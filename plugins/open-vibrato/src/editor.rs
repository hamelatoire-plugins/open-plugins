use crate::presets::{current, KEPT, PRESETS};
use crate::{OpenVibrato, ShapeParam, Shared, VibratoParams, FLOOR_DB};
use egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape as Path, Stroke, Vec2};
use lfo::shape_value;
use look::{at_right, choice, header, level_bar, panel, panel_title, set, title, together, Knob, Theme};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;
use update_notice::{Product, Updates};
use user_presets::{Factory, PresetMenu};

/// The family's look, in the vibrato's coral (ADR 0018 at the root). A cool blue marks the values
/// below a knob's origin, since the family's amber is too close to coral.
const THEME: Theme = Theme::new(Color32::from_rgb(240, 150, 110)).with_negative(Color32::from_rgb(110, 170, 230));
/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-vibrato", name: "OpenVibrato", version: env!("CARGO_PKG_VERSION") };
/// The right channel, beside the accent for the left.
const RIGHT: Color32 = Color32::from_rgb(120, 190, 235);

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(1020.0, 560.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(980.0, 520.0);

const METER_MIN: f32 = -60.0;
const METER_MAX: f32 = 6.0;
const FALL_DB_PER_SECOND: f32 = 30.0;
/// How many frames of pitch motion the trace keeps.
const HISTORY: usize = 300;

pub type Editor = EguiEditor<VibratoEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<VibratoParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        VibratoEditor {
            presets: PresetMenu::new(OpenVibrato::NAME, OpenVibrato::CLAP_ID, &KEPT, params.user_preset.clone()),
            params,
            shared,
            gui: None,
            updates: Updates::new(PRODUCT),
            meters: Meters::default(),
            history: VecDeque::with_capacity(HISTORY),
        },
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

/// Where the pitch was at one editor frame.
#[derive(Clone, Copy)]
struct Snapshot {
    cents: [f32; 2],
}

impl Snapshot {
    fn read(shared: &Shared) -> Self {
        Self { cents: std::array::from_fn(|c| shared.cents[c].load(Ordering::Relaxed)) }
    }
}

pub struct VibratoEditor {
    params: Arc<VibratoParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    /// The opt-in update notice (ADR 0017 at the repository's root).
    updates: Updates,
    meters: Meters,
    /// The newest snapshot is at the back.
    history: VecDeque<Snapshot>,
    /// The preset menu, with the user presets (ADR 0014).
    presets: PresetMenu,
}

impl NiceEguiApp for VibratoEditor {
    fn build(
        &mut self,
        ctx: egui::Context,
        gui: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        THEME.apply(&ctx);
        self.gui = Some(gui);
        // Only does anything if the user has turned the update check on.
        self.updates.start();
        self.presets.refresh();
        Ok(())
    }

    fn editor_closed(&mut self) {
        self.gui = None;
        self.history.clear();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut nice_plug_egui::Frame) {
        self.draw(ui);
    }
}

impl VibratoEditor {
    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        let setter = &gui.param_setter();
        let (params, shared) = (&*self.params, &*self.shared);
        self.meters.update(shared);
        if self.history.len() == HISTORY {
            self.history.pop_front();
        }
        self.history.push_back(Snapshot::read(shared));
        let (meters, history) = (&self.meters, &self.history);
        ui.ctx().request_repaint();

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                top_bar(ui, gui, setter, params, shared, &mut self.presets, &mut self.updates);
                ui.add_space(6.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let gap = 10.0;
                let bottom = Rect::from_min_max(Pos2::new(full.left(), full.bottom() - 150.0), full.max);
                let top = Rect::from_min_max(full.min, Pos2::new(full.right(), bottom.top() - gap));
                let meters_rect = Rect::from_min_max(Pos2::new(top.right() - 120.0, top.top()), top.max);
                let lfo_rect = Rect::from_min_max(
                    Pos2::new(meters_rect.left() - gap - 230.0, top.top()),
                    Pos2::new(meters_rect.left() - gap, top.bottom()),
                );
                let motion_rect = Rect::from_min_max(top.min, Pos2::new(lfo_rect.left() - gap, top.bottom()));

                motion_view(ui, motion_rect, params, shared, history);
                lfo_view(ui, lfo_rect, params, shared);
                level_meters(ui, meters_rect, meters, shared);
                if params.advanced_view.load(Ordering::Relaxed) {
                    controls(ui, setter, bottom, params, shared);
                } else {
                    simple_controls(ui, setter, bottom, params);
                }
            });
        });
    }
}

