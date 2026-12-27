use crate::auto_filter::modulated_cutoff;
use crate::filter::{self, MAX_STAGES};
use crate::lfo::{shape_value, Shape};
use crate::presets::{current, KEPT, PRESETS};
use crate::{AutoFilterParams, ModeParam, OpenAutoFilter, ShapeParam, Shared, SlopeParam, FLOOR_DB};
use egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape as Path, Stroke, Vec2};
use look::{at_right, choice, header, keep_arrows, panel, set, title, together, Knob, Theme, BLUE};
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
/// The right channel, when it differs from the left.
const RIGHT: Color32 = Color32::from_rgb(190, 120, 235);

/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-auto-filter", name: "OpenAutoFilter", version: env!("CARGO_PKG_VERSION") };
const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(1000.0, 620.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(960.0, 580.0);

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
        let advanced = params.advanced_view.load(Ordering::Relaxed);
        ui.ctx().request_repaint();

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                top_bar(ui, gui, setter, params, shared, &mut self.presets, &mut self.updates);
                ui.add_space(6.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let gap = 10.0;
                // The simple view has one row of knobs and a line under it, so the graphs get the rest.
                let bottom_height = if advanced { 172.0 } else { 150.0 };
                let bottom = Rect::from_min_max(Pos2::new(full.left(), full.bottom() - bottom_height), full.max);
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
                if advanced {
                    controls(ui, setter, bottom, params, shared);
                } else {
                    simple_controls(ui, setter, bottom, params);
                }
            });
        });
    }
}

