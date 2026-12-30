use crate::compressor::auto_makeup_db;
use crate::dynamics::detector::Detection;
use crate::dynamics::FLOOR_DB;
use crate::presets::{KEPT, PRESETS};
use crate::{CharacterParam, CompressorParams, DetectionParam, OpenCompressor, Shared, GRAPH_LENGTH};
use egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};
use look::{choice, level_meter, panel, panel_title, set, title, toggle, turn_with_keys, Knob, Theme, BLUE, KNOB_SIZE};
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
const WAVE: Color32 = Color32::from_rgb(120, 132, 148);

/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-compressor", name: "OpenCompressor", version: env!("CARGO_PKG_VERSION") };
const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(980.0, 600.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(900.0, 560.0);

/// The level meters' range, in dB.
const METER_MIN: f32 = -60.0;
const METER_MAX: f32 = 6.0;
/// The gain reduction meter's and graph's depth, in dB.
const REDUCTION_RANGE: f32 = 24.0;
/// The transfer curve's range, in dB, on both axes.
const CURVE_MIN: f32 = -60.0;
/// How fast the meters fall, in dB per second.
const FALL_DB_PER_SECOND: f32 = 30.0;

pub type Editor = EguiEditor<CompressorEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<CompressorParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        CompressorEditor::new(params, shared),
    )
}

/// The meters as drawn: they jump up to a new peak and fall back slowly.
struct Meters {
    input: [f32; 2],
    output: [f32; 2],
    reduction: f32,
    last: Option<Instant>,
}

impl Default for Meters {
    fn default() -> Self {
        Self { input: [FLOOR_DB; 2], output: [FLOOR_DB; 2], reduction: 0.0, last: None }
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
        self.reduction = (self.reduction + fall).min(take(&shared.gain_reduction, 0.0)).min(0.0);
    }
}

pub struct CompressorEditor {
    params: Arc<CompressorParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    meters: Meters,
    /// The preset menu, with the user presets (ADR 0015).
    presets: PresetMenu,
    /// The opt-in update check (ADR 0019).
    updates: Updates,
}

impl NiceEguiApp for CompressorEditor {
    fn build(
        &mut self,
        ctx: egui::Context,
        gui: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        THEME.apply(&ctx);
        self.gui = Some(gui);
        self.presets.refresh();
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

impl CompressorEditor {
    fn new(params: Arc<CompressorParams>, shared: Arc<Shared>) -> Self {
        Self {
            presets: PresetMenu::new(OpenCompressor::NAME, OpenCompressor::CLAP_ID, &KEPT, params.user_preset.clone()),
            params,
            shared,
            updates: Updates::new(PRODUCT),
            gui: None,
            meters: Meters::default(),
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
                // The kind of compressor, the knobs you reach for, then the row that sets what it listens to.
                let detector_rect = Rect::from_min_max(Pos2::new(full.left(), full.bottom() - 62.0), full.max);
                let knobs_bottom = detector_rect.top() - 8.0;
                let bottom = Rect::from_min_max(Pos2::new(full.left(), knobs_bottom - 98.0), Pos2::new(full.right(), knobs_bottom));
                let kind = Rect::from_min_max(Pos2::new(full.left(), bottom.top() - 50.0), Pos2::new(full.right(), bottom.top() - 8.0));
                let top = Rect::from_min_max(full.min, Pos2::new(full.right(), kind.top() - gap));
                let curve_rect = Rect::from_min_size(top.min, Vec2::splat(top.height()));
                let meters_rect = Rect::from_min_max(Pos2::new(top.right() - 190.0, top.top()), top.max);
                let graph_rect =
                    Rect::from_min_max(Pos2::new(curve_rect.right() + gap, top.top()), Pos2::new(meters_rect.left() - gap, top.bottom()));

                transfer_curve(ui, setter, curve_rect, params, shared);
                history_graph(ui, graph_rect, shared);
                status(ui, graph_rect, params, shared);
                level_meters(ui, meters_rect, meters, shared);
                character(ui, setter, kind, params);
                knobs(ui, setter, bottom, params);
                detector(ui, setter, detector_rect, params, shared);
            });
        });
    }
}

