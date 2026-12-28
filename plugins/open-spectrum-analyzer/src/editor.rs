use crate::display::{self, FreqAxis, Smoother};
use crate::spectrum::ANALYSES_PER_SECOND;
use crate::{AnalyzerParams, Shared, View};
use egui::{
    self, Align, Align2, Color32, ColorImage, FontId, Layout, Mesh, PointerButton, Pos2, Rect, RichText, Sense, Shape, Stroke,
    TextureHandle, TextureOptions, Vec2,
};
use look::{choice, panel, set, title, toggle, Knob, Theme, BLUE};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use update_notice::{Product, Updates};

/// The family's look, in the family's blue (ADR 0018 at the root).
const THEME: Theme = Theme::new(BLUE);
/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-spectrum-analyzer", name: "OpenSpectrumAnalyzer", version: env!("CARGO_PKG_VERSION") };
const HOLD: Color32 = Color32::from_rgb(255, 196, 70);

/// How fast the level meters fall, in dB per second.
const METER_FALL_DB: f32 = 24.0;
/// The bottom of the level meters.
const METER_FLOOR_DB: f32 = -80.0;
/// The sonogram's history: columns of time, rows of frequency.
const SONOGRAM_COLUMNS: usize = 600;
const SONOGRAM_ROWS: usize = 400;
/// Room left of the sonogram for the frequency labels or the keyboard.
const SONOGRAM_MARGIN: f32 = 46.0;
/// Natural weighting's tilt, which makes pink noise look even.
const NATURAL_DB_PER_OCTAVE: f32 = 3.0;
/// Levels in the sonogram history before anything arrives.
const SILENT_DB: f32 = -200.0;
const METERS_WIDTH: f32 = 190.0;

/// What the display remembers between frames.
struct State {
    smoother: Smoother,
    /// Spectra copied out of the audio thread.
    averaged: Vec<f32>,
    raw: Vec<f32>,
    bin_hz: f32,
    generation: u64,
    /// How many analyses the latest copy covers, as the editor can miss some.
    frames_elapsed: u32,
    paused: bool,

    /// One frequency per pixel column of the graph, and the levels there.
    freqs: Vec<f32>,
    curve: Vec<f32>,
    hold: Vec<f32>,

    meters_db: [f32; 2],
    max_db: f32,
    width: f32,

    sonogram: Sonogram,
    texture: Option<TextureHandle>,
}

/// The sonogram's history and its picture.
struct Sonogram {
    axis: FreqAxis,
    /// Band edges in Hz, from the top row's upper edge down.
    edges: Vec<f32>,
    /// Each row's centre frequency.
    centers: Vec<f32>,
    /// The levels of the analyses not yet written to a column, as the louder of each.
    pending: Vec<f32>,
    band: Vec<f32>,
    /// Columns owed to the picture, as a fraction.
    owed: f32,
    /// Unweighted level in dB per row and column, row-major, newest column on the right.
    levels: Vec<f32>,
    image: ColorImage,
    /// Range, gain and natural weighting the picture was coloured with.
    look: (f32, f32, bool),
    dirty: bool,
}

impl Sonogram {
    fn new(axis: FreqAxis) -> Self {
        let edges: Vec<f32> = (0..=SONOGRAM_ROWS).map(|row| axis.freq_at(1.0 - row as f32 / SONOGRAM_ROWS as f32)).collect();
        let centers = (0..SONOGRAM_ROWS).map(|row| axis.freq_at(1.0 - (row as f32 + 0.5) / SONOGRAM_ROWS as f32)).collect();
        Self {
            axis,
            edges,
            centers,
            pending: vec![SILENT_DB; SONOGRAM_ROWS],
            band: Vec::with_capacity(SONOGRAM_ROWS),
            owed: 0.0,
            levels: vec![SILENT_DB; SONOGRAM_ROWS * SONOGRAM_COLUMNS],
            image: ColorImage::filled([SONOGRAM_COLUMNS, SONOGRAM_ROWS], Color32::BLACK),
            look: (f32::NAN, 0.0, false),
            dirty: true,
        }
    }

    fn clear(&mut self) {
        *self = Self::new(self.axis);
    }

    /// What weighting adds to the level of `row`, in dB.
    fn weight(&self, row: usize, gain: f32, natural: bool) -> f32 {
        let tilt = if natural { NATURAL_DB_PER_OCTAVE * (self.centers[row] / 1000.0).log2() } else { 0.0 };
        gain + tilt
    }

    fn color(&self, row: usize, db: f32) -> Color32 {
        let (floor, gain, natural) = self.look;
        heat(1.0 - ((db + self.weight(row, gain, natural)) / floor).clamp(0.0, 1.0))
    }