/// Two rows: the title, the view, the preset and what the host is doing; then the filter's
/// mode and, in the advanced view, its slope.
fn top_bar(
    ui: &mut egui::Ui,
    gui: &GuiContext,
    setter: &ParamSetter,
    params: &AutoFilterParams,
    shared: &Shared,
    presets: &mut PresetMenu,
    updates: &mut Updates,
) {
    let advanced = params.advanced_view.load(Ordering::Relaxed);
    header(ui, |ui| {
        title(ui, &THEME, "OPEN AUTO FILTER");
        ui.add_space(16.0);
        for (text, value, hover) in [
            ("SIMPLE", false, "The main controls only. The hidden ones keep working as set"),
            ("ADVANCED", true, "Every control: slope, drive, the LFO's shape, phase, stereo and retrigger, and the envelope follower"),
        ] {
            if choice(ui, advanced == value, text, hover, 76.0).clicked() {
                params.advanced_view.store(value, Ordering::Relaxed);
            }
        }
        ui.add_space(8.0);
        together(ui, "preset", |ui| {
            ui.label(RichText::new("PRESET").color(THEME.label));
            let factory: Vec<Factory> = PRESETS.iter().map(|p| Factory { name: p.name, description: p.description }).collect();
            let selected = current(params).and_then(|c| PRESETS.iter().position(|p| p.name == c.name));
            if let Some(preset) = presets.ui(ui, params, gui, &factory, selected).and_then(|i| PRESETS.get(i)) {
                preset.apply(params, gui);
            }
        });
        ui.add_space(8.0);
        updates.menu(ui);
        at_right(ui, |ui| {
            let tempo = shared.tempo.load(Ordering::Relaxed);
            let playing = shared.playing.load(Ordering::Relaxed);
            let text = if tempo > 0.0 { format!("{tempo:.1} BPM") } else { "no host tempo (120 BPM)".to_owned() };
            ui.label(RichText::new(text).color(if playing { THEME.accent } else { THEME.label }));
            if params.env_sidechain.value() {
                ui.add_space(16.0);
                let (text, color) = if shared.sidechain_connected.load(Ordering::Relaxed) {
                    ("Envelope: sidechain", THEME.negative)
                } else {
                    ("Envelope: sidechain (nothing routed yet)", THEME.clip)
                };
                ui.label(RichText::new(text).color(color)).on_hover_text("Route a track to this plugin's sidechain input in your host");
            }
        });
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let mode = params.mode.value();
        for (m, text, hover) in [
            (ModeParam::LowPass, "LOW-PASS", "Passes what's below the cutoff"),
            (ModeParam::HighPass, "HIGH-PASS", "Passes what's above the cutoff"),
            (ModeParam::BandPass, "BAND-PASS", "Passes a band around the cutoff. Resonance narrows it"),
            (ModeParam::Notch, "NOTCH", "Cuts a band around the cutoff. Resonance narrows it"),
        ] {
            if choice(ui, mode == m, text, hover, 82.0).clicked() && mode != m {
                set(setter, &params.mode, m);
            }
        }
        // The slope is advanced only.
        if advanced {
            ui.add_space(12.0);
        }
        let slope = params.slope.value();
        for (s, text) in [(SlopeParam::Db12, "12 dB"), (SlopeParam::Db24, "24 dB")].into_iter().filter(|_| advanced) {
            if choice(ui, slope == s, text, "How steeply the filter cuts, per octave", 60.0).clicked() && slope != s {
                set(setter, &params.slope, s);
            }
        }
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
    let y_of = |db: f32| plot.bottom() - (db.clamp(DB_MIN, DB_MAX) - DB_MIN) / (DB_MAX - DB_MIN) * plot.height();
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
                Pos2::new(x, y_of(filter::response_db(stages, freq, sample_rate)))
            })
            .collect()
    };
    painter.add(Path::line(curve(base), Stroke::new(1.5, THEME.label.gamma_multiply(0.5))));

    let left = shared.cutoff[0].load(Ordering::Relaxed);
    let right = shared.cutoff[1].load(Ordering::Relaxed);
    let stereo = shared.channels.load(Ordering::Relaxed) > 1 && (left / right - 1.0).abs() > 0.01;
    if stereo {
        // Dashed, so the two channels differ by more than colour (ADR 0020).
        painter.extend(Path::dashed_line(&curve(right), Stroke::new(2.0, RIGHT), 6.0, 4.0));
        let x = x_of_freq(plot, right);
        painter.line_segment([Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())], Stroke::new(1.0, RIGHT.gamma_multiply(0.4)));
    }
    painter.add(Path::line(curve(left), Stroke::new(2.5, THEME.accent)));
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
    let column = bars.width() / 2.0;
    let y_of = |db: f32| bars.bottom() - ((db - METER_MIN) / (METER_MAX - METER_MIN)).clamp(0.0, 1.0) * bars.height();
    for (index, (title, values)) in [("IN", &meters.input), ("OUT", &meters.output)].into_iter().enumerate() {
        let area = Rect::from_min_size(Pos2::new(bars.left() + column * index as f32, bars.top()), Vec2::new(column, bars.height()));
        let width = (column - 14.0) / channels as f32;
        for (c, &db) in values[..channels].iter().enumerate() {
            let left = area.left() + 5.0 + c as f32 * (width + 3.0);
            let bar = Rect::from_min_max(Pos2::new(left, area.top()), Pos2::new(left + width, area.bottom()));
            painter.rect_filled(bar, 2.0, THEME.graph);
            let color = THEME.level_color(db);
            painter.rect_filled(Rect::from_min_max(Pos2::new(bar.left(), y_of(db)), bar.max), 2.0, color);
        }
        let y0 = y_of(0.0);
        painter.line_segment([Pos2::new(area.left() + 3.0, y0), Pos2::new(area.right() - 3.0, y0)], Stroke::new(1.0, THEME.label));
        painter.text(Pos2::new(area.center().x, rect.top() + 10.0), Align2::CENTER_TOP, title, FontId::proportional(12.0), THEME.label);
        let peak = values[..channels].iter().copied().fold(FLOOR_DB, f32::max);
        let text = if peak <= METER_MIN { "-∞".to_owned() } else { format!("{peak:.1}") };
        painter.text(Pos2::new(area.center().x, rect.bottom() - 8.0), Align2::CENTER_BOTTOM, text, FontId::proportional(12.0), THEME.text);
    }
}

