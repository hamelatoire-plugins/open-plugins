use crate::modes::{Dither, QuantizeMode, RateMode};
use crate::presets::{KEPT, PRESETS};
use crate::{bits_to_string, BitcrusherParams, Shared, SCOPE_LEN};
use crusher::quantize::quantize;
use egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};
use look::{choice, panel, panel_title, set, title, toggle, Knob, Theme};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use update_notice::{Product, Updates};
use user_presets::PresetMenu;

/// The family's look, in the plugin's own accent (ADR 0018 at the root). Bits is turned down from
/// its neutral value to crush more, so a knob below its neutral keeps the accent.
const THEME: Theme = Theme::new(Color32::from_rgb(255, 150, 60)).with_negative(Color32::from_rgb(255, 150, 60));
const INPUT: Color32 = Color32::from_rgb(110, 160, 210);

/// How fast the level meters fall, in dB per second.
const METER_FALL_DB: f32 = 24.0;
const METER_FLOOR_DB: f32 = -60.0;
const METER_WIDTH: f32 = 170.0;
/// The display's top and bottom, in full scale.
const SCOPE_RANGE: f32 = 1.1;
/// Quantizer levels are drawn behind the waveform up to this many bits.
const MAX_GRID_BITS: f64 = 6.0;
/// The strip over the waveform, for its names and its own controls.
const SCOPE_HEADER: f32 = 28.0;
/// The knobs and the two rows of switches under them.
const CONTROLS_HEIGHT: f32 = 172.0;

/// How many samples the display spans.
const ZOOMS: [(usize, &str); 4] = [(256, "256"), (1024, "1k"), (4096, "4k"), (16384, "16k")];

/// What the display remembers between frames.
struct State {
    /// In L, In R, Out L, Out R in dB, falling at `METER_FALL_DB`.
    meters_db: [f32; 4],
    max_db: [f32; 4],
    zoom: usize,
    /// Starts the view on a rising zero crossing of the input, so a steady tone stands still.
    sync: bool,
    frozen: bool,
    input: Vec<f32>,
    crushed: Vec<f32>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            meters_db: [METER_FLOOR_DB; 4],
            max_db: [f32::NEG_INFINITY; 4],
            zoom: 1024,
            sync: true,
            frozen: false,
            input: Vec::new(),
            crushed: Vec::new(),
        }
    }
}

impl State {
    fn update(&mut self, shared: &Shared, dt: f32) {
        let peaks = shared.input_peaks.iter().chain(shared.output_peaks.iter());
        for (i, peak) in peaks.enumerate() {
            let gain = peak.swap(0.0, Ordering::Relaxed);
            let db = util::gain_to_db(gain).max(METER_FLOOR_DB);
            self.meters_db[i] = db.max(self.meters_db[i] - METER_FALL_DB * dt);
            if gain > 0.0 {
                self.max_db[i] = self.max_db[i].max(util::gain_to_db(gain));
            }
        }
        if !self.frozen {
            self.read_scope(shared);
        }
    }

    /// Copies the `zoom` samples to show out of the shared ring.
    fn read_scope(&mut self, shared: &Shared) {
        let scope = &shared.scope;
        let written = scope.written.load(Ordering::Acquire);
        let span = self.zoom;
        let available = written.min(SCOPE_LEN);
        self.input.clear();
        self.crushed.clear();
        if available < span {
            return;
        }
        let read = |buffer: &[AtomicF32], at: usize| buffer[at % SCOPE_LEN].load(Ordering::Relaxed);
        // The newest start that still shows `span` samples, moved back to a rising zero
        // crossing when syncing. Look back at most one more span.
        let mut start = written - span;
        if self.sync {
            let oldest = written - available;
            let limit = start.saturating_sub(span).max(oldest + 1);
            let mut at = start;
            while at > limit {
                if read(&scope.input, at - 1) < 0.0 && read(&scope.input, at) >= 0.0 {
                    start = at;
                    break;
                }
                at -= 1;
            }
        }
        for at in start..start + span {
            self.input.push(read(&scope.input, at));
            self.crushed.push(read(&scope.crushed, at));
        }
    }
}