    /// Takes in a new analysis that stands for `frames` analyses, and scrolls by however many
    /// columns showing `span` seconds across the width asks for. Between columns, each row
    /// keeps the loudest analysis, so short sounds don't vanish when it scrolls slowly.
    fn push(&mut self, smoother: &mut Smoother, power: &[f32], bin_hz: f32, frames: u32, span: f32) {
        smoother.bands(power, bin_hz, &self.edges, &mut self.band);
        for (pending, &db) in self.pending.iter_mut().zip(&self.band) {
            *pending = pending.max(db);
        }
        self.owed += frames as f32 * SONOGRAM_COLUMNS as f32 / (span * ANALYSES_PER_SECOND);
        let n = (self.owed.floor() as usize).min(SONOGRAM_COLUMNS);
        if n == 0 {
            return;
        }
        self.owed -= n as f32;
        let w = SONOGRAM_COLUMNS;
        for row in 0..SONOGRAM_ROWS {
            let line = row * w..(row + 1) * w;
            self.levels[line.clone()].copy_within(n.., 0);
            self.image.pixels[line.clone()].copy_within(n.., 0);
            let db = self.pending[row];
            let color = self.color(row, db);
            self.levels[line.end - n..line.end].fill(db);
            self.image.pixels[line.end - n..line.end].fill(color);
        }
        self.pending.fill(SILENT_DB);
        self.dirty = true;
    }

    /// Recolours the whole picture when the range, gain or weighting changes.
    fn set_look(&mut self, look: (f32, f32, bool)) {
        if look == self.look {
            return;
        }
        self.look = look;
        for row in 0..SONOGRAM_ROWS {
            for col in 0..SONOGRAM_COLUMNS {
                let i = row * SONOGRAM_COLUMNS + col;
                self.image.pixels[i] = self.color(row, self.levels[i]);
            }
        }
        self.dirty = true;
    }
}

impl Default for State {
    fn default() -> Self {
        Self {
            smoother: Smoother::default(),
            averaged: Vec::new(),
            raw: Vec::new(),
            bin_hz: 0.0,
            generation: 0,
            frames_elapsed: 0,
            paused: false,
            freqs: Vec::new(),
            curve: Vec::new(),
            hold: Vec::new(),
            meters_db: [METER_FLOOR_DB; 2],
            max_db: f32::NEG_INFINITY,
            width: 0.0,
            sonogram: Sonogram::new(FreqAxis::new(0.5)),
            texture: None,
        }
    }
}

impl State {
    /// Copies the latest spectrum from the audio thread. Returns true if it's a new one.
    fn take_frame(&mut self, shared: &Shared) -> bool {
        if self.paused {
            return false;
        }
        let Ok(frame) = shared.spectrum.lock() else {
            return false;
        };
        if frame.generation == self.generation || frame.bins == 0 {
            return false;
        }
        self.frames_elapsed = frame.generation.saturating_sub(self.generation).clamp(1, 30) as u32;
        self.generation = frame.generation;
        self.averaged.clear();
        self.averaged.extend_from_slice(&frame.averaged[..frame.bins]);
        self.raw.clear();
        self.raw.extend_from_slice(&frame.raw[..frame.bins]);
        self.bin_hz = frame.bin_hz;
        true
    }

    fn clear(&mut self) {
        self.hold.clear();
        self.max_db = f32::NEG_INFINITY;
        self.sonogram.clear();
    }
}

/// The window's size when it first opens.
const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(980.0, 460.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(720.0, 380.0);

pub type Editor = EguiEditor<AnalyzerEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<AnalyzerParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        AnalyzerEditor::new(params, shared),
    )
}

pub struct AnalyzerEditor {
    params: Arc<AnalyzerParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    /// The opt-in update notice (ADR 0017 at the repository's root).
    updates: Updates,
    state: State,
}

impl NiceEguiApp for AnalyzerEditor {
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
        Ok(())
    }

    fn editor_closed(&mut self) {
        self.gui = None;
        // The texture belongs to the closed window's egui context.
        self.state.texture = None;
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut nice_plug_egui::Frame) {
        self.draw(ui);
    }
}

impl AnalyzerEditor {
    fn new(params: Arc<AnalyzerParams>, shared: Arc<Shared>) -> Self {
        Self { params, shared, gui: None, updates: Updates::new(PRODUCT), state: State::default() }
    }

    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        let setter = &gui.param_setter();
        let (params, shared, state) = (&*self.params, &*self.shared, &mut self.state);

        // The display moves all the time, so draw every frame.
        ui.ctx().request_repaint();
        let dt = ui.input(|i| i.stable_dt).min(0.1);
        let new_frame = state.take_frame(shared);
        update_meters(state, shared, dt);

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                top_bar(ui, setter, params, state, &mut self.updates);
                ui.add_space(6.0);
                knobs(ui, setter, params, params.view.value());
                ui.add_space(8.0);

