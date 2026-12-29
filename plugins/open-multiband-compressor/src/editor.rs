#![allow(clippy::needless_range_loop)]
use crate::display::{self, Smoother};
use crate::dynamics::FLOOR_DB;
use crate::presets::{KEPT, PRESETS};
use crate::{hz_to_string, BandParams, DetectionParam, MultibandParams, OpenMultibandCompressor, Shared, BAND_NAMES};
use crossover::{self, BANDS, MIN_RATIO, SPLITS};
use egui::{self, Align2, Color32, FontId, Mesh, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};
use look::{at_right, choice, header, level_meter, panel, set, title, together, toggle, turn_with_keys, Knob, Theme, BLUE, KNOB_SIZE};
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
/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-multiband-compressor", name: "OpenMultibandCompressor", version: env!("CARGO_PKG_VERSION") };
const REDUCTION: Color32 = Color32::from_rgb(240, 130, 70);
const PRE: Color32 = Color32::from_rgb(110, 120, 135);
const BAND_COLORS: [Color32; BANDS] =
    [Color32::from_rgb(235, 110, 110), Color32::from_rgb(120, 210, 140), Color32::from_rgb(110, 160, 245)];

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(1060.0, 680.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(980.0, 640.0);
/// The band strips' height, with two rows of knobs. The spectrum gets the rest.
const STRIPS_HEIGHT: f32 = 248.0;
/// The room for the AUTO switch beside a band's Release knob.
const AUTO_WIDTH: f32 = 38.0;

/// The level meters' range, in dB.
const METER_MIN: f32 = -60.0;
const METER_MAX: f32 = 6.0;
/// The gain reduction meters' depth, in dB.
const REDUCTION_RANGE: f32 = 24.0;
/// How fast the meters fall, in dB per second.
const FALL_DB_PER_SECOND: f32 = 30.0;
/// The analyzer's range, its tilt in dB per octave and its smoothing in octaves.
const SPECTRUM_FLOOR_DB: f32 = -90.0;
const SPECTRUM_SLOPE: f32 = 4.5;
const SPECTRUM_SMOOTHING: f32 = 1.0 / 6.0;
/// The band curves' range, in dB.
const CURVE_TOP: f32 = 12.0;
const CURVE_BOTTOM: f32 = -36.0;

pub type Editor = EguiEditor<MultibandEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<MultibandParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        MultibandEditor::new(params, shared),
    )
}

/// The meters as drawn: they jump up to a new peak and fall back slowly.
struct Meters {
    input: [f32; 2],
    output: [f32; 2],
    reduction: [f32; BANDS],
    last: Option<Instant>,
}

impl Default for Meters {
    fn default() -> Self {
        Self { input: [FLOOR_DB; 2], output: [FLOOR_DB; 2], reduction: [0.0; BANDS], last: None }
    }
}

impl Meters {
    fn update(&mut self, shared: &Shared) {
        let now = Instant::now();
        let fall = self.last.map_or(0.0, |t| (now - t).as_secs_f32()) * FALL_DB_PER_SECOND;
        self.last = Some(now);
        let take = |a: &AtomicF32, reset: f32| a.swap(reset, Ordering::Relaxed);
        for c in 0..2 {
            self.input[c] = (self.input[c] - fall).max(take(&shared.input_peak[c], FLOOR_DB));
            self.output[c] = (self.output[c] - fall).max(take(&shared.output_peak[c], FLOOR_DB));
        }
        for (r, a) in self.reduction.iter_mut().zip(&shared.gain_reduction) {
            *r = (*r + fall).min(take(a, 0.0)).min(0.0);
        }
    }
}

/// The editor's copy of the spectra, and the buffers for drawing them.
#[derive(Default)]
struct SpectrumView {
    pre: Vec<f32>,
    post: Vec<f32>,
    bin_hz: f32,
    generation: u64,
    freqs: Vec<f32>,
    pre_curve: Vec<f32>,
    post_curve: Vec<f32>,
    smoother: Smoother,
    /// The crossover being dragged.
    dragging: Option<usize>,
}

