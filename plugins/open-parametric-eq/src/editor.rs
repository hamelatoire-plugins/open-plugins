use crate::display::{self, Smoother};
use crate::eq::BANDS;
use crate::filter::{design, response_db_at_w, warp, BandSettings};
use crate::presets::{KEPT, PRESETS};
use crate::{
    AnalyzerMode, BandParams, BandPlacement, BandSlope, BandType, EqParams, EqPlugin, Shared, MAX_FREQ, MAX_GAIN, MIN_FREQ, NOT_LISTENING,
};
use egui::{self, Align2, Color32, FontId, Mesh, Pos2, Rect, RichText, Role, Sense, Shape, Stroke, UiBuilder, Vec2, WidgetInfo};
use look::{at_right, drag_field, focus_outline, header, panel, set, title, together, toggle, Theme, BLUE};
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
/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-parametric-eq", name: "OpenParametricEQ", version: env!("CARGO_PKG_VERSION") };
const CURVE: Color32 = Color32::from_rgb(255, 214, 120);
const PRE: Color32 = Color32::from_rgb(110, 120, 135);

/// One colour per band.
const BAND_COLORS: [Color32; BANDS] = [
    Color32::from_rgb(236, 94, 94),
    Color32::from_rgb(240, 150, 70),
    Color32::from_rgb(230, 205, 80),
    Color32::from_rgb(120, 205, 100),
    Color32::from_rgb(70, 200, 180),
    Color32::from_rgb(80, 160, 240),
    Color32::from_rgb(150, 120, 240),
    Color32::from_rgb(225, 105, 200),
];

/// The analyzer's scale: 0 dBFS at the top of the graph, this at the bottom.
const SPECTRUM_FLOOR_DB: f32 = -96.0;
/// The analyzer's tilt, so pink noise looks flat.
const SPECTRUM_SLOPE: f32 = 4.5;
const SPECTRUM_SMOOTHING: f32 = 1.0 / 6.0;
const NODE_RADIUS: f32 = 9.0;
/// The band strip's height: seven rows.
const STRIP_HEIGHT: f32 = 194.0;

/// The window's size when it first opens.
const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(1080.0, 680.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(1000.0, 572.0);

pub type Editor = EguiEditor<EqEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<EqParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        EqEditor::new(params, shared),
    )
}

/// What the display remembers between frames.
#[derive(Default)]
struct State {
    smoother: Smoother,
    pre: Vec<f32>,
    post: Vec<f32>,
    bin_hz: f32,
    generation: u64,

    /// One frequency per pixel column, its prewarped value, and the curves there in dB.
    freqs: Vec<f32>,
    warped: Vec<f64>,
    warped_rate: f32,
    bands: [Vec<f32>; BANDS],
    total: Vec<f32>,
    /// The focused band's curve with its dynamics all the way in.
    reach: Vec<f32>,
    pre_curve: Vec<f32>,
    post_curve: Vec<f32>,

    selected: Option<usize>,
    dragging: Option<usize>,
    /// Shown in dB, falling slowly.
    output_db: f32,
}

impl State {
    fn take_frame(&mut self, shared: &Shared) {
        let Ok(frame) = shared.spectrum.lock() else {
            return;
        };
        if frame.generation == self.generation || frame.bins == 0 {
            return;
        }
        self.generation = frame.generation;
        self.bin_hz = frame.bin_hz;
        self.pre.clear();
        self.pre.extend_from_slice(&frame.pre[..frame.bins]);
        self.post.clear();
        self.post.extend_from_slice(&frame.post[..frame.bins]);
    }
}

pub struct EqEditor {
    params: Arc<EqParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    /// The opt-in update notice (ADR 0017 at the repository's root).
    updates: Updates,
    state: State,
    /// The preset menu, with the user presets (ADR 0016).
    presets: PresetMenu,
}

impl NiceEguiApp for EqEditor {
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
        self.state.dragging = None;
        // Nothing would show that a band is still being listened to.
        self.shared.listen.store(NOT_LISTENING, Ordering::Relaxed);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut nice_plug_egui::Frame) {
        self.draw(ui);
    }
}

impl EqEditor {
    fn new(params: Arc<EqParams>, shared: Arc<Shared>) -> Self {
        Self {
            presets: PresetMenu::new(EqPlugin::NAME, EqPlugin::CLAP_ID, &KEPT, params.user_preset.clone()),
            params,
            shared,
            gui: None,
            updates: Updates::new(PRODUCT),
            state: State::default(),
        }
    }

    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        let setter = &gui.param_setter();
        let (params, shared, state, presets) = (&*self.params, &*self.shared, &mut self.state, &mut self.presets);

