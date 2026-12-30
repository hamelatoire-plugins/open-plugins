use crate::deesser::{BandFilters, FilterMode, FLOOR_DB};
use crate::display::{Smoother, MAX_HZ, MIN_HZ};
use crate::presets::{KEPT, PRESETS};
use crate::{DeEsserParams, DeEsserPlugin, Filter, Mode, Shared};
use egui::{self, Align2, Color32, FontId, Mesh, Pos2, Rect, Sense, Shape, Stroke, Vec2};
use look::{
    at_right, choices, fill_to, header, knob_row, panel, panel_title, set, title, together, toggle, Axis, HzLabels, Knob, Plot, Theme, BLUE,
};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use update_notice::{Product, Updates};
use user_presets::PresetMenu;

/// The family's look, in the family's blue (ADR 0018 at the root).
const THEME: Theme = Theme::new(BLUE);
/// The detection band and everything about the reduction.
const BAND: Color32 = Color32::from_rgb(255, 150, 60);

/// The spectrum's level scale, from 0 dBFS at the top down to this.
const SPECTRUM_FLOOR_DB: f32 = -90.0;
const SPECTRUM_SMOOTHING_OCTAVES: f32 = 1.0 / 12.0;
/// Tilt that makes pink noise, and most program material, look roughly flat.
const SPECTRUM_SLOPE: f32 = 3.0;
/// The cut curve's scale: this much reduction reaches halfway down the spectrum.
const CUT_RANGE_DB: f32 = 24.0;
/// The reduction history: how many columns, and how many a second.
const HISTORY_COLUMNS: usize = 600;
const HISTORY_PER_SECOND: f32 = 60.0;
/// The level meter's range and how fast the meters fall, in dB per second.
const LEVEL_FLOOR_DB: f32 = -60.0;
const METER_FALL_DB: f32 = 30.0;
const METERS_WIDTH: f32 = 150.0;
/// A graph's margins: its title line above, its scales at both sides and its axis below.
const GRAPH_TOP: f32 = 28.0;
const GRAPH_LEFT: f32 = 42.0;
const GRAPH_RIGHT: f32 = 32.0;
const GRAPH_BOTTOM: f32 = 20.0;

/// What the display remembers between frames.
struct State {
    smoother: Smoother,
    input: Vec<f32>,
    output: Vec<f32>,
    bin_hz: f32,
    generation: u64,
    /// One frequency per pixel column of the spectrum, and the levels there.
    freqs: Vec<f32>,
    input_curve: Vec<f32>,
    output_curve: Vec<f32>,

    /// Gain reduction in dB per column, oldest first.
    history: Vec<f32>,
    /// The most reduction since the last history column.
    pending: f32,
    /// History columns owed, as a fraction.
    owed: f32,

    reduction_db: f32,
    level_db: f32,
    max_reduction: f32,
}

impl Default for State {
    fn default() -> Self {
        Self {
            smoother: Smoother::default(),
            input: Vec::new(),
            output: Vec::new(),
            bin_hz: 0.0,
            generation: 0,
            freqs: Vec::new(),
            input_curve: Vec::new(),
            output_curve: Vec::new(),
            history: vec![0.0; HISTORY_COLUMNS],
            pending: 0.0,
            owed: 0.0,
            reduction_db: 0.0,
            level_db: LEVEL_FLOOR_DB,
            max_reduction: 0.0,
        }
    }
}

impl State {
    /// Copies the latest spectra from the audio thread.
    fn take_frame(&mut self, shared: &Shared) {
        let Ok(frame) = shared.spectrum.lock() else {
            return;
        };
        if frame.generation == self.generation || frame.bins == 0 {
            return;
        }
        self.generation = frame.generation;
        self.input.clear();
        self.input.extend_from_slice(&frame.input[..frame.bins]);
        self.output.clear();
        self.output.extend_from_slice(&frame.output[..frame.bins]);
        self.bin_hz = frame.bin_hz;
    }