impl SpectrumView {
    fn update(&mut self, shared: &Shared, columns: usize) {
        if self.freqs.len() != columns {
            self.freqs = (0..columns).map(|i| display::freq_at(i as f32 / (columns - 1) as f32)).collect();
        }
        if shared.generation.load(Ordering::Relaxed) == self.generation {
            return;
        }
        if let Ok(frame) = shared.spectrum.try_lock() {
            self.pre.clear();
            self.pre.extend_from_slice(&frame.pre[..frame.bins]);
            self.post.clear();
            self.post.extend_from_slice(&frame.post[..frame.bins]);
            self.bin_hz = frame.bin_hz;
            self.generation = frame.generation;
        }
    }
}

pub struct MultibandEditor {
    params: Arc<MultibandParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    /// The opt-in update notice (ADR 0017 at the repository's root).
    updates: Updates,
    meters: Meters,
    spectrum: SpectrumView,
    /// The preset menu, with the user presets (ADR 0016).
    presets: PresetMenu,
}

impl NiceEguiApp for MultibandEditor {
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
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut nice_plug_egui::Frame) {
        self.draw(ui);
    }
}

impl MultibandEditor {
    fn new(params: Arc<MultibandParams>, shared: Arc<Shared>) -> Self {
        Self {
            presets: PresetMenu::new(OpenMultibandCompressor::NAME, OpenMultibandCompressor::CLAP_ID, &KEPT, params.user_preset.clone()),
            params,
            shared,
            gui: None,
            updates: Updates::new(PRODUCT),
            meters: Meters::default(),
            spectrum: SpectrumView::default(),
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
        let spectrum = &mut self.spectrum;
        ui.ctx().request_repaint();

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                header(ui, |ui| {
                    title(ui, &THEME, "OPEN MULTIBAND COMPRESSOR");
                    ui.add_space(12.0);
                    together(ui, "preset", |ui| {
                        preset_menu(ui, gui, params, &mut self.presets);
                        self.updates.menu(ui);
                    });
                    at_right(ui, |ui| {
                        ui.label(RichText::new("no latency").color(THEME.label))
                            .on_hover_text("The crossovers are minimum-phase filters, so nothing is delayed");
                    });
                });
                ui.add_space(6.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let gap = 10.0;
                let side = Rect::from_min_max(Pos2::new(full.right() - 230.0, full.top()), full.max);
                let main = Rect::from_min_max(full.min, Pos2::new(side.left() - gap, full.bottom()));
                let graph = Rect::from_min_max(main.min, Pos2::new(main.right(), main.bottom() - STRIPS_HEIGHT - gap));
                let strips = Rect::from_min_max(Pos2::new(main.left(), graph.bottom() + gap), main.max);
                let meters_rect = Rect::from_min_max(side.min, Pos2::new(side.right(), graph.bottom()));
                let globals = Rect::from_min_max(Pos2::new(side.left(), strips.top()), side.max);

                spectrum_view(ui, setter, graph, params, shared, meters, spectrum);
                level_meters(ui, meters_rect, meters, shared);
                global_controls(ui, setter, globals, params);
                let width = (strips.width() - 2.0 * gap) / BANDS as f32;
                for i in 0..BANDS {
                    let rect = Rect::from_min_size(
                        Pos2::new(strips.left() + i as f32 * (width + gap), strips.top()),
                        Vec2::new(width, strips.height()),
                    );
                    band_strip(ui, setter, rect, params, i, meters.reduction[i]);
                }
            });
        });
    }
}

/// The preset menu (ADR 0011, ADR 0016): the user presets, then the factory presets. Its name
/// shows the matching preset, or "Custom" once a knob moves. A factory preset is applied through
/// the host like any knob move.
fn preset_menu(ui: &mut egui::Ui, gui: &GuiContext, params: &MultibandParams, presets: &mut PresetMenu) {
    presets.ui(ui, params, gui, &PRESETS);
}

