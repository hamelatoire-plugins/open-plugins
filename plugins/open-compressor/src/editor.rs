use crate::compressor::auto_makeup_db;
use crate::dynamics::FLOOR_DB;
use crate::presets::{current, KEPT, PRESETS};
use crate::{CompressorParams, DetectionParam, OpenCompressor, Shared, GRAPH_LENGTH};
use egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};
use look::{choice, panel, set, title, turn_with_keys, Knob, Theme, BLUE};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;
use update_notice::{Product, Updates};
use user_presets::{Factory, PresetMenu};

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
        let advanced = params.advanced_view.load(Ordering::Relaxed);
        ui.ctx().request_repaint();

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                top_bar(ui, gui, params, shared, &mut self.presets, &mut self.updates);
                ui.add_space(6.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let gap = 10.0;
                // The simple view has one row of knobs, so the graphs get the rest.
                let bottom_height = if advanced { 216.0 } else { 112.0 };
                let bottom = Rect::from_min_max(Pos2::new(full.left(), full.bottom() - bottom_height), full.max);
                let top = Rect::from_min_max(full.min, Pos2::new(full.right(), bottom.top() - gap));
                let curve_rect = Rect::from_min_size(top.min, Vec2::splat(top.height()));
                let meters_rect = Rect::from_min_max(Pos2::new(top.right() - 190.0, top.top()), top.max);
                let graph_rect =
                    Rect::from_min_max(Pos2::new(curve_rect.right() + gap, top.top()), Pos2::new(meters_rect.left() - gap, top.bottom()));
                let toggles_rect = Rect::from_min_max(Pos2::new(bottom.right() - 300.0, bottom.top()), bottom.max);
                let knobs_rect = Rect::from_min_max(bottom.min, Pos2::new(toggles_rect.left() - gap, bottom.bottom()));

                transfer_curve(ui, setter, curve_rect, params, shared);
                history_graph(ui, graph_rect, shared);
                status(ui, graph_rect, params, shared);
                level_meters(ui, meters_rect, meters, shared);
                knobs(ui, setter, knobs_rect, params, advanced);
                if advanced {
                    toggles(ui, setter, toggles_rect, params, shared);
                } else {
                    simple_toggles(ui, setter, toggles_rect, params);
                }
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
        ui.add_space(10.0);
        let advanced = params.advanced_view.load(Ordering::Relaxed);
        for (text, value, hover) in [
            ("SIMPLE", false, "The main controls only. The hidden ones keep working as set"),
            ("ADVANCED", true, "Every control: knee, detection, stereo link, lookahead and the sidechain"),
        ] {
            if choice(ui, advanced == value, text, hover, 76.0).clicked() {
                params.advanced_view.store(value, Ordering::Relaxed);
            }
        }
        ui.add_space(4.0);
        // No "PRESET" label, so the menus and the latency fit at the minimum width.
        let factory: Vec<Factory> = PRESETS.iter().map(|p| Factory { name: p.name, description: p.description }).collect();
        let selected = current(params).and_then(|c| PRESETS.iter().position(|p| p.name == c.name));
        if let Some(preset) = presets.ui(ui, params, gui, &factory, selected).and_then(|i| PRESETS.get(i)) {
            preset.apply(params, gui);
        }
        updates.menu(ui);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let latency_ms = shared.latency_seconds.load(Ordering::Relaxed) * 1000.0;
            let latency = if latency_ms > 0.0 { format!("{latency_ms:.1} ms") } else { "0 ms".to_owned() };
            ui.label(RichText::new(latency).color(THEME.label))
                .on_hover_text("Latency. Lookahead delays the sound, and your host delays the other tracks to match.");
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
    let tx = x_of(curve.threshold_db);
    painter.line_segment([Pos2::new(tx, plot.top()), Pos2::new(tx, plot.bottom())], Stroke::new(1.0, THEME.accent.gamma_multiply(0.35)));
    if curve.knee_db > 0.0 {
        let knee = Rect::from_x_y_ranges(
            x_of((curve.threshold_db - curve.knee_db / 2.0).max(CURVE_MIN))..=x_of((curve.threshold_db + curve.knee_db / 2.0).min(0.0)),
            plot.y_range(),
        );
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
        format!("{:.1} dB  {}", curve.threshold_db, params.ratio),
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
    let y_of_level = |db: f32| bars.bottom() - ((db - METER_MIN) / (METER_MAX - METER_MIN)).clamp(0.0, 1.0) * bars.height();

    let level_meter = |index: usize, title: &str, values: &[f32; 2]| {
        let area = Rect::from_min_size(Pos2::new(bars.left() + column * index as f32, bars.top()), Vec2::new(column, bars.height()));
        let width = (column - 22.0) / channels as f32;
        for (c, &db) in values[..channels].iter().enumerate() {
            let left = area.left() + 6.0 + c as f32 * (width + 4.0);
            let bar = Rect::from_min_max(Pos2::new(left, area.top()), Pos2::new(left + width, area.bottom()));
            painter.rect_filled(bar, 2.0, THEME.graph);
            let fill = Rect::from_min_max(Pos2::new(bar.left(), y_of_level(db)), bar.max);
            let color = THEME.level_color(db);
            painter.rect_filled(fill, 2.0, color);
        }
        let y0 = y_of_level(0.0);
        painter.line_segment([Pos2::new(area.left() + 4.0, y0), Pos2::new(area.right() - 12.0, y0)], Stroke::new(1.0, THEME.label));
        painter.text(
            Pos2::new(area.center().x - 6.0, rect.top() + 12.0),
            Align2::CENTER_TOP,
            title,
            FontId::proportional(12.0),
            THEME.label,
        );
        let peak = values[..channels].iter().copied().fold(FLOOR_DB, f32::max);
        let text = if peak <= METER_MIN { "-∞".to_owned() } else { format!("{peak:.1}") };
        painter.text(
            Pos2::new(area.center().x - 6.0, rect.bottom() - 10.0),
            Align2::CENTER_BOTTOM,
            text,
            FontId::proportional(12.0),
            THEME.text,
        );
    };
    level_meter(0, "IN", &meters.input);
    level_meter(2, "OUT", &meters.output);

    // Gain reduction, from the top down.
    let area = Rect::from_min_size(Pos2::new(bars.left() + column, bars.top()), Vec2::new(column, bars.height()));
    let bar = Rect::from_center_size(area.center(), Vec2::new(column - 26.0, area.height()));
    painter.rect_filled(bar, 2.0, THEME.graph);
    let depth = (-meters.reduction).clamp(0.0, REDUCTION_RANGE) / REDUCTION_RANGE * bar.height();
    painter.rect_filled(Rect::from_min_max(bar.min, Pos2::new(bar.right(), bar.top() + depth)), 2.0, THEME.negative);
    for db in [6.0, 12.0, 18.0] {
        let y = bar.top() + db / REDUCTION_RANGE * bar.height();
        painter.line_segment([Pos2::new(bar.left() - 4.0, y), Pos2::new(bar.left(), y)], Stroke::new(1.0, THEME.dim));
    }
    painter.text(Pos2::new(area.center().x, rect.top() + 12.0), Align2::CENTER_TOP, "GR", FontId::proportional(12.0), THEME.label);
    let text = if meters.reduction > -0.05 { "0.0".to_owned() } else { format!("{:.1}", meters.reduction) };
    painter.text(Pos2::new(area.center().x, rect.bottom() - 10.0), Align2::CENTER_BOTTOM, text, FontId::proportional(12.0), THEME.negative);
}

fn knobs(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &CompressorParams, advanced: bool) {
    panel(ui.painter(), rect, THEME.panel);
    let auto_release = params.auto_release.value();
    let auto_makeup = params.auto_makeup.value();
    let makeup_hover = if auto_makeup {
        format!("Auto makeup is on: {:+.1} dB, half the gain reduction at 0 dBFS", auto_makeup_db(&params.curve()))
    } else {
        "Gain after compression, to bring the level back up".to_owned()
    };
    let threshold = (&params.threshold, "THRESHOLD", "The level where compression starts", true);
    let ratio = (
        &params.ratio,
        "RATIO",
        "How much the level over the threshold is turned down. 4:1 lets 1 dB through for every 4 dB over; ∞:1 holds it at the threshold",
        true,
    );
    let attack = (&params.attack, "ATTACK", "How fast the gain reduction starts. Slower attacks let the start of each hit through", true);
    let release =
        (&params.release, "RELEASE", "How fast the gain reduction lets go. Auto release adapts it to the material", !auto_release);
    let makeup = (&params.makeup, "MAKEUP", makeup_hover.as_str(), !auto_makeup);
    let mix = (&params.mix, "MIX", "The compressed sound against the dry one, for parallel compression", true);
    let rows: Vec<Vec<(&FloatParam, &str, &str, bool)>> = if advanced {
        vec![
            vec![
                threshold,
                ratio,
                (&params.knee, "KNEE", "How gradually compression starts around the threshold. 0 dB is a hard knee", true),
                attack,
                release,
                makeup,
            ],
            vec![
                mix,
                (&params.link, "STEREO LINK", "At 100 % both channels get the same gain reduction, so the stereo image holds still. Lower lets each side compress on its own", true),
                (&params.lookahead, "LOOKAHEAD", "Delays the sound so the compressor can react before a peak arrives. Adds this much latency", true),
                (&params.sidechain_hpf_freq, "SC FILTER", "The sidechain high-pass filter's cutoff, so the bass doesn't pump the compressor. Turn on SC filter to use it", params.sidechain_hpf.value()),
            ],
        ]
    } else {
        vec![vec![threshold, ratio, attack, release, makeup, mix]]
    };
    let row_height = (rect.height() - 12.0) / rows.len() as f32;
    let cell = rect.width() / 6.0;
    for (r, row) in rows.into_iter().enumerate() {
        for (i, (param, label, hover, enabled)) in row.into_iter().enumerate() {
            let area = Rect::from_min_size(
                Pos2::new(rect.left() + cell * i as f32, rect.top() + 8.0 + row_height * r as f32),
                Vec2::new(cell, row_height),
            );
            Knob::new(param, label).hover(hover).from_zero().active(enabled).show(ui, setter, &THEME, area);
        }
    }
}

fn toggles(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &CompressorParams, shared: &Shared) {
    panel(ui.painter(), rect, THEME.panel);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(12.0)));
    let ui = &mut child;
    ui.spacing_mut().item_spacing = Vec2::new(4.0, 7.0);

    let detection = params.detection.value();
    labelled_choice(
        ui,
        "Detection",
        "Peak reacts to every peak. RMS follows the average level, which is gentler on drums and smoother on a mix",
        [("PEAK", detection == DetectionParam::Peak), ("RMS", detection == DetectionParam::Rms)],
        |i| set(setter, &params.detection, if i == 0 { DetectionParam::Peak } else { DetectionParam::Rms }),
    );
    switch(
        ui,
        setter,
        &params.auto_release,
        "Auto release",
        "Recovers fast from short peaks and slowly from long stretches of compression, instead of the Release knob",
    );
    switch(ui, setter, &params.auto_makeup, "Auto makeup", "Sets the makeup gain from the threshold and ratio, instead of the Makeup knob");
    let external = params.sidechain.value();
    let hover = if shared.sidechain_connected.load(Ordering::Relaxed) {
        "What drives the compressor: its own input, or the sidechain input your host routes to it"
    } else {
        "What drives the compressor: its own input, or the sidechain input. Route a track to the sidechain in your host"
    };
    labelled_choice(ui, "Sidechain", hover, [("INT", !external), ("EXT", external)], |i| set(setter, &params.sidechain, i == 1));
    switch(ui, setter, &params.sidechain_hpf, "SC filter", "A high-pass filter on the sidechain, so the bass doesn't drive the compressor");
    switch(ui, setter, &params.listen, "SC listen", "Hear the sidechain, after its filter, instead of the output");
}