    /// Takes the meter readings since the last frame and scrolls the history.
    fn update_meters(&mut self, shared: &Shared, dt: f32) {
        let reduction = shared.reduction.swap(0.0, Ordering::Relaxed);
        let level = shared.level.swap(FLOOR_DB, Ordering::Relaxed).max(LEVEL_FLOOR_DB);
        self.reduction_db = reduction.max(self.reduction_db - METER_FALL_DB * dt);
        self.level_db = level.max(self.level_db - METER_FALL_DB * dt);
        self.max_reduction = self.max_reduction.max(reduction);

        self.pending = self.pending.max(reduction);
        self.owed += dt * HISTORY_PER_SECOND;
        let n = (self.owed.floor() as usize).min(HISTORY_COLUMNS);
        if n > 0 {
            self.owed -= n as f32;
            self.history.copy_within(n.., 0);
            let len = self.history.len();
            self.history[len - n..].fill(self.pending);
            self.pending = 0.0;
        }
    }
}

/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-de-esser", name: "OpenDeEsser", version: env!("CARGO_PKG_VERSION") };
/// The window's size when it first opens.
const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(1060.0, 600.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(900.0, 520.0);

pub type Editor = EguiEditor<DeEsserEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<DeEsserParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        DeEsserEditor::new(params, shared),
    )
}

pub struct DeEsserEditor {
    params: Arc<DeEsserParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    state: State,
    presets: PresetMenu,
    updates: Updates,
}

impl NiceEguiApp for DeEsserEditor {
    fn build(
        &mut self,
        ctx: egui::Context,
        gui: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        THEME.apply(&ctx);
        self.gui = Some(gui);
        self.presets.refresh();
        // Only does anything if the user has turned the update check on (ADR 0016).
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

impl DeEsserEditor {
    fn new(params: Arc<DeEsserParams>, shared: Arc<Shared>) -> Self {
        Self {
            presets: PresetMenu::new(DeEsserPlugin::NAME, DeEsserPlugin::CLAP_ID, &KEPT, params.user_preset.clone()),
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
        let (params, shared, state, presets) = (&*self.params, &*self.shared, &mut self.state, &mut self.presets);
        let updates = &mut self.updates;

        // The display moves all the time, so draw every frame.
        ui.ctx().request_repaint();
        let dt = ui.input(|i| i.stable_dt).min(0.1);
        state.take_frame(shared);
        state.update_meters(shared, dt);

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                top_bar(ui, gui, params, state, presets, updates);
                ui.add_space(6.0);
                controls(ui, setter, params);
                ui.add_space(8.0);

                let full = ui.available_rect_before_wrap();
                let meters_rect = Rect::from_min_max(Pos2::new(full.right() - METERS_WIDTH, full.top()), full.max);
                let left = Rect::from_min_max(full.min, Pos2::new(meters_rect.left() - 10.0, full.bottom()));
                let history_rect =
                    Rect::from_min_max(Pos2::new(left.left(), left.bottom() - (0.34 * left.height()).clamp(112.0, 180.0)), left.max);
                let spectrum_rect = Rect::from_min_max(left.min, Pos2::new(left.right(), history_rect.top() - 8.0));
                ui.allocate_rect(full, Sense::hover());

                spectrum(ui, spectrum_rect, setter, params, shared, state);
                history(ui, history_rect, params, state);
                meters(ui, meters_rect, params, shared, state);
            });
        });
    }
}

fn top_bar(
    ui: &mut egui::Ui,
    gui: &GuiContext,
    params: &DeEsserParams,
    state: &mut State,
    presets: &mut PresetMenu,
    updates: &mut Updates,
) {
    header(ui, |ui| {
        title(ui, &THEME, "OPEN DE-ESSER");
        ui.add_space(16.0);
        together(ui, "preset", |ui| {
            presets.ui(ui, params, gui, &PRESETS);
        });
        ui.add_space(8.0);
        together(ui, "updates", |ui| updates.menu(ui));
        at_right(ui, |ui| {
            if ui.button("⟲ Reset").on_hover_text("Clears the history and the most reduction").clicked() {
                state.history.fill(0.0);
                state.max_reduction = 0.0;
            }
        });
    });
}