fn x_of(plot: Rect, freq: f32) -> f32 {
    plot.left() + display::position_of(freq) * plot.width()
}

fn freq_of(plot: Rect, x: f32) -> f32 {
    display::freq_at(((x - plot.left()) / plot.width()).clamp(0.0, 1.0))
}

fn curve_y(plot: Rect, db: f32) -> f32 {
    plot.top() + ((CURVE_TOP - db) / (CURVE_TOP - CURVE_BOTTOM)).clamp(0.0, 1.0) * plot.height()
}

fn spectrum_y(plot: Rect, db: f32) -> f32 {
    plot.top() + (db / SPECTRUM_FLOOR_DB).clamp(0.0, 1.0) * plot.height()
}

fn crossover_param(params: &MultibandParams, i: usize) -> &FloatParam {
    if i == 0 {
        &params.crossover_low
    } else {
        &params.crossover_high
    }
}

/// The spectrum before (grey) and after (blue) the compressor, each band's filter shape moved by
/// its gain reduction and makeup, and the crossovers: drag one sideways to move it, double-click
/// to reset it.
fn spectrum_view(
    ui: &mut egui::Ui,
    setter: &ParamSetter,
    rect: Rect,
    params: &MultibandParams,
    shared: &Shared,
    meters: &Meters,
    view: &mut SpectrumView,
) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.panel);
    let plot = Rect::from_min_max(rect.min + Vec2::new(34.0, 10.0), rect.max - Vec2::new(10.0, 22.0));
    painter.rect_filled(plot, 0.0, THEME.graph);
    let freqs = params.crossovers();
    let sample_rate = shared.sample_rate.load(Ordering::Relaxed);

    // The crossovers' handles.
    let (mut hovered, mut focused) = (None, None);
    for i in 0..SPLITS {
        let x = x_of(plot, freqs[i]);
        let handle = Rect::from_x_y_ranges(x - 7.0..=x + 7.0, plot.y_range());
        let id = ui.scope_id().with(("crossover", i));
        let response = ui
            .interact(handle, id, Sense::click_and_drag())
            .on_hover_text("Drag sideways to move the crossover. Double-click to reset it.");
        let param = crossover_param(params, i);
        response.widget_info(|| {
            let name = format!("{}: {}", param.name(), hz_to_string(freqs[i]));
            egui::WidgetInfo::labeled(egui::Role::Slider, true, name)
        });
        turn_with_keys(ui, setter, param, &response);
        if response.has_focus() {
            focused = Some(i);
        }
        if response.hovered() {
            hovered = Some(i);
        }
        if response.double_clicked() {
            set(setter, param, param.default_plain_value());
        } else if response.drag_started() {
            setter.begin_set_parameter(param);
            view.dragging = Some(i);
        } else if response.dragged() {
            if let Some(pos) = response.interact_pointer_pos() {
                let freq = freq_of(plot, pos.x);
                // Keep half an octave from the other crossover, as the audio does.
                let freq = if i == 0 {
                    freq.min(params.crossover_high.value() / MIN_RATIO)
                } else {
                    freq.max(params.crossover_low.value() * MIN_RATIO)
                };
                let freq = freq.clamp(crossover::MIN_FREQ, crossover::MAX_FREQ);
                setter.set_parameter(param, freq.round());
            }
        }
        if response.drag_stopped() {
            setter.end_set_parameter(param);
            view.dragging = None;
        }
    }
    if hovered.is_some() || view.dragging.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }

    // The grid: frequencies across, the curves' dB up the left.
    for decade in [10.0, 100.0, 1000.0, 10_000.0] {
        for m in 1..10 {
            let freq = decade * m as f32;
            if !(display::MIN_HZ..=display::MAX_HZ).contains(&freq) {
                continue;
            }
            let x = x_of(plot, freq);
            painter.line_segment(
                [Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())],
                Stroke::new(1.0, if m == 1 { THEME.grid } else { THEME.faint }),
            );
            if matches!(m, 1 | 2 | 5) {
                let text = if freq >= 1000.0 { format!("{}k", freq / 1000.0) } else { format!("{freq}") };
                painter.text(Pos2::new(x, plot.bottom() + 4.0), Align2::CENTER_TOP, text, FontId::proportional(10.0), THEME.dim);
            }
        }
    }
    for db in [12.0, 0.0, -12.0, -24.0, -36.0] {
        let y = curve_y(plot, db);
        painter.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            Stroke::new(1.0, if db == 0.0 { THEME.grid } else { THEME.faint }),
        );
        painter.text(
            Pos2::new(plot.left() - 5.0, y),
            Align2::RIGHT_CENTER,
            format!("{db:+.0}").replace("+0", "0"),
            FontId::proportional(10.0),
            THEME.dim,
        );
    }

    let painter = ui.painter_at(plot);
    // Each band's region, tinted, dark when it isn't heard.
    let any_solo = params.bands.iter().any(|b| b.solo.value());
    let edges = [plot.left(), x_of(plot, freqs[0]), x_of(plot, freqs[1]), plot.right()];
    for i in 0..BANDS {
        let band = &params.bands[i];
        let heard = if any_solo { band.solo.value() } else { !band.mute.value() };
        let region = Rect::from_x_y_ranges(edges[i]..=edges[i + 1], plot.y_range());
        let tint = if heard { BAND_COLORS[i].gamma_multiply(0.05) } else { Color32::from_black_alpha(120) };
        painter.rect_filled(region, 0.0, tint);
    }

    // The analyzer.
    let columns = (plot.width().max(2.0) as usize).min(600);
    view.update(shared, columns);
    let x_at = |i: usize| plot.left() + i as f32 / (columns - 1) as f32 * plot.width();
    if !view.post.is_empty() {
        let SpectrumView { pre, post, bin_hz, freqs: fs, pre_curve, post_curve, smoother, .. } = view;
        smoother.curve(pre, *bin_hz, fs, SPECTRUM_SMOOTHING, SPECTRUM_SLOPE, pre_curve);
        let points: Vec<Pos2> = pre_curve.iter().enumerate().map(|(i, &db)| Pos2::new(x_at(i), spectrum_y(plot, db))).collect();
        fill_under(&painter, &points, plot.bottom(), PRE.gamma_multiply(0.3));
        smoother.curve(post, *bin_hz, fs, SPECTRUM_SMOOTHING, SPECTRUM_SLOPE, post_curve);
        let points: Vec<Pos2> = post_curve.iter().enumerate().map(|(i, &db)| Pos2::new(x_at(i), spectrum_y(plot, db))).collect();
        fill_under(&painter, &points, plot.bottom(), THEME.accent.gamma_multiply(0.18));
        painter.add(Shape::line(points, Stroke::new(1.0, THEME.accent.gamma_multiply(0.6))));
    }

    // Each band's filter shape, moved by its gain: makeup minus the gain reduction now.
    for i in 0..BANDS {
        let band = &params.bands[i];
        let gain = if band.bypass.value() { 0.0 } else { band.makeup.value() + meters.reduction[i] };
        let points: Vec<Pos2> = (0..columns)
            .map(|c| {
                let f = display::freq_at(c as f32 / (columns - 1) as f32);
                Pos2::new(x_at(c), curve_y(plot, crossover::band_response_db(i, freqs, f, sample_rate) + gain))
            })
            .collect();
        let color = if band.bypass.value() { THEME.dim } else { BAND_COLORS[i] };
        painter.add(Shape::line(points, Stroke::new(1.5, color)));
    }

    // The crossover lines and their handles.
    for i in 0..SPLITS {
        let x = x_of(plot, freqs[i]);
        let hot = hovered == Some(i) || view.dragging == Some(i);
        let color = if hot { Color32::WHITE } else { THEME.text.gamma_multiply(0.6) };
        painter.line_segment([Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())], Stroke::new(if hot { 2.0 } else { 1.0 }, color));
        let knob = Pos2::new(x, plot.top() + 16.0);
        painter.circle_filled(knob, if hot { 8.0 } else { 7.0 }, color);
        if focused == Some(i) {
            painter.circle_stroke(knob, 11.0, Stroke::new(1.5, Color32::WHITE));
        }
        on_graph(&painter, knob + Vec2::new(0.0, 15.0), Align2::CENTER_TOP, hz_to_string(freqs[i]), 11.0, THEME.text);
    }

    // The bands' names and gain reduction in their regions.
    for i in 0..BANDS {
        let centre = (edges[i].max(plot.left()) + edges[i + 1].min(plot.right())) / 2.0;
        let gr = meters.reduction[i];
        let text = if gr > -0.05 { BAND_NAMES[i].to_uppercase() } else { format!("{}  {gr:.1}", BAND_NAMES[i].to_uppercase()) };
        on_graph(&painter, Pos2::new(centre, plot.bottom() - 8.0), Align2::CENTER_BOTTOM, text, 12.0, BAND_COLORS[i]);
    }
}