fn top_bar(
    ui: &mut egui::Ui,
    gui: &GuiContext,
    params: &CompressorParams,
    shared: &Shared,
    presets: &mut PresetMenu,
    updates: &mut Updates,
) {
    ui.horizontal(|ui| {
        title(ui, &THEME, "OPEN COMPRESSOR");
        ui.add_space(16.0);
        presets.ui(ui, params, gui, &PRESETS);
        updates.menu(ui);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let latency_ms = shared.latency_seconds.load(Ordering::Relaxed) * 1000.0;
            let latency = if latency_ms > 0.0 { format!("Latency {latency_ms:.1} ms") } else { "No latency".to_owned() };
            ui.label(RichText::new(latency).color(THEME.label))
                .on_hover_text("Lookahead delays the sound, and your host delays the other tracks to match.");
        });
    });
}

/// What needs saying about the sound or the host, along the bottom of the graph, where there's
/// room for it at any window size.
fn status(ui: &mut egui::Ui, graph: Rect, params: &CompressorParams, shared: &Shared) {
    let mut lines = Vec::new();
    if shared.lookahead_pending.load(Ordering::Relaxed) {
        lines.push((
            "Lookahead: restart pending",
            THEME.negative,
            "The new Lookahead takes effect when the host restarts the plugin. If it doesn't by itself, turn the plugin off and on again.",
        ));
    }
    if params.sidechain.value() {
        let (text, color) = if shared.sidechain_connected.load(Ordering::Relaxed) {
            ("Sidechain: external", THEME.accent)
        } else {
            ("Sidechain: external (nothing routed yet)", THEME.negative)
        };
        lines.push((text, color, "Route a track to this plugin's sidechain input in your host"));
    }
    for (i, (text, color, hover)) in lines.into_iter().enumerate() {
        let line =
            Rect::from_min_size(graph.left_bottom() + Vec2::new(44.0, -34.0 - 18.0 * i as f32), Vec2::new(graph.width() - 56.0, 18.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(line));
        child.label(RichText::new(text).color(color).background_color(THEME.graph)).on_hover_text(hover);
    }
}

/// The static curve, input level across and output level up, with the detector's level as a
/// dot on it. Drag up or down on it to move the threshold, double-click to reset it.
fn transfer_curve(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &CompressorParams, shared: &Shared) {
    let id = ui.scope_id().with("curve");
    let response =
        ui.interact(rect, id, Sense::click_and_drag()).on_hover_text("Drag up or down to move the threshold. Double-click to reset it.");
    let threshold = &params.threshold;
    if response.double_clicked() {
        set(setter, threshold, threshold.default_plain_value());
    } else if response.drag_started() {
        setter.begin_set_parameter(threshold);
        ui.data_mut(|d| d.insert_temp(id, threshold.value()));
    } else if response.dragged() {
        let value = ui.data_mut(|d| {
            let value = d.get_temp_mut_or(id, threshold.value());
            *value = (*value - response.drag_delta().y * -CURVE_MIN / rect.height()).clamp(-60.0, 0.0);
            *value
        });
        setter.set_parameter(threshold, (value * 10.0).round() / 10.0);
    }
    if response.drag_stopped() {
        setter.end_set_parameter(threshold);
    }

    response.widget_info(|| egui::WidgetInfo::slider(true, threshold.value() as f64, "Threshold, on the transfer curve"));
    turn_with_keys(ui, setter, threshold, &response);
    if response.has_focus() {
        ui.painter().rect_stroke(rect.shrink(2.0), 6.0, Stroke::new(1.5, Color32::WHITE), egui::StrokeKind::Outside);
    }

    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.graph);
    let plot = Rect::from_min_max(rect.min + Vec2::new(34.0, 12.0), rect.max - Vec2::new(12.0, 30.0));
    let x_of = |db: f32| plot.left() + (db - CURVE_MIN) / -CURVE_MIN * plot.width();
    let y_of = |db: f32| plot.bottom() - (db.max(CURVE_MIN) - CURVE_MIN) / -CURVE_MIN * plot.height();
    for db in (-60..=0).step_by(12).map(|d| d as f32) {
        painter.line_segment([Pos2::new(x_of(db), plot.top()), Pos2::new(x_of(db), plot.bottom())], Stroke::new(1.0, THEME.faint));
        painter.line_segment([Pos2::new(plot.left(), y_of(db)), Pos2::new(plot.right(), y_of(db))], Stroke::new(1.0, THEME.faint));
        painter.text(
            Pos2::new(plot.left() - 6.0, y_of(db)),
            Align2::RIGHT_CENTER,
            format!("{db:.0}"),
            FontId::proportional(10.0),
            THEME.dim,
        );
        painter.text(
            Pos2::new(x_of(db), plot.bottom() + 4.0),
            Align2::CENTER_TOP,
            format!("{db:.0}"),
            FontId::proportional(10.0),
            THEME.dim,
        );
    }
    // Unity, for comparison.
    painter.line_segment([Pos2::new(x_of(CURVE_MIN), y_of(CURVE_MIN)), Pos2::new(x_of(0.0), y_of(0.0))], Stroke::new(1.0, THEME.grid));

    let curve = params.curve();
    // Compression lowers the threshold the knob sets.
    let threshold_db = params.settings().applied_threshold_db();
    let tx = x_of(threshold_db.max(CURVE_MIN));
    painter.line_segment([Pos2::new(tx, plot.top()), Pos2::new(tx, plot.bottom())], Stroke::new(1.0, THEME.accent.gamma_multiply(0.35)));
    let (knee_start, knee_end) = curve.knee();
    if knee_end > knee_start {
        let within = |db: f32| x_of(db.clamp(CURVE_MIN, 0.0));
        let knee = Rect::from_x_y_ranges(within(knee_start)..=within(knee_end), plot.y_range());
        painter.rect_filled(knee, 0.0, THEME.accent.gamma_multiply(0.06));
    }
    let points: Vec<Pos2> = (0..=240)
        .map(|i| {
            let x = CURVE_MIN + -CURVE_MIN * i as f32 / 240.0;
            Pos2::new(x_of(x), y_of(curve.output_level(x)))
        })
        .collect();
    painter.add(Shape::line(points, Stroke::new(2.5, THEME.accent)));

    let level = shared.level.load(Ordering::Relaxed);
    if level > CURVE_MIN {
        let x = level.min(0.0);
        let dot = Pos2::new(x_of(x), y_of(curve.output_level(x)));
        let color = if curve.gain_reduction(x) < -0.1 { THEME.negative } else { THEME.level };
        painter.circle_filled(dot, 5.0, color);
    }

    painter.text(rect.left_top() + Vec2::new(42.0, 16.0), Align2::LEFT_TOP, "TRANSFER", FontId::proportional(12.0), THEME.label);
    painter.text(
        rect.left_top() + Vec2::new(42.0, 32.0),
        Align2::LEFT_TOP,
        format!("{threshold_db:.1} dB  {}", params.ratio),
        FontId::proportional(12.0),
        THEME.text,
    );
    painter.text(rect.center_bottom() + Vec2::new(10.0, -4.0), Align2::CENTER_BOTTOM, "input dB", FontId::proportional(10.0), THEME.dim);
}