        // The analyzer moves all the time, so draw every frame.
        ui.ctx().request_repaint();
        let dt = ui.input(|i| i.stable_dt).min(0.1);
        state.take_frame(shared);
        let peak = util::gain_to_db(shared.output_peak.swap(0.0, Ordering::Relaxed)).max(-80.0);
        state.output_db = peak.max(state.output_db - 24.0 * dt);

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                top_bar(ui, gui, setter, params, state, presets, &mut self.updates);
                ui.add_space(8.0);
                let full = ui.available_rect_before_wrap();
                let graph_rect = Rect::from_min_max(full.min, Pos2::new(full.right(), full.bottom() - STRIP_HEIGHT - 8.0));
                let strip_rect = Rect::from_min_max(Pos2::new(full.left(), graph_rect.bottom() + 8.0), full.max);
                graph(ui, graph_rect, setter, params, shared, state);
                band_strip(ui, strip_rect, setter, params, shared, state);
                ui.allocate_rect(full, Sense::hover());
            });
        });
    }
}

fn combo<E: Enum + PartialEq + Copy + 'static>(
    ui: &mut egui::Ui,
    setter: &ParamSetter,
    param: &EnumParam<E>,
    id: impl std::hash::Hash + std::fmt::Debug,
    width: f32,
) {
    combo_of(ui, setter, param, (0..E::variants().len()).map(E::from_index), id, width);
}

/// The slopes from the gentlest to the steepest, which isn't the order they're saved in.
fn slope_combo(
    ui: &mut egui::Ui,
    setter: &ParamSetter,
    param: &EnumParam<BandSlope>,
    id: impl std::hash::Hash + std::fmt::Debug,
    width: f32,
) {
    combo_of(ui, setter, param, BandSlope::BY_STEEPNESS.into_iter(), id, width);
}

fn combo_of<E: Enum + PartialEq + Copy + 'static>(
    ui: &mut egui::Ui,
    setter: &ParamSetter,
    param: &EnumParam<E>,
    options: impl Iterator<Item = E>,
    id: impl std::hash::Hash + std::fmt::Debug,
    width: f32,
) {
    let current = param.value();
    let name = |option: E| E::variants()[option.to_index()];
    egui::ComboBox::from_id_salt(egui::Id::unique(id)).selected_text(name(current)).width(width).truncate().show_ui(ui, |ui| {
        for option in options {
            if ui.selectable_label(option == current, name(option)).clicked() {
                set(setter, param, option);
            }
        }
    });
}

fn top_bar(
    ui: &mut egui::Ui,
    gui: &GuiContext,
    setter: &ParamSetter,
    params: &EqParams,
    state: &mut State,
    presets: &mut PresetMenu,
    updates: &mut Updates,
) {
    header(ui, |ui| {
        title(ui, &THEME, "OPEN PARAMETRIC EQ");
        ui.add_space(12.0);
        together(ui, "preset", |ui| {
            presets.ui(ui, params, gui, &PRESETS);
            updates.menu(ui);
        });
        at_right(ui, |ui| {
            let (meter, _) = ui.allocate_exact_size(Vec2::new(70.0, 22.0), Sense::hover());
            let text = if state.output_db <= -79.9 { "-inf".to_owned() } else { format!("{:.1}", state.output_db) };
            let color = if state.output_db > -0.1 { THEME.clip } else { THEME.label };
            ui.painter().rect_filled(meter, 4.0, THEME.panel);
            ui.painter().text(meter.center(), Align2::CENTER_CENTER, text, FontId::monospace(13.0), color);
            let (field, _) = ui.allocate_exact_size(Vec2::new(150.0, 24.0), Sense::hover());
            drag_field(ui, setter, &THEME, &params.output, "Output", "Output", field, THEME.accent);
        });
    });
    // The display settings only change what's drawn, so they come after the header, on a row with
    // what acts on the whole curve.
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Analyzer").color(THEME.label));
        combo(ui, setter, &params.analyzer, "analyzer", 95.0);
        ui.add_space(12.0);
        ui.label(RichText::new("Range").color(THEME.label));
        combo(ui, setter, &params.range, "range", 70.0);
        at_right(ui, |ui| {
            let hover = "Keeps the loudness about the same as you change the curve";
            toggle(ui, setter, &THEME, &params.auto_gain, "Auto gain", hover, THEME.accent);
            let (field, _) = ui.allocate_exact_size(Vec2::new(150.0, 24.0), Sense::hover());
            drag_field(ui, setter, &THEME, &params.scale, "Gain scale", "Gain scale", field, THEME.accent);
        });
    });
}