/// Text over the graph's lines, on a patch of the graph's own colour so they don't run through it.
fn on_graph(painter: &egui::Painter, at: Pos2, align: Align2, text: String, size: f32, color: Color32) {
    let galley = painter.layout_no_wrap(text, FontId::proportional(size), color);
    let place = align.anchor_size(at, galley.size());
    painter.rect_filled(place.expand2(Vec2::new(4.0, 1.0)), 3.0, THEME.graph.gamma_multiply(0.85));
    painter.galley(place.min, galley, color);
}

/// Fills from a line down to `bottom`, fading out.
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

/// Input and output peak meters.
fn level_meters(ui: &mut egui::Ui, rect: Rect, meters: &Meters, shared: &Shared) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.panel);
    let channels = shared.channels.load(Ordering::Relaxed).clamp(1, 2);
    let bars = Rect::from_min_max(rect.min + Vec2::new(16.0, 34.0), rect.max - Vec2::new(16.0, 30.0));
    let y_of_level = |db: f32| bars.bottom() - ((db - METER_MIN) / (METER_MAX - METER_MIN)).clamp(0.0, 1.0) * bars.height();
    // Room between the two for the scale.
    let (left, right) = bars.split_left_right_at_fraction(0.5);
    let level_area = |half: Rect| Rect::from_min_max(half.min + Vec2::new(5.0, 0.0), half.max - Vec2::new(10.0, 0.0));
    level_meter(&painter, &THEME, level_area(left), METER_MIN..=METER_MAX, "IN", &meters.input[..channels]);
    level_meter(&painter, &THEME, level_area(right), METER_MIN..=METER_MAX, "OUT", &meters.output[..channels]);
    for db in [-6.0, -12.0, -24.0, -48.0] {
        let y = y_of_level(db);
        painter.text(Pos2::new(rect.center().x - 6.0, y), Align2::CENTER_CENTER, format!("{db:.0}"), FontId::proportional(9.0), THEME.dim);
    }
}