/// The four sections of knobs and switches along the bottom.
fn controls(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &AutoFilterParams, shared: &Shared) {
    let gap = 10.0;
    let cell = (rect.width() - 3.0 * gap) / 13.0;
    let mut left = rect.left();
    let mut section = |cells: f32| {
        let r = Rect::from_min_max(Pos2::new(left, rect.top()), Pos2::new(left + cells * cell, rect.bottom()));
        left = r.right() + gap;
        r
    };
    let filter_rect = section(3.0);
    let lfo_rect = section(5.0);
    let env_rect = section(3.0);
    let out_rect = section(2.0);
    let knob_area = |r: Rect, i: usize| Rect::from_min_size(Pos2::new(r.left() + cell * i as f32, r.top() + 26.0), Vec2::new(cell, 84.0));
    let below = |r: Rect| Rect::from_min_max(Pos2::new(r.left() + 10.0, r.top() + 118.0), r.max - Vec2::new(10.0, 8.0));

    for (r, title) in [(filter_rect, "FILTER"), (lfo_rect, "LFO"), (env_rect, "ENVELOPE FOLLOWER"), (out_rect, "OUTPUT")] {
        panel(ui.painter(), r, THEME.panel);
        ui.painter().text(r.left_top() + Vec2::new(12.0, 8.0), Align2::LEFT_TOP, title, FontId::proportional(12.0), THEME.label);
    }

    Knob::new(&params.cutoff, "CUTOFF").hover(CUTOFF_HOVER).show(ui, setter, &THEME, knob_area(filter_rect, 0));
    Knob::new(&params.resonance, "RESONANCE").hover(RESONANCE_HOVER).show(ui, setter, &THEME, knob_area(filter_rect, 1));
    Knob::new(&params.drive, "DRIVE").hover("Soft saturation before the filter. 0 dB is clean").show(
        ui,
        setter,
        &THEME,
        knob_area(filter_rect, 2),
    );

    rate_knob(ui, setter, params, knob_area(lfo_rect, 0));
    Knob::new(&params.lfo_depth, "DEPTH").hover(DEPTH_HOVER).show(ui, setter, &THEME, knob_area(lfo_rect, 1));
    Knob::new(&params.lfo_phase, "PHASE").hover("Where in its cycle the LFO starts, and where it sits on the beat when synced").show(
        ui,
        setter,
        &THEME,
        knob_area(lfo_rect, 2),
    );
    Knob::new(&params.lfo_stereo, "STEREO")
        .hover("How far ahead the right channel's LFO runs of the left's. 180° moves them in opposite directions")
        .active(shared.channels.load(Ordering::Relaxed) > 1)
        .show(ui, setter, &THEME, knob_area(lfo_rect, 3));
    {
        let area = Rect::from_min_max(
            Pos2::new(lfo_rect.left() + cell * 4.0, lfo_rect.top() + 26.0),
            Pos2::new(lfo_rect.right() - 8.0, lfo_rect.top() + 110.0),
        );
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
        child.spacing_mut().item_spacing = Vec2::new(4.0, 6.0);
        let w = area.width() - 4.0;
        sync_buttons(&mut child, setter, params, w);
        let retrigger = params.lfo_retrigger.value();
        if choice(&mut child, retrigger, "RETRIG", "Restart the LFO from its phase when the transport starts", w).clicked() {
            set(setter, &params.lfo_retrigger, !retrigger);
        }
    }
    {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(below(lfo_rect)));
        child.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
        let current = params.lfo_shape.value();
        let row = below(lfo_rect);
        let w = (row.width() - 5.0 * 4.0) / 6.0;
        for (i, (s, text, hover)) in [
            (ShapeParam::Sine, "SINE", "A smooth sweep"),
            (ShapeParam::Triangle, "TRI", "A straight sweep up and down"),
            (ShapeParam::SawUp, "SAW UP", "Rises, then drops back"),
            (ShapeParam::SawDown, "SAW DN", "Drops, then jumps back up"),
            (ShapeParam::Square, "SQR", "Jumps between the top and bottom"),
            (ShapeParam::SampleAndHold, "S&H", "Sample & hold: a random cutoff each cycle"),
        ]
        .into_iter()
        .enumerate()
        {
            let r = Rect::from_min_size(Pos2::new(row.left() + i as f32 * (w + 4.0), row.top()), Vec2::new(w, 26.0));
            if child
                .put(r, egui::Button::selectable(current == s, text).wrap_mode(egui::TextWrapMode::Extend))
                .on_hover_text(hover)
                .clicked()
                && current != s
            {
                set(setter, &params.lfo_shape, s);
            }
        }
    }

    Knob::new(&params.env_amount, "AMOUNT")
        .hover("How far the envelope moves the cutoff at full level, in octaves. Negative closes the filter as the level rises")
        .origin(0.0)
        .show(ui, setter, &THEME, knob_area(env_rect, 0));
    Knob::new(&params.env_attack, "ATTACK").hover("How fast the envelope follows a rise in level").show(
        ui,
        setter,
        &THEME,
        knob_area(env_rect, 1),
    );
    Knob::new(&params.env_release, "RELEASE").hover("How fast the envelope falls back").show(ui, setter, &THEME, knob_area(env_rect, 2));
    {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(below(env_rect)));
        child.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
        let external = params.env_sidechain.value();
        let w = (below(env_rect).width() - 4.0) / 2.0;
        let hover = "What the envelope follows: this track, or the sidechain input your host routes to it";
        child.horizontal(|ui| {
            if choice(ui, !external, "INPUT", hover, w).clicked() && external {
                set(setter, &params.env_sidechain, false);
            }
            if choice(ui, external, "SIDECHAIN", hover, w).clicked() && !external {
                set(setter, &params.env_sidechain, true);
            }
        });
    }

    output_knobs(ui, setter, params, knob_area(out_rect, 0), knob_area(out_rect, 1));
}