/// The last four seconds: the input's level in grey behind, the gain reduction in orange
/// hanging from the top.
fn history_graph(ui: &mut egui::Ui, rect: Rect, shared: &Shared) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.graph);
    let plot = Rect::from_min_max(rect.min + Vec2::new(36.0, 28.0), rect.max - Vec2::new(12.0, 12.0));
    let head = shared.graph_head.load(Ordering::Relaxed);
    let point = |ring: &[AtomicF32], i: usize| ring[(head + i) % GRAPH_LENGTH].load(Ordering::Relaxed);
    let x_of = |i: usize| plot.left() + plot.width() * i as f32 / (GRAPH_LENGTH - 1) as f32;
    let y_of_reduction = |db: f32| plot.top() + (-db).clamp(0.0, REDUCTION_RANGE) / REDUCTION_RANGE * plot.height();

    for db in [0.0, -6.0, -12.0, -18.0, -24.0] {
        let y = y_of_reduction(db);
        painter.line_segment([Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], Stroke::new(1.0, THEME.faint));
        painter.text(Pos2::new(plot.left() - 6.0, y), Align2::RIGHT_CENTER, format!("{db:.0}"), FontId::proportional(10.0), THEME.dim);
    }

    // The input level, -60 to 0 dB from the bottom up.
    for i in 0..GRAPH_LENGTH {
        let db = point(&shared.graph_input, i);
        if db <= METER_MIN {
            continue;
        }
        let height = ((db - METER_MIN) / -METER_MIN).clamp(0.0, 1.0) * plot.height();
        let x = x_of(i);
        painter
            .line_segment([Pos2::new(x, plot.bottom()), Pos2::new(x, plot.bottom() - height)], Stroke::new(1.5, WAVE.gamma_multiply(0.35)));
    }

    // The gain reduction, filled down from 0 dB.
    let mut line: Vec<Pos2> = Vec::with_capacity(GRAPH_LENGTH);
    for i in 0..GRAPH_LENGTH {
        let p = Pos2::new(x_of(i), y_of_reduction(point(&shared.graph_reduction, i)));
        painter.line_segment([Pos2::new(p.x, plot.top()), p], Stroke::new(1.5, THEME.negative.gamma_multiply(0.25)));
        line.push(p);
    }
    painter.add(Shape::line(line, Stroke::new(2.0, THEME.negative)));

    painter.text(rect.left_top() + Vec2::new(12.0, 8.0), Align2::LEFT_TOP, "GAIN REDUCTION", FontId::proportional(12.0), THEME.label);
    painter.text(rect.right_top() + Vec2::new(-12.0, 8.0), Align2::RIGHT_TOP, "last 4 seconds", FontId::proportional(12.0), THEME.dim);
}