fn global_controls(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &MultibandParams) {
    panel(ui.painter(), rect, THEME.panel);
    ui.painter().text(rect.left_top() + Vec2::new(12.0, 8.0), Align2::LEFT_TOP, "GLOBAL", FontId::proportional(12.0), THEME.label);
    let input = (&params.input, "INPUT", "Gain before the crossover, to drive the bands harder or softer");
    let output = (&params.output, "OUTPUT", "Gain after everything else");
    let mix = (&params.mix, "MIX", "The compressed sound against the dry one, for parallel compression. The dry sound gets the crossover's phase shift, so the two blend without comb filtering");
    let link =
        (&params.link, "STEREO LINK", "At 100 % both channels get the same gain reduction in each band, so the stereo image holds still");
    let knobs: [(&FloatParam, &str, &str); 4] = [output, mix, input, link];
    let cell = Vec2::new(rect.width() / 2.0, 88.0);
    for (i, (param, label, hover)) in knobs.into_iter().enumerate() {
        let area = Rect::from_min_size(Pos2::new(rect.left() + cell.x * (i % 2) as f32, rect.top() + 30.0 + cell.y * (i / 2) as f32), cell);
        Knob::new(param, label).hover(hover).from_zero().show(ui, setter, &THEME, area);
    }
    let row = Rect::from_min_max(Pos2::new(rect.left() + 12.0, rect.bottom() - 36.0), rect.max - Vec2::new(12.0, 8.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(row));
    let ui = &mut child;
    let detection = params.detection.value();
    let hover = "Peak reacts to every peak. RMS follows the average level, gentler on the low band";
    ui.horizontal(|ui| {
        ui.add_sized([64.0, 22.0], egui::Label::new(RichText::new("Detection").color(THEME.text))).on_hover_text(hover);
        for (text, value) in [("PEAK", DetectionParam::Peak), ("RMS", DetectionParam::Rms)] {
            let selected = detection == value;
            if choice(ui, selected, text, hover, 60.0).clicked() && !selected {
                set(setter, &params.detection, value);
            }
        }
    });
}

/// One band: its solo, mute and bypass, its gain reduction meter and its knobs: how hard
/// it compresses and how loud it comes back, then how it moves.
fn band_strip(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &MultibandParams, index: usize, reduction: f32) {
    let band: &BandParams = &params.bands[index];
    let color = BAND_COLORS[index];
    let painter = ui.painter().clone();
    panel(&painter, rect, THEME.panel);
    painter.rect_filled(Rect::from_min_size(rect.min, Vec2::new(rect.width(), 3.0)), 2.0, color);
    let freqs = params.crossovers();
    let range = match index {
        0 => format!("below {}", hz_to_string(freqs[0])),
        1 => format!("{} – {}", hz_to_string(freqs[0]), hz_to_string(freqs[1])),
        _ => format!("above {}", hz_to_string(freqs[1])),
    };
    painter.text(
        rect.left_top() + Vec2::new(12.0, 10.0),
        Align2::LEFT_TOP,
        BAND_NAMES[index].to_uppercase(),
        FontId::proportional(14.0),
        color,
    );
    painter.text(rect.left_top() + Vec2::new(12.0, 28.0), Align2::LEFT_TOP, range, FontId::proportional(11.0), THEME.label);

    // Solo, mute and bypass, top right.
    let buttons = Rect::from_min_max(Pos2::new(rect.right() - 118.0, rect.top() + 10.0), Pos2::new(rect.right() - 8.0, rect.top() + 34.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(buttons));
    child.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let toggles: [(&BoolParam, &str, &str, Color32); 3] = [
            (&band.solo, "S", "Solo: hear only the soloed bands (the Mix knob is ignored while one is)", THEME.warn),
            (&band.mute, "M", "Mute: leave this band out of the compressed sound", THEME.clip),
            (&band.bypass, "B", "Bypass: pass this band without compression or makeup", THEME.accent),
        ];
        for (param, text, hover, on_color) in toggles {
            let on = param.value();
            let button = egui::Button::new(RichText::new(text).strong().color(if on { Color32::BLACK } else { THEME.text }))
                .fill(if on { on_color } else { THEME.graph })
                .min_size(Vec2::new(32.0, 22.0));
            let response = ui.add(button).on_hover_text(hover);
            // "S" alone says nothing to a screen reader.
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, param.name()));
            if response.clicked() {
                set(setter, param, !on);
            }
        }
    });

    // The gain reduction meter down the left.
    let meter = Rect::from_min_max(Pos2::new(rect.left() + 12.0, rect.top() + 66.0), Pos2::new(rect.left() + 26.0, rect.bottom() - 30.0));
    painter.rect_filled(meter, 2.0, THEME.graph);
    let depth = (-reduction).clamp(0.0, REDUCTION_RANGE) / REDUCTION_RANGE * meter.height();
    painter.rect_filled(Rect::from_min_max(meter.min, Pos2::new(meter.right(), meter.top() + depth)), 2.0, REDUCTION);
    for db in [6.0, 12.0, 18.0] {
        let y = meter.top() + db / REDUCTION_RANGE * meter.height();
        painter.line_segment([Pos2::new(meter.right(), y), Pos2::new(meter.right() + 4.0, y)], Stroke::new(1.0, THEME.dim));
    }
    let text = if reduction > -0.05 { "0.0".to_owned() } else { format!("{reduction:.1}") };
    painter.text(
        Pos2::new(meter.center().x + 4.0, rect.bottom() - 10.0),
        Align2::CENTER_BOTTOM,
        text,
        FontId::proportional(11.0),
        REDUCTION,
    );
    painter.text(Pos2::new(meter.center().x, meter.top() - 4.0), Align2::CENTER_BOTTOM, "GR", FontId::proportional(10.0), THEME.label);

    let enabled = !band.bypass.value();
    let threshold = (&band.threshold, "THRESHOLD", "The level where this band starts compressing");
    let ratio = (&band.ratio, "RATIO", "How much this band's level over the threshold is turned down. ∞:1 holds it at the threshold");
    let makeup = (&band.makeup, "MAKEUP", "Gain after this band's compression");
    let attack = (&band.attack, "ATTACK", "How fast the gain reduction starts");
    let release = (&band.release, "RELEASE", "How fast the gain reduction lets go");
    let knee = (&band.knee, "KNEE", "How gradually compression starts around the threshold. 0 dB is a hard knee");
    let knobs: [(&FloatParam, &str, &str); 6] = [threshold, ratio, makeup, attack, release, knee];
    let auto = band.auto_release.value();
    let area = Rect::from_min_max(Pos2::new(meter.right() + 8.0, rect.top() + 54.0), rect.max - Vec2::new(4.0, 6.0));
    let rows = knobs.len().div_ceil(3);
    let cell = Vec2::new(area.width() / 3.0, area.height() / rows as f32);
    for (i, (param, label, hover)) in knobs.into_iter().enumerate() {
        let mut cell_rect =
            Rect::from_min_size(Pos2::new(area.left() + cell.x * (i % 3) as f32, area.top() + cell.y * (i / 3) as f32), cell);
        if i >= 3 {
            // The second row makes room for the AUTO switch between Release and Knee.
            let width = (area.width() - AUTO_WIDTH) / 3.0;
            let left = area.left() + width * (i - 3) as f32 + if label == "KNEE" { AUTO_WIDTH } else { 0.0 };
            cell_rect = Rect::from_min_size(Pos2::new(left, cell_rect.top()), Vec2::new(width, cell.y));
        }
        let active = enabled && !(label == "RELEASE" && auto);
        Knob::new(param, label).hover(hover).from_zero().active(active).color(color).show(ui, setter, &THEME, cell_rect);
        if label == "RELEASE" {
            let knob = cell_rect.center_top() + Vec2::splat(KNOB_SIZE / 2.0);
            let place = Rect::from_min_size(knob + Vec2::new(4.0, -11.0), Vec2::new(AUTO_WIDTH + 4.0, 22.0));
            let mut child = ui.new_child(egui::UiBuilder::new().id_salt(band.auto_release.name()).max_rect(place));
            child.spacing_mut().button_padding.x = 3.0;
            let hover = "Recovers fast from short peaks and slowly from long stretches of compression, instead of the Release knob";
            let response = toggle(&mut child, setter, &THEME, &band.auto_release, "AUTO", hover, THEME.accent);
            // "AUTO" alone doesn't say of which band.
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, auto, band.auto_release.name()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::multiband::MultibandCompressor;
    use crate::spectrum::SpectrumAnalyzer;
    use look::headless::Headless;

    /// One sample of a drum loop at 120 BPM and 48 kHz, over a little noise.
    fn drums(i: usize) -> f32 {
        let t = i as f32 / 48_000.0;
        let since = |every: f32, offset: f32| (t - offset).rem_euclid(every);
        let mut hash = (i as u32).wrapping_mul(0x9E37_79B1);
        hash = (hash ^ (hash >> 15)).wrapping_mul(0x85EB_CA77);
        let noise = (hash ^ (hash >> 13)) as i32 as f32 / 2_147_483_648.0;
        let (kick, snare, hat) = (since(0.5, 0.0), since(1.0, 0.5), since(0.25, 0.0));
        let body = (std::f32::consts::TAU * (50.0 * kick + 4.0 * (1.0 - (-30.0 * kick).exp()))).sin() * (-9.0 * kick).exp();
        0.4 * body + noise * (0.2 * (-18.0 * snare).exp() + 0.12 * (-60.0 * hat).exp() + 0.002)
    }

    /// Applies a factory preset, the way a host does.
    fn load(params: &impl Params, name: &str) {
        let preset = PRESETS.iter().find(|p| p.name == name).unwrap();
        for (ptr, value) in preset.targets(params, &KEPT) {
            // SAFETY: the parameters outlive the call, and nothing else reads them meanwhile.
            unsafe { ptr._internal_set_normalized_value(value) };
        }
        for (_, ptr, _) in params.param_map() {
            // SAFETY: as above.
            unsafe { ptr._internal_update_smoother(48_000.0, true) };
        }
    }

    /// Plays the drum loop until just after a hit, and keeps what the display shows of it.
    fn play(plugin: &mut crate::OpenMultibandCompressor) {
        let (params, shared) = (plugin.params.clone(), plugin.shared.clone());
        let mut compressor = MultibandCompressor::new(48_000.0);
        let mut analyzers = [SpectrumAnalyzer::new(48_000.0), SpectrumAnalyzer::new(48_000.0)];
        {
            let mut frame = shared.spectrum.lock().unwrap();
            frame.pre = vec![0.0; analyzers[0].max_bins()];
            frame.post = frame.pre.clone();
        }
        let db = |x: f32| 20.0 * x.abs().max(1e-6).log10();
        for x in (0..73_500).map(drums) {
            compressor.set(&params.next_settings());
            let mut out = [0.0; 2];
            let reduction = compressor.process(&[x, x], &mut out).gain_reduction_db;
            analyzers[0].push(x, crate::ANALYZER_AVERAGING);
            analyzers[1].push(out[0], crate::ANALYZER_AVERAGING);
            for c in 0..2 {
                shared.input_peak[c].fetch_max(db(x), Ordering::Relaxed);
                shared.output_peak[c].fetch_max(db(out[c]), Ordering::Relaxed);
            }
            for (shown, now) in shared.gain_reduction.iter().zip(reduction) {
                shown.fetch_min(now, Ordering::Relaxed);
            }
        }
        let [pre, post] = analyzers;
        (plugin.pre, plugin.post) = (Some(pre), Some(post));
        plugin.publish_spectrum();
    }

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, picture) in [(MIN_SIZE, "multiband-compressor-smallest"), (WINDOW_SIZE, "multiband-compressor")] {
            let mut plugin = crate::OpenMultibandCompressor::default();
            load(&*plugin.params, "Drum Bus Punch");
            let mut editor = MultibandEditor::new(plugin.params.clone(), plugin.shared.clone());
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            editor.gui = Some(window.gui());
            window.frame(vec![], |ui| editor.draw(ui));
            play(&mut plugin);
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
            // SAFETY: the parameters outlive the call, and nothing else reads them meanwhile.
            unsafe { plugin.params.bands[0].auto_release.as_ptr()._internal_set_normalized_value(1.0) };
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(&format!("{picture}-auto"));
            assert!(window.crowded().is_empty(), "{picture}: {}", window.crowded().join(", "));
            let names = window.tab_through(|ui| editor.draw(ui));
            for control in [
                "Low/Mid Crossover",
                "Mid/High Crossover",
                "Low Solo",
                "Mid Mute",
                "High Bypass",
                "Low Auto release",
                "High Auto release",
                "THRESHOLD: ",
                "RATIO: ",
                "MAKEUP: ",
                "ATTACK: ",
                "RELEASE: ",
                "KNEE: ",
                "OUTPUT: ",
                "MIX: ",
                "INPUT: ",
                "STEREO LINK: ",
            ] {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }
}