/// Every control, in the order a de-esser is set: where the sibilance is, how much of it goes, and
/// how fast. A section's switches are on its title line, over the knobs they change.
fn controls(ui: &mut egui::Ui, setter: &ParamSetter, params: &DeEsserParams) {
    const GAP: f32 = 8.0;
    // The widths the title lines need at the smallest size. A wider window shares its room out.
    const WIDTHS: [f32; 3] = [292.0, 332.0, 240.0];
    let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 116.0), Sense::hover());
    let scale = (row.width() - 2.0 * GAP) / WIDTHS.iter().sum::<f32>();
    let mut left = row.left();
    let [detection, reduction, timing] = WIDTHS.map(|width| {
        let rect = Rect::from_min_size(Pos2::new(left, row.top()), Vec2::new(width * scale, row.height()));
        left = rect.right() + GAP;
        rect
    });

    let knobs = section(ui, detection, "DETECTION", 88.0, |ui| {
        let options = [
            (Filter::Band, "Listens to a band around the frequency, as wide as the Q"),
            (Filter::HighPass, "Listens to everything above the frequency"),
        ];
        choices(ui, setter, &params.filter, &options);
        ui.add_space(6.0);
        toggle(ui, setter, &THEME, &params.listen, "🎧 Listen", "Plays what the detector hears, to find the sibilance", BAND);
    });
    let band = params.filter.value() == Filter::Band;
    let row = [
        Knob::new(&params.freq, "FREQUENCY").hover("Where the sibilance is. Drag the band on the spectrum to do the same"),
        Knob::new(&params.q, "Q")
            .hover("How narrow the band is. Scroll over the spectrum to do the same. Only the band filter uses it")
            .active(band),
    ];
    knob_row(ui, setter, &THEME, knobs, row);

    let knobs = section(ui, reduction, "REDUCTION", 90.0, |ui| {
        let options = [
            (Mode::Split, "Turns down only the sibilant band and leaves the rest alone"),
            (Mode::Wide, "Turns down the whole signal while sibilance is over the threshold"),
        ];
        choices(ui, setter, &params.mode, &options);
        ui.add_space(6.0);
        let hover = "The threshold follows the overall level, so the same setting works on loud and quiet passages";
        toggle(ui, setter, &THEME, &params.relative, "Relative", hover, THEME.accent);
    });
    let threshold = if params.relative.value() { &params.relative_threshold } else { &params.threshold };
    let row = [
        Knob::new(threshold, "THRESHOLD").hover("How loud the sibilance gets before it's turned down"),
        Knob::new(&params.ratio, "RATIO").hover("How hard sibilance over the threshold is turned down"),
        Knob::new(&params.depth, "DEPTH").hover("The most it ever takes off"),
    ];
    knob_row(ui, setter, &THEME, knobs, row);

    let knobs = section(ui, timing, "TIMING AND LINK", 0.0, |_| {});
    let row = [
        Knob::new(&params.attack, "ATTACK").hover("How fast it turns down"),
        Knob::new(&params.release, "RELEASE").hover("How fast it comes back up"),
        Knob::new(&params.link, "STEREO LINK")
            .hover("At 100 % both channels are turned down together, so the stereo image holds still. At 0 % each is on its own"),
    ];
    knob_row(ui, setter, &THEME, knobs, row);
}