/// Input and output peak meters on either side of the gain reduction meter.
fn level_meters(ui: &mut egui::Ui, rect: Rect, meters: &Meters, shared: &Shared) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.panel);
    let channels = shared.channels.load(Ordering::Relaxed).clamp(1, 2);
    let bars = Rect::from_min_max(rect.min + Vec2::new(12.0, 34.0), rect.max - Vec2::new(12.0, 30.0));
    let column = bars.width() / 3.0;
    let column_at = |index: f32| Rect::from_min_size(Pos2::new(bars.left() + column * index, bars.top()), Vec2::new(column, bars.height()));
    // A little narrower than its column, to stand clear of the gain reduction's marks.
    let level_area = |index: f32| column_at(index).with_max_x(column_at(index).right() - 6.0);
    level_meter(&painter, &THEME, level_area(0.0), METER_MIN..=METER_MAX, "IN", &meters.input[..channels]);
    level_meter(&painter, &THEME, level_area(2.0), METER_MIN..=METER_MAX, "OUT", &meters.output[..channels]);

    // Gain reduction, from the top down.
    let area = column_at(1.0);
    let bar = Rect::from_center_size(area.center(), Vec2::new(column - 26.0, area.height()));
    painter.rect_filled(bar, 2.0, THEME.graph);
    let depth = (-meters.reduction).clamp(0.0, REDUCTION_RANGE) / REDUCTION_RANGE * bar.height();
    painter.rect_filled(Rect::from_min_max(bar.min, Pos2::new(bar.right(), bar.top() + depth)), 2.0, THEME.negative);
    for db in [6.0, 12.0, 18.0] {
        let y = bar.top() + db / REDUCTION_RANGE * bar.height();
        painter.line_segment([Pos2::new(bar.left() - 4.0, y), Pos2::new(bar.left(), y)], Stroke::new(1.0, THEME.dim));
    }
    painter.text(area.center_top() - Vec2::new(0.0, 20.0), Align2::CENTER_TOP, "GR", FontId::proportional(12.0), THEME.label);
    let text = if meters.reduction > -0.05 { "0.0".to_owned() } else { format!("{:.1}", meters.reduction) };
    painter.text(area.center_bottom() + Vec2::new(0.0, 6.0), Align2::CENTER_TOP, text, FontId::proportional(12.0), THEME.negative);
}

/// The kinds of compressor, with what each does to the sound (ADR 0023).
const CHARACTERS: [(CharacterParam, &str, &str); 5] = [
    (CharacterParam::Clean, "CLEAN", "Measures the input and turns it down exactly as the knobs say. Its saturation is odd harmonics only"),
    (
        CharacterParam::Optical,
        "OPTICAL",
        "Soft and smooth. Half of the compression lets go at once and the rest lingers, longer the longer it compressed. Good on voices and bass",
    ),
    (
        CharacterParam::Fet,
        "FET",
        "Firm and gritty, and at its best with an attack under a millisecond. Lets go fast after a hit and slower after a held note. Good on drums",
    ),
    (
        CharacterParam::Vca,
        "VCA",
        "Tight and punchy. Attacks big jumps faster than small ones and recovers a steady number of dB each second. The cleanest saturation",
    ),
    (
        CharacterParam::Valve,
        "VALVE",
        "Barely compresses at first, and harder the louder it gets. Its release slows down under long compression. Warm, even harmonics. Good on a mix",
    ),
];