/// The simple view's controls: cutoff and resonance, the LFO's rate and depth, mix and output,
/// and a warning under them when a control it hides is shaping the sound.
fn simple_controls(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &AutoFilterParams) {
    let gap = 10.0;
    let panels = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 118.0));
    let cell = (panels.width() - 2.0 * gap) / 7.0;
    let mut left = panels.left();
    let mut section = |cells: f32| {
        let r = Rect::from_min_max(Pos2::new(left, panels.top()), Pos2::new(left + cells * cell, panels.bottom()));
        left = r.right() + gap;
        r
    };
    let filter_rect = section(2.0);
    let lfo_rect = section(3.0);
    let out_rect = section(2.0);
    let knob_area = |r: Rect, i: usize| Rect::from_min_size(Pos2::new(r.left() + cell * i as f32, r.top() + 26.0), Vec2::new(cell, 84.0));

    for (r, title) in [(filter_rect, "FILTER"), (lfo_rect, "LFO"), (out_rect, "OUTPUT")] {
        panel(ui.painter(), r, THEME.panel);
        ui.painter().text(r.left_top() + Vec2::new(12.0, 8.0), Align2::LEFT_TOP, title, FontId::proportional(12.0), THEME.label);
    }

    Knob::new(&params.cutoff, "CUTOFF").hover(CUTOFF_HOVER).show(ui, setter, &THEME, knob_area(filter_rect, 0));
    Knob::new(&params.resonance, "RESONANCE").hover(RESONANCE_HOVER).show(ui, setter, &THEME, knob_area(filter_rect, 1));
    rate_knob(ui, setter, params, knob_area(lfo_rect, 0));
    Knob::new(&params.lfo_depth, "DEPTH").hover(DEPTH_HOVER).show(ui, setter, &THEME, knob_area(lfo_rect, 1));
    {
        let column = knob_area(lfo_rect, 2);
        let w = column.width().min(96.0);
        let area = Rect::from_center_size(Pos2::new(column.center().x, column.top() + 26.0), Vec2::new(w, 52.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
        child.spacing_mut().item_spacing = Vec2::new(4.0, 6.0);
        sync_buttons(&mut child, setter, params, w);
    }
    output_knobs(ui, setter, params, knob_area(out_rect, 0), knob_area(out_rect, 1));

    let hidden = params.hidden_changes();
    if !hidden.is_empty() {
        let line = Rect::from_min_max(Pos2::new(rect.left() + 4.0, panels.bottom() + 8.0), rect.max);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(line));
        let text = format!("Also set in Advanced: {}", hidden.join(", "));
        let label = egui::Label::new(RichText::new(text).size(12.0).color(THEME.negative)).truncate().sense(Sense::click());
        if child.add(label).on_hover_text("These controls are hidden here but still shape the sound. Click to show them").clicked() {
            params.advanced_view.store(true, Ordering::Relaxed);
        }
    }
}

