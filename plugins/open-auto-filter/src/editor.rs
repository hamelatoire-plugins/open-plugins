use crate::auto_filter::modulated_cutoff;
use crate::filter::{self, MAX_STAGES};
use crate::lfo::{shape_value, Shape};
use crate::presets::{KEPT, PRESETS};
use crate::{AutoFilterParams, ModeParam, OpenAutoFilter, ShapeParam, Shared, SlopeParam, FLOOR_DB};
use egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape as Path, Stroke, Vec2};
use look::{at_right, choice, header, in_out_meters, keep_arrows, panel, panel_title, set, title, together, toggle, Knob, Theme, BLUE};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;
use update_notice::{Product, Updates};
use user_presets::PresetMenu;

/// The family's look, in the family's blue (ADR 0018 at the root).
const THEME: Theme = Theme::new(BLUE);
/// The right channel, when it differs from the left.
const RIGHT: Color32 = Color32::from_rgb(190, 120, 235);

/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-auto-filter", name: "OpenAutoFilter", version: env!("CARGO_PKG_VERSION") };
const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(1000.0, 620.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(960.0, 580.0);

/// The knobs and the two rows of switches under them.
const CONTROLS_HEIGHT: f32 = 172.0;

const METER_MIN: f32 = -60.0;
const METER_MAX: f32 = 6.0;
const FALL_DB_PER_SECOND: f32 = 30.0;
/// The response graph's ranges.
const FREQ_MIN: f32 = 20.0;
const FREQ_MAX: f32 = 20_000.0;
const DB_MIN: f32 = -48.0;
const DB_MAX: f32 = 30.0;

pub type Editor = EguiEditor<AutoFilterEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<AutoFilterParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        AutoFilterEditor::new(params, shared),
    )
}

/// The meters as drawn: they jump up to a new peak and fall back slowly.
struct Meters {
    input: [f32; 2],
    output: [f32; 2],
    last: Option<Instant>,
}

impl Default for Meters {
    fn default() -> Self {
        Self { input: [FLOOR_DB; 2], output: [FLOOR_DB; 2], last: None }
    }
}

impl Meters {
    fn update(&mut self, shared: &Shared) {
        let now = Instant::now();
        let fall = self.last.map_or(0.0, |t| (now - t).as_secs_f32()) * FALL_DB_PER_SECOND;
        self.last = Some(now);
        for c in 0..2 {
            self.input[c] = (self.input[c] - fall).max(shared.input_peak[c].swap(FLOOR_DB, Ordering::Relaxed));
            self.output[c] = (self.output[c] - fall).max(shared.output_peak[c].swap(FLOOR_DB, Ordering::Relaxed));
        }
    }
}

pub struct AutoFilterEditor {
    params: Arc<AutoFilterParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    meters: Meters,
    /// The preset menu, with the user presets (ADR 0016).
    presets: PresetMenu,
    /// The opt-in update check (ADR 0017). Lives in the editor only; `process` never sees it.
    updates: Updates,
}

impl NiceEguiApp for AutoFilterEditor {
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

impl AutoFilterEditor {
    fn new(params: Arc<AutoFilterParams>, shared: Arc<Shared>) -> Self {
        Self {
            presets: PresetMenu::new(OpenAutoFilter::NAME, OpenAutoFilter::CLAP_ID, &KEPT, params.user_preset.clone()),
            params,
            shared,
            gui: None,
            meters: Meters::default(),
            updates: Updates::new(PRODUCT),
        }
    }

    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        let setter = &gui.param_setter();
        let (params, shared) = (&*self.params, &*self.shared);
        self.meters.update(shared);
        let meters = &self.meters;
        ui.ctx().request_repaint();

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                top_bar(ui, gui, params, shared, &mut self.presets, &mut self.updates);
                ui.add_space(6.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let gap = 10.0;
                let bottom = Rect::from_min_max(Pos2::new(full.left(), full.bottom() - CONTROLS_HEIGHT), full.max);
                let top = Rect::from_min_max(full.min, Pos2::new(full.right(), bottom.top() - gap));
                let meters_rect = Rect::from_min_max(Pos2::new(top.right() - 120.0, top.top()), top.max);
                let lfo_rect = Rect::from_min_max(
                    Pos2::new(meters_rect.left() - gap - 250.0, top.top()),
                    Pos2::new(meters_rect.left() - gap, top.bottom()),
                );
                let graph_rect = Rect::from_min_max(top.min, Pos2::new(lfo_rect.left() - gap, top.bottom()));

                response_graph(ui, setter, graph_rect, params, shared);
                lfo_view(ui, lfo_rect, params, shared);
                level_meters(ui, meters_rect, meters, shared);
                controls(ui, setter, bottom, params, shared);
            });
        });
    }
}