                let full = ui.available_rect_before_wrap();
                let meters_rect = Rect::from_min_max(Pos2::new(full.right() - METERS_WIDTH, full.top()), full.max);
                let graph_rect = Rect::from_min_max(full.min, Pos2::new(meters_rect.left() - 10.0, full.bottom()));
                let graph = ui.allocate_rect(graph_rect, Sense::click());
                if graph.clicked_by(PointerButton::Middle) {
                    state.paused = !state.paused;
                }

                match params.view.value() {
                    View::Spectrum => spectrum(ui, graph_rect, params, state, new_frame),
                    View::Sonogram => sonogram(ui, graph_rect, params, state, new_frame),
                }
                meters(ui, meters_rect, state);
            });
        });
    }
}

fn update_meters(state: &mut State, shared: &Shared, dt: f32) {
    for (meter, peak) in state.meters_db.iter_mut().zip(&shared.peak) {
        let gain = peak.swap(0.0, Ordering::Relaxed);
        let db = util::gain_to_db(gain).max(METER_FLOOR_DB);
        *meter = db.max(*meter - METER_FALL_DB * dt);
        // Silence has no highest level.
        if gain > 0.0 {
            state.max_db = state.max_db.max(db);
        }
    }
    let width = 1.0 - shared.correlation.load(Ordering::Relaxed);
    state.width += (width - state.width) * (1.0 - (-dt * 8.0).exp());
}

/// Two rows at any width: the window's own controls beside the title, then what the graph shows and
/// how at the left, and what it listens to at the right.
fn top_bar(ui: &mut egui::Ui, setter: &ParamSetter, params: &AnalyzerParams, state: &mut State, updates: &mut Updates) {
    ui.horizontal(|ui| {
        title(ui, &THEME, "OPEN SPECTRUM ANALYZER");
        // Right to left, so in reverse.
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            updates.menu(ui);
            if ui.button("⟲ Reset").on_hover_text("Clears the peak hold and the sonogram").clicked() {
                state.clear();
            }
            let pause = if state.paused { "▶ Resume" } else { "⏸ Pause" };
            if choice(ui, state.paused, pause, "Freezes the display. Middle-click the graph to do the same.", 0.0).clicked() {
                state.paused = !state.paused;
            }
        });
    });
    ui.horizontal(|ui| {
        let view = params.view.value();
        for option in [View::Spectrum, View::Sonogram] {
            let name = View::variants()[option.to_index()];
            if choice(ui, view == option, name, "", 0.0).clicked() {
                set(setter, &params.view, option);
            }
        }
        ui.separator();
        if view == View::Spectrum {
            toggle(ui, setter, &THEME, &params.fill, "Fill", "Fills in the area under the curve", THEME.accent);
            // Lit in the colour of its line.
            let hold = toggle(ui, setter, &THEME, &params.hold, "Peak hold", "Keeps the highest level at each frequency", HOLD);
            if hold.clicked() {
                state.hold.clear();
            }
        } else {
            toggle(
                ui,
                setter,
                &THEME,
                &params.natural,
                "Natural",
                "Tilts the colours by 3 dB per octave, so pink noise looks even and the highs \
                     don't outshine what you hear",
                THEME.accent,
            );
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            enum_combo(ui, setter, &params.channel, "channel", 100.0);
            ui.label(RichText::new("Channel").color(THEME.label));
            ui.add_space(8.0);
            enum_combo(ui, setter, &params.resolution, "resolution", 80.0).on_hover_text(
                "The FFT size. High and Max separate low notes better, but blur fast changes \
                 and use more CPU.",
            );
            ui.label(RichText::new("Resolution").color(THEME.label));
        });
    });
}

fn enum_combo<T: Enum + PartialEq + Copy + 'static>(
    ui: &mut egui::Ui,
    setter: &ParamSetter,
    param: &EnumParam<T>,
    id: &str,
    width: f32,
) -> egui::Response {
    let current = param.value();
    let combo = egui::ComboBox::from_id_salt(id).selected_text(T::variants()[current.to_index()]).width(width);
    combo
        .show_ui(ui, |ui| {
            for (i, name) in T::variants().iter().enumerate() {
                let option = T::from_index(i);
                if ui.selectable_label(option == current, *name).clicked() {
                    set(setter, param, option);
                }
            }
        })
        .response
}

