use crate::flanger::{magnitude, reference_delay_ms, MAX_CHANNELS};
use crate::presets::{KEPT, PRESETS};
use crate::{FlangerParams, ModeParam, OpenFlanger, ShapeParam, Shared, SweepParam, FLOOR_DB};
use egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape as Path, Stroke, Vec2};
use lfo::shape_value;
use look::{choice, header, in_out_meters, mix_bar, panel, panel_title, set, title, together, Knob, Theme};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;
use update_notice::{Product, Updates};
use user_presets::PresetMenu;

/// The family's look, in the plugin's own accent (ADR 0018 at the root).
const THEME: Theme = Theme::new(Color32::from_rgb(120, 170, 255));
const RIGHT: Color32 = Color32::from_rgb(230, 140, 230);
const REFERENCE: Color32 = Color32::from_rgb(240, 190, 90);

/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-flanger", name: "OpenFlanger", version: env!("CARGO_PKG_VERSION") };
const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(1000.0, 660.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(940.0, 620.0);

/// The row of knobs along the bottom.
const CONTROLS_HEIGHT: f32 = 124.0;

const METER_MIN: f32 = -60.0;
const METER_MAX: f32 = 6.0;
const FALL_DB_PER_SECOND: f32 = 30.0;
/// How many frames of sweep the trace keeps.
const HISTORY: usize = 300;
/// The response view's range.
const RESPONSE_MIN_DB: f32 = -36.0;
const RESPONSE_MAX_DB: f32 = 18.0;
const FREQ_MIN: f32 = 20.0;
const FREQ_MAX: f32 = 20_000.0;

pub type Editor = EguiEditor<FlangerEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<FlangerParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        FlangerEditor::new(params, shared),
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

/// The swept tap's delay on each channel at one editor frame, in ms.
type Snapshot = [f32; MAX_CHANNELS];

fn snapshot(shared: &Shared) -> Snapshot {
    std::array::from_fn(|c| shared.delay_ms[c].load(Ordering::Relaxed))
}

pub struct FlangerEditor {
    params: Arc<FlangerParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    meters: Meters,
    /// The newest snapshot is at the back.
    history: VecDeque<Snapshot>,
    /// The preset menu, with the user presets (ADR 0013).
    presets: PresetMenu,
    /// The opt-in update check (ADR 0015).
    updates: Updates,
}

impl NiceEguiApp for FlangerEditor {
    fn build(
        &mut self,
        ctx: egui::Context,
        gui: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        THEME.apply(&ctx);
        self.gui = Some(gui);
        self.presets.refresh();
        // Only does anything if the user has turned the update check on (ADR 0015).
        self.updates.start();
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

impl FlangerEditor {
    fn new(params: Arc<FlangerParams>, shared: Arc<Shared>) -> Self {
        Self {
            presets: PresetMenu::new(OpenFlanger::NAME, OpenFlanger::CLAP_ID, &KEPT, params.user_preset.clone()),
            params,
            shared,
            updates: Updates::new(PRODUCT),
            gui: None,
            meters: Meters::default(),
            history: VecDeque::with_capacity(HISTORY),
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
        if self.history.len() == HISTORY {
            self.history.pop_front();
        }
        self.history.push_back(snapshot(shared));
        let (meters, history) = (&self.meters, &self.history);
        let presets = &mut self.presets;
        let updates = &mut self.updates;
        ui.ctx().request_repaint();

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                top_bar(ui, gui, setter, params, presets, updates);
                ui.add_space(6.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let gap = 10.0;
                let bottom = Rect::from_min_max(Pos2::new(full.left(), full.bottom() - CONTROLS_HEIGHT), full.max);
                let top = Rect::from_min_max(full.min, Pos2::new(full.right(), bottom.top() - gap));
                let meters_rect = Rect::from_min_max(Pos2::new(top.right() - 120.0, top.top()), top.max);
                let lfo_rect = Rect::from_min_max(
                    Pos2::new(meters_rect.left() - gap - 230.0, top.top()),
                    Pos2::new(meters_rect.left() - gap, top.bottom()),
                );
                let graphs = Rect::from_min_max(top.min, Pos2::new(lfo_rect.left() - gap, top.bottom()));
                let split = graphs.top() + (graphs.height() - gap) * 0.55;
                let response_rect = Rect::from_min_max(graphs.min, Pos2::new(graphs.right(), split));
                let sweep_rect = Rect::from_min_max(Pos2::new(graphs.left(), split + gap), graphs.max);

                response_view(ui, response_rect, params, shared, history.back());
                sweep_view(ui, sweep_rect, params, shared, history);
                lfo_view(ui, lfo_rect, params, shared);
                level_meters(ui, meters_rect, meters, shared, params);
                controls(ui, setter, bottom, params, shared);
            });
        });
    }
}

fn top_bar(
    ui: &mut egui::Ui,
    gui: &GuiContext,
    setter: &ParamSetter,
    params: &FlangerParams,
    presets: &mut PresetMenu,
    updates: &mut Updates,
) {
    header(ui, |ui| {
        title(ui, &THEME, "OPEN FLANGER");
        ui.add_space(14.0);
        let mode = params.mode.value();
        for (m, text, hover) in [
            (ModeParam::Flange, "FLANGE", "The swept delay against the dry signal"),
            (
                ModeParam::ThroughZero,
                "THROUGH-ZERO",
                "The swept delay against a fixed reference delay in the middle of the sweep, so the delay between them passes through zero. Fullest at 100% mix; with Invert it cancels at the zero point",
            ),
        ] {
            if choice(ui, mode == m, text, hover, 106.0).clicked() && mode != m {
                set(setter, &params.mode, m);
            }
        }
        ui.add_space(14.0);
        together(ui, "preset", |ui| {
            ui.label(RichText::new("PRESET").color(THEME.label));
            presets.ui(ui, params, gui, &PRESETS);
            updates.menu(ui);
        });
    });
}

fn freq_to_x(freq: f32, plot: Rect) -> f32 {
    plot.left() + (freq / FREQ_MIN).ln() / (FREQ_MAX / FREQ_MIN).ln() * plot.width()
}

/// The comb filter the flanger makes right now, across the spectrum: left solid, right faint.
fn response_view(ui: &mut egui::Ui, rect: Rect, params: &FlangerParams, shared: &Shared, last: Option<&Snapshot>) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.graph);
    let plot = Rect::from_min_max(rect.min + Vec2::new(40.0, 30.0), rect.max - Vec2::new(14.0, 22.0));
    let y_of = |db: f32| plot.bottom() - ((db - RESPONSE_MIN_DB) / (RESPONSE_MAX_DB - RESPONSE_MIN_DB)).clamp(0.0, 1.0) * plot.height();
    for db in [-36.0, -24.0, -12.0, 0.0, 12.0] {
        let y = y_of(db);
        painter.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            Stroke::new(1.0, if db == 0.0 { THEME.grid } else { THEME.faint }),
        );
        painter.text(Pos2::new(plot.left() - 6.0, y), Align2::RIGHT_CENTER, format!("{db:.0}"), FontId::proportional(10.0), THEME.dim);
    }
    for (freq, text) in
        [(50.0, "50"), (100.0, "100"), (200.0, "200"), (500.0, "500"), (1_000.0, "1k"), (2_000.0, "2k"), (5_000.0, "5k"), (10_000.0, "10k")]
    {
        let x = freq_to_x(freq, plot);
        painter.line_segment([Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())], Stroke::new(1.0, THEME.faint));
        painter.text(Pos2::new(x, plot.bottom() + 4.0), Align2::CENTER_TOP, text, FontId::proportional(10.0), THEME.dim);
    }
    painter.text(Pos2::new(plot.left() - 6.0, plot.bottom() + 4.0), Align2::RIGHT_TOP, "dB", FontId::proportional(10.0), THEME.dim);

    let sample_rate = shared.sample_rate.load(Ordering::Relaxed).max(1.0);
    let (manual, depth) = (params.manual.value(), params.depth.value());
    let through_zero = params.mode.value() == ModeParam::ThroughZero;
    let reference = through_zero.then(|| reference_delay_ms(manual, depth, params.sweep.value().sweep().amount()));
    let (invert, feedback, mix) = (params.invert.value(), params.feedback.value(), params.mix.value());
    let stereo = shared.channels.load(Ordering::Relaxed) > 1;
    let delays = last.copied().unwrap_or([manual; MAX_CHANNELS]);
    let top_freq = FREQ_MAX.min(sample_rate * 0.49);
    for c in (0..if stereo { 2 } else { 1 }).rev() {
        // Three points a pixel, so the dense notches at the top stay sharp.
        let steps = (plot.width() * 3.0).max(100.0) as usize;
        let points: Vec<Pos2> = (0..=steps)
            .filter_map(|i| {
                let freq = FREQ_MIN * (FREQ_MAX / FREQ_MIN).powf(i as f32 / steps as f32);
                (freq <= top_freq).then(|| {
                    let gain = magnitude(freq, sample_rate, delays[c], reference, invert, feedback, mix);
                    let db = 20.0 * gain.max(1e-6).log10();
                    Pos2::new(freq_to_x(freq, plot), y_of(db))
                })
            })
            .collect();
        let (color, width) = if c == 0 { (THEME.accent, 2.0) } else { (RIGHT.gamma_multiply(0.5), 1.2) };
        if c == 0 {
            // A polygon fill would cover the notches, so fill under each point with a thin bar.
            for p in points.iter().step_by(3) {
                painter.line_segment([*p, Pos2::new(p.x, plot.bottom())], Stroke::new(1.0, THEME.accent.gamma_multiply(0.06)));
            }
        }
        painter.add(Path::line(points, Stroke::new(width, color)));
    }

    painter.text(rect.left_top() + Vec2::new(12.0, 8.0), Align2::LEFT_TOP, "RESPONSE", FontId::proportional(12.0), THEME.label);
    painter.text(
        rect.left_top() + Vec2::new(90.0, 8.0),
        Align2::LEFT_TOP,
        if stereo { "the comb filter now  (left solid, right faint)" } else { "the comb filter now" },
        FontId::proportional(12.0),
        THEME.dim,
    );
    // A comb's notches are 1 / delay apart, whatever the polarity.
    let text = match reference {
        Some(r) if (delays[0] - r).abs() < 0.02 => "at the zero point".to_owned(),
        Some(r) => format!("{:+.2} ms from the zero point", delays[0] - r),
        None => format!("{:.2} ms  notches every {}", delays[0], hz_text(1000.0 / delays[0].max(1e-3))),
    };
    painter.text(rect.right_top() + Vec2::new(-12.0, 8.0), Align2::RIGHT_TOP, text, FontId::proportional(12.0), THEME.text);
}