/// A panel with its title and, `title_width` points in, its switches. Returns the room for its knobs.
fn section(ui: &mut egui::Ui, rect: Rect, name: &str, title_width: f32, switches: impl FnOnce(&mut egui::Ui)) -> Rect {
    panel(ui.painter(), rect, THEME.panel);
    panel_title(ui.painter(), &THEME, rect, name);
    let line = Rect::from_min_max(rect.min + Vec2::new(title_width, 4.0), Pos2::new(rect.right() - 4.0, rect.top() + 27.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(line).layout(egui::Layout::left_to_right(egui::Align::Center)));
    child.spacing_mut().item_spacing.x = 2.0;
    switches(&mut child);
    Rect::from_min_max(Pos2::new(rect.left() + 4.0, rect.top() + 33.0), rect.max - Vec2::splat(4.0))
}

/// A graph's box with its title, and the rect its curves go in.
fn graph(painter: &egui::Painter, rect: Rect, name: &str) -> Rect {
    panel(painter, rect, THEME.panel);
    panel_title(painter, &THEME, rect, name);
    let inside = Rect::from_min_max(rect.min + Vec2::new(GRAPH_LEFT, GRAPH_TOP), rect.max - Vec2::new(GRAPH_RIGHT, GRAPH_BOTTOM));
    painter.rect_filled(inside, 0.0, THEME.graph);
    inside
}

/// The scale the reduction is drawn on: the depth, rounded up to 6 dB.
fn reduction_range(params: &DeEsserParams) -> f32 {
    (params.depth.value() / 6.0).ceil().max(1.0) * 6.0
}

/// Steps of 3 or 6 dB from 0 to `range`.
fn reduction_steps(range: f32) -> impl Iterator<Item = f32> {
    let step = if range > 12.0 { 6.0 } else { 3.0 };
    (0..=(range / step) as usize).map(move |i| i as f32 * step)
}

/// The input spectrum, the output over it, the detection band, and the cut being made now.
/// Drag the band sideways to move it; scroll over the graph to change the Q.
fn spectrum(ui: &mut egui::Ui, rect: Rect, setter: &ParamSetter, params: &DeEsserParams, shared: &Shared, state: &mut State) {
    let painter = ui.painter_at(rect);
    let plot = Plot::new(graph(&painter, rect, "SPECTRUM"), Axis::log(MIN_HZ, MAX_HZ), Axis::linear(SPECTRUM_FLOOR_DB, 0.0));
    let response = ui.interact(plot.rect, ui.scope_id().with("band"), Sense::click_and_drag());
    if response.drag_started() {
        setter.begin_set_parameter(&params.freq);
    }
    if response.dragged() || response.clicked() {
        if let Some(pos) = response.interact_pointer_pos() {
            let freq = plot.x_value(pos.x);
            if response.clicked() {
                set(setter, &params.freq, freq);
            } else {
                setter.set_parameter(&params.freq, freq);
            }
        }
    }
    if response.drag_stopped() {
        setter.end_set_parameter(&params.freq);
    }
    let filter = params.filter.value();
    if response.hovered() && filter == Filter::Band {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 {
            let normalized = (params.q.unmodulated_normalized_value() + scroll / 600.0).clamp(0.0, 1.0);
            set(setter, &params.q, params.q.preview_plain(normalized));
        }
    }

    plot.y_lines(&painter, &THEME, (0..=6).map(|i| 0.0 - 15.0 * i as f32), None, |db| format!("{db:.0}"));
    plot.hz_lines(&painter, &THEME, HzLabels::Every);

    // One point per pixel column.
    let columns = plot.rect.width().max(2.0) as usize;
    if state.freqs.len() != columns {
        state.freqs = (0..columns).map(|i| plot.x.value(i as f32 / (columns - 1) as f32)).collect();
    }
    let x_at = |i: usize| plot.rect.left() + i as f32 / (columns - 1) as f32 * plot.rect.width();

    // The detection band, shaded by the detector's filter gain.
    let sample_rate = shared.sample_rate.load(Ordering::Relaxed);
    let mode = match filter {
        Filter::Band => FilterMode::Band,
        Filter::HighPass => FilterMode::HighPass,
    };
    let freq = params.freq.value();
    let filters = BandFilters::new(mode, freq, params.q.value(), sample_rate);
    let mut mesh = Mesh::default();
    for (i, &f) in state.freqs.iter().enumerate() {
        let alpha = if f < sample_rate / 2.0 { filters.detect_gain(f, sample_rate).clamp(0.0, 1.0) } else { 0.0 };
        let color = BAND.gamma_multiply(0.22 * alpha);
        mesh.colored_vertex(Pos2::new(x_at(i), plot.rect.top()), color);
        mesh.colored_vertex(Pos2::new(x_at(i), plot.rect.bottom()), color);
    }
    for i in 0..columns as u32 - 1 {
        let (a, b) = (2 * i, 2 * i + 2);
        mesh.add_triangle(a, a + 1, b);
        mesh.add_triangle(b, a + 1, b + 1);
    }
    painter.add(Shape::mesh(mesh));

    // The spectra.
    if state.input.is_empty() {
        painter.text(plot.rect.center(), Align2::CENTER_CENTER, "Waiting for audio", FontId::proportional(18.0), THEME.label);
    } else {
        state.smoother.curve(&state.input, state.bin_hz, &state.freqs, SPECTRUM_SMOOTHING_OCTAVES, SPECTRUM_SLOPE, &mut state.input_curve);
        state.smoother.curve(
            &state.output,
            state.bin_hz,
            &state.freqs,
            SPECTRUM_SMOOTHING_OCTAVES,
            SPECTRUM_SLOPE,
            &mut state.output_curve,
        );
        let points = |curve: &[f32]| -> Vec<Pos2> { curve.iter().enumerate().map(|(i, &db)| Pos2::new(x_at(i), plot.y_of(db))).collect() };
        let input = points(&state.input_curve);
        fill_to(&painter, &input, plot.rect.bottom(), THEME.accent.gamma_multiply(0.3));
        painter.add(Shape::line(input, Stroke::new(1.2_f32, THEME.accent.gamma_multiply(0.7))));
        painter.add(Shape::line(points(&state.output_curve), Stroke::new(1.6_f32, Color32::from_gray(235))));
    }

    // The cut being made now, hanging from the top of the graph on its own scale, at the right.
    let gain = 10f32.powf(-state.reduction_db / 20.0);
    let cut_plot = Plot { y: Axis::linear(-2.0 * CUT_RANGE_DB, 0.0), ..plot };
    let cut: Vec<Pos2> = state
        .freqs
        .iter()
        .map(|&f| {
            let g = match params.mode.value() {
                Mode::Split if f < sample_rate / 2.0 => filters.split_gain(f, sample_rate, gain),
                Mode::Split => 1.0,
                Mode::Wide => gain,
            };
            cut_plot.at(f, 20.0 * g.max(1e-6).log10())
        })
        .collect();
    for db in [0.0, -6.0, -12.0, -18.0, -24.0] {
        let at = Pos2::new(plot.rect.right() + 6.0, cut_plot.y_of(db));
        painter.text(at, Align2::LEFT_CENTER, format!("{db:.0}"), FontId::proportional(10.0), BAND);
    }
    painter.add(Shape::line(cut, Stroke::new(2.0_f32, BAND)));

    // The handle on the band's frequency.
    let x = plot.x_of(freq);
    let plot = plot.rect;
    painter.line_segment([Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())], Stroke::new(1.0_f32, BAND.gamma_multiply(0.7)));
    let label = params.freq.to_string();
    let galley = painter.layout_no_wrap(label, FontId::proportional(13.0), Color32::BLACK);
    let tag = Align2::CENTER_BOTTOM.anchor_size(Pos2::new(x, plot.bottom() - 4.0), galley.size() + Vec2::new(10.0, 4.0));
    let tag = tag.translate(Vec2::new((plot.left() + 4.0 - tag.left()).max(0.0) + (plot.right() - 4.0 - tag.right()).min(0.0), 0.0));
    painter.rect_filled(tag, 4.0, BAND);
    painter.galley(tag.min + Vec2::new(5.0, 2.0), galley, Color32::BLACK);

    // The legend, on the title line, where no curve crosses it.
    let legend = [("Input", THEME.accent), ("Output", Color32::from_gray(235)), ("Cut", BAND)];
    let mut lx = plot.right();
    for (name, color) in legend.iter().rev() {
        let r = painter.text(Pos2::new(lx, rect.top() + 8.0), Align2::RIGHT_TOP, *name, FontId::proportional(12.0), THEME.label);
        painter.line_segment(
            [Pos2::new(r.left() - 18.0, r.center().y), Pos2::new(r.left() - 4.0, r.center().y)],
            Stroke::new(2.0_f32, *color),
        );
        lx = r.left() - 30.0;
    }
}