fn knobs(ui: &mut egui::Ui, setter: &ParamSetter, params: &AnalyzerParams, view: View) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 62.0), Sense::hover());
    panel(ui.painter(), rect, THEME.panel);
    let knobs: &[(&FloatParam, &str)] = match view {
        View::Spectrum => &[
            (&params.averaging, "AVERAGING"),
            (&params.smoothing, "SMOOTHING"),
            (&params.slope, "SLOPE"),
            (&params.range, "RANGE"),
            (&params.gain, "GAIN"),
        ],
        View::Sonogram => {
            &[(&params.sonogram_span, "TIME"), (&params.sonogram_scale, "SCALE"), (&params.range, "RANGE"), (&params.gain, "GAIN")]
        }
    };
    let cell = rect.width() / knobs.len() as f32;
    for (i, &(param, label)) in knobs.iter().enumerate() {
        let area = Rect::from_min_size(Pos2::new(rect.left() + cell * i as f32 + 10.0, rect.top() + 7.0), Vec2::new(cell - 20.0, 48.0));
        Knob::new(param, label).from_zero().beside().show(ui, setter, &THEME, area);
    }
}

fn x_of(rect: Rect, freq: f32) -> f32 {
    rect.left() + display::position_of(freq) * rect.width()
}

fn y_of(rect: Rect, db: f32, floor: f32) -> f32 {
    let t = (db / floor).clamp(0.0, 1.0);
    rect.top() + t * rect.height()
}

/// Gridlines at 1, 2, 3 … 9 times each power of ten, labelled at 1, 2 and 5.
fn frequency_grid(painter: &egui::Painter, plot: Rect, labels: Rect) {
    for decade in [10.0, 100.0, 1000.0, 10_000.0] {
        for m in 1..10 {
            let freq = decade * m as f32;
            if !(display::MIN_HZ..=display::MAX_HZ).contains(&freq) {
                continue;
            }
            let x = x_of(plot, freq);
            let major = m == 1;
            painter.line_segment(
                [Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())],
                Stroke::new(1.0_f32, if major { THEME.grid.gamma_multiply(1.6) } else { THEME.grid }),
            );
            if matches!(m, 1 | 2 | 5) {
                let text = if freq >= 1000.0 { format!("{}k", freq / 1000.0) } else { format!("{freq}") };
                // The last one would run off the panel.
                let align = if freq < display::MAX_HZ { Align2::CENTER_BOTTOM } else { Align2::RIGHT_BOTTOM };
                painter.text(Pos2::new(x, labels.bottom() - 2.0), align, text, FontId::proportional(12.0), THEME.label);
            }
        }
    }
}

/// The plot area inside `rect`, leaving room for the scales.
fn plot_area(rect: Rect) -> Rect {
    Rect::from_min_max(rect.min + Vec2::new(48.0, 8.0), rect.max - Vec2::new(8.0, 22.0))
}

fn spectrum(ui: &mut egui::Ui, rect: Rect, params: &AnalyzerParams, state: &mut State, new_frame: bool) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.panel);
    let plot = plot_area(rect);
    painter.rect_filled(plot, 0.0, THEME.graph);
    let floor = params.range.value();

    let step = if floor < -100.0 { 20 } else { 10 };
    let mut db = 0;
    while db as f32 >= floor {
        let y = y_of(plot, db as f32, floor);
        painter.line_segment([Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], Stroke::new(1.0_f32, THEME.grid));
        painter.text(Pos2::new(plot.left() - 6.0, y), Align2::RIGHT_CENTER, format!("{db} dB"), FontId::proportional(12.0), THEME.label);
        db -= step;
    }
    frequency_grid(&painter, plot, rect);

    // One point per pixel column.
    let columns = plot.width().max(2.0) as usize;
    if state.freqs.len() != columns {
        state.freqs = (0..columns).map(|i| display::freq_at(i as f32 / (columns - 1) as f32)).collect();
        state.hold.clear();
    }
    state.smoother.curve(&state.averaged, state.bin_hz, &state.freqs, params.smoothing.value(), params.slope.value(), &mut state.curve);
    let gain = params.gain.value();
    for db in &mut state.curve {
        *db += gain;
    }
    if state.averaged.is_empty() {
        painter.text(plot.center(), Align2::CENTER_CENTER, "Waiting for audio", FontId::proportional(18.0), THEME.label);
        return;
    }

    let x_at = |i: usize| plot.left() + i as f32 / (columns - 1) as f32 * plot.width();
    let points: Vec<Pos2> = state.curve.iter().enumerate().map(|(i, &db)| Pos2::new(x_at(i), y_of(plot, db, floor))).collect();

    if params.fill.value() {
        let mut mesh = Mesh::default();
        let top = THEME.accent.gamma_multiply(0.55);
        let bottom = THEME.accent.gamma_multiply(0.12);
        for p in &points {
            let t = (p.y - plot.top()) / plot.height();
            mesh.colored_vertex(*p, lerp_color(top, bottom, t));
            mesh.colored_vertex(Pos2::new(p.x, plot.bottom()), bottom);
        }
        for i in 0..points.len() as u32 - 1 {
            let (a, b) = (2 * i, 2 * i + 2);
            mesh.add_triangle(a, a + 1, b);
            mesh.add_triangle(b, a + 1, b + 1);
        }
        painter.add(Shape::mesh(mesh));
    }
    painter.add(Shape::line(points, Stroke::new(1.6_f32, THEME.accent)));

    if params.hold.value() {
        if state.hold.len() != columns {
            state.hold = state.curve.clone();
        } else if new_frame {
            for (hold, &db) in state.hold.iter_mut().zip(&state.curve) {
                *hold = hold.max(db);
            }
        }
        let points: Vec<Pos2> = state.hold.iter().enumerate().map(|(i, &db)| Pos2::new(x_at(i), y_of(plot, db, floor))).collect();
        painter.add(Shape::line(points, Stroke::new(1.2_f32, HOLD.gamma_multiply(0.8))));
    }

    if let Some(pointer) = ui.ctx().pointer_hover_pos().filter(|p| plot.contains(*p)) {
        let t = (pointer.x - plot.left()) / plot.width();
        let freq = display::freq_at(t);
        let i = ((t * (columns - 1) as f32).round() as usize).min(columns - 1);
        let level = state.curve[i];
        let crosshair = Stroke::new(1.0_f32, Color32::from_white_alpha(70));
        painter.line_segment([Pos2::new(pointer.x, plot.top()), Pos2::new(pointer.x, plot.bottom())], crosshair);
        painter.circle_filled(Pos2::new(pointer.x, y_of(plot, level, floor)), 3.5, Color32::WHITE);
        let hz = if freq >= 1000.0 { format!("{:.2} kHz", freq / 1000.0) } else { format!("{freq:.1} Hz") };
        let text = format!("{hz}   {}   {level:.1} dB", display::note_name(freq));
        let anchor = if t > 0.7 { Align2::RIGHT_TOP } else { Align2::LEFT_TOP };
        let offset = if t > 0.7 { -8.0 } else { 8.0 };
        readout(&painter, Pos2::new(pointer.x + offset, plot.top() + 6.0), anchor, text);
    }
}