fn hz_text(v: f32) -> String {
    if v >= 1000.0 {
        format!("{:.1} kHz", v / 1000.0)
    } else {
        format!("{v:.0} Hz")
    }
}

/// The range of delays the trace shows, in ms, and its grid step.
fn scale(params: &FlangerParams) -> (f32, f32) {
    let most = params.manual.value() + params.depth.value();
    let step = if most > 5.0 {
        1.0
    } else if most > 2.0 {
        0.5
    } else if most > 1.0 {
        0.25
    } else {
        0.1
    };
    let top = ((most + step * 0.5) / step).ceil() * step;
    (top, step)
}

/// The swept delay over the last few seconds: left solid, right faint.
fn sweep_view(ui: &mut egui::Ui, rect: Rect, params: &FlangerParams, shared: &Shared, history: &VecDeque<Snapshot>) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.graph);
    let plot = Rect::from_min_max(rect.min + Vec2::new(40.0, 30.0), rect.max - Vec2::new(14.0, 20.0));
    let (top, step) = scale(params);
    let y_of = |ms: f32| plot.bottom() - (ms / top).clamp(0.0, 1.0) * plot.height();
    let mut ms = 0.0;
    while ms <= top + 1e-3 {
        let y = y_of(ms);
        painter.line_segment([Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], Stroke::new(1.0, THEME.faint));
        let text = if step < 0.5 { format!("{ms:.2}") } else { format!("{ms:.1}") };
        painter.text(Pos2::new(plot.left() - 6.0, y), Align2::RIGHT_CENTER, text, FontId::proportional(10.0), THEME.dim);
        ms += step;
    }
    painter.text(Pos2::new(plot.left() - 6.0, plot.bottom() + 4.0), Align2::RIGHT_TOP, "ms", FontId::proportional(10.0), THEME.dim);
    painter.text(Pos2::new(plot.right(), plot.bottom() + 4.0), Align2::RIGHT_TOP, "now", FontId::proportional(10.0), THEME.dim);

    // The sweep the knobs set, shaded.
    let (manual, depth) = (params.manual.value(), params.depth.value());
    painter.rect_filled(Rect::from_x_y_ranges(plot.x_range(), y_of(manual + depth)..=y_of(manual)), 0.0, THEME.accent.gamma_multiply(0.07));
    let through_zero = params.mode.value() == ModeParam::ThroughZero;
    if through_zero {
        let y = y_of(reference_delay_ms(manual, depth, params.sweep.value().sweep().amount()));
        painter.add(Path::dashed_line(&[Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], Stroke::new(1.5, REFERENCE), 6.0, 4.0));
    }

    let stereo = shared.channels.load(Ordering::Relaxed) > 1;
    let n = history.len();
    if n >= 2 {
        let x_of = |i: usize| plot.right() - (n - 1 - i) as f32 / (HISTORY - 1) as f32 * plot.width();
        for c in (0..if stereo { 2 } else { 1 }).rev() {
            let points: Vec<Pos2> = history.iter().enumerate().map(|(i, snap)| Pos2::new(x_of(i), y_of(snap[c]))).collect();
            let (color, width) = if c == 0 { (THEME.accent, 2.0) } else { (RIGHT.gamma_multiply(0.6), 1.2) };
            painter.add(Path::line(points, Stroke::new(width, color)));
        }
        if let Some(last) = history.back() {
            painter.circle_filled(Pos2::new(plot.right(), y_of(last[0])), 4.5, THEME.accent);
        }
    }

    painter.text(rect.left_top() + Vec2::new(12.0, 8.0), Align2::LEFT_TOP, "SWEEP", FontId::proportional(12.0), THEME.label);
    let note = painter.text(
        rect.left_top() + Vec2::new(70.0, 8.0),
        Align2::LEFT_TOP,
        "the delay over time",
        FontId::proportional(12.0),
        THEME.dim,
    );
    if through_zero {
        // Up here, since the traces cross the line all along it.
        let at = Pos2::new(note.right() + 16.0, note.top());
        painter.text(at, Align2::LEFT_TOP, "dashed: the reference, or zero point", FontId::proportional(12.0), REFERENCE);
    }
    painter.text(
        rect.right_top() + Vec2::new(-12.0, 8.0),
        Align2::RIGHT_TOP,
        format!("{} to {} ms", ms_text(manual), ms_text(manual + depth)),
        FontId::proportional(12.0),
        THEME.text,
    );
}