/// The title, the preset and what the host is doing.
fn top_bar(
    ui: &mut egui::Ui,
    gui: &GuiContext,
    params: &AutoFilterParams,
    shared: &Shared,
    presets: &mut PresetMenu,
    updates: &mut Updates,
) {
    header(ui, |ui| {
        title(ui, &THEME, "OPEN AUTO FILTER");
        ui.add_space(16.0);
        together(ui, "preset", |ui| {
            ui.label(RichText::new("PRESET").color(THEME.label));
            presets.ui(ui, params, gui, &PRESETS);
        });
        ui.add_space(8.0);
        updates.menu(ui);
        at_right(ui, |ui| {
            let tempo = shared.tempo.load(Ordering::Relaxed);
            let playing = shared.playing.load(Ordering::Relaxed);
            let text = if tempo > 0.0 { format!("{tempo:.1} BPM") } else { "no host tempo (120 BPM)".to_owned() };
            ui.label(RichText::new(text).color(if playing { THEME.accent } else { THEME.label }));
        });
    });
}

fn x_of_freq(plot: Rect, freq: f32) -> f32 {
    plot.left() + (freq / FREQ_MIN).log10() / (FREQ_MAX / FREQ_MIN).log10() * plot.width()
}

fn freq_of_x(plot: Rect, x: f32) -> f32 {
    FREQ_MIN * (FREQ_MAX / FREQ_MIN).powf(((x - plot.left()) / plot.width()).clamp(0.0, 1.0))
}