fn sonogram(ui: &mut egui::Ui, rect: Rect, params: &AnalyzerParams, state: &mut State, new_frame: bool) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.panel);
    let plot = Rect::from_min_max(rect.min + Vec2::new(SONOGRAM_MARGIN, 8.0), rect.max - Vec2::new(8.0, 22.0));
    let span = params.sonogram_span.value();
    let gain = params.gain.value();
    let natural = params.natural.value();

    // A new scale means new rows, so the history starts over.
    let axis = FreqAxis::new(params.sonogram_scale.value());
    if axis != state.sonogram.axis {
        state.sonogram = Sonogram::new(axis);
    }
    let sono = &mut state.sonogram;
    sono.set_look((params.range.value(), gain, natural));
    if new_frame {
        sono.push(&mut state.smoother, &state.raw, state.bin_hz, state.frames_elapsed, span);
    }
    let dirty = std::mem::take(&mut sono.dirty);
    let texture = state.texture.get_or_insert_with(|| ui.ctx().load_texture("sonogram", sono.image.clone(), TextureOptions::LINEAR));
    if dirty {
        texture.set(sono.image.clone(), TextureOptions::LINEAR);
    }
    painter.image(texture.id(), plot, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);

    if axis.is_piano() {
        keyboard(&painter, plot, &axis);
    } else {
        sonogram_freq_grid(&painter, plot, &axis);
    }
    time_grid(&painter, plot, span);

    if let Some(pointer) = ui.ctx().pointer_hover_pos().filter(|p| plot.contains(*p)) {
        let freq = axis.freq_at((plot.bottom() - pointer.y) / plot.height());
        let ago = (plot.right() - pointer.x) / plot.width() * span;
        let row = (((pointer.y - plot.top()) / plot.height() * SONOGRAM_ROWS as f32) as usize).min(SONOGRAM_ROWS - 1);
        let col = (((pointer.x - plot.left()) / plot.width() * SONOGRAM_COLUMNS as f32) as usize).min(SONOGRAM_COLUMNS - 1);
        let raw = sono.levels[row * SONOGRAM_COLUMNS + col];
        let level = if raw > SILENT_DB { format!("{:.1} dB", raw + sono.weight(row, gain, natural)) } else { "-inf".to_owned() };
        let hz = if freq >= 1000.0 { format!("{:.2} kHz", freq / 1000.0) } else { format!("{freq:.1} Hz") };
        let crosshair = Stroke::new(1.0_f32, Color32::from_white_alpha(60));
        painter.line_segment([Pos2::new(plot.left(), pointer.y), Pos2::new(plot.right(), pointer.y)], crosshair);
        let text = format!("{hz}   {}   {level}   -{ago:.1} s", display::note_name(freq));
        let (anchor, dx) = if pointer.x > plot.center().x { (Align2::RIGHT_BOTTOM, -10.0) } else { (Align2::LEFT_BOTTOM, 10.0) };
        let pos = Pos2::new(pointer.x + dx, (pointer.y - 6.0).max(plot.top() + 18.0));
        readout(&painter, pos, anchor, text);
    }
}