fn top_bar(
    ui: &mut egui::Ui,
    gui: &GuiContext,
    setter: &ParamSetter,
    params: &VibratoParams,
    shared: &Shared,
    presets: &mut PresetMenu,
    updates: &mut Updates,
) {
    header(ui, |ui| {
        title(ui, &THEME, "OPEN VIBRATO");
        ui.add_space(14.0);
        let advanced = params.advanced_view.load(Ordering::Relaxed);
        for (text, value, hover) in [
            ("SIMPLE", false, "The main controls only. The hidden ones keep working as set"),
            ("ADVANCED", true, "Every control: tempo sync, spread and output"),
        ] {
            if choice(ui, advanced == value, text, hover, 76.0).clicked() {
                params.advanced_view.store(value, Ordering::Relaxed);
            }
        }
        ui.add_space(14.0);
        let shape = params.shape.value();
        for (s, text, hover) in [
            (ShapeParam::Sine, "SINE", "A smooth wobble: the pitch glides up and down"),
            (ShapeParam::Triangle, "TRIANGLE", "The pitch flips between sharp and flat, a quicker, choppier shake"),
        ] {
            if choice(ui, shape == s, text, hover, 76.0).clicked() && shape != s {
                set(setter, &params.shape, s);
            }
        }
        ui.add_space(14.0);
        together(ui, "preset", |ui| {
            ui.label(RichText::new("PRESET").color(THEME.label));
            let factory: Vec<Factory> = PRESETS.iter().map(|p| Factory { name: p.name, description: p.description }).collect();
            let selected = current(params).and_then(|c| PRESETS.iter().position(|p| p.name == c.name));
            if let Some(preset) = presets.ui(ui, params, gui, &factory, selected).and_then(|i| PRESETS.get(i)) {
                preset.apply(params, gui);
            }
            updates.menu(ui);
        });
        at_right(ui, |ui| {
            let tempo = shared.tempo.load(Ordering::Relaxed);
            let playing = shared.playing.load(Ordering::Relaxed);
            let text = if tempo > 0.0 { format!("{tempo:.1} BPM") } else { "no host tempo (120 BPM)".to_owned() };
            ui.label(RichText::new(text).color(if playing { THEME.accent } else { THEME.label }));
        });
    });
}

/// The pitch over the last few seconds, in cents either side of the original: left solid,
/// right faint.
fn motion_view(ui: &mut egui::Ui, rect: Rect, params: &VibratoParams, shared: &Shared, history: &VecDeque<Snapshot>) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.graph);
    let plot = Rect::from_min_max(rect.min + Vec2::new(44.0, 32.0), rect.max - Vec2::new(14.0, 24.0));
    // The range is a round number of cents a little over the depth, the same both ways.
    let depth = params.depth.value();
    let step = if depth > 60.0 {
        50.0
    } else if depth > 25.0 {
        20.0
    } else if depth > 10.0 {
        10.0
    } else {
        5.0
    };
    let limit = ((depth * 1.1 + step * 0.5) / step).ceil().max(1.0) * step;
    let y_of = |cents: f32| plot.center().y - (cents / limit).clamp(-1.0, 1.0) * plot.height() * 0.5;
    let mut cents = -limit;
    while cents <= limit + 0.01 {
        let y = y_of(cents);
        let color = if cents.abs() < 0.01 { THEME.grid } else { THEME.faint };
        painter.line_segment([Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], Stroke::new(1.0, color));
        painter.text(Pos2::new(plot.left() - 6.0, y), Align2::RIGHT_CENTER, format!("{cents:+.0}"), FontId::proportional(10.0), THEME.dim);
        cents += step;
    }
    painter.text(Pos2::new(plot.left() - 6.0, plot.bottom() + 6.0), Align2::RIGHT_TOP, "cents", FontId::proportional(10.0), THEME.dim);
    painter.text(Pos2::new(plot.right(), plot.bottom() + 6.0), Align2::RIGHT_TOP, "now", FontId::proportional(10.0), THEME.dim);

    // The depth knob's range, shaded.
    painter.rect_filled(Rect::from_x_y_ranges(plot.x_range(), y_of(depth)..=y_of(-depth)), 0.0, THEME.accent.gamma_multiply(0.06));

    let stereo = shared.channels.load(Ordering::Relaxed) > 1;
    let n = history.len();
    if n >= 2 {
        let x_of = |i: usize| plot.right() - (n - 1 - i) as f32 / (HISTORY - 1) as f32 * plot.width();
        for c in (0..if stereo { 2 } else { 1 }).rev() {
            let points: Vec<Pos2> = history.iter().enumerate().map(|(i, snap)| Pos2::new(x_of(i), y_of(snap.cents[c]))).collect();
            let (color, width) = if c == 0 { (THEME.accent, 2.0) } else { (RIGHT.gamma_multiply(0.6), 1.4) };
            painter.add(Path::line(points, Stroke::new(width, color)));
        }
        if let Some(last) = history.back() {
            painter.circle_filled(Pos2::new(plot.right(), y_of(last.cents[0])), 4.5, THEME.accent);
        }
    }

    panel_title(&painter, &THEME, rect, "PITCH");
    painter.text(
        rect.left_top() + Vec2::new(60.0, 8.0),
        Align2::LEFT_TOP,
        if stereo { "change over time  (left solid, right faint)" } else { "change over time" },
        FontId::proportional(12.0),
        THEME.dim,
    );
    painter.text(
        rect.right_top() + Vec2::new(-12.0, 8.0),
        Align2::RIGHT_TOP,
        format!("{}  {}", params.shape, params.depth),
        FontId::proportional(12.0),
        THEME.text,
    );
}