/// The filter's response: faint at the knob's cutoff, bright where the LFO and envelope have
/// moved it now, with the LFO's sweep shaded. Drag the handle sideways for the cutoff and up
/// or down for the resonance.
fn response_graph(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &AutoFilterParams, shared: &Shared) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.graph);
    let plot = Rect::from_min_max(rect.min + Vec2::new(34.0, 30.0), rect.max - Vec2::new(12.0, 22.0));
    let y_of = |db: f32| plot.bottom() - (db - DB_MIN) / (DB_MAX - DB_MIN) * plot.height();
    let sample_rate = shared.sample_rate.load(Ordering::Relaxed);

    for freq in [50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10_000.0] {
        let x = x_of_freq(plot, freq);
        painter.line_segment([Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())], Stroke::new(1.0, THEME.faint));
        let text = if freq >= 1000.0 { format!("{}k", freq / 1000.0) } else { format!("{freq}") };
        painter.text(Pos2::new(x, plot.bottom() + 4.0), Align2::CENTER_TOP, text, FontId::proportional(10.0), THEME.dim);
    }
    for db in [-36.0, -24.0, -12.0, 0.0, 12.0, 24.0] {
        let y = y_of(db);
        painter.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            Stroke::new(1.0, if db == 0.0 { THEME.grid } else { THEME.faint }),
        );
        painter.text(Pos2::new(plot.left() - 6.0, y), Align2::RIGHT_CENTER, format!("{db:.0}"), FontId::proportional(10.0), THEME.dim);
    }
    painter.text(Pos2::new(plot.left() - 6.0, plot.top()), Align2::RIGHT_CENTER, "dB", FontId::proportional(10.0), THEME.dim);
    painter.text(Pos2::new(plot.right(), plot.bottom() + 4.0), Align2::RIGHT_TOP, "Hz", FontId::proportional(10.0), THEME.dim);

    let base = params.cutoff.value();
    let depth = params.lfo_depth.value();
    let (mode, slope) = (params.mode.value().mode(), params.slope.value().slope());
    let q = filter::resonance_to_q(params.resonance.value());

    // The LFO's sweep.
    if depth > 0.0 {
        let lo = x_of_freq(plot, modulated_cutoff(base, -depth, sample_rate).max(FREQ_MIN));
        let hi = x_of_freq(plot, modulated_cutoff(base, depth, sample_rate).min(FREQ_MAX));
        painter.rect_filled(Rect::from_x_y_ranges(lo..=hi, plot.y_range()), 0.0, THEME.accent.gamma_multiply(0.07));
    }

    let curve = |cutoff: f32| -> Vec<Pos2> {
        let (stages, n) = filter::design(mode, slope, filter::warp(filter::clamp_cutoff(cutoff, sample_rate), sample_rate), q);
        let stages: &[filter::Coefs] = &stages[..n.min(MAX_STAGES)];
        let count = plot.width().max(2.0) as usize;
        (0..=count)
            .map(|i| {
                let x = plot.left() + plot.width() * i as f32 / count as f32;
                let freq = freq_of_x(plot, x).min(sample_rate * 0.4999);
                // A little past the plot's floor, where it's cut off, so a deep cut doesn't draw a line there.
                Pos2::new(x, y_of(filter::response_db(stages, freq, sample_rate).clamp(DB_MIN - 12.0, DB_MAX)))
            })
            .collect()
    };
    let in_plot = painter.with_clip_rect(plot);
    in_plot.add(Path::line(curve(base), Stroke::new(1.5, THEME.label.gamma_multiply(0.5))));

    let left = shared.cutoff[0].load(Ordering::Relaxed);
    let right = shared.cutoff[1].load(Ordering::Relaxed);
    let stereo = shared.channels.load(Ordering::Relaxed) > 1 && (left / right - 1.0).abs() > 0.01;
    if stereo {
        // Dashed, so the two channels differ by more than colour (ADR 0020).
        in_plot.extend(Path::dashed_line(&curve(right), Stroke::new(2.0, RIGHT), 6.0, 4.0));
        let x = x_of_freq(plot, right);
        painter.line_segment([Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())], Stroke::new(1.0, RIGHT.gamma_multiply(0.4)));
    }
    in_plot.add(Path::line(curve(left), Stroke::new(2.5, THEME.accent)));
    let x = x_of_freq(plot, left);
    painter.line_segment([Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())], Stroke::new(1.0, THEME.accent.gamma_multiply(0.4)));

    // The handle: the knob's cutoff across, the resonance up.
    let handle =
        Pos2::new(x_of_freq(plot, base), plot.top() + (1.0 - params.resonance.value()) * plot.height() * 0.5 + plot.height() * 0.1);
    let id = ui.scope_id().with("handle");
    let response = ui.interact(Rect::from_center_size(handle, Vec2::splat(22.0)), id, Sense::click_and_drag()).on_hover_text(
        "Drag sideways to set the cutoff, up or down for the resonance. Double-click to reset both. With focus, the arrow keys move it.",
    );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Slider,
            true,
            format!("Filter handle: cutoff {}, resonance {}", params.cutoff, params.resonance),
        )
    });
    // With focus, left and right move the cutoff and up and down the resonance (ADR 0020).
    if response.has_focus() {
        keep_arrows(ui, response.id);
        let (across, up) = ui.input(|i| {
            let fine = if i.modifiers.shift { 0.1 } else { 1.0 };
            let across = (i.key_pressed(egui::Key::ArrowRight) as i32 - i.key_pressed(egui::Key::ArrowLeft) as i32) as f32;
            let up = (i.key_pressed(egui::Key::ArrowUp) as i32 - i.key_pressed(egui::Key::ArrowDown) as i32) as f32;
            (across * fine, up * fine)
        });
        for (param, steps) in [(&params.cutoff, across), (&params.resonance, up)] {
            if steps != 0.0 {
                setter.begin_set_parameter(param);
                setter.set_parameter_normalized(param, (param.unmodulated_normalized_value() + steps * 0.01).clamp(0.0, 1.0));
                setter.end_set_parameter(param);
            }
        }
    }
    if response.double_clicked() {
        set(setter, &params.cutoff, params.cutoff.default_plain_value());
        set(setter, &params.resonance, params.resonance.default_plain_value());
    } else if response.drag_started() {
        setter.begin_set_parameter(&params.cutoff);
        setter.begin_set_parameter(&params.resonance);
    } else if response.dragged() {
        let delta = response.drag_delta();
        let cutoff = freq_of_x(plot, x_of_freq(plot, params.cutoff.value()) + delta.x);
        setter.set_parameter(&params.cutoff, cutoff);
        let resonance = (params.resonance.value() - delta.y / (plot.height() * 0.5)).clamp(0.0, 1.0);
        setter.set_parameter(&params.resonance, resonance);
    }
    if response.drag_stopped() {
        setter.end_set_parameter(&params.cutoff);
        setter.end_set_parameter(&params.resonance);
    }
    let hot = response.hovered() || response.dragged();
    painter.circle_filled(handle, if hot { 8.0 } else { 6.5 }, Color32::WHITE);
    painter.circle_stroke(handle, 9.5, Stroke::new(1.5, THEME.accent));
    if response.has_focus() {
        focus_ring(&painter, handle, 11.0);
    }

    painter.text(rect.left_top() + Vec2::new(12.0, 8.0), Align2::LEFT_TOP, "FILTER", FontId::proportional(12.0), THEME.label);
    let now = if stereo {
        format!("now  L {}   R {}", crate::hz_to_string(left), crate::hz_to_string(right))
    } else {
        format!("now  {}", crate::hz_to_string(left))
    };
    painter.text(rect.right_top() + Vec2::new(-12.0, 8.0), Align2::RIGHT_TOP, now, FontId::proportional(12.0), THEME.text);
    painter.text(
        rect.left_top() + Vec2::new(70.0, 8.0),
        Align2::LEFT_TOP,
        format!("{}  {}  {}", params.mode, params.slope, crate::hz_to_string(base)),
        FontId::proportional(12.0),
        THEME.dim,
    );
}