/// What's under the mouse, on a backing that keeps it readable over the graph.
fn readout(painter: &egui::Painter, pos: Pos2, anchor: Align2, text: String) {
    let galley = painter.layout_no_wrap(text, FontId::monospace(13.0), Color32::WHITE);
    let text_rect = anchor.anchor_size(pos, galley.size());
    painter.rect_filled(text_rect.expand(3.0), 3.0, Color32::from_black_alpha(160));
    painter.galley(text_rect.min, galley, Color32::WHITE);
}

/// Frequency labels down the left of the sonogram, skipping any that would crowd the last.
fn sonogram_freq_grid(painter: &egui::Painter, plot: Rect, axis: &FreqAxis) {
    let mut last_y = f32::INFINITY;
    for freq in [20.0, 50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 3000.0, 5000.0, 7000.0, 10_000.0, 15_000.0, 20_000.0] {
        let t = axis.position_of(freq);
        if !(-0.001..=1.001).contains(&t) {
            continue;
        }
        let y = plot.bottom() - t * plot.height();
        if last_y - y < 16.0 {
            continue;
        }
        last_y = y;
        painter.line_segment(
            [Pos2::new(plot.left() - 4.0, y), Pos2::new(plot.right(), y)],
            Stroke::new(1.0_f32, Color32::from_white_alpha(28)),
        );
        let text = if freq >= 1000.0 { format!("{}k", freq / 1000.0) } else { format!("{freq}") };
        painter.text(
            Pos2::new(plot.left() - 6.0, y.clamp(plot.top() + 6.0, plot.bottom() - 6.0)),
            Align2::RIGHT_CENTER,
            text,
            FontId::proportional(12.0),
            THEME.label,
        );
    }
}

/// A piano keyboard down the left of the sonogram, A0 to C8, with a faint line across the graph
/// below each C. A note's fundamental is usually the lowest of a stack of lines; the ones above
/// it are its harmonics.
fn keyboard(painter: &egui::Painter, plot: Rect, axis: &FreqAxis) {
    let keys = Rect::from_min_max(Pos2::new(plot.left() - SONOGRAM_MARGIN + 6.0, plot.top()), Pos2::new(plot.left() - 2.0, plot.bottom()));
    let y_of = |note: f32| plot.bottom() - axis.position_of(display::freq_of_midi(note)) * plot.height();
    painter.rect_filled(keys, 0.0, THEME.text);
    for note in 21..=108 {
        if display::is_black_key(note) {
            continue;
        }
        // White keys share the room of the black keys beside them.
        let below = if display::is_black_key(note - 1) { 1.0 } else { 0.5 };
        let above = if display::is_black_key(note + 1) { 1.0 } else { 0.5 };
        let bottom = y_of(note as f32 - below).min(keys.bottom());
        let top = y_of(note as f32 + above).max(keys.top());
        painter
            .line_segment([Pos2::new(keys.left(), bottom), Pos2::new(keys.right(), bottom)], Stroke::new(1.0_f32, Color32::from_gray(150)));
        if note % 12 == 0 {
            painter.text(
                // C8's key is cut short by the top of the graph.
                Pos2::new(keys.right() - 2.0, ((top + bottom) / 2.0).max(keys.top() + 5.0)),
                Align2::RIGHT_CENTER,
                format!("C{}", note / 12 - 1),
                FontId::proportional(9.0),
                Color32::from_gray(60),
            );
            painter.line_segment(
                [Pos2::new(plot.left(), bottom), Pos2::new(plot.right(), bottom)],
                Stroke::new(1.0_f32, Color32::from_white_alpha(30)),
            );
        }
    }
    for note in 21..=108 {
        if !display::is_black_key(note) {
            continue;
        }
        let key = Rect::from_min_max(
            Pos2::new(keys.left(), y_of(note as f32 + 0.5)),
            Pos2::new(keys.left() + keys.width() * 0.6, y_of(note as f32 - 0.5)),
        );
        painter.rect_filled(key, 1.0, Color32::from_gray(30));
    }
}