/// One cycle of the LFO with a dot where each channel is in it.
fn lfo_view(ui: &mut egui::Ui, rect: Rect, params: &VibratoParams, shared: &Shared) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.graph);
    let plot = Rect::from_min_max(rect.min + Vec2::new(12.0, 34.0), rect.max - Vec2::new(12.0, 40.0));
    let shape = params.shape.value().shape().shape();
    let y_of = |v: f32| plot.center().y - v * plot.height() * 0.5;
    painter.line_segment([Pos2::new(plot.left(), plot.center().y), Pos2::new(plot.right(), plot.center().y)], Stroke::new(1.0, THEME.grid));
    for v in [-1.0, 1.0] {
        painter.line_segment([Pos2::new(plot.left(), y_of(v)), Pos2::new(plot.right(), y_of(v))], Stroke::new(1.0, THEME.faint));
    }
    let points: Vec<Pos2> = (0..=300)
        .map(|i| {
            let p = i as f32 / 300.0;
            Pos2::new(plot.left() + p * plot.width(), y_of(shape_value(shape, p as f64)))
        })
        .collect();
    painter.add(Path::line(points, Stroke::new(2.0, THEME.label.gamma_multiply(0.6))));

    let stereo = shared.channels.load(Ordering::Relaxed) > 1;
    let spread = params.spread.value() / 360.0;
    let phase = shared.phase.load(Ordering::Relaxed);
    if stereo && spread > 0.0 {
        let p = (phase + spread).rem_euclid(1.0);
        let pos = Pos2::new(plot.left() + p * plot.width(), y_of(shape_value(shape, p as f64)));
        painter.circle_stroke(pos, 4.5, Stroke::new(1.5, RIGHT));
    }
    let pos = Pos2::new(plot.left() + phase * plot.width(), y_of(shape_value(shape, phase as f64)));
    painter.circle_filled(pos, 5.0, THEME.accent);

    panel_title(&painter, &THEME, rect, "LFO");
    let rate = if params.sync.value() { params.division.to_string() } else { params.rate.to_string() };
    painter.text(rect.right_top() + Vec2::new(-12.0, 8.0), Align2::RIGHT_TOP, rate, FontId::proportional(12.0), THEME.text);
    let legend = if stereo { "dot: left   ring: right" } else { "the delay's sweep" };
    painter.text(Pos2::new(rect.center().x, rect.bottom() - 12.0), Align2::CENTER_BOTTOM, legend, FontId::proportional(11.0), THEME.dim);
}