/// The gain reduction over the last ten seconds, newest on the right.
fn history(ui: &mut egui::Ui, rect: Rect, params: &DeEsserParams, state: &State) {
    let painter = ui.painter_at(rect);
    let range = reduction_range(params);
    let seconds = HISTORY_COLUMNS as f32 / HISTORY_PER_SECOND;
    let plot = Plot::new(graph(&painter, rect, "GAIN REDUCTION"), Axis::linear(-seconds, 0.0), Axis::linear(-range, 0.0));
    plot.y_lines(&painter, &THEME, reduction_steps(range).map(|db| 0.0 - db), None, |db| format!("{db:.0}"));
    let bottom = plot.rect.bottom();
    for s in 0..=seconds as usize {
        let x = plot.x_of(-(s as f32));
        painter.vline(x, bottom..=bottom + 4.0, Stroke::new(1.0_f32, THEME.label));
        if s % 2 == 0 {
            let text = if s == 0 { "now".to_owned() } else { format!("-{s} s") };
            painter.text(Pos2::new(x, bottom + 5.0), Align2::CENTER_TOP, text, FontId::proportional(10.0), THEME.dim);
        }
    }

    let last = (state.history.len() - 1) as f32;
    let line: Vec<Pos2> = state.history.iter().enumerate().map(|(i, &db)| plot.at(plot.x.value(i as f32 / last), -db)).collect();
    fill_to(&painter, &line, plot.rect.top(), BAND.gamma_multiply(0.35));
    painter.add(Shape::line(line, Stroke::new(1.5_f32, BAND)));
}