/// The kind of compressor, and how much of its harmonics.
fn character(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &CompressorParams) {
    panel(ui.painter(), rect, THEME.panel);
    let row = rect.shrink2(Vec2::new(12.0, 5.0));
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt("character").max_rect(row).layout(layout));
    child.spacing_mut().item_spacing.x = 4.0;
    child.label(RichText::new("CHARACTER").size(12.0).color(THEME.label));
    child.add_space(12.0);
    for (value, text, hover) in CHARACTERS {
        let selected = params.character.value() == value;
        let response = choice(&mut child, selected, text, hover, 84.0);
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, format!("Character: {text}")));
        if response.clicked() && !selected {
            set(setter, &params.character, value);
        }
    }
    child.add_space(24.0);
    let (area, _) = child.allocate_exact_size(Vec2::new(150.0, 32.0), Sense::hover());
    let hover = "The harmonics of this kind of compressor, after the gain reduction. 0 % adds none";
    Knob::new(&params.saturation, "SATURATION").hover(hover).beside().show(&mut child, setter, &THEME, area);
}

/// The controls most mixes need: the one that compresses more, then the curve, the timing and
/// the level. An AUTO switch sits beside the knob it takes over.
fn knobs(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &CompressorParams) {
    panel(ui.painter(), rect, THEME.panel);
    let auto_release = params.auto_release.value();
    let auto_makeup = params.auto_makeup.value();
    let makeup_hover = if auto_makeup {
        format!("Auto makeup is on: {:+.1} dB, half the gain reduction at 0 dBFS", auto_makeup_db(&params.settings().plain_curve()))
    } else {
        "Gain after compression, to bring the level back up".to_owned()
    };
    let knobs: [(&FloatParam, &str, &str, bool); 8] = [
        (
            &params.compression,
            "COMPRESSION",
            "Compresses more while the loudness stays about the same: it lowers the threshold by up to 30 dB and makes up the difference",
            true,
        ),
        (&params.threshold, "THRESHOLD", "The level where compression starts", true),
        (
            &params.ratio,
            "RATIO",
            "How much the level over the threshold is turned down. 4:1 lets 1 dB through for every 4 dB over; ∞:1 holds it at the threshold",
            true,
        ),
        (&params.knee, "KNEE", "How gradually compression starts around the threshold. 0 dB is a hard knee", true),
        (&params.attack, "ATTACK", "How fast the gain reduction starts. Slower attacks let the start of each hit through", true),
        (&params.release, "RELEASE", "How fast the gain reduction lets go. Auto release adapts it to the material", !auto_release),
        (&params.makeup, "MAKEUP", makeup_hover.as_str(), !auto_makeup),
        (&params.mix, "MIX", "The compressed sound against the dry one, for parallel compression", true),
    ];
    // Release and makeup are wider, with room for their AUTO switch after the knob.
    let auto_width = 40.0;
    let cell = Vec2::new((rect.width() - 2.0 * auto_width) / knobs.len() as f32, rect.height() - 20.0);
    let area = |i: usize| {
        let autos = i.clamp(5, 7) - 5;
        Rect::from_min_size(rect.min + Vec2::new(cell.x * i as f32 + auto_width * autos as f32, 10.0), cell)
    };
    for (i, (param, label, hover, enabled)) in knobs.into_iter().enumerate() {
        Knob::new(param, label).hover(hover).from_zero().active(enabled).show(ui, setter, &THEME, area(i));
    }
    // The one knob, the curve, the timing and the level, told apart by a line.
    for i in [1, 4, 6] {
        let x = area(i).left();
        ui.painter().line_segment([Pos2::new(x, rect.top() + 12.0), Pos2::new(x, rect.bottom() - 12.0)], Stroke::new(1.0, THEME.grid));
    }
    let autos = [
        (
            5,
            &params.auto_release,
            "Recovers fast from short peaks and slowly from long stretches of compression, instead of the Release knob",
        ),
        (6, &params.auto_makeup, "Sets the makeup gain from the threshold and ratio, instead of the Makeup knob"),
    ];
    for (i, param, hover) in autos {
        let knob = area(i).center_top() + Vec2::new(KNOB_SIZE / 2.0, KNOB_SIZE / 2.0);
        let place = Rect::from_min_size(knob + Vec2::new(6.0, -11.0), Vec2::new(auto_width + 10.0, 22.0));
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt(param.name()).max_rect(place));
        child.spacing_mut().button_padding.x = 3.0;
        named_toggle(&mut child, setter, param, "AUTO", hover);
    }
}