/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-bitcrusher", name: "OpenBitcrusher", version: env!("CARGO_PKG_VERSION") };
const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(880.0, 560.0);
/// As wide as the default: the header's presets and Updates menu need it.
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(880.0, 520.0);

pub type Editor = EguiEditor<BitcrusherEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<BitcrusherParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        BitcrusherEditor::new(params, shared),
    )
}

pub struct BitcrusherEditor {
    params: Arc<BitcrusherParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    state: State,
    /// The preset menu, with the user presets (ADR 0015).
    presets: PresetMenu,
    /// The opt-in update check (ADR 0017). Lives in the editor only; `process` never sees it.
    updates: Updates,
}

impl NiceEguiApp for BitcrusherEditor {
    fn build(
        &mut self,
        ctx: egui::Context,
        gui: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        THEME.apply(&ctx);
        self.gui = Some(gui);
        self.presets.refresh();
        // Only does anything if the user has turned the update check on (ADR 0017).
        self.updates.start();
        Ok(())
    }

    fn editor_closed(&mut self) {
        self.gui = None;
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut nice_plug_egui::Frame) {
        self.draw(ui);
    }
}

impl BitcrusherEditor {
    fn new(params: Arc<BitcrusherParams>, shared: Arc<Shared>) -> Self {
        Self {
            presets: PresetMenu::new(crate::BitcrusherPlugin::NAME, crate::BitcrusherPlugin::CLAP_ID, &KEPT, params.user_preset.clone()),
            params,
            shared,
            gui: None,
            state: State::default(),
            updates: Updates::new(PRODUCT),
        }
    }

    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        let setter = &gui.param_setter();
        let params = &*self.params;
        let shared = &*self.shared;
        let state = &mut self.state;
        let presets = &mut self.presets;
        let updates = &mut self.updates;

        ui.ctx().request_repaint();
        let dt = ui.input(|i| i.stable_dt).min(0.1);
        state.update(shared, dt);

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                top_bar(ui, params, gui, presets, updates);
                ui.add_space(8.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let upper = Rect::from_min_max(full.min, Pos2::new(full.right(), full.bottom() - CONTROLS_HEIGHT - 10.0));
                let meter_rect = Rect::from_min_max(Pos2::new(upper.right() - METER_WIDTH, upper.top()), upper.max);
                let scope_rect = Rect::from_min_max(upper.min, Pos2::new(meter_rect.left() - 10.0, upper.bottom()));
                let bottom = Rect::from_min_max(Pos2::new(full.left(), full.bottom() - CONTROLS_HEIGHT), full.max);
                scope(ui, scope_rect, params, state);
                view_controls(ui, scope_rect, state);
                meters(ui, meter_rect, state);
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(bottom));
                controls(&mut child, setter, params);
            });
        });
    }
}

fn top_bar(ui: &mut egui::Ui, params: &BitcrusherParams, gui: &GuiContext, presets: &mut PresetMenu, updates: &mut Updates) {
    ui.horizontal(|ui| {
        title(ui, &THEME, "OPEN BITCRUSHER");
        ui.add_space(16.0);
        ui.label(RichText::new("PRESET").size(12.0).color(THEME.label));
        presets.ui(ui, params, gui, &PRESETS);
        ui.add_space(8.0);
        updates.menu(ui);
    });
}

/// The waveform's own controls, at the right of the strip over it: the span, Sync and Freeze.
fn view_controls(ui: &mut egui::Ui, rect: Rect, state: &mut State) {
    let row = Rect::from_min_max(Pos2::new(rect.left() + 220.0, rect.top() + 3.0), Pos2::new(rect.right() - 8.0, rect.top() + 25.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(row));
    let ui = &mut child;
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if choice(ui, state.frozen, "Freeze", "Stops the waveform so you can look at it", 0.0).clicked() {
            state.frozen = !state.frozen;
        }
        if choice(ui, state.sync, "Sync", "Starts the view on a rising zero crossing, so a steady tone stands still", 0.0).clicked() {
            state.sync = !state.sync;
        }
        ui.add_space(8.0);
        for &(zoom, name) in ZOOMS.iter().rev() {
            let hover = format!("Shows the last {zoom} samples");
            if choice(ui, state.zoom == zoom, name, &hover, 0.0).clicked() {
                state.zoom = zoom;
            }
        }
        ui.label(RichText::new("SAMPLES").size(12.0).color(THEME.label));
    });
}