/// The detection level against the threshold, and the gain reduction.
fn meters(ui: &mut egui::Ui, rect: Rect, params: &DeEsserParams, shared: &Shared, state: &mut State) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.panel);
    let inner = rect.shrink(10.0);
    let top = inner.top() + 24.0;
    let bottom = inner.bottom() - 40.0;
    let half = inner.width() / 2.0;
    // Under each bar, what its number is.
    let reading = |x: f32, name: &str, value: String| {
        painter.text(Pos2::new(x, inner.bottom() - 26.0), Align2::CENTER_CENTER, name, FontId::proportional(10.0), THEME.label);
        painter.text(Pos2::new(x, inner.bottom() - 10.0), Align2::CENTER_CENTER, value, FontId::proportional(13.0), THEME.text);
    };

    // Detection level, with the threshold in force.
    let level_bar = Rect::from_min_max(Pos2::new(inner.left() + 28.0, top), Pos2::new(inner.left() + half - 6.0, bottom));
    painter.text(Pos2::new(level_bar.center().x, inner.top()), Align2::CENTER_TOP, "LEVEL", FontId::proportional(12.0), THEME.label);
    let y_level = |db: f32| top + (db / LEVEL_FLOOR_DB).clamp(0.0, 1.0) * (bottom - top);
    for db in (0..=60).step_by(10) {
        let label = if db == 0 { "0".to_owned() } else { format!("-{db}") };
        let db = -(db as f32);
        painter.text(Pos2::new(level_bar.left() - 5.0, y_level(db)), Align2::RIGHT_CENTER, label, FontId::proportional(11.0), THEME.label);
    }
    painter.rect_filled(level_bar, 2.0, THEME.graph);
    let threshold = shared.threshold.load(Ordering::Relaxed);
    let over = state.level_db > threshold;
    painter.rect_filled(
        Rect::from_min_max(Pos2::new(level_bar.left(), y_level(state.level_db)), level_bar.max),
        2.0,
        if over { BAND } else { THEME.level },
    );
    let yt = y_level(threshold);
    painter.line_segment(
        [Pos2::new(level_bar.left() - 3.0, yt), Pos2::new(level_bar.right() + 3.0, yt)],
        Stroke::new(2.0_f32, Color32::WHITE),
    );
    reading(level_bar.center().x - 6.0, "THRESHOLD", format!("{threshold:.1}"));

    // Gain reduction, growing down from the top.
    let gr_bar = Rect::from_min_max(Pos2::new(inner.left() + half + 18.0, top), Pos2::new(inner.right() - 4.0, bottom));
    painter.text(Pos2::new(gr_bar.center().x, inner.top()), Align2::CENTER_TOP, "CUT", FontId::proportional(12.0), THEME.label);
    let gr_range = reduction_range(params);
    let y_gr = |db: f32| top + (db / gr_range).clamp(0.0, 1.0) * (bottom - top);
    for db in reduction_steps(gr_range) {
        painter.text(
            Pos2::new(gr_bar.left() - 5.0, y_gr(db)),
            Align2::RIGHT_CENTER,
            format!("{db:.0}"),
            FontId::proportional(11.0),
            THEME.label,
        );
    }
    painter.rect_filled(gr_bar, 2.0, THEME.graph);
    painter.rect_filled(Rect::from_min_max(gr_bar.min, Pos2::new(gr_bar.right(), y_gr(state.reduction_db))), 2.0, BAND);
    let max_rect = Rect::from_center_size(Pos2::new(gr_bar.center().x, inner.bottom() - 18.0), Vec2::new(60.0, 32.0));
    let response = ui.interact(max_rect, ui.scope_id().with("max"), Sense::click());
    reading(max_rect.center().x, "MOST", format!("{:.1}", state.max_reduction));
    if response.on_hover_text("Most reduction so far. Click to reset.").clicked() {
        state.max_reduction = 0.0;
    }
}