/// One cycle of the LFO's shape with a dot where each channel is now, and the envelope.
fn lfo_view(ui: &mut egui::Ui, rect: Rect, params: &AutoFilterParams, shared: &Shared) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.graph);
    let env_height = 46.0;
    let plot = Rect::from_min_max(rect.min + Vec2::new(12.0, 34.0), Pos2::new(rect.right() - 12.0, rect.bottom() - env_height - 18.0));
    let shape = params.lfo_shape.value().shape();
    let y_of = |v: f32| plot.center().y - v * plot.height() * 0.5;
    painter.line_segment([Pos2::new(plot.left(), plot.center().y), Pos2::new(plot.right(), plot.center().y)], Stroke::new(1.0, THEME.grid));
    for v in [-1.0, 1.0] {
        painter.line_segment([Pos2::new(plot.left(), y_of(v)), Pos2::new(plot.right(), y_of(v))], Stroke::new(1.0, THEME.faint));
    }
    // Sample & hold has no fixed shape: draw an example of steps.
    let example = [0.6, -0.3, 0.9, -0.8, 0.1, -0.5, 0.4, -0.1];
    let value = |phase: f32| match shape {
        Shape::SampleAndHold => example[((phase * example.len() as f32) as usize).min(example.len() - 1)],
        _ => shape_value(shape, phase as f64, 0.0),
    };
    let points: Vec<Pos2> = (0..=400)
        .map(|i| {
            let p = i as f32 / 400.0;
            Pos2::new(plot.left() + p * plot.width(), y_of(value(p)))
        })
        .collect();
    painter.add(Path::line(points, Stroke::new(2.0, THEME.accent.gamma_multiply(0.7))));

    let stereo = shared.channels.load(Ordering::Relaxed) > 1;
    for c in (0..if stereo { 2 } else { 1 }).rev() {
        let phase = shared.lfo_phase[c].load(Ordering::Relaxed);
        let v = shared.lfo_value[c].load(Ordering::Relaxed);
        let x = plot.left() + phase * plot.width();
        let color = if c == 0 { THEME.accent } else { RIGHT };
        painter.line_segment([Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())], Stroke::new(1.0, color.gamma_multiply(0.3)));
        // The right channel's dot is a ring, so the two differ by more than colour (ADR 0020).
        if c == 0 {
            painter.circle_filled(Pos2::new(x, y_of(v)), 5.0, color);
        } else {
            painter.circle_stroke(Pos2::new(x, y_of(v)), 4.5, Stroke::new(2.0, color));
        }
    }

    painter.text(rect.left_top() + Vec2::new(12.0, 8.0), Align2::LEFT_TOP, "LFO", FontId::proportional(12.0), THEME.label);
    let rate = if params.lfo_sync.value() { params.lfo_division.to_string() } else { params.lfo_rate.to_string() };
    painter.text(
        rect.right_top() + Vec2::new(-12.0, 8.0),
        Align2::RIGHT_TOP,
        format!("{}  {}", params.lfo_shape, rate),
        FontId::proportional(12.0),
        THEME.text,
    );

    // The envelope follower's amount.
    let env = shared.envelope.load(Ordering::Relaxed).clamp(0.0, 1.0);
    let bar = Rect::from_min_max(
        Pos2::new(rect.left() + 12.0, rect.bottom() - env_height + 8.0),
        Pos2::new(rect.right() - 12.0, rect.bottom() - 14.0),
    );
    painter.text(Pos2::new(bar.left(), bar.top() - 4.0), Align2::LEFT_BOTTOM, "ENVELOPE", FontId::proportional(11.0), THEME.label);
    let amount = params.env_amount.value();
    painter.text(
        Pos2::new(bar.right(), bar.top() - 4.0),
        Align2::RIGHT_BOTTOM,
        format!("{amount:+.2} oct at full"),
        FontId::proportional(11.0),
        if amount == 0.0 { THEME.dim } else { THEME.text },
    );
    painter.rect_filled(bar, 2.0, THEME.panel);
    let fill = Rect::from_min_max(bar.min, Pos2::new(bar.left() + env * bar.width(), bar.bottom()));
    painter.rect_filled(fill, 2.0, if amount == 0.0 { THEME.dim } else { THEME.negative });
}