fn ms_text(v: f32) -> String {
    if v < 1.0 {
        format!("{v:.2}")
    } else {
        format!("{v:.1}")
    }
}

/// One cycle of the LFO with a dot where each channel is in it.
fn lfo_view(ui: &mut egui::Ui, rect: Rect, params: &FlangerParams, shared: &Shared) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.graph);
    let plot = Rect::from_min_max(rect.min + Vec2::new(12.0, 34.0), rect.max - Vec2::new(12.0, 40.0));
    let shape = params.shape.value().shape();
    let y_of = |v: f32| plot.center().y - v * plot.height() * 0.5;
    painter.line_segment([Pos2::new(plot.left(), plot.center().y), Pos2::new(plot.right(), plot.center().y)], Stroke::new(1.0, THEME.grid));
    for v in [-1.0, 1.0] {
        painter.line_segment([Pos2::new(plot.left(), y_of(v)), Pos2::new(plot.right(), y_of(v))], Stroke::new(1.0, THEME.faint));
    }
    painter.text(Pos2::new(plot.right(), y_of(1.0) + 3.0), Align2::RIGHT_TOP, "longest", FontId::proportional(10.0), THEME.dim);
    painter.text(Pos2::new(plot.right(), y_of(-1.0) - 3.0), Align2::RIGHT_BOTTOM, "shortest", FontId::proportional(10.0), THEME.dim);
    let points: Vec<Pos2> = (0..=300)
        .map(|i| {
            let p = i as f32 / 300.0;
            Pos2::new(plot.left() + p * plot.width(), y_of(shape_value(shape, p as f64)))
        })
        .collect();
    painter.add(Path::line(points, Stroke::new(2.0, THEME.label.gamma_multiply(0.6))));

    let stereo = shared.channels.load(Ordering::Relaxed) > 1;
    let at = |phase: f32| Pos2::new(plot.left() + phase * plot.width(), y_of(shape_value(shape, phase as f64)));
    if stereo {
        painter.circle_stroke(at(shared.phase[1].load(Ordering::Relaxed)), 5.0, Stroke::new(1.8, RIGHT));
    }
    painter.circle_filled(at(shared.phase[0].load(Ordering::Relaxed)), 5.0, THEME.accent);

    painter.text(rect.left_top() + Vec2::new(12.0, 8.0), Align2::LEFT_TOP, "LFO", FontId::proportional(12.0), THEME.label);
    // The host's tempo, lit while the transport plays. Without one, a synced rate goes by 120 BPM.
    let tempo = shared.tempo.load(Ordering::Relaxed);
    let text = if tempo > 0.0 { format!("{tempo:.1} BPM") } else { "120 BPM (no host)".to_owned() };
    let color = if shared.playing.load(Ordering::Relaxed) { THEME.accent } else { THEME.dim };
    painter.text(rect.left_top() + Vec2::new(46.0, 8.0), Align2::LEFT_TOP, text, FontId::proportional(12.0), color);
    let rate = if params.sync.value() { params.division.to_string() } else { params.rate.to_string() };
    painter.text(rect.right_top() + Vec2::new(-12.0, 8.0), Align2::RIGHT_TOP, rate, FontId::proportional(12.0), THEME.text);
    let legend = if stereo { "dot: left   ring: right" } else { "mono" };
    painter.text(Pos2::new(rect.center().x, rect.bottom() - 12.0), Align2::CENTER_BOTTOM, legend, FontId::proportional(11.0), THEME.dim);
}