fn plot_area(rect: Rect) -> Rect {
    Rect::from_min_max(rect.min + Vec2::new(44.0, 8.0), rect.max - Vec2::new(40.0, 22.0))
}

fn x_of(plot: Rect, freq: f32) -> f32 {
    plot.left() + display::position_of(freq) * plot.width()
}

fn freq_of(plot: Rect, x: f32) -> f32 {
    display::freq_at(((x - plot.left()) / plot.width()).clamp(0.0, 1.0)).clamp(MIN_FREQ, MAX_FREQ)
}

/// The EQ's scale: `range` dB at the top, -`range` at the bottom.
fn y_of(plot: Rect, db: f32, range: f32) -> f32 {
    let t = (0.5 - db / (2.0 * range)).clamp(-0.02, 1.02);
    plot.top() + t * plot.height()
}

fn db_of(plot: Rect, y: f32, range: f32) -> f32 {
    (0.5 - (y - plot.top()) / plot.height()) * 2.0 * range
}

fn spectrum_y(plot: Rect, db: f32) -> f32 {
    let t = (db / SPECTRUM_FLOOR_DB).clamp(0.0, 1.0);
    plot.top() + t * plot.height()
}

/// The gain that puts a band's handle at `y`, with the gain scale undone.
fn gain_at(plot: Rect, y: f32, range: f32, scale: f32) -> f32 {
    let db = (db_of(plot, y, range) / scale.max(0.01)).clamp(-MAX_GAIN, MAX_GAIN);
    (db * 10.0).round() / 10.0
}

/// Where a band's handle sits: at its scaled gain for the types with one, otherwise on the 0 dB line.
fn node_pos(plot: Rect, band: &BandParams, range: f32, scale: f32) -> Pos2 {
    let settings = band.settings(scale);
    let db = if settings.kind.has_gain() { settings.gain_db } else { 0.0 };
    Pos2::new(x_of(plot, settings.freq), y_of(plot, db, range))
}

fn grid(painter: &egui::Painter, rect: Rect, plot: Rect, range: f32) {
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
                painter.text(Pos2::new(x, rect.bottom() - 4.0), Align2::CENTER_BOTTOM, text, FontId::proportional(12.0), THEME.label);
            }
        }
    }
    let step = match range as i32 {
        6 => 2,
        12 => 3,
        _ => 6,
    };
    let mut db = -(range as i32);
    while db <= range as i32 {
        let y = y_of(plot, db as f32, range);
        let stroke = if db == 0 { Stroke::new(1.0_f32, THEME.grid.gamma_multiply(2.0)) } else { Stroke::new(1.0_f32, THEME.grid) };
        painter.line_segment([Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], stroke);
        painter.text(Pos2::new(plot.left() - 6.0, y), Align2::RIGHT_CENTER, format!("{db:+}"), FontId::proportional(12.0), THEME.label);
        db += step;
    }
    // The analyzer's own scale, on the right.
    for db in [-12.0, -24.0, -48.0, -72.0] {
        painter.text(
            Pos2::new(plot.right() + 6.0, spectrum_y(plot, db)),
            Align2::LEFT_CENTER,
            format!("{db}"),
            FontId::proportional(11.0),
            THEME.label.gamma_multiply(0.7),
        );
    }
}

/// A filled area under `points`, fading toward the bottom.
fn fill_under(painter: &egui::Painter, points: &[Pos2], bottom: f32, color: Color32) {
    if points.len() < 2 {
        return;
    }
    let mut mesh = Mesh::default();
    for p in points {
        mesh.colored_vertex(*p, color);
        mesh.colored_vertex(Pos2::new(p.x, bottom), color.gamma_multiply(0.15));
    }
    for i in 0..points.len() as u32 - 1 {
        let (a, b) = (2 * i, 2 * i + 2);
        mesh.add_triangle(a, a + 1, b);
        mesh.add_triangle(b, a + 1, b + 1);
    }
    painter.add(Shape::mesh(mesh));
}