fn level_meters(ui: &mut egui::Ui, rect: Rect, meters: &Meters, shared: &Shared) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.panel);
    let channels = shared.channels.load(Ordering::Relaxed).clamp(1, 2);
    let bars = Rect::from_min_max(rect.min + Vec2::new(8.0, 30.0), rect.max - Vec2::new(8.0, 28.0));
    in_out_meters(&painter, &THEME, bars, METER_MIN..=METER_MAX, &meters.input[..channels], &meters.output[..channels]);
}

/// The four sections of knobs along the bottom, each with its switches in two rows under them.
fn controls(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &AutoFilterParams, shared: &Shared) {
    let gap = 10.0;
    let unit = (rect.width() - 3.0 * gap) / 13.0;
    let mut left = rect.left();
    let mut section = |title: &str, units: f32| {
        let r = Rect::from_min_max(Pos2::new(left, rect.top()), Pos2::new(left + units * unit, rect.bottom()));
        left = r.right() + gap;
        panel(ui.painter(), r, THEME.panel);
        panel_title(ui.painter(), &THEME, r, title);
        r
    };
    // The filter and the LFO have the longest rows of switches.
    let filter_rect = section("FILTER", 3.4);
    let lfo_rect = section("LFO", 4.8);
    let env_rect = section("ENVELOPE FOLLOWER", 2.9);
    let out_rect = section("OUTPUT", 1.9);
    // The `i`th of `n` knobs in a section.
    let knob_area = |r: Rect, i: usize, n: usize| {
        let cell = (r.width() - 8.0) / n as f32;
        Rect::from_min_size(Pos2::new(r.left() + 4.0 + cell * i as f32, r.top() + 26.0), Vec2::new(cell, 84.0))
    };

    let knob = knob_area(filter_rect, 0, 3);
    Knob::new(&params.cutoff, "CUTOFF")
        .hover("The filter's cutoff (or centre) frequency, before the LFO and envelope move it")
        .show(ui, setter, &THEME, knob);
    let knob = knob_area(filter_rect, 1, 3);
    Knob::new(&params.resonance, "RESONANCE")
        .hover("A peak at the cutoff. On band-pass and notch, it narrows the band")
        .show(ui, setter, &THEME, knob);
    let knob = knob_area(filter_rect, 2, 3);
    Knob::new(&params.drive, "DRIVE").hover("Soft saturation before the filter. 0 dB is clean").show(ui, setter, &THEME, knob);
    switch_row(ui, filter_rect, 0, |ui| {
        let modes = [
            (ModeParam::LowPass, "LOW", "Low-pass: passes what's below the cutoff"),
            (ModeParam::HighPass, "HIGH", "High-pass: passes what's above the cutoff"),
            (ModeParam::BandPass, "BAND", "Band-pass: passes a band around the cutoff. Resonance narrows it"),
            (ModeParam::Notch, "NOTCH", "Notch: cuts a band around the cutoff. Resonance narrows it"),
        ];
        choices(ui, setter, &params.mode, &modes);
    });
    switch_row(ui, filter_rect, 1, |ui| {
        let hover = "How steeply the filter cuts, per octave";
        choices(ui, setter, &params.slope, &[(SlopeParam::Db12, "12 dB/oct", hover), (SlopeParam::Db24, "24 dB/oct", hover)]);
    });

    // Without any depth, the rest of the LFO does nothing.
    let sweeping = params.lfo_depth.value() > 0.0;
    rate_knob(ui, setter, params, sweeping, knob_area(lfo_rect, 0, 4));
    let knob = knob_area(lfo_rect, 1, 4);
    Knob::new(&params.lfo_depth, "DEPTH").hover("How far the LFO moves the cutoff each way, in octaves").show(ui, setter, &THEME, knob);
    let knob = knob_area(lfo_rect, 2, 4);
    Knob::new(&params.lfo_phase, "PHASE")
        .hover("Where in its cycle the LFO starts, and where it sits on the beat when synced")
        .active(sweeping)
        .show(ui, setter, &THEME, knob);
    let knob = knob_area(lfo_rect, 3, 4);
    Knob::new(&params.lfo_stereo, "STEREO")
        .hover("How far ahead the right channel's LFO runs of the left's. 180° moves them in opposite directions")
        .active(sweeping && shared.channels.load(Ordering::Relaxed) > 1)
        .show(ui, setter, &THEME, knob);
    // Under the rate, which they change.
    switch_row(ui, lfo_rect, 0, |ui| {
        let sync = params.lfo_sync.value();
        if choice(ui, !sync, "Hz", "A free rate in Hz", 0.0).clicked() && sync {
            set(setter, &params.lfo_sync, false);
        }
        let hover = "Lock the rate to the host's tempo, and the phase to the song position while it plays";
        if choice(ui, sync, "SYNC", hover, 0.0).clicked() && !sync {
            set(setter, &params.lfo_sync, true);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let hover = "Restart the LFO from its phase when the transport starts";
            toggle(ui, setter, &THEME, &params.lfo_retrigger, "RETRIGGER", hover, THEME.accent);
        });
    });
    switch_row(ui, lfo_rect, 1, |ui| {
        let shapes = [
            (ShapeParam::Sine, "SINE", "A smooth sweep"),
            (ShapeParam::Triangle, "TRI", "A straight sweep up and down"),
            (ShapeParam::SawUp, "SAW UP", "Rises, then drops back"),
            (ShapeParam::SawDown, "SAW DN", "Drops, then jumps back up"),
            (ShapeParam::Square, "SQR", "Jumps between the top and bottom"),
            (ShapeParam::SampleAndHold, "S&H", "Sample & hold: a random cutoff each cycle"),
        ];
        choices(ui, setter, &params.lfo_shape, &shapes);
    });

    // Without any amount, nor does the rest of the envelope follower.
    let following = params.env_amount.value() != 0.0;
    let knob = knob_area(env_rect, 0, 3);
    Knob::new(&params.env_amount, "AMOUNT")
        .hover("How far the envelope moves the cutoff at full level, in octaves. Negative closes the filter as the level rises")
        .origin(0.0)
        .show(ui, setter, &THEME, knob);
    let knob = knob_area(env_rect, 1, 3);
    Knob::new(&params.env_attack, "ATTACK")
        .hover("How fast the envelope follows a rise in level")
        .active(following)
        .show(ui, setter, &THEME, knob);
    let knob = knob_area(env_rect, 2, 3);
    Knob::new(&params.env_release, "RELEASE").hover("How fast the envelope falls back").active(following).show(ui, setter, &THEME, knob);
    let external = params.env_sidechain.value();
    switch_row(ui, env_rect, 0, |ui| {
        let hover = "What the envelope follows: this track, or the sidechain input your host routes to it";
        if choice(ui, !external, "INPUT", hover, 0.0).clicked() && external {
            set(setter, &params.env_sidechain, false);
        }
        if choice(ui, external, "SIDECHAIN", hover, 0.0).clicked() && !external {
            set(setter, &params.env_sidechain, true);
        }
    });
    if external && !shared.sidechain_connected.load(Ordering::Relaxed) {
        switch_row(ui, env_rect, 1, |ui| {
            ui.label(RichText::new("No sidechain signal yet").size(12.0).color(THEME.clip))
                .on_hover_text("Route a track to this plugin's sidechain input in your host");
        });
    }

    let knob = knob_area(out_rect, 0, 2);
    Knob::new(&params.mix, "MIX").hover("The filtered sound against the dry one").show(ui, setter, &THEME, knob);
    let knob = knob_area(out_rect, 1, 2);
    Knob::new(&params.output, "OUTPUT").hover("The level after the filter and mix").origin(0.0).show(ui, setter, &THEME, knob);
}