fn level_meters(ui: &mut egui::Ui, rect: Rect, meters: &Meters, shared: &Shared, params: &FlangerParams) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.panel);
    let channels = shared.channels.load(Ordering::Relaxed).clamp(1, 2);
    // The mix as a dry/wet bar along the bottom.
    let mix_area =
        Rect::from_min_max(Pos2::new(rect.left() + 10.0, rect.bottom() - 18.0), Pos2::new(rect.right() - 10.0, rect.bottom() - 12.0));
    let bars = Rect::from_min_max(rect.min + Vec2::new(8.0, 30.0), Pos2::new(rect.right() - 8.0, mix_area.top() - 44.0));
    in_out_meters(&painter, &THEME, bars, METER_MIN..=METER_MAX, &meters.input[..channels], &meters.output[..channels]);
    mix_bar(&painter, &THEME, mix_area, params.mix.value(), "DRY", "WET");
}

/// Two switches, one above the other, as wide as `area`. Returns the one just picked.
fn stacked_choice(ui: &mut egui::Ui, area: Rect, options: [(&str, &str, bool); 2]) -> Option<usize> {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
    child.spacing_mut().item_spacing = Vec2::new(4.0, 8.0);
    let mut picked = None;
    for (i, (text, hover, selected)) in options.into_iter().enumerate() {
        if choice(&mut child, selected, text, hover, area.width()).clicked() && !selected {
            picked = Some(i);
        }
    }
    picked
}