/// A filled area between `points` and the horizontal line at `zero`.
fn fill_to(painter: &egui::Painter, points: &[Pos2], zero: f32, color: Color32) {
    if points.len() < 2 {
        return;
    }
    let mut mesh = Mesh::default();
    for p in points {
        mesh.colored_vertex(*p, color);
        mesh.colored_vertex(Pos2::new(p.x, zero), color);
    }
    for i in 0..points.len() as u32 - 1 {
        let (a, b) = (2 * i, 2 * i + 2);
        mesh.add_triangle(a, a + 1, b);
        mesh.add_triangle(b, a + 1, b + 1);
    }
    painter.add(Shape::mesh(mesh));
}

fn update_curves(state: &mut State, params: &EqParams, shared: &Shared, focus: Option<usize>, columns: usize) {
    let sample_rate = shared.sample_rate.load(Ordering::Relaxed);
    let scale = params.scale.value();
    if state.freqs.len() != columns || state.warped_rate != sample_rate {
        state.freqs = (0..columns).map(|i| display::freq_at(i as f32 / (columns - 1) as f32)).collect();
        state.warped = state.freqs.iter().map(|&f| warp(f, sample_rate)).collect();
        state.warped_rate = sample_rate;
    }
    state.total.clear();
    state.total.resize(columns, 0.0);
    state.reach.clear();
    for (i, (band, curve)) in params.bands.iter().zip(&mut state.bands).enumerate() {
        curve.clear();
        let settings = band.settings(scale);
        let moved = |db: f32| BandSettings { gain_db: (settings.gain_db + db).clamp(-MAX_GAIN, MAX_GAIN), ..settings };
        let dynamics = band.dynamics(scale);
        let dynamic = band.enabled.value() && dynamics.range_db != 0.0 && settings.kind.has_gain();
        if dynamic && focus == Some(i) {
            let stages = design(&moved(dynamics.range_db), sample_rate);
            state.reach.extend(state.warped.iter().map(|&w| response_db_at_w(&stages, w)));
        }
        // Where the band is now, as you hear it.
        let offset = if dynamic { shared.offsets[i].load(Ordering::Relaxed) } else { 0.0 };
        let stages = design(&moved(offset), sample_rate);
        curve.extend(state.warped.iter().map(|&w| response_db_at_w(&stages, w)));
        if band.enabled.value() {
            for (total, db) in state.total.iter_mut().zip(curve.iter()) {
                *total += db;
            }
        }
    }
}