/// One of the two rows of switches under a section's knobs.
fn switch_row(ui: &mut egui::Ui, section: Rect, row: usize, add: impl FnOnce(&mut egui::Ui)) {
    let top = section.top() + 116.0 + 26.0 * row as f32;
    let area = Rect::from_min_max(Pos2::new(section.left() + 10.0, top), Pos2::new(section.right() - 10.0, top + 22.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(egui::Layout::left_to_right(egui::Align::Center)));
    child.spacing_mut().item_spacing.x = 4.0;
    add(&mut child);
}

/// A choice for each of `options`: its value, name and hover text.
fn choices<E: Enum + PartialEq + Copy + 'static>(
    ui: &mut egui::Ui,
    setter: &ParamSetter,
    param: &EnumParam<E>,
    options: &[(E, &str, &str)],
) {
    let current = param.value();
    for &(option, text, hover) in options {
        if choice(ui, current == option, text, hover, 0.0).clicked() && current != option {
            set(setter, param, option);
        }
    }
}

/// The LFO's rate: a note length when synced, Hz otherwise.
fn rate_knob(ui: &mut egui::Ui, setter: &ParamSetter, params: &AutoFilterParams, active: bool, area: Rect) {
    if params.lfo_sync.value() {
        Knob::new(&params.lfo_division, "RATE")
            .hover("The LFO's cycle as a note length at the host's tempo. A bar is four beats")
            .active(active)
            .show(ui, setter, &THEME, area);
    } else {
        Knob::new(&params.lfo_rate, "RATE").hover("The LFO's speed in cycles per second").active(active).show(ui, setter, &THEME, area);
    }
}