/// What the compressor listens to and how it measures it: set once for a sound, so it's one
/// quieter row.
fn detector(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &CompressorParams, shared: &Shared) {
    panel(ui.painter(), rect, THEME.panel);
    let halves = rect.split_left_right_at_fraction(0.5);
    let row = |half: Rect| Rect::from_min_max(half.min + Vec2::new(12.0, 25.0), half.max - Vec2::new(8.0, 5.0));
    let row_ui = |ui: &mut egui::Ui, half: Rect, name: &str| {
        let layout = egui::Layout::left_to_right(egui::Align::Center);
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt(name).max_rect(row(half)).layout(layout));
        child.spacing_mut().item_spacing.x = 4.0;
        child
    };
    let knob = |ui: &mut egui::Ui, param: &FloatParam, label: &str, hover: &str, active: bool| {
        let (area, _) = ui.allocate_exact_size(Vec2::new(128.0, 32.0), Sense::hover());
        Knob::new(param, label).hover(hover).active(active).beside().show(ui, setter, &THEME, area);
    };

    panel_title(ui.painter(), &THEME, halves.0, "DETECTOR");
    let mut child = row_ui(ui, halves.0, "detector");
    // Most characters bring a detector of their own: it's the one lit, and the choice does nothing.
    let applied = params.settings().applied_detection();
    let free = params.character.value().character().profile().detection.is_none();
    let hover = if free {
        "Peak reacts to every peak. RMS follows the average level, which is gentler on drums and smoother on a mix"
    } else {
        "This character always uses the detector that is lit. Clean lets you choose"
    };
    for (text, value, detection) in [("PEAK", DetectionParam::Peak, Detection::Peak), ("RMS", DetectionParam::Rms, Detection::Rms)] {
        let selected = applied == detection;
        let response = child.add_enabled_ui(free, |ui| choice(ui, selected, text, hover, 50.0)).inner.on_disabled_hover_text(hover);
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, free, selected, format!("Detection: {text}")));
        if response.clicked() && !selected {
            set(setter, &params.detection, value);
        }
    }
    child.add_space(12.0);
    let hover =
        "At 100 % both channels get the same gain reduction, so the stereo image holds still. Lower lets each side compress on its own";
    knob(&mut child, &params.link, "STEREO LINK", hover, true);
    child.add_space(12.0);
    let hover = "Delays the sound so the compressor can react before a peak arrives. Adds this much latency";
    knob(&mut child, &params.lookahead, "LOOKAHEAD", hover, true);

    let x = halves.1.left();
    ui.painter().line_segment([Pos2::new(x, rect.top() + 12.0), Pos2::new(x, rect.bottom() - 12.0)], Stroke::new(1.0, THEME.grid));
    panel_title(ui.painter(), &THEME, halves.1, "SIDECHAIN");
    let mut child = row_ui(ui, halves.1, "sidechain");
    let hover = if shared.sidechain_connected.load(Ordering::Relaxed) {
        "What drives the compressor: its own input, or the sidechain input your host routes to it"
    } else {
        "What drives the compressor: its own input, or the sidechain input. Route a track to the sidechain in your host"
    };
    for (text, external) in [("INT", false), ("EXT", true)] {
        let selected = params.sidechain.value() == external;
        let response = choice(&mut child, selected, text, hover, 44.0);
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, format!("Sidechain: {text}")));
        if response.clicked() && !selected {
            set(setter, &params.sidechain, external);
        }
    }
    child.add_space(12.0);
    named_toggle(
        &mut child,
        setter,
        &params.sidechain_hpf,
        "FILTER",
        "A high-pass filter on the sidechain, so the bass doesn't drive the compressor",
    );
    child.add_space(4.0);
    let hover = "The sidechain filter's cutoff, so the bass doesn't pump the compressor. Turn on FILTER to use it";
    knob(&mut child, &params.sidechain_hpf_freq, "LOW CUT", hover, params.sidechain_hpf.value());
    let hover = "Hear the sidechain, after its filter, instead of the output";
    // Amber, since it replaces the sound.
    let response = toggle(&mut child, setter, &THEME, &params.listen, "LISTEN", hover, THEME.warn);
    name_switch(&response, &params.listen);
}