fn graph(ui: &mut egui::Ui, rect: Rect, setter: &ParamSetter, params: &EqParams, shared: &Shared, state: &mut State) {
    let plot = plot_area(rect);
    let response = ui.interact(plot, egui::Id::unique("graph"), Sense::click_and_drag());
    let range = params.range.value().db();
    let scale = params.scale.value();
    let pointer = ui.ctx().pointer_latest_pos();

    // Which band the pointer is over, nearest first.
    let hovered = pointer.and_then(|p| {
        params
            .bands
            .iter()
            .enumerate()
            .map(|(i, band)| (i, node_pos(plot, band, range, scale).distance(p)))
            .filter(|&(_, d)| d <= NODE_RADIUS + 4.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    });

    if response.drag_started() {
        if let Some(i) = hovered {
            state.dragging = Some(i);
            state.selected = Some(i);
            let band = &params.bands[i];
            setter.begin_set_parameter(&band.freq);
            setter.begin_set_parameter(&band.gain);
        }
    }
    if let (Some(i), Some(p)) = (state.dragging, pointer) {
        let band = &params.bands[i];
        if response.dragged() {
            setter.set_parameter(&band.freq, freq_of(plot, p.x));
            if band.kind.value().filter().has_gain() {
                setter.set_parameter(&band.gain, gain_at(plot, p.y, range, scale));
            }
        }
    }
    if response.drag_stopped() {
        if let Some(i) = state.dragging.take() {
            let band = &params.bands[i];
            setter.end_set_parameter(&band.freq);
            setter.end_set_parameter(&band.gain);
        }
    }
    if response.clicked() {
        state.selected = hovered;
    }
    if response.double_clicked() {
        match hovered {
            // Double-click a handle to switch its band on or off.
            Some(i) => {
                let band = &params.bands[i];
                set(setter, &band.enabled, !band.enabled.value());
            }
            // Double-click elsewhere to add a bell there, from the first band that's off.
            None => {
                if let (Some(i), Some(p)) = (params.bands.iter().position(|b| !b.enabled.value()), pointer) {
                    let band = &params.bands[i];
                    set(setter, &band.kind, BandType::Bell);
                    set(setter, &band.freq, freq_of(plot, p.x));
                    set(setter, &band.gain, gain_at(plot, p.y, range, scale));
                    set(setter, &band.dynamics, 0.0);
                    set(setter, &band.enabled, true);
                    state.selected = Some(i);
                }
            }
        }
    }
    // Scroll over a handle, or anywhere while a band is selected, to change its Q.
    let scroll = ui.input(|i| i.smooth_scroll_delta().y);
    if scroll != 0.0 && response.hovered() {
        if let Some(i) = hovered.or(state.selected) {
            let q = &params.bands[i].q;
            let normalized = (q.unmodulated_normalized_value() + scroll / 600.0).clamp(0.0, 1.0);
            setter.begin_set_parameter(q);
            setter.set_parameter_normalized(q, normalized);
            setter.end_set_parameter(q);
        }
    }

    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.panel);
    painter.rect_filled(plot, 0.0, THEME.graph);
    grid(&painter, rect, plot, range);
    let painter = ui.painter_at(plot);

    let columns = plot.width().max(2.0) as usize;
    let x_at = |i: usize| plot.left() + i as f32 / (columns - 1) as f32 * plot.width();
    let focus = state.dragging.or(hovered).or(state.selected);
    update_curves(state, params, shared, focus, columns);

    // The analyzer, behind the curves.
    let mode = params.analyzer.value();
    if mode != AnalyzerMode::Off && !state.post.is_empty() {
        if mode == AnalyzerMode::PrePost {
            state.smoother.curve(&state.pre, state.bin_hz, &state.freqs, SPECTRUM_SMOOTHING, SPECTRUM_SLOPE, &mut state.pre_curve);
            let points: Vec<Pos2> = state.pre_curve.iter().enumerate().map(|(i, &db)| Pos2::new(x_at(i), spectrum_y(plot, db))).collect();
            fill_under(&painter, &points, plot.bottom(), PRE.gamma_multiply(0.35));
        }
        state.smoother.curve(&state.post, state.bin_hz, &state.freqs, SPECTRUM_SMOOTHING, SPECTRUM_SLOPE, &mut state.post_curve);
        let points: Vec<Pos2> = state.post_curve.iter().enumerate().map(|(i, &db)| Pos2::new(x_at(i), spectrum_y(plot, db))).collect();
        fill_under(&painter, &points, plot.bottom(), THEME.accent.gamma_multiply(0.22));
        painter.add(Shape::line(points, Stroke::new(1.0_f32, THEME.accent.gamma_multiply(0.7))));
    }

    // The highlighted band's own curve, filled to 0 dB.
    let zero = y_of(plot, 0.0, range);
    for (i, band) in params.bands.iter().enumerate() {
        if !band.enabled.value() {
            continue;
        }
        let points: Vec<Pos2> = state.bands[i].iter().enumerate().map(|(c, &db)| Pos2::new(x_at(c), y_of(plot, db, range))).collect();
        let color = BAND_COLORS[i];
        if focus == Some(i) {
            fill_to(&painter, &points, zero, color.gamma_multiply(0.18));
            painter.add(Shape::line(points, Stroke::new(1.5_f32, color)));
        } else {
            painter.add(Shape::line(points, Stroke::new(1.0_f32, color.gamma_multiply(0.35))));
        }
    }

    // How far the focused band's dynamics can take it.
    if let Some(i) = focus {
        let points: Vec<Pos2> = state.reach.iter().enumerate().map(|(c, &db)| Pos2::new(x_at(c), y_of(plot, db, range))).collect();
        painter.extend(Shape::dashed_line(&points, Stroke::new(1.0_f32, BAND_COLORS[i]), 4.0, 4.0));
    }

    // The sum of all bands.
    let points: Vec<Pos2> = state.total.iter().enumerate().map(|(c, &db)| Pos2::new(x_at(c), y_of(plot, db, range))).collect();
    painter.add(Shape::line(points, Stroke::new(2.5_f32, CURVE)));

    // The handles.
    for (i, band) in params.bands.iter().enumerate() {
        let pos = node_pos(plot, band, range, scale);
        let color = BAND_COLORS[i];
        let on = band.enabled.value();
        let hot = focus == Some(i);
        let radius = if hot { NODE_RADIUS + 2.0 } else { NODE_RADIUS };
        if on {
            painter.circle_filled(pos, radius, color.gamma_multiply(if hot { 1.0 } else { 0.85 }));
        } else {
            painter.circle_filled(pos, radius, THEME.graph);
            painter.circle_stroke(pos, radius, Stroke::new(1.5_f32, color.gamma_multiply(0.5)));
        }
        if hot {
            painter.circle_stroke(pos, radius + 2.0, Stroke::new(1.5_f32, Color32::WHITE));
        }
        let text_color = if on { Color32::from_gray(15) } else { color.gamma_multiply(0.7) };
        painter.text(pos, Align2::CENTER_CENTER, format!("{}", i + 1), FontId::proportional(12.0), text_color);
        let tag = match band.placement.value() {
            BandPlacement::Stereo => None,
            BandPlacement::Mid => Some("M"),
            BandPlacement::Side => Some("S"),
            BandPlacement::Left => Some("L"),
            BandPlacement::Right => Some("R"),
        };
        if let Some(tag) = tag {
            painter.text(pos + Vec2::new(radius + 2.0, -radius), Align2::LEFT_BOTTOM, tag, FontId::proportional(11.0), color);
        }
    }

    let listening = shared.listen.load(Ordering::Relaxed);
    if listening < BANDS {
        painter.text(
            plot.left_top() + Vec2::new(8.0, 6.0),
            Align2::LEFT_TOP,
            format!("Listening to band {}", listening + 1),
            FontId::proportional(13.0),
            BAND_COLORS[listening],
        );
    }

    // What the focused band is set to.
    if let Some(i) = state.dragging.or(hovered) {
        let band = &params.bands[i];
        let pos = node_pos(plot, band, range, scale);
        let kind = band.kind.value();
        let mut text = format!("{}  {}", BandType::variants()[kind.to_index()], band.freq);
        if kind.filter().has_gain() {
            text += &format!("  {}", band.gain);
            if band.dynamics.value() != 0.0 {
                text += &format!("  Dyn {}", band.dynamics);
            }
        }
        if kind.filter().has_slope() {
            text += &format!("  {}", BandSlope::variants()[band.slope.value().to_index()]);
        }
        text += &format!("  Q {}", band.q);
        let below = pos.y < plot.top() + 40.0;
        let anchor = Pos2::new(pos.x.clamp(plot.left() + 120.0, plot.right() - 120.0), pos.y + if below { 18.0 } else { -18.0 });
        let galley_rect = painter.text(
            anchor,
            if below { Align2::CENTER_TOP } else { Align2::CENTER_BOTTOM },
            text.clone(),
            FontId::monospace(12.0),
            Color32::WHITE,
        );
        painter.rect_filled(galley_rect.expand(4.0), 4.0, Color32::from_black_alpha(190));
        painter.text(anchor, if below { Align2::CENTER_TOP } else { Align2::CENTER_BOTTOM }, text, FontId::monospace(12.0), Color32::WHITE);
    } else if let Some(p) = pointer.filter(|p| plot.contains(*p)) {
        let freq = freq_of(plot, p.x);
        let hz = if freq >= 1000.0 { format!("{:.2} kHz", freq / 1000.0) } else { format!("{freq:.0} Hz") };
        painter.text(
            Pos2::new(plot.right() - 8.0, plot.top() + 6.0),
            Align2::RIGHT_TOP,
            format!("{hz}  {}", display::note_name(freq)),
            FontId::monospace(12.0),
            THEME.label,
        );
    }
}