/// Seconds-ago marks along the bottom of the sonogram.
fn time_grid(painter: &egui::Painter, plot: Rect, span: f32) {
    let step = [0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0].into_iter().find(|step| span / step <= 8.0).unwrap_or(30.0);
    let mut ago = 0.0;
    while ago <= span + 1e-3 {
        let x = plot.right() - ago / span * plot.width();
        painter.line_segment([Pos2::new(x, plot.bottom()), Pos2::new(x, plot.bottom() + 4.0)], Stroke::new(1.0_f32, THEME.label));
        let (text, anchor) = if ago == 0.0 { ("now".to_owned(), Align2::RIGHT_TOP) } else { (format!("-{ago}s"), Align2::CENTER_TOP) };
        if x - plot.left() > 14.0 || ago == 0.0 {
            painter.text(Pos2::new(x, plot.bottom() + 5.0), anchor, text, FontId::proportional(12.0), THEME.label);
        }
        ago += step;
    }
}

/// Black through blue, purple, red and orange to pale yellow.
fn heat(t: f32) -> Color32 {
    const STOPS: [(u8, u8, u8); 6] = [(0, 0, 0), (20, 30, 110), (120, 30, 150), (220, 50, 60), (250, 160, 40), (255, 250, 200)];
    let x = t.clamp(0.0, 1.0) * (STOPS.len() - 1) as f32;
    let i = (x.floor() as usize).min(STOPS.len() - 2);
    let (a, b) = (STOPS[i], STOPS[i + 1]);
    let f = x - i as f32;
    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * f) as u8;
    Color32::from_rgb(mix(a.0, b.0), mix(a.1, b.1), mix(a.2, b.2))
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t) as u8;
    Color32::from_rgba_premultiplied(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()), mix(a.a(), b.a()))
}