/// The three sections of knobs along the bottom.
fn controls(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &FlangerParams, shared: &Shared) {
    let gap = 10.0;
    let cell = (rect.width() - 2.0 * gap) / 11.0;
    let mut left = rect.left();
    let mut section = |cells: f32, title: &str| {
        let r = Rect::from_min_max(Pos2::new(left, rect.top()), Pos2::new(left + cells * cell, rect.bottom()));
        left = r.right() + gap;
        panel(ui.painter(), r, THEME.panel);
        panel_title(ui.painter(), &THEME, r, title);
        r
    };
    let mod_rect = section(6.0, "MODULATION");
    let delay_rect = section(3.0, "DELAY");
    let out_rect = section(2.0, "OUTPUT");
    let knob_area = |r: Rect, i: usize| Rect::from_min_size(Pos2::new(r.left() + cell * i as f32, r.top() + 30.0), Vec2::new(cell, 84.0));
    let switch_area =
        |r: Rect, i: usize| Rect::from_min_size(Pos2::new(r.left() + cell * i as f32 + 4.0, r.top() + 34.0), Vec2::new(cell - 8.0, 66.0));
    let stereo = shared.channels.load(Ordering::Relaxed) > 1;

    let sync = params.sync.value();
    if sync {
        let hover = "The LFO's cycle as a note length at the host's tempo. A bar is four beats";
        Knob::new(&params.division, "RATE").hover(hover).show(ui, setter, &THEME, knob_area(mod_rect, 0));
    } else {
        Knob::new(&params.rate, "RATE").hover("The LFO's speed in cycles per second").show(ui, setter, &THEME, knob_area(mod_rect, 0));
    }
    // What the rate counts in, beside the knob it changes.
    let picked = stacked_choice(
        ui,
        switch_area(mod_rect, 1),
        [
            ("Hz", "A free rate in Hz", !sync),
            ("SYNC", "Lock the rate to the host's tempo, and the LFO to the song position while it plays", sync),
        ],
    );
    if let Some(i) = picked {
        set(setter, &params.sync, i == 1);
    }
    let hover = "How far the LFO sweeps the delay up from the manual delay, in ms. 0 is a static comb";
    Knob::new(&params.depth, "DEPTH").hover(hover).show(ui, setter, &THEME, knob_area(mod_rect, 2));
    // How the sweep moves: the LFO's shape, and whether it's even in ms or in octaves.
    let shape = params.shape.value();
    let picked = stacked_choice(
        ui,
        switch_area(mod_rect, 3),
        [
            ("TRIANGLE", "A steady sweep at an even speed, the classic flanger", shape == ShapeParam::Triangle),
            ("SINE", "A smooth sweep that lingers at each end", shape == ShapeParam::Sine),
        ],
    );
    if let Some(i) = picked {
        set(setter, &params.shape, if i == 0 { ShapeParam::Triangle } else { ShapeParam::Sine });
    }
    let sweep = params.sweep.value();
    let picked = stacked_choice(
        ui,
        switch_area(mod_rect, 4),
        [
            ("LINEAR", "The delay sweeps evenly in milliseconds", sweep == SweepParam::Linear),
            (
                "LOG",
                "The delay sweeps evenly in octaves, so the notches move at an even pace and linger less at the long end",
                sweep == SweepParam::Log,
            ),
        ],
    );
    if let Some(i) = picked {
        set(setter, &params.sweep, if i == 0 { SweepParam::Linear } else { SweepParam::Log });
    }
    let hover = "How far ahead the right channel's LFO runs of the left's. 180° sweeps them in opposite directions";
    Knob::new(&params.stereo_phase, "STEREO").hover(hover).active(stereo).show(ui, setter, &THEME, knob_area(mod_rect, 5));

    let hover = "Feeds the wet signal back into the delay for sharper, ringing peaks. Negative flips its polarity for a hollower sound";
    Knob::new(&params.feedback, "FEEDBACK").hover(hover).origin(0.0).show(ui, setter, &THEME, knob_area(delay_rect, 0));
    let hover = "The shortest delay, the bottom of the sweep, in ms. Shorter moves the notches up";
    Knob::new(&params.manual, "MANUAL").hover(hover).show(ui, setter, &THEME, knob_area(delay_rect, 1));
    let invert = params.invert.value();
    let picked = stacked_choice(
        ui,
        switch_area(delay_rect, 2),
        [
            ("NORMAL", "The swept delay as it is", !invert),
            (
                "INVERT",
                "Flip the swept delay's polarity: the notches move to where the peaks were, and through zero cancels at the zero point",
                invert,
            ),
        ],
    );
    if let Some(i) = picked {
        set(setter, &params.invert, i == 1);
    }

    let hover = "The flanged sound against the dry one. 50% gives the deepest notches; 0% is the dry signal untouched";
    Knob::new(&params.mix, "MIX").hover(hover).show(ui, setter, &THEME, knob_area(out_rect, 0));
    Knob::new(&params.output, "OUTPUT").hover("The level after the mix").origin(0.0).show(ui, setter, &THEME, knob_area(out_rect, 1));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accessibility::contrast;
    use crate::flanger::swept_delay_ms;
    use look::headless::Headless;

    #[test]
    fn text_colours_pass_contrast_on_every_panel() {
        let rgb = |c: Color32| [c.r(), c.g(), c.b()];
        for background in [THEME.background, THEME.panel, THEME.graph] {
            for text in [THEME.label, THEME.text, THEME.dim, THEME.negative, THEME.accent, REFERENCE] {
                let ratio = contrast(rgb(text), rgb(background));
                assert!(ratio >= 4.5, "{text:?} on {background:?}: {ratio:.2}");
            }
        }
    }

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, mode, picture) in [
            (MIN_SIZE, ModeParam::Flange, "flanger-smallest"),
            (WINDOW_SIZE, ModeParam::Flange, "flanger"),
            (WINDOW_SIZE, ModeParam::ThroughZero, "flanger-through-zero"),
        ] {
            let plugin = crate::OpenFlanger::default();
            let (params, shared) = (plugin.params.clone(), plugin.shared.clone());
            let through_zero = mode == ModeParam::ThroughZero;
            // SAFETY: the parameters outlive the calls, and nothing else reads them meanwhile.
            unsafe {
                params.mode.as_ptr()._internal_set_normalized_value(params.mode.preview_normalized(mode));
                // Inverted and fully wet, it cancels at the zero point.
                params.invert.as_ptr()._internal_set_normalized_value(params.invert.preview_normalized(through_zero));
                params.mix.as_ptr()._internal_set_normalized_value(if through_zero { 1.0 } else { 0.5 });
            }
            shared.channels.store(2, Ordering::Relaxed);
            shared.tempo.store(120.0, Ordering::Relaxed);
            let mut editor = FlangerEditor::new(params.clone(), shared.clone());
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            editor.gui = Some(window.gui());
            window.frame(vec![], |ui| editor.draw(ui));
            editor.history.clear();
            for i in 0..HISTORY {
                for c in 0..MAX_CHANNELS {
                    let phase = (i as f32 / 60.0 * params.rate.value() + c as f32 * params.stereo_phase.value() / 360.0).fract();
                    let lfo = shape_value(params.shape.value().shape(), phase as f64);
                    let ms = swept_delay_ms(params.manual.value(), params.depth.value(), lfo, params.sweep.value().sweep().amount());
                    shared.phase[c].store(phase, Ordering::Relaxed);
                    shared.delay_ms[c].store(ms, Ordering::Relaxed);
                }
                editor.history.push_back(snapshot(&shared));
            }
            for (peak, db) in shared.input_peak.iter().chain(&shared.output_peak).zip([-12.0, -9.0, -10.0, -5.0]) {
                peak.store(db, Ordering::Relaxed);
            }
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
            if picture != "flanger-smallest" {
                continue;
            }
            let names = window.tab_through(|ui| editor.draw(ui));
            for control in [
                "THROUGH-ZERO",
                "RATE: ",
                "SYNC",
                "DEPTH: ",
                "SINE",
                "LOG",
                "STEREO: ",
                "FEEDBACK: ",
                "MANUAL: ",
                "INVERT",
                "MIX: ",
                "OUTPUT: ",
            ] {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }
}