const CUTOFF_HOVER: &str = "The filter's cutoff (or centre) frequency, before the LFO and envelope move it";
const RESONANCE_HOVER: &str = "A peak at the cutoff. On band-pass and notch, it narrows the band";
const DEPTH_HOVER: &str = "How far the LFO moves the cutoff each way, in octaves";

/// The LFO's rate: a note length when synced, Hz otherwise.
fn rate_knob(ui: &mut egui::Ui, setter: &ParamSetter, params: &AutoFilterParams, area: Rect) {
    if params.lfo_sync.value() {
        Knob::new(&params.lfo_division, "RATE")
            .hover("The LFO's cycle as a note length at the host's tempo. A bar is four beats")
            .show(ui, setter, &THEME, area);
    } else {
        Knob::new(&params.lfo_rate, "RATE").hover("The LFO's speed in cycles per second").show(ui, setter, &THEME, area);
    }
}

/// The Hz and SYNC switches, one above the other, `width` wide.
fn sync_buttons(ui: &mut egui::Ui, setter: &ParamSetter, params: &AutoFilterParams, width: f32) {
    let sync = params.lfo_sync.value();
    if choice(ui, !sync, "Hz", "A free rate in Hz", width).clicked() && sync {
        set(setter, &params.lfo_sync, false);
    }
    if choice(ui, sync, "SYNC", "Lock the rate to the host's tempo, and the phase to the song position while it plays", width).clicked()
        && !sync
    {
        set(setter, &params.lfo_sync, true);
    }
}

fn output_knobs(ui: &mut egui::Ui, setter: &ParamSetter, params: &AutoFilterParams, mix: Rect, output: Rect) {
    Knob::new(&params.mix, "MIX").hover("The filtered sound against the dry one").show(ui, setter, &THEME, mix);
    Knob::new(&params.output, "OUTPUT").hover("The level after the filter and mix").origin(0.0).show(ui, setter, &THEME, output);
}

/// Where keyboard focus is: a ring in the text colour around the focused control (ADR 0020).
fn focus_ring(painter: &egui::Painter, centre: Pos2, radius: f32) {
    painter.circle_stroke(centre, radius + 2.0, Stroke::new(2.0, THEME.text));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accessibility::{contrast, delta_e, linear, simulate};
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
    fn the_hot_warning_reads_on_the_header() {
        assert!(contrast(rgb(THEME.clip), rgb(THEME.background)) >= 4.5);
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

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, advanced, picture) in
            [(MIN_SIZE, false, "auto-filter-simple"), (MIN_SIZE, true, "auto-filter-smallest"), (WINDOW_SIZE, true, "auto-filter")]
        {
            let plugin = crate::OpenAutoFilter::default();
            plugin.params.advanced_view.store(advanced, Ordering::Relaxed);
            let mut editor = AutoFilterEditor::new(plugin.params.clone(), plugin.shared.clone());
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            editor.gui = Some(window.gui());
            window.frame(vec![], |ui| editor.draw(ui));
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            let hidden = ["DRIVE: ", "ATTACK: "].into_iter().filter(|_| advanced);
            for control in ["Filter handle", "CUTOFF: ", "RESONANCE: ", "RATE: ", "DEPTH: ", "MIX: ", "OUTPUT: "].into_iter().chain(hidden)
            {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }
}