/// Where keyboard focus is: a ring in the text colour around the focused control (ADR 0020).
fn focus_ring(painter: &egui::Painter, centre: Pos2, radius: f32) {
    painter.circle_stroke(centre, radius + 2.0, Stroke::new(2.0, THEME.text));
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
        for (name, colour) in [
            ("DIM", THEME.dim),
            ("LABEL", THEME.label),
            ("TEXT", THEME.text),
            ("ACCENT", THEME.accent),
            ("RIGHT", RIGHT),
            ("ENVELOPE", THEME.negative),
        ] {
            for bg in PANELS {
                let ratio = contrast(rgb(colour), rgb(bg));
                assert!(ratio >= 4.5, "{name} on {bg:?} is {ratio:.2}");
            }
        }
    }

    #[test]
    fn dim_is_the_darkest_grey_that_passes() {
        let backgrounds = PANELS.map(rgb);
        assert_eq!(crate::accessibility::smallest_grey_for(4.5, &backgrounds), Some(THEME.dim.r()));
    }

    #[test]
    fn the_sidechain_warning_reads_on_its_panel() {
        assert!(contrast(rgb(THEME.clip), rgb(THEME.panel)) >= 4.5);
    }

    /// The left and right channels are blue and purple, which a deuteranope barely tells apart.
    /// That is why the right channel's curve is dashed and its LFO dot a ring. The knob's two
    /// directions (blue up, orange down) stay apart under every simulation.
    #[test]
    fn colour_pairs_under_colour_vision_deficiency() {
        let deutan = delta_e(simulate(rgb(THEME.accent), "deutan"), simulate(rgb(RIGHT), "deutan"));
        assert!(deutan < 10.0, "if this grows, the dashes are no longer the only cue: {deutan:.1}");
        for kind in ["protan", "deutan", "tritan"] {
            let d = delta_e(simulate(rgb(THEME.accent), kind), simulate(rgb(THEME.negative), kind));
            assert!(d > 40.0, "ACCENT and ENVELOPE under {kind}: {d:.1}");
        }
        assert!(delta_e(linear(rgb(THEME.accent)), linear(rgb(RIGHT))) > 40.0);
    }

    /// Plays a beat of drums through the plugin's engine and leaves what it shows in `shared`, as
    /// `process` does, so a picture shows a filter at work.
    fn play(params: &AutoFilterParams, shared: &Shared) {
        let sample_rate = shared.sample_rate.load(Ordering::Relaxed);
        let transport = crate::lfo::Transport { playing: true, tempo: Some(120.0), pos_beats: Some(0.0) };
        let mut engine = crate::auto_filter::AutoFilter::new(sample_rate);
        engine.set_block(&params.block_settings(), &transport);
        let mut settings = params.next_sample_settings();
        settings.cutoff_hz = params.cutoff.value();
        settings.resonance = params.resonance.value();
        settings.drive_db = params.drive.value();
        settings.lfo_depth = params.lfo_depth.value();
        settings.env_amount = params.env_amount.value();
        let (mut peaks, mut last) = ([[0.0_f32; 2]; 2], None);
        for n in 0..(sample_rate * 0.07) as usize {
            let t = n as f32 / sample_rate;
            let hit = 0.7 * (-t / 0.12).exp() * (std::f32::consts::TAU * 110.0 * t).sin();
            let (input, mut output) = ([hit, 0.9 * hit], [0.0; 2]);
            last = Some(engine.process(&settings, &input, &input, &mut output));
            for c in 0..2 {
                peaks[0][c] = peaks[0][c].max(input[c].abs());
                peaks[1][c] = peaks[1][c].max(output[c].abs());
            }
        }
        let frame = last.expect("some samples were played");
        for (c, phase) in engine.lfo_phases().into_iter().enumerate() {
            shared.cutoff[c].store(frame.cutoff[c], Ordering::Relaxed);
            shared.lfo_value[c].store(frame.lfo[c], Ordering::Relaxed);
            shared.lfo_phase[c].store(phase as f32, Ordering::Relaxed);
            shared.input_peak[c].store(crate::gain_to_db(peaks[0][c]), Ordering::Relaxed);
            shared.output_peak[c].store(crate::gain_to_db(peaks[1][c]), Ordering::Relaxed);
        }
        shared.envelope.store(frame.envelope, Ordering::Relaxed);
        shared.tempo.store(120.0, Ordering::Relaxed);
        shared.playing.store(true, Ordering::Relaxed);
    }

    /// The window with `set_up` applied, after the two frames egui needs to settle its layout.
    fn window(size: LogicalSize<f32>, set_up: impl FnOnce(&OpenAutoFilter)) -> (AutoFilterEditor, Headless) {
        let plugin = OpenAutoFilter::default();
        set_up(&plugin);
        let mut editor = AutoFilterEditor::new(plugin.params.clone(), plugin.shared.clone());
        let mut window = Headless::new(size.width, size.height);
        THEME.apply(window.ctx());
        editor.gui = Some(window.gui());
        window.frame(vec![], |ui| editor.draw(ui));
        window.frame(vec![], |ui| editor.draw(ui));
        (editor, window)
    }

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, picture) in [(MIN_SIZE, "auto-filter-smallest"), (WINDOW_SIZE, "auto-filter")] {
            let (mut editor, mut window) = window(size, |_| ());
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            for control in [
                "Filter handle",
                "CUTOFF: ",
                "RESONANCE: ",
                "DRIVE: ",
                "LOW",
                "HIGH",
                "BAND",
                "NOTCH",
                "12 dB/oct",
                "24 dB/oct",
                "RATE: ",
                "DEPTH: ",
                "PHASE: ",
                "STEREO: ",
                "Hz",
                "SYNC",
                "RETRIGGER",
                "SINE",
                "TRI",
                "SAW UP",
                "SAW DN",
                "SQR",
                "S&H",
                "AMOUNT: ",
                "ATTACK: ",
                "RELEASE: ",
                "INPUT",
                "SIDECHAIN",
                "MIX: ",
                "OUTPUT: ",
            ] {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }

    /// The longest values, the two channels apart, and a sidechain with nothing in it. `picture`
    /// fails if any texts overlap.
    #[test]
    fn the_smallest_window_has_room_for_the_longest_texts() {
        let (_editor, window) = window(MIN_SIZE, |plugin| {
            let params = &plugin.params;
            set_plain(&params.cutoff, 12_345.0);
            set_plain(&params.resonance, 1.0);
            set_plain(&params.drive, crate::auto_filter::MAX_DRIVE_DB);
            set_plain(&params.lfo_shape, ShapeParam::SampleAndHold);
            set_plain(&params.lfo_sync, true);
            set_plain(&params.lfo_division, crate::DivisionParam::ThirtySecondTriplet);
            set_plain(&params.lfo_depth, 6.0);
            set_plain(&params.lfo_phase, 360.0);
            set_plain(&params.lfo_stereo, 180.0);
            set_plain(&params.env_amount, -6.0);
            set_plain(&params.env_attack, 500.0);
            set_plain(&params.env_release, 5_000.0);
            set_plain(&params.env_sidechain, true);
            set_plain(&params.output, -24.0);
            plugin.shared.cutoff[0].store(12_345.0, Ordering::Relaxed);
            plugin.shared.cutoff[1].store(10_234.0, Ordering::Relaxed);
        });
        window.picture("auto-filter-longest");
    }

    /// The README's and the website's pictures: an envelope and a stereo LFO at work, and the
    /// preset menu open.
    #[test]
    fn the_window_shows_a_filter_at_work() {
        let (mut editor, mut window) = window(WINDOW_SIZE, |plugin| {
            let params = &plugin.params;
            set_plain(&params.slope, SlopeParam::Db24);
            set_plain(&params.cutoff, 700.0);
            set_plain(&params.resonance, 0.5);
            set_plain(&params.drive, 4.0);
            set_plain(&params.lfo_sync, true);
            set_plain(&params.lfo_depth, 1.5);
            set_plain(&params.lfo_stereo, 90.0);
            set_plain(&params.env_amount, 1.0);
            play(params, &plugin.shared);
        });
        window.picture("auto-filter-playing");

        let at = Pos2::new(300.0, 21.0);
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        for events in [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)]] {
            window.frame(events, |ui| editor.draw(ui));
        }
        // Long enough for the menu to fade in, with the meters up.
        for _ in 0..12 {
            play(&editor.params, &editor.shared);
            window.frame(vec![], |ui| editor.draw(ui));
        }
        // The menu covers the window's own texts, so this isn't checked for overlaps.
        if let Some(folder) = std::env::var_os("LOOK_PICTURES") {
            std::fs::write(std::path::Path::new(&folder).join("auto-filter-presets.png"), window.png()).unwrap();
        }
    }
}