/// A switch that a screen reader hears by its parameter's whole name, such as "Auto release".
fn named_toggle(ui: &mut egui::Ui, setter: &ParamSetter, param: &BoolParam, text: &str, hover: &str) {
    let response = toggle(ui, setter, &THEME, param, text, hover, THEME.accent);
    name_switch(&response, param);
}

fn name_switch(response: &egui::Response, param: &BoolParam) {
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, param.value(), param.name()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accessibility::{contrast, delta_e, simulate, smallest_grey_for};
    use crate::host_tests::{activate, process, Host};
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

    /// Plays the drum loop until just after a hit, as a host does.
    fn play(plugin: &mut crate::OpenCompressor) {
        let mut host = Host::new(48_000.0);
        activate(plugin, &mut host, 48_000.0);
        let loop_ = || (0..217_500).map(drums).collect::<Vec<_>>();
        process(plugin, &mut host, &mut [loop_(), loop_()], 480);
    }

    fn rgb(c: Color32) -> [u8; 3] {
        [c.r(), c.g(), c.b()]
    }

    #[test]
    fn text_colours_pass_aa_on_every_panel() {
        let panels = [THEME.background, THEME.panel, THEME.graph].map(rgb);
        for (name, colour) in
            [("LABEL", THEME.label), ("TEXT", THEME.text), ("DIM", THEME.dim), ("ACCENT", THEME.accent), ("REDUCTION", THEME.negative)]
        {
            for panel in panels {
                let ratio = contrast(rgb(colour), panel);
                assert!(ratio >= 4.5, "{name} on {panel:?}: {ratio:.2}");
            }
        }
        // The dim grey stays as quiet as it can while still passing.
        assert_eq!(smallest_grey_for(4.5, &panels), Some(THEME.dim.r()));
    }

    /// The pairs that mean different things: the dot above or below the threshold, and a knob
    /// filled up or down from zero.
    #[test]
    fn colours_that_mean_different_things_differ_for_colour_blind_eyes() {
        for (a, b) in [(THEME.level, THEME.negative), (THEME.accent, THEME.negative)] {
            for kind in ["protan", "deutan", "tritan"] {
                let d = delta_e(simulate(rgb(a), kind), simulate(rgb(b), kind));
                assert!(d > 15.0, "{kind}: {d:.1}");
            }
        }
    }

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, preset, picture) in [
            (MIN_SIZE, "Drum Bus Glue", "compressor-smallest"),
            (MIN_SIZE, "FET Drums", "compressor-fet"),
            (WINDOW_SIZE, "Drum Bus Glue", "compressor"),
        ] {
            let mut plugin = crate::OpenCompressor::default();
            load(&*plugin.params, preset);
            let mut editor = CompressorEditor::new(plugin.params.clone(), plugin.shared.clone());
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            editor.gui = Some(window.gui());
            window.frame(vec![], |ui| editor.draw(ui));
            play(&mut plugin);
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            for control in [
                "Threshold, on",
                "Character: OPTICAL",
                "SATURATION: ",
                "COMPRESSION: ",
                "THRESHOLD: ",
                "RATIO: ",
                "KNEE: ",
                "ATTACK: ",
                "RELEASE: ",
                "MAKEUP: ",
                "MIX: ",
                "Auto release",
                "Auto makeup",
                "Detection: RMS",
                "STEREO LINK: ",
                "LOOKAHEAD: ",
                "Sidechain: EXT",
                "Sidechain filter",
                "LOW CUT: ",
                "Sidechain listen",
            ] {
                // A character with a detector of its own leaves nothing to choose.
                let wanted = control != "Detection: RMS" || preset != "FET Drums";
                assert_eq!(names.iter().any(|name| name.starts_with(control)), wanted, "{control} among {names:?}");
            }
        }
    }
}