/// The simple view's switches, and a warning when a control it hides is shaping the sound.
fn simple_toggles(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &CompressorParams) {
    panel(ui.painter(), rect, THEME.panel);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(12.0)));
    let ui = &mut child;
    ui.spacing_mut().item_spacing = Vec2::new(4.0, 7.0);

    switch(
        ui,
        setter,
        &params.auto_release,
        "Auto release",
        "Recovers fast from short peaks and slowly from long stretches of compression, instead of the Release knob",
    );
    switch(ui, setter, &params.auto_makeup, "Auto makeup", "Sets the makeup gain from the threshold and ratio, instead of the Makeup knob");
    let hidden = params.hidden_changes();
    if !hidden.is_empty() {
        let text = format!("Also set in Advanced: {}", hidden.join(", "));
        let label = egui::Label::new(RichText::new(text).size(11.0).color(THEME.negative)).truncate().sense(Sense::click());
        if ui.add(label).on_hover_text("These controls are hidden here but still shape the sound. Click to show them").clicked() {
            params.advanced_view.store(true, Ordering::Relaxed);
        }
    }
}

fn labelled_choice(ui: &mut egui::Ui, label: &str, hover: &str, options: [(&str, bool); 2], mut pick: impl FnMut(usize)) {
    ui.horizontal(|ui| {
        ui.add_sized([96.0, 22.0], egui::Label::new(RichText::new(label).color(THEME.text))).on_hover_text(hover);
        for (i, (text, selected)) in options.into_iter().enumerate() {
            let response = choice(ui, selected, text, hover, 80.0);
            // "ON" alone says nothing to a screen reader, so name what it switches.
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, format!("{label}: {text}")));
            if response.clicked() && !selected {
                pick(i);
            }
        }
    });
}

fn switch(ui: &mut egui::Ui, setter: &ParamSetter, param: &BoolParam, label: &str, hover: &str) {
    let on = param.value();
    labelled_choice(ui, label, hover, [("ON", on), ("OFF", !on)], |i| set(setter, param, i == 0));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accessibility::{contrast, delta_e, simulate, smallest_grey_for};
    use look::headless::Headless;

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
        for (size, advanced, picture) in
            [(MIN_SIZE, false, "compressor-simple"), (MIN_SIZE, true, "compressor-smallest"), (WINDOW_SIZE, true, "compressor")]
        {
            let plugin = crate::OpenCompressor::default();
            plugin.params.advanced_view.store(advanced, Ordering::Relaxed);
            let mut editor = CompressorEditor::new(plugin.params.clone(), plugin.shared.clone());
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            editor.gui = Some(window.gui());
            window.frame(vec![], |ui| editor.draw(ui));
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            let hidden = ["KNEE: ", "LOOKAHEAD: ", "Sidechain: EXT"].into_iter().filter(|_| advanced);
            for control in ["Threshold, on", "THRESHOLD: ", "RATIO: ", "MAKEUP: ", "MIX: ", "Auto release: ON"].into_iter().chain(hidden) {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }
}