#[cfg(test)]
mod tests {
    //! The palette's contrast (ADR 0019), checked on the real constants.

    use super::*;
    use crate::accessibility::contrast;
    use conformance::{sound, Host};
    use look::headless::Headless;

    fn rgb(c: Color32) -> [u8; 3] {
        [c.r(), c.g(), c.b()]
    }

    #[test]
    fn text_passes_aa_on_every_background() {
        for bg in [THEME.background, THEME.panel, THEME.graph] {
            for fg in [THEME.label, BAND, THEME.accent] {
                let ratio = contrast(rgb(fg), rgb(bg));
                assert!(ratio >= 4.5, "{fg:?} on {bg:?} is {ratio:.2}");
            }
        }
    }

    #[test]
    fn the_frequency_tag_and_the_marks_pass() {
        assert!(contrast([0, 0, 0], rgb(BAND)) >= 4.5);
        for bg in [THEME.panel, THEME.graph] {
            assert!(contrast(rgb(THEME.level), rgb(bg)) >= 3.0);
        }
    }

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, picture) in [(MIN_SIZE, "de-esser-smallest"), (WINDOW_SIZE, "de-esser")] {
            let plugin = crate::DeEsserPlugin::default();
            let mut editor = DeEsserEditor::new(plugin.params.clone(), plugin.shared.clone());
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            editor.gui = Some(window.gui());
            window.frame(vec![], |ui| editor.draw(ui));
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            for control in [
                "Band",
                "High-pass",
                "🎧 Listen",
                "FREQUENCY: ",
                "Q: ",
                "Split-band",
                "Wideband",
                "Relative",
                "THRESHOLD: ",
                "RATIO: ",
                "DEPTH: ",
                "ATTACK: ",
                "RELEASE: ",
                "STEREO LINK: ",
            ] {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }

    /// The README's and the website's pictures: a voice with an S every second and a half, in both
    /// modes, and at the smallest size with the deepest cut.
    #[test]
    fn the_window_shows_a_voice() {
        if std::env::var_os("LOOK_PICTURES").is_none() {
            return;
        }
        // At once, since each plays ten seconds.
        std::thread::scope(|threads| {
            for (size, wide, depth, picture) in [
                (WINDOW_SIZE, false, 12.0, "de-esser-split-band"),
                (WINDOW_SIZE, true, 12.0, "de-esser-wideband"),
                (MIN_SIZE, false, 30.0, "de-esser-voice-smallest"),
            ] {
                threads.spawn(move || voice_picture(size, wide, depth, picture));
            }
        });
    }

    fn voice_picture(size: LogicalSize<f32>, wide: bool, depth: f32, picture: &str) {
        let mut host = Host::<crate::DeEsserPlugin>::new(crate::DeEsserPlugin::AUDIO_IO_LAYOUTS[0], 48_000.0);
        let (params, shared) = (host.plugin.params.clone(), host.plugin.shared.clone());
        host.set_plain(&params.depth, depth);
        if wide {
            host.set_plain(&params.mode, Mode::Wide);
            host.set_plain(&params.filter, Filter::HighPass);
            host.set_plain(&params.relative, true);
        }
        assert!(host.activate());
        // The S is noise with its lows taken off, and the vowel stops under it.
        let voice = |t: f64| {
            let s = if t % 1.5 > 1.2 { 0.3 * (sound::noise(t) - sound::noise(t - 1.0 / 48_000.0)) } else { 0.0 };
            let vowel = if t % 1.5 > 1.2 { 0.05 } else { 0.3 };
            [vowel * sound::note(140.0, t, t % 1.5, 0.1) + s; 2]
        };
        let mut editor = DeEsserEditor::new(params.clone(), shared.clone());
        let mut window = Headless::new(size.width, size.height);
        THEME.apply(window.ctx());
        editor.gui = Some(window.gui());
        // The editor keeps the history itself, so it draws all ten seconds, up to the middle of an S.
        for _ in 0..(60 * 104 / 10) {
            host.perform(1.0 / 60.0, voice);
            window.frame(vec![], |ui| editor.draw(ui));
        }
        window.picture(picture);
    }
}