/// Input levels for both channels and the stereo width.
fn meters(ui: &mut egui::Ui, rect: Rect, state: &mut State) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.panel);
    let inner = rect.shrink(10.0);
    let top = inner.top() + 22.0;
    let bottom = inner.bottom() - 26.0;

    // Levels.
    let level_area = Rect::from_min_max(Pos2::new(inner.left() + 30.0, top), Pos2::new(inner.left() + 80.0, bottom));
    painter.text(Pos2::new(level_area.center().x, inner.top()), Align2::CENTER_TOP, "Input", FontId::proportional(15.0), THEME.text);
    let y_for = |db: f32| top + (db / METER_FLOOR_DB).clamp(0.0, 1.0) * (bottom - top);
    for db in (0..=80).step_by(10) {
        let db = -(db as f32);
        let label = if db == 0.0 { "0".to_owned() } else { format!("{db:.0}") };
        painter.text(Pos2::new(level_area.left() - 6.0, y_for(db)), Align2::RIGHT_CENTER, label, FontId::proportional(11.0), THEME.label);
    }
    let bar_width = (level_area.width() - 6.0) / 2.0;
    for (i, &db) in state.meters_db.iter().enumerate() {
        let x = level_area.left() + i as f32 * (bar_width + 6.0);
        let bar = Rect::from_min_max(Pos2::new(x, top), Pos2::new(x + bar_width, bottom));
        painter.rect_filled(bar, 2.0, THEME.graph);
        let filled = Rect::from_min_max(Pos2::new(bar.left(), y_for(db)), bar.max);
        painter.rect_filled(filled, 2.0, THEME.level_color(db));
        painter.line_segment(
            [Pos2::new(bar.left(), y_for(0.0)), Pos2::new(bar.right(), y_for(0.0))],
            Stroke::new(1.0_f32, THEME.clip.gamma_multiply(0.7)),
        );
    }
    let max_text = if state.max_db.is_finite() { format!("{:.1} dB", state.max_db) } else { "-inf dB".to_owned() };
    let max_rect = Rect::from_center_size(Pos2::new(level_area.center().x, inner.bottom() - 10.0), Vec2::new(76.0, 20.0));
    let max_response = ui.interact(max_rect, ui.scope_id().with("max"), Sense::click());
    painter.text(
        max_rect.center(),
        Align2::CENTER_CENTER,
        max_text,
        FontId::monospace(14.0),
        if state.max_db > -0.1 { THEME.clip } else { THEME.text },
    );
    if max_response.on_hover_text("Highest level so far. Click to reset.").clicked() {
        state.max_db = f32::NEG_INFINITY;
    }

    // Width: 0 for mono, 1 for unrelated channels, 2 for one channel inverted.
    let width_area = Rect::from_min_max(Pos2::new(inner.right() - 46.0, top), Pos2::new(inner.right(), bottom));
    painter.text(Pos2::new(width_area.center().x, inner.top()), Align2::CENTER_TOP, "Width", FontId::proportional(15.0), THEME.text);
    painter.rect_filled(width_area, 2.0, THEME.graph);
    let y_width = |w: f32| bottom - (w / 2.0).clamp(0.0, 1.0) * (bottom - top);
    let width = state.width.clamp(0.0, 2.0);
    let color = if width > 1.0 { THEME.clip } else { THEME.level };
    painter.rect_filled(Rect::from_min_max(Pos2::new(width_area.left(), y_width(width)), width_area.max), 2.0, color.gamma_multiply(0.85));
    for (w, label) in [(2.0, "200%"), (1.0, "100%"), (0.0, "mono")] {
        let y = y_width(w);
        painter.line_segment(
            [Pos2::new(width_area.left(), y), Pos2::new(width_area.right(), y)],
            Stroke::new(1.0_f32, Color32::from_white_alpha(40)),
        );
        painter.text(Pos2::new(width_area.left() - 6.0, y), Align2::RIGHT_CENTER, label, FontId::proportional(11.0), THEME.label);
    }
    painter.text(
        Pos2::new(width_area.center().x, inner.bottom() - 10.0),
        Align2::CENTER_CENTER,
        format!("{:.0}%", width * 100.0),
        FontId::monospace(14.0),
        THEME.text,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spectrum::SpectrumAnalyzer;
    use look::headless::Headless;
    use std::f32::consts::TAU;

    const RATE: f32 = 48_000.0;

    /// Draws frames while a bass line with its harmonics plays over quiet noise.
    fn play_a_bass_line(plugin: &mut crate::SpectrumPlugin, frames: usize, mut draw: impl FnMut()) {
        const NOTES_HZ: [f32; 8] = [82.4, 98.0, 110.0, 123.5, 146.8, 123.5, 110.0, 98.0];
        // As `activate` does.
        let analyzer = SpectrumAnalyzer::new(RATE);
        if let Ok(mut frame) = plugin.shared.spectrum.lock() {
            frame.raw = vec![0.0; analyzer.max_bins()];
            frame.averaged = frame.raw.clone();
        }
        plugin.analyzer = Some(analyzer);
        let (mut seed, mut low, mut phase) = (1_u32, [0.0_f32; 2], 0.0_f32);
        for frame in 0..frames {
            let mut energy = [0.0_f32; 3];
            for n in frame * 800..(frame + 1) * 800 {
                let t = n as f32 / RATE;
                phase = (phase + NOTES_HZ[(t / 0.6) as usize % NOTES_HZ.len()] / RATE).fract();
                let decay = (-2.5 * (t % 0.6)).exp();
                let note: f32 = (1..=12).map(|k| (TAU * phase * k as f32).sin() * decay.powf(0.6 + 0.12 * k as f32) / (k * k) as f32).sum();
                for low in &mut low {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    *low += 0.15 * (seed as f32 / u32::MAX as f32 * 2.0 - 1.0 - *low);
                }
                let (left, right) = (0.36 * note + 0.09 * low[0], 0.33 * note + 0.09 * low[1]);
                plugin.peak[0] = plugin.peak[0].max(left.abs());
                plugin.peak[1] = plugin.peak[1].max(right.abs());
                for (sum, product) in energy.iter_mut().zip([left * left, right * right, left * right]) {
                    *sum += product / 800.0;
                }
                if plugin.analyzer.as_mut().is_some_and(|analyzer| analyzer.push(0.5 * (left + right), 0.4)) {
                    plugin.stereo = energy;
                    plugin.publish();
                }
            }
            draw();
        }
    }

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        // Long enough to fill the sonogram, which the test needn't wait for without a picture.
        let pictures = std::env::var_os("LOOK_PICTURES").is_some();
        for (size, view, picture) in [
            (MIN_SIZE, View::Spectrum, "spectrum-analyzer-smallest"),
            (MIN_SIZE, View::Sonogram, "spectrum-analyzer-sonogram-smallest"),
            (WINDOW_SIZE, View::Spectrum, "spectrum-analyzer"),
            (WINDOW_SIZE, View::Sonogram, "spectrum-analyzer-sonogram"),
        ] {
            let mut plugin = crate::SpectrumPlugin::default();
            let mut editor = AnalyzerEditor::new(plugin.params.clone(), plugin.shared.clone());
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            let gui = window.gui();
            let (setter, params) = (gui.param_setter(), plugin.params.clone());
            set(&setter, &params.view, view);
            set(&setter, &params.hold, true);
            set(&setter, &params.sonogram_scale, 1.0);
            set(&setter, &params.sonogram_span, 5.0);
            editor.gui = Some(gui.clone());
            let frames = match view {
                _ if !pictures => 3,
                View::Spectrum => 45,
                View::Sonogram => 320,
            };
            play_a_bass_line(&mut plugin, frames, || window.frame(vec![], |ui| editor.draw(ui)));
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            let own: &[&str] = match view {
                View::Spectrum => &["AVERAGING: ", "SMOOTHING: ", "SLOPE: ", "Peak hold"],
                View::Sonogram => &["TIME: ", "SCALE: ", "Natural"],
            };
            for control in own.iter().chain(&["RANGE: ", "GAIN: ", "⏸ Pause"]) {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }
}