fn level_meters(ui: &mut egui::Ui, rect: Rect, meters: &Meters, shared: &Shared) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.panel);
    let channels = shared.channels.load(Ordering::Relaxed).clamp(1, 2);
    let bars = Rect::from_min_max(rect.min + Vec2::new(8.0, 30.0), Pos2::new(rect.right() - 8.0, rect.bottom() - 30.0));
    let column = bars.width() / 2.0;
    let y_of = |db: f32| bars.bottom() - ((db - METER_MIN) / (METER_MAX - METER_MIN)).clamp(0.0, 1.0) * bars.height();
    for (index, (title, values)) in [("IN", &meters.input), ("OUT", &meters.output)].into_iter().enumerate() {
        let area = Rect::from_min_size(Pos2::new(bars.left() + column * index as f32, bars.top()), Vec2::new(column, bars.height()));
        let width = (column - 14.0) / channels as f32;
        for (c, &db) in values[..channels].iter().enumerate() {
            let left = area.left() + 5.0 + c as f32 * (width + 3.0);
            let bar = Rect::from_min_max(Pos2::new(left, area.top()), Pos2::new(left + width, area.bottom()));
            level_bar(&painter, &THEME, bar, METER_MIN..=METER_MAX, db);
        }
        let y0 = y_of(0.0);
        painter.line_segment([Pos2::new(area.left() + 3.0, y0), Pos2::new(area.right() - 3.0, y0)], Stroke::new(1.0, THEME.label));
        painter.text(Pos2::new(area.center().x, rect.top() + 10.0), Align2::CENTER_TOP, title, FontId::proportional(12.0), THEME.label);
        let peak = values[..channels].iter().copied().fold(FLOOR_DB, f32::max);
        let text = if peak <= METER_MIN { "-∞".to_owned() } else { format!("{peak:.1}") };
        painter.text(Pos2::new(area.center().x, bars.bottom() + 6.0), Align2::CENTER_TOP, text, FontId::proportional(12.0), THEME.text);
    }
}

const RATE_HOVER: &str = "The LFO's speed in cycles per second";
const DIVISION_HOVER: &str = "The LFO's cycle as a note length at the host's tempo. A bar is four beats";
const DEPTH_HOVER: &str =
    "How far the pitch goes up, in cents (100 is a semitone). It holds at any rate, down to the longest sweep the delay allows";

/// The two sections of knobs along the bottom.
fn controls(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &VibratoParams, shared: &Shared) {
    let gap = 10.0;
    let cell = (rect.width() - 2.0 * gap) / 12.0;
    let mod_rect = Rect::from_min_max(rect.min, Pos2::new(rect.left() + 7.0 * cell, rect.bottom()));
    let out_rect =
        Rect::from_min_max(Pos2::new(mod_rect.right() + gap, rect.top()), Pos2::new(mod_rect.right() + gap + 2.0 * cell, rect.bottom()));
    let knob_area = |r: Rect, i: usize| Rect::from_min_size(Pos2::new(r.left() + cell * i as f32, r.top() + 30.0), Vec2::new(cell, 84.0));

    for (r, title) in [(mod_rect, "MODULATION"), (out_rect, "OUTPUT")] {
        panel(ui.painter(), r, THEME.panel);
        panel_title(ui.painter(), &THEME, r, title);
    }
    let stereo = shared.channels.load(Ordering::Relaxed) > 1;

    let sync = params.sync.value();
    if sync {
        Knob::new(&params.division, "RATE").hover(DIVISION_HOVER).show(ui, setter, &THEME, knob_area(mod_rect, 0));
    } else {
        Knob::new(&params.rate, "RATE").hover(RATE_HOVER).show(ui, setter, &THEME, knob_area(mod_rect, 0));
    }
    Knob::new(&params.depth, "DEPTH").hover(DEPTH_HOVER).show(ui, setter, &THEME, knob_area(mod_rect, 1));
    let hover = "How far ahead the right channel's LFO runs of the left's. 180° moves them in opposite directions";
    Knob::new(&params.spread, "SPREAD").hover(hover).active(stereo).show(ui, setter, &THEME, knob_area(mod_rect, 2));
    {
        let area = Rect::from_min_max(
            Pos2::new(mod_rect.left() + cell * 3.0 + 8.0, mod_rect.top() + 34.0),
            Pos2::new(mod_rect.left() + cell * 4.0 + 8.0, mod_rect.top() + 100.0),
        );
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
        child.spacing_mut().item_spacing = Vec2::new(4.0, 8.0);
        let w = area.width();
        if choice(&mut child, !sync, "Hz", "A free rate in Hz", w).clicked() && sync {
            set(setter, &params.sync, false);
        }
        let hover = "Lock the rate to the host's tempo, and the LFO to the song position while it plays";
        if choice(&mut child, sync, "SYNC", hover, w).clicked() && !sync {
            set(setter, &params.sync, true);
        }
    }
    Knob::new(&params.output, "OUTPUT").hover("The level of the vibrato's output").origin(0.0).show(
        ui,
        setter,
        &THEME,
        knob_area(out_rect, 0),
    );
}