/// A row of choices for an enum parameter.
fn choices<E: Enum + PartialEq + Copy + 'static>(ui: &mut egui::Ui, setter: &ParamSetter, param: &EnumParam<E>, options: &[(E, &str)]) {
    let current = param.value();
    for &(option, hover) in options {
        let name = E::variants()[option.to_index()];
        if choice(ui, current == option, name, hover, 0.0).clicked() {
            set(setter, param, option);
        }
    }
}

/// The bit depth the crusher uses, which is rounded unless the fractional mode is on.
fn effective_bits(params: &BitcrusherParams) -> f32 {
    let bits = params.bits.value();
    if params.fractional.value() {
        bits
    } else {
        bits.round()
    }
}

/// The knobs and switches in three sections: the two that crush, then the levels. Each section's
/// switches are in two rows under its knobs.
fn controls(ui: &mut egui::Ui, setter: &ParamSetter, params: &BitcrusherParams) {
    let rect = ui.max_rect();
    let gap = 10.0;
    let width = rect.width() - 2.0 * gap;
    let mut left = rect.left();
    let mut section = |title: &str, share: f32| {
        let r = Rect::from_min_size(Pos2::new(left, rect.top()), Vec2::new(width * share, rect.height()));
        left = r.right() + gap;
        panel(ui.painter(), r, THEME.panel);
        panel_title(ui.painter(), &THEME, r, title);
        r
    };
    let bits_rect = section("BIT DEPTH", 0.32);
    let rate_rect = section("SAMPLE RATE", 0.36);
    let level_rect = section("LEVEL", 0.32);
    // The `i`th of `n` places for a knob in a section.
    let place = |r: Rect, i: usize, n: usize| {
        let cell = (r.width() - 8.0) / n as f32;
        Rect::from_min_size(Pos2::new(r.left() + 4.0 + cell * i as f32, r.top() + 26.0), Vec2::new(cell, 84.0))
    };

    let snap = !params.fractional.value();
    let shown = bits_to_string(effective_bits(params));
    Knob::new(&params.bits, "BITS")
        .hover("How many bits each sample keeps: 2 to this power is the number of levels")
        .origin(crusher::quantize::MAX_BITS)
        .value(&shown)
        .whole_units(snap)
        .show(ui, setter, &THEME, place(bits_rect, 0, 2));
    // Beside the knob, since it changes how it turns.
    let beside = Rect::from_center_size(place(bits_rect, 1, 2).center_top() + Vec2::new(0.0, 22.0), Vec2::new(90.0, 22.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(beside).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let hover = "Lets the bit depth fall between whole bits, for smooth sweeps";
    toggle(&mut child, setter, &THEME, &params.fractional, "Fractional", hover, THEME.accent);
    switch_row(ui, bits_rect, 0, "QUANTIZER", |ui| {
        let options = [
            (QuantizeMode::MidTread, "A level at zero, like an integer converter: silence stays silent"),
            (QuantizeMode::MidRise, "Levels either side of zero, symmetric: even quiet signals toggle between two levels"),
        ];
        choices(ui, setter, &params.quantize, &options);
    });
    switch_row(ui, bits_rect, 1, "DITHER", |ui| {
        let options = [
            (Dither::Off, "No dither: the error follows the signal, the gritty sound"),
            (Dither::Tpdf, "Triangular dither of one step, without noise shaping: turns the distortion into steady hiss"),
        ];
        choices(ui, setter, &params.dither, &options);
    });

    let area = place(rate_rect, 0, 2);
    if params.rate_mode.value() == RateMode::Hertz {
        Knob::new(&params.rate, "RATE").hover("The rate the samples are held at").origin(crate::MAX_RATE_HZ).show(ui, setter, &THEME, area);
    } else {
        Knob::new(&params.downsample, "DOWNSAMPLE")
            .hover("How many host samples each one is held for")
            .origin(1.0)
            .show(ui, setter, &THEME, area);
    }
    Knob::new(&params.jitter, "JITTER").hover("Varies the length of each hold at random, like a wobbly converter clock").show(
        ui,
        setter,
        &THEME,
        place(rate_rect, 1, 2),
    );
    switch_row(ui, rate_rect, 0, "SET BY", |ui| {
        let options = [
            (RateMode::Factor, "Holds each sample for a number of host samples"),
            (RateMode::Hertz, "Holds samples at a rate in hertz, the same at any host rate"),
        ];
        choices(ui, setter, &params.rate_mode, &options);
    });
    switch_row(ui, rate_rect, 1, "FILTERS", |ui| {
        let hover = "Low-passes the input below the reduced rate's Nyquist frequency, so nothing folds back";
        toggle(ui, setter, &THEME, &params.pre_filter, "Anti-alias", hover, THEME.accent);
        steep_switch(ui, setter, params);
        let hover = "Low-passes the held steps at the same frequency, rounding them off";
        toggle(ui, setter, &THEME, &params.post_filter, "Smooth", hover, THEME.accent);
    });

    let hover = "The level into the crusher. It clips at full scale";
    Knob::new(&params.drive, "DRIVE").hover(hover).origin(0.0).show(ui, setter, &THEME, place(level_rect, 0, 3));
    let hover = "The crushed sound against the dry one";
    Knob::new(&params.mix, "MIX").hover(hover).show(ui, setter, &THEME, place(level_rect, 1, 3));
    let hover = "The level after the mix";
    Knob::new(&params.output, "OUTPUT").hover(hover).origin(0.0).show(ui, setter, &THEME, place(level_rect, 2, 3));
    switch_row(ui, level_rect, 0, "", |ui| {
        let hover = "Removes the offset low bit depths leave (5 Hz high pass)";
        toggle(ui, setter, &THEME, &params.dc_blocker, "DC Blocker", hover, THEME.accent);
    });
}

/// Steep, dimmed while Anti-alias is off, since it only adds to that filter.
fn steep_switch(ui: &mut egui::Ui, setter: &ParamSetter, params: &BitcrusherParams) {
    let active = params.pre_filter.value();
    ui.scope(|ui| {
        if !active && !params.steep_filter.value() {
            ui.visuals_mut().override_text_color = Some(THEME.dim);
        }
        let hover = "Adds an eighth-order low pass to the anti-alias filter: about 40 dB less aliasing, a little less top end. Only heard with Anti-alias on";
        toggle(ui, setter, &THEME, &params.steep_filter, "Steep", hover, if active { THEME.accent } else { THEME.off });
    });
}

/// One of the two rows of switches under a section's knobs, with its `name` at the left if it
/// has one.
fn switch_row(ui: &mut egui::Ui, section: Rect, row: usize, name: &str, add: impl FnOnce(&mut egui::Ui)) {
    let top = section.top() + 116.0 + 26.0 * row as f32;
    let area = Rect::from_min_max(Pos2::new(section.left() + 12.0, top), Pos2::new(section.right() - 10.0, top + 22.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(egui::Layout::left_to_right(egui::Align::Center)));
    child.spacing_mut().item_spacing.x = 4.0;
    if !name.is_empty() {
        child.label(RichText::new(name).size(12.0).color(THEME.label));
        child.add_space(4.0);
    }
    add(&mut child);
}

/// The waveform: the input after the drive in blue, the crushed signal in orange, over the
/// quantizer's levels when there are few enough to see.
fn scope(ui: &mut egui::Ui, rect: Rect, params: &BitcrusherParams, state: &State) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.graph);
    let plot = Rect::from_min_max(rect.min + Vec2::new(24.0, SCOPE_HEADER), rect.max - Vec2::new(8.0, 4.0));
    let y_for = |v: f32| plot.center().y - (v / SCOPE_RANGE).clamp(-1.0, 1.0) * plot.height() / 2.0;

    // Full scale and zero.
    for v in [-1.0, 0.0, 1.0] {
        painter.line_segment([Pos2::new(plot.left(), y_for(v)), Pos2::new(plot.right(), y_for(v))], Stroke::new(1.0_f32, THEME.grid));
        painter.text(
            Pos2::new(plot.left() - 6.0, y_for(v)),
            Align2::RIGHT_CENTER,
            format!("{v:.0}"),
            FontId::proportional(10.0),
            THEME.label,
        );
    }
    // The quantizer's levels.
    let bits = effective_bits(params) as f64;
    if bits <= MAX_GRID_BITS {
        let mode = params.quantize.value();
        let count = (bits.exp2().ceil() as usize).max(2);
        let mut last = f64::NAN;
        for i in 0..=count * 4 {
            let x = -1.0 + 2.0 * i as f64 / (count * 4) as f64;
            let level = quantize(x, bits, mode.into());
            if level != last {
                last = level;
                let y = y_for(level as f32);
                painter.line_segment(
                    [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
                    Stroke::new(1.0_f32, THEME.accent.gamma_multiply(0.15)),
                );
            }
        }
    }

    draw_trace(&painter, plot, &state.input, INPUT.gamma_multiply(0.8), 1.2, false, &y_for);
    draw_trace(&painter, plot, &state.crushed, THEME.accent, 1.6, true, &y_for);

    painter.text(rect.left_top() + Vec2::new(12.0, 7.0), Align2::LEFT_TOP, "Input (after drive)", FontId::proportional(12.0), INPUT);
    painter.text(rect.left_top() + Vec2::new(130.0, 7.0), Align2::LEFT_TOP, "Crushed", FontId::proportional(12.0), THEME.accent);
    if state.frozen {
        painter.text(plot.right_bottom() + Vec2::new(-4.0, -2.0), Align2::RIGHT_BOTTOM, "FROZEN", FontId::proportional(12.0), THEME.text);
    }
}

/// Draws `samples` across `plot`: as steps or lines while there's room for every sample, as a
/// min-max band per pixel when there isn't.
fn draw_trace(painter: &egui::Painter, plot: Rect, samples: &[f32], color: Color32, width: f32, steps: bool, y_for: &dyn Fn(f32) -> f32) {
    if samples.len() < 2 {
        return;
    }
    let n = samples.len();
    let columns = plot.width().floor().max(1.0) as usize;
    let stroke = Stroke::new(width, color);
    if n <= columns {
        let dx = plot.width() / (n - 1) as f32;
        let mut points = Vec::with_capacity(n * 2);
        for (i, &v) in samples.iter().enumerate() {
            let x = plot.left() + i as f32 * dx;
            if steps && i > 0 {
                points.push(Pos2::new(x, y_for(samples[i - 1])));
            }
            points.push(Pos2::new(x, y_for(v)));
        }
        painter.add(Shape::line(points, stroke));
    } else {
        let per = n as f32 / columns as f32;
        let mut previous = samples[0];
        for c in 0..columns {
            let from = (c as f32 * per) as usize;
            let to = (((c + 1) as f32 * per) as usize).clamp(from + 1, n);
            // Include the last sample of the column before, so the trace stays joined.
            let (lo, hi) = samples[from..to].iter().fold((previous, previous), |(lo, hi), &v| (lo.min(v), hi.max(v)));
            previous = samples[to - 1];
            let x = plot.left() + c as f32 + 0.5;
            painter
                .line_segment([Pos2::new(x, y_for(hi) - width / 2.0), Pos2::new(x, y_for(lo) + width / 2.0)], Stroke::new(1.0_f32, color));
        }
    }
}

/// The input and output peak meters for L and R, with the highest level so far below each bar.
fn meters(ui: &mut egui::Ui, rect: Rect, state: &mut State) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.panel);
    let inner = rect.shrink(10.0);
    let top = inner.top() + 40.0;
    let bottom = inner.bottom() - 26.0;
    let y_for = |db: f32| top + (db / METER_FLOOR_DB).clamp(0.0, 1.0) * (bottom - top);

    let scale_x = inner.left() + 20.0;
    for db in (0..=60).step_by(12) {
        let text = if db == 0 { "0".to_owned() } else { format!("-{db}") };
        painter.text(Pos2::new(scale_x, y_for(-(db as f32))), Align2::RIGHT_CENTER, text, FontId::proportional(11.0), THEME.label);
    }

    let gap = 4.0;
    let group_gap = 10.0;
    let bar_width = ((inner.right() - scale_x - 6.0) - 2.0 * gap - group_gap) / 4.0;
    let mut x = scale_x + 6.0;
    for group in 0..2 {
        let group_left = x;
        for side in 0..2 {
            let i = group * 2 + side;
            let bar = Rect::from_min_max(Pos2::new(x, top), Pos2::new(x + bar_width, bottom));
            painter.text(
                Pos2::new(bar.center().x, top - 4.0),
                Align2::CENTER_BOTTOM,
                ["L", "R"][side],
                FontId::proportional(11.0),
                THEME.label,
            );
            painter.rect_filled(bar, 2.0, THEME.graph);
            let db = state.meters_db[i];
            let color = if db > -0.1 { THEME.clip } else { THEME.level };
            painter.rect_filled(Rect::from_min_max(Pos2::new(bar.left(), y_for(db)), bar.max), 2.0, color.gamma_multiply(0.9));
            let max = state.max_db[i];
            if max.is_finite() {
                let y = y_for(max.min(0.0));
                painter.line_segment(
                    [Pos2::new(bar.left(), y), Pos2::new(bar.right(), y)],
                    Stroke::new(1.5_f32, if max > -0.1 { THEME.clip } else { THEME.text }),
                );
            }
            let max_rect = Rect::from_center_size(Pos2::new(bar.center().x, inner.bottom() - 8.0), Vec2::new(bar_width + gap, 18.0));
            let response = ui.interact(max_rect, ui.scope_id().with(("max", i)), Sense::click());
            painter.text(
                max_rect.center(),
                Align2::CENTER_CENTER,
                // Over full scale reads CLIP, so the warning isn't colour alone (ADR 0020).
                if max > -0.1 {
                    "CLIP".to_owned()
                } else if max.is_finite() {
                    format!("{max:.0}")
                } else {
                    "-inf".to_owned()
                },
                FontId::monospace(10.0),
                if max > -0.1 { THEME.clip } else { THEME.text },
            );
            if response.on_hover_text("Highest level so far. Click to reset.").clicked() {
                state.max_db[i] = f32::NEG_INFINITY;
            }
            x += bar_width + gap;
        }
        painter.text(
            Pos2::new((group_left + x - gap) / 2.0, inner.top()),
            Align2::CENTER_TOP,
            ["In", "Out"][group],
            FontId::proportional(14.0),
            THEME.text,
        );
        x += group_gap - gap;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accessibility::{contrast, delta_e, linear, simulate};
    use crate::tests::set_plain;
    use look::headless::Headless;

    fn rgb(c: Color32) -> [u8; 3] {
        [c.r(), c.g(), c.b()]
    }

    const PANELS: [Color32; 3] = [THEME.background, THEME.panel, THEME.graph];

    #[test]
    fn every_text_colour_reads_at_4_5_to_1_on_every_panel() {
        let colours = [
            ("LABEL", THEME.label),
            ("TEXT", THEME.text),
            ("ACCENT", THEME.accent),
            ("INPUT", INPUT),
            ("CLIP", THEME.clip),
            ("METER", THEME.level),
        ];
        for (name, colour) in colours {
            for bg in PANELS {
                let ratio = contrast(rgb(colour), rgb(bg));
                assert!(ratio >= 4.5, "{name} on {bg:?} is {ratio:.2}");
            }
        }
    }

    /// The input and crushed traces are blue and orange, which stay apart under every
    /// simulation; the crushed one is also drawn in steps and named in the corner.
    #[test]
    fn the_two_traces_stay_apart_under_colour_vision_deficiency() {
        for kind in ["protan", "deutan", "tritan"] {
            let d = delta_e(simulate(rgb(INPUT), kind), simulate(rgb(THEME.accent), kind));
            assert!(d > 20.0, "INPUT and ACCENT under {kind}: {d:.1}");
        }
    }

    /// The meter's green and the clip red come close for a deuteranope, which is why a clip
    /// also reads CLIP under the bar.
    #[test]
    fn clip_is_not_told_by_colour_alone() {
        let normal = delta_e(linear(rgb(THEME.level)), linear(rgb(THEME.clip)));
        let deutan = delta_e(simulate(rgb(THEME.level), "deutan"), simulate(rgb(THEME.clip), "deutan"));
        assert!(deutan < normal, "normal {normal:.1}, deutan {deutan:.1}");
        assert!(include_str!("editor.rs").contains(&["\"CL", "IP\""].concat()));
    }

    /// Plays a sine through the crusher and leaves what it shows in `shared`, as `process` does,
    /// so a picture shows it at work.
    fn play(params: &BitcrusherParams, shared: &Shared) {
        let sample_rate = 48_000.0;
        let settings = params.settings(sample_rate);
        let mut crusher = crusher::Crusher::new(sample_rate, &settings);
        let mut peaks = [0.0_f32; 2];
        for n in 0..SCOPE_LEN {
            let x = 0.8 * (std::f32::consts::TAU * 100.0 * n as f32 / sample_rate).sin();
            let mut frame = [x; 2];
            let tap = crusher.process(&settings, &mut frame);
            shared.scope.input[n].store(tap.input, Ordering::Relaxed);
            shared.scope.crushed[n].store(tap.crushed, Ordering::Relaxed);
            peaks = [peaks[0].max(x.abs()), peaks[1].max(frame[0].abs())];
        }
        shared.scope.written.store(SCOPE_LEN, Ordering::Release);
        for c in 0..2 {
            shared.input_peaks[c].store(peaks[0], Ordering::Relaxed);
            shared.output_peaks[c].store(peaks[1], Ordering::Relaxed);
        }
    }

    /// The window with `set_up` applied, after the two frames egui needs to settle its layout.
    fn window(size: LogicalSize<f32>, set_up: impl FnOnce(&crate::BitcrusherPlugin)) -> (BitcrusherEditor, Headless) {
        let plugin = crate::BitcrusherPlugin::default();
        set_up(&plugin);
        let mut editor = BitcrusherEditor::new(plugin.params.clone(), plugin.shared.clone());
        let mut window = Headless::new(size.width, size.height);
        THEME.apply(window.ctx());
        editor.gui = Some(window.gui());
        window.frame(vec![], |ui| editor.draw(ui));
        window.frame(vec![], |ui| editor.draw(ui));
        (editor, window)
    }

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, picture) in [(MIN_SIZE, "bitcrusher-smallest"), (WINDOW_SIZE, "bitcrusher")] {
            let (mut editor, mut window) = window(size, |_| ());
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            for control in [
                "BITS: ",
                "Fractional",
                "Mid-tread",
                "Mid-rise",
                "Off",
                "TPDF",
                "DOWNSAMPLE: ",
                "JITTER: ",
                "Factor",
                "Hz",
                "Anti-alias",
                "Steep",
                "Smooth",
                "DRIVE: ",
                "MIX: ",
                "OUTPUT: ",
                "DC Blocker",
                "Sync",
                "Freeze",
            ] {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }

    /// The longest values, and the rate in hertz. `picture` fails if any texts overlap.
    #[test]
    fn the_smallest_window_has_room_for_the_longest_texts() {
        let (_editor, window) = window(MIN_SIZE, |plugin| {
            let params = &plugin.params;
            set_plain(&params.fractional, true);
            set_plain(&params.bits, 12.34);
            set_plain(&params.rate_mode, RateMode::Hertz);
            set_plain(&params.rate, 44_100.0);
            set_plain(&params.jitter, 1.0);
            set_plain(&params.steep_filter, true);
            set_plain(&params.drive, crate::DRIVE_MAX_DB);
            set_plain(&params.output, crate::OUTPUT_MIN_DB);
            play(params, &plugin.shared);
        });
        window.picture("bitcrusher-longest");
    }

    /// The README's and the website's picture: 3 bits, held 24 samples.
    #[test]
    fn the_window_shows_a_crusher_at_work() {
        let (_editor, window) = window(WINDOW_SIZE, |plugin| {
            set_plain(&plugin.params.bits, 3.0);
            set_plain(&plugin.params.downsample, 24.0);
            play(&plugin.params, &plugin.shared);
        });
        window.picture("bitcrusher-playing");
    }
}