/// One column per band: its number, a listen button and its placement, its type, then the
/// frequency, the gain or the slope, Q, and its dynamics. A cut has a slope and no gain, and the
/// shelves and the bell the other way round, so the two share a row.
fn band_strip(ui: &mut egui::Ui, rect: Rect, setter: &ParamSetter, params: &EqParams, shared: &Shared, state: &mut State) {
    panel(ui.painter(), rect, THEME.panel);
    let cell = rect.width() / BANDS as f32;
    for (i, band) in params.bands.iter().enumerate() {
        let column = Rect::from_min_size(
            Pos2::new(rect.left() + cell * i as f32 + 5.0, rect.top() + 6.0),
            Vec2::new(cell - 10.0, rect.height() - 12.0),
        );
        let color = BAND_COLORS[i];
        let selected = state.selected == Some(i);
        if selected {
            ui.painter().rect_stroke(column.expand(2.0), 5.0, Stroke::new(1.0_f32, color.gamma_multiply(0.6)), egui::StrokeKind::Outside);
        }
        let on = band.enabled.value();
        let row = 22.0;
        let gap = 4.0;
        let at =
            |n: usize| Rect::from_min_size(Pos2::new(column.left(), column.top() + n as f32 * (row + gap)), Vec2::new(column.width(), row));

        // The band's number, which switches it on and off.
        let head = at(0);
        let toggle = Rect::from_min_size(head.min, Vec2::new(22.0, row));
        let response = ui.interact(toggle, egui::Id::unique(("toggle", i)), Sense::click());
        if response.clicked() {
            set(setter, &band.enabled, !on);
            state.selected = Some(i);
        }
        response.widget_info(|| WidgetInfo::selected(Role::Button, true, on, format!("Band {}", i + 1)));
        let painter = ui.painter();
        painter.rect_filled(toggle, 4.0, if on { color } else { Color32::from_gray(40) });
        painter.text(
            toggle.center(),
            Align2::CENTER_CENTER,
            format!("{}", i + 1),
            FontId::proportional(13.0),
            if on { Color32::from_gray(15) } else { color },
        );

        if response.has_focus() {
            painter.rect_stroke(toggle, 4.0, Stroke::new(1.5, Color32::WHITE), egui::StrokeKind::Outside);
        }

        // Plays only the part of the input this band works on.
        let listening = shared.listen.load(Ordering::Relaxed) == i;
        let ear = Rect::from_min_size(head.min + Vec2::new(25.0, 0.0), Vec2::new(20.0, row));
        let response = ui
            .interact(ear, egui::Id::unique(("listen", i)), Sense::click())
            .on_hover_text("Listen to only the part of the input this band works on");
        if response.clicked() {
            shared.listen.store(if listening { NOT_LISTENING } else { i }, Ordering::Relaxed);
            state.selected = Some(i);
        }
        response.widget_info(|| WidgetInfo::selected(Role::Button, true, listening, format!("Listen {}", i + 1)));
        let painter = ui.painter();
        painter.rect_filled(ear, 4.0, if listening { color } else { Color32::from_gray(40) });
        painter.text(
            ear.center(),
            Align2::CENTER_CENTER,
            "🎧",
            FontId::proportional(13.0),
            if listening { Color32::from_gray(15) } else { THEME.label },
        );
        focus_outline(ui, &response, ear, 4.0);

        let combo_width = column.width() - 48.0;
        let beside = Rect::from_min_size(head.min + Vec2::new(48.0, 0.0), Vec2::new(combo_width, row));
        let tint = if on { color } else { Color32::from_gray(90) };
        ui.scope_builder(UiBuilder::new().max_rect(beside), |ui| {
            // Room for "Stereo" at the smallest size.
            ui.spacing_mut().button_padding.x = 4.0;
            combo(ui, setter, &band.placement, ("place", i), combo_width);
        });
        ui.scope_builder(UiBuilder::new().max_rect(at(1)), |ui| {
            combo(ui, setter, &band.kind, ("type", i), column.width());
        });
        let number = i + 1;
        drag_field(ui, setter, &THEME, &band.freq, "Freq", &format!("Freq {number}"), at(2), tint);
        let filter = band.kind.value().filter();
        if filter.has_gain() {
            drag_field(ui, setter, &THEME, &band.gain, "Gain", &format!("Gain {number}"), at(3), tint);
        } else if filter.has_slope() {
            ui.scope_builder(UiBuilder::new().max_rect(at(3)), |ui| {
                slope_combo(ui, setter, &band.slope, ("slope", i), column.width());
            });
        } else {
            ui.painter().rect_filled(at(3), 4.0, Color32::from_gray(30));
        }
        drag_field(ui, setter, &THEME, &band.q, "Q", &format!("Q {number}"), at(4), tint);
        // Only a band with a gain has one to move.
        if filter.has_gain() {
            drag_field(ui, setter, &THEME, &band.dynamics, "Dyn", &format!("Dynamics {number}"), at(5), tint);
            // The threshold does nothing until the band is dynamic.
            let tint = if band.dynamics.value() != 0.0 { tint } else { Color32::from_gray(90) };
            drag_field(ui, setter, &THEME, &band.threshold, "Thr", &format!("Threshold {number}"), at(6), tint);
        } else {
            for n in [5, 6] {
                ui.painter().rect_filled(at(n), 4.0, Color32::from_gray(30));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eq::Equalizer;
    use crate::spectrum::SpectrumAnalyzer;
    use look::headless::Headless;

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, picture) in [(MIN_SIZE, "parametric-eq-smallest"), (WINDOW_SIZE, "parametric-eq")] {
            let plugin = crate::EqPlugin::default();
            let mut editor = EqEditor::new(plugin.params.clone(), plugin.shared.clone());
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            editor.gui = Some(window.gui());
            window.frame(vec![], |ui| editor.draw(ui));
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            for control in [
                "Band 1",
                "Freq 1: ",
                "Gain 2: ",
                "Q 8: ",
                "Output: ",
                "Listen 1",
                "Dynamics 2: ",
                "Threshold 2: ",
                "Gain scale: ",
                "Auto gain",
            ] {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }

    /// Two seconds of noise that falls by 3 dB an octave, like most music, a little louder at the end.
    fn noise() -> impl Iterator<Item = f32> {
        let (mut seed, mut slow) = (1u32, [0.0f32; 3]);
        (0..96_000).map(move |n| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let white = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
            // Paul Kellet's three-pole approximation of pink noise.
            slow[0] = 0.99765 * slow[0] + white * 0.0990460;
            slow[1] = 0.96300 * slow[1] + white * 0.2965164;
            slow[2] = 0.57000 * slow[2] + white * 1.0526913;
            (slow.iter().sum::<f32>() + white * 0.1848) * if n < 72_000 { 0.06 } else { 0.09 }
        })
    }

    /// Plays noise through a preset with one band made dynamic, and draws the window as it is then. Its
    /// picture is the one in the README and on the website.
    #[test]
    fn a_dynamic_band_is_drawn_where_the_sound_has_taken_it() {
        let plugin = crate::EqPlugin::default();
        let (params, shared) = (&plugin.params, &plugin.shared);
        let map = params.param_map();
        for &(id, value) in PRESETS[1].values.iter().chain(&[("dyn_6", -6.0), ("thresh_6", -24.0)]) {
            let (_, ptr, _) = map.iter().find(|(name, _, _)| name == id).unwrap();
            // SAFETY: the parameters outlive the call, and nothing else reads them meanwhile.
            unsafe { ptr._internal_set_normalized_value(ptr.preview_normalized(value)) };
        }

        let mut eq = Equalizer::new(48_000.0);
        let (mut pre, mut post) = (SpectrumAnalyzer::new(48_000.0), SpectrumAnalyzer::new(48_000.0));
        for (i, band) in params.bands.iter().enumerate() {
            eq.set_band(i, band.settings(1.0), band.enabled.value(), band.placement.value().placement());
            eq.set_dynamics(i, band.dynamics(1.0));
        }
        let mut peak = 0.0f32;
        for x in noise() {
            let (y, _) = eq.process(x, x);
            pre.push(x, crate::ANALYZER_AVERAGING);
            post.push(y, crate::ANALYZER_AVERAGING);
            peak = peak.max(y.abs());
        }
        shared.output_peak.store(peak, Ordering::Relaxed);
        for (i, offset) in shared.offsets.iter().enumerate() {
            offset.store(eq.offset_db(i), Ordering::Relaxed);
        }
        *shared.spectrum.lock().unwrap() = crate::SpectrumFrame {
            pre: pre.averaged().to_vec(),
            post: post.averaged().to_vec(),
            bins: post.bins(),
            bin_hz: post.bin_hz(),
            generation: 1,
        };

        let mut editor = EqEditor::new(params.clone(), shared.clone());
        editor.state.selected = Some(5);
        let mut window = Headless::new(WINDOW_SIZE.width, WINDOW_SIZE.height);
        THEME.apply(window.ctx());
        editor.gui = Some(window.gui());
        window.frame(vec![], |ui| editor.draw(ui));
        window.frame(vec![], |ui| editor.draw(ui));
        window.picture("plugin-eq");

        let offset = eq.offset_db(5);
        assert!((-5.9..-0.5).contains(&offset), "{offset} dB isn't partway");
        let at_3k = editor.state.freqs.iter().position(|&f| f >= 3_000.0).unwrap();
        assert!((editor.state.bands[5][at_3k] - (2.5 + offset)).abs() < 0.05);
        assert!((editor.state.reach[at_3k] - (2.5 - 6.0)).abs() < 0.05);
    }

    #[test]
    fn closing_the_window_stops_listening_to_a_band() {
        let plugin = crate::EqPlugin::default();
        let mut editor = EqEditor::new(plugin.params.clone(), plugin.shared.clone());
        plugin.shared.listen.store(2, Ordering::Relaxed);
        editor.editor_closed();
        assert_eq!(plugin.shared.listen.load(Ordering::Relaxed), NOT_LISTENING);
    }
}