/// The simple view's knobs, and a note on what the advanced view adds, in orange when a
/// control it hides is shaping the sound.
fn simple_controls(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &VibratoParams) {
    let gap = 10.0;
    // The same knob spacing as the advanced view, so knobs don't jump when switching.
    let cell = (rect.width() - 2.0 * gap) / 12.0;
    let mod_rect = Rect::from_min_max(rect.min, Pos2::new(rect.left() + 2.0 * cell, rect.bottom()));
    let note_rect = Rect::from_min_max(Pos2::new(mod_rect.right() + gap, rect.top()), rect.max);
    let knob_area = |r: Rect, i: usize| Rect::from_min_size(Pos2::new(r.left() + cell * i as f32, r.top() + 30.0), Vec2::new(cell, 84.0));

    for (r, title) in [(mod_rect, "MODULATION"), (note_rect, "ADVANCED")] {
        panel(ui.painter(), r, THEME.panel);
        panel_title(ui.painter(), &THEME, r, title);
    }

    if params.sync.value() {
        Knob::new(&params.division, "RATE").hover(DIVISION_HOVER).show(ui, setter, &THEME, knob_area(mod_rect, 0));
    } else {
        Knob::new(&params.rate, "RATE").hover(RATE_HOVER).show(ui, setter, &THEME, knob_area(mod_rect, 0));
    }
    Knob::new(&params.depth, "DEPTH").hover(DEPTH_HOVER).show(ui, setter, &THEME, knob_area(mod_rect, 1));

    let area = Rect::from_min_max(note_rect.min + Vec2::new(12.0, 34.0), note_rect.max - Vec2::new(12.0, 12.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
    let ui = &mut child;
    ui.spacing_mut().item_spacing = Vec2::new(4.0, 8.0);
    ui.label(RichText::new("Tempo sync, stereo spread and the output level are in the advanced view.").color(THEME.dim));
    let hidden = params.hidden_changes();
    if !hidden.is_empty() {
        let text = format!("Also set in Advanced: {}", hidden.join(", "));
        let label = egui::Label::new(RichText::new(text).color(THEME.warn)).truncate().sense(Sense::click());
        if ui.add(label).on_hover_text("These controls are hidden here but still shape the sound. Click to show them").clicked() {
            params.advanced_view.store(true, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use look::headless::Headless;

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (advanced, size, picture) in
            [(true, MIN_SIZE, "vibrato-smallest"), (true, WINDOW_SIZE, "vibrato"), (false, WINDOW_SIZE, "vibrato-simple")]
        {
            let (params, shared) = (Arc::new(VibratoParams::default()), Arc::new(Shared::default()));
            params.advanced_view.store(advanced, Ordering::Relaxed);
            shared.channels.store(2, Ordering::Relaxed);
            shared.tempo.store(120.0, Ordering::Relaxed);
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            let mut editor = VibratoEditor {
                presets: PresetMenu::with_store(None, &KEPT, params.user_preset.clone()),
                params: params.clone(),
                shared: shared.clone(),
                gui: Some(window.gui()),
                updates: Updates::new(PRODUCT),
                meters: Meters::default(),
                history: VecDeque::new(),
            };
            for i in 0..HISTORY {
                let phase = i as f32 / 60.0;
                shared.phase.store(phase.fract(), Ordering::Relaxed);
                for (c, cents) in shared.cents.iter().enumerate() {
                    let turn = (phase + c as f32 * 0.25) * std::f32::consts::TAU;
                    cents.store(params.depth.value() * turn.sin(), Ordering::Relaxed);
                }
                for (peak, db) in shared.input_peak.iter().chain(&shared.output_peak).zip([-12.0, -9.0, -5.0, 1.0]) {
                    peak.store(db, Ordering::Relaxed);
                }
                window.frame(vec![], |ui| editor.draw(ui));
            }
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            let hidden: &[&str] = if advanced { &["SPREAD: ", "OUTPUT: ", "SYNC"] } else { &[] };
            for control in ["SIMPLE", "ADVANCED", "SINE", "TRIANGLE", "RATE: ", "DEPTH: "].iter().chain(hidden) {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }
}
