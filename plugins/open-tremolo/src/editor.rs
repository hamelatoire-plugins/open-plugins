use crate::lfo::{shape_value, Shape};
use crate::presets::{current, KEPT, PRESETS};
use crate::tremolo::tremolo_gain;
use crate::{ModeParam, OpenTremolo, ShapeParam, Shared, TremoloParams, FLOOR_DB};
use egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape as Path, Stroke, Vec2};
use look::{at_right, choice, header, panel, set, title, together, Knob, Theme};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;
use update_notice::{Product, Updates};
use user_presets::{Factory, PresetMenu};

/// The family's look, in the plugin's own accent (ADR 0018 at the root).
const THEME: Theme = Theme::new(Color32::from_rgb(235, 170, 80)).with_negative(Color32::from_rgb(120, 175, 245));
/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-tremolo", name: "OpenTremolo", version: env!("CARGO_PKG_VERSION") };
/// The simple view's warning about the controls it hides.
const WARNING: Color32 = Color32::from_rgb(240, 130, 70);

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(980.0, 600.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(940.0, 560.0);

const METER_MIN: f32 = -60.0;
const METER_MAX: f32 = 6.0;
const FALL_DB_PER_SECOND: f32 = 30.0;

pub type Editor = EguiEditor<TremoloEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<TremoloParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        TremoloEditor::new(params, shared),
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

pub struct TremoloEditor {
    params: Arc<TremoloParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    /// The opt-in update notice (ADR 0017 at the repository's root).
    updates: Updates,
    meters: Meters,
    /// The preset menu, with the user presets (ADR 0014).
    presets: PresetMenu,
}

impl NiceEguiApp for TremoloEditor {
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

impl TremoloEditor {
    fn new(params: Arc<TremoloParams>, shared: Arc<Shared>) -> Self {
        Self {
            presets: PresetMenu::new(OpenTremolo::NAME, OpenTremolo::CLAP_ID, &KEPT, params.user_preset.clone()),
            params,
            shared,
            gui: None,
            updates: Updates::new(PRODUCT),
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
        let presets = &mut self.presets;
        ui.ctx().request_repaint();

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                top_bar(ui, gui, setter, params, shared, presets, &mut self.updates);
                ui.add_space(6.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let gap = 10.0;
                let bottom = Rect::from_min_max(Pos2::new(full.left(), full.bottom() - 150.0), full.max);
                let top = Rect::from_min_max(full.min, Pos2::new(full.right(), bottom.top() - gap));
                let meters_rect = Rect::from_min_max(Pos2::new(top.right() - 120.0, top.top()), top.max);
                let gain_rect = Rect::from_min_max(
                    Pos2::new(meters_rect.left() - gap - 130.0, top.top()),
                    Pos2::new(meters_rect.left() - gap, top.bottom()),
                );
                let lfo_rect = Rect::from_min_max(top.min, Pos2::new(gain_rect.left() - gap, top.bottom()));

                lfo_view(ui, lfo_rect, params, shared);
                gain_view(ui, gain_rect, params, shared);
                level_meters(ui, meters_rect, meters, shared);
                controls(ui, setter, bottom, params, shared);
            });
        });
    }
}

fn stereo(shared: &Shared) -> bool {
    shared.channels.load(Ordering::Relaxed) > 1
}

/// Whether the auto-pan is on and has two channels to pan between.
fn panning(params: &TremoloParams, shared: &Shared) -> bool {
    params.mode.value() == ModeParam::Pan && stereo(shared)
}

fn top_bar(
    ui: &mut egui::Ui,
    gui: &GuiContext,
    setter: &ParamSetter,
    params: &TremoloParams,
    shared: &Shared,
    presets: &mut PresetMenu,
    updates: &mut Updates,
) {
    header(ui, |ui| {
        title(ui, &THEME, "OPEN TREMOLO");
        ui.add_space(20.0);
        let advanced = params.advanced_view.load(Ordering::Relaxed);
        for (value, text, hover) in [
            (false, "SIMPLE", "The main controls only. The hidden ones keep working as set"),
            (true, "ADVANCED", "Every control: smoothing, stereo phase, the harmonic mode and its crossover"),
        ] {
            if choice(ui, advanced == value, text, hover, 84.0).clicked() {
                params.advanced_view.store(value, Ordering::Relaxed);
            }
        }
        ui.add_space(12.0);
        let mode = params.mode.value();
        for (m, text, hover) in [
            (ModeParam::Tremolo, "TREMOLO", "The level goes up and down"),
            (ModeParam::Pan, "AUTO-PAN", "The sound moves between the left and the right. On a mono track it works as a tremolo"),
        ] {
            if choice(ui, mode == m, text, hover, 92.0).clicked() && mode != m {
                set(setter, &params.mode, m);
            }
        }
        if advanced {
            ui.add_space(12.0);
            let harmonic = params.harmonic.value();
            if choice(
                ui,
                harmonic,
                "HARMONIC",
                "Split the sound at the crossover: the lows and the highs move in opposite directions",
                92.0,
            )
            .clicked()
            {
                set(setter, &params.harmonic, !harmonic);
            }
        }
        ui.add_space(20.0);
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

/// One cycle of the LFO as what it does to the sound (the gain, or the pan position), with a
/// dot where each channel is in it.
fn lfo_view(ui: &mut egui::Ui, rect: Rect, params: &TremoloParams, shared: &Shared) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.graph);
    let plot = Rect::from_min_max(rect.min + Vec2::new(46.0, 36.0), rect.max - Vec2::new(16.0, 30.0));
    let pan = panning(params, shared);
    let stereo = stereo(shared);
    let s = params.sample_settings();
    let shape = params.shape.value().shape();
    let harmonic = params.harmonic.value();

    // Gain: 0 at the bottom, unity at the top. Pan: left at the top, right at the bottom.
    let y_of = |v: f32| if pan { plot.center().y + v * plot.height() * 0.5 } else { plot.bottom() - v * plot.height() };
    let grid: &[(f32, &str)] = if pan { &[(-1.0, "L"), (0.0, "C"), (1.0, "R")] } else { &[(0.0, "0%"), (0.5, "50%"), (1.0, "100%")] };
    for &(v, text) in grid {
        let y = y_of(v);
        painter.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            Stroke::new(1.0, if v == 0.0 && pan { THEME.grid } else { THEME.faint }),
        );
        painter.text(Pos2::new(plot.left() - 8.0, y), Align2::RIGHT_CENTER, text, FontId::proportional(10.0), THEME.dim);
    }
    for i in 1..4 {
        let x = plot.left() + plot.width() * i as f32 / 4.0;
        painter.line_segment([Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())], Stroke::new(1.0, THEME.faint));
    }

    // What one band (0 low or whole, 1 high) does at an LFO value.
    let effect = |v: f32, band: usize| {
        let v = if band == 1 { -v } else { v };
        if pan {
            s.depth * v
        } else {
            tremolo_gain(v, s.depth)
        }
    };
    let position = shared.position();
    let curve = |cycle: f64, band: usize| -> Vec<Pos2> {
        (0..=400)
            .map(|i| {
                let x = i as f64 / 400.0;
                Pos2::new(plot.left() + x as f32 * plot.width(), y_of(effect(shape_value(shape, cycle + x, s.smooth), band)))
            })
            .collect()
    };
    let bands: &[(usize, Color32)] = if harmonic { &[(1, THEME.negative), (0, THEME.accent)] } else { &[(0, THEME.accent)] };
    // The right channel runs `offset` ahead, so it can be in the next cycle.
    let offset = if stereo && !pan { s.offset as f64 } else { 0.0 };
    let channels: &[(f64, bool)] = if stereo && !pan { &[(offset, true), (0.0, false)] } else { &[(0.0, false)] };
    for &(band, color) in bands {
        let cycle = position.floor();
        if shape == Shape::Random && offset > 0.0 {
            // Each channel goes through its own cycle's random values.
            painter.add(Path::line(curve((position + offset).floor(), band), Stroke::new(1.2, color.gamma_multiply(0.35))));
        }
        painter.add(Path::line(curve(cycle, band), Stroke::new(2.2, color)));
        for &(ahead, right) in channels {
            let p = position + ahead;
            let x = plot.left() + p.rem_euclid(1.0) as f32 * plot.width();
            let pos = Pos2::new(x, y_of(effect(shape_value(shape, p, s.smooth), band)));
            if right {
                painter.circle_stroke(pos, 5.0, Stroke::new(1.8, color));
            } else {
                painter.circle_filled(pos, 5.5, color);
            }
        }
    }

    painter.text(rect.left_top() + Vec2::new(12.0, 10.0), Align2::LEFT_TOP, "LFO", FontId::proportional(12.0), THEME.label);
    let what = if pan { "pan position over one cycle" } else { "gain over one cycle" };
    painter.text(rect.left_top() + Vec2::new(46.0, 10.0), Align2::LEFT_TOP, what, FontId::proportional(12.0), THEME.dim);
    let rate = if params.sync.value() { params.division.to_string() } else { params.rate.to_string() };
    painter.text(
        rect.right_top() + Vec2::new(-14.0, 10.0),
        Align2::RIGHT_TOP,
        format!("{}   {}", params.shape, rate),
        FontId::proportional(12.0),
        THEME.text,
    );
    let mut legend = String::new();
    if stereo && !pan {
        legend.push_str("dot: left   ring: right");
    }
    if harmonic {
        if !legend.is_empty() {
            legend.push_str("      ");
        }
        legend.push_str(&format!("orange: below {}   blue: above", params.crossover));
    }
    painter.text(Pos2::new(plot.center().x, rect.bottom() - 9.0), Align2::CENTER_BOTTOM, legend, FontId::proportional(11.0), THEME.dim);
}

/// The gain each channel (and band) has right now.
fn gain_view(ui: &mut egui::Ui, rect: Rect, params: &TremoloParams, shared: &Shared) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.panel);
    painter.text(Pos2::new(rect.center().x, rect.top() + 10.0), Align2::CENTER_TOP, "GAIN", FontId::proportional(12.0), THEME.label);
    let channels = shared.channels.load(Ordering::Relaxed).clamp(1, 2);
    let harmonic = shared.harmonic.load(Ordering::Relaxed) > 0.0 || params.harmonic.value();
    let bars = Rect::from_min_max(rect.min + Vec2::new(12.0, 32.0), rect.max - Vec2::new(12.0, 28.0));
    let column = bars.width() / channels as f32;
    // `c` is a channel: it places the column and names it, and indexes the second level of `gain`.
    #[allow(clippy::needless_range_loop)]
    for c in 0..channels {
        let area = Rect::from_min_size(Pos2::new(bars.left() + column * c as f32, bars.top()), Vec2::new(column, bars.height()));
        let bands: &[(usize, Color32)] = if harmonic { &[(0, THEME.accent), (1, THEME.negative)] } else { &[(0, THEME.accent)] };
        let width = (column - 12.0 - 3.0 * (bands.len() - 1) as f32) / bands.len() as f32;
        for (i, &(band, color)) in bands.iter().enumerate() {
            let left = area.left() + 6.0 + i as f32 * (width + 3.0);
            let bar = Rect::from_min_max(Pos2::new(left, area.top()), Pos2::new(left + width, area.bottom()));
            painter.rect_filled(bar, 2.0, THEME.graph);
            let g = shared.gain[band][c].load(Ordering::Relaxed).clamp(0.0, 1.0);
            painter.rect_filled(Rect::from_min_max(Pos2::new(bar.left(), bar.bottom() - g * bar.height()), bar.max), 2.0, color);
        }
        let name = if channels == 1 {
            "MONO"
        } else if c == 0 {
            "L"
        } else {
            "R"
        };
        painter.text(Pos2::new(area.center().x, bars.bottom() + 6.0), Align2::CENTER_TOP, name, FontId::proportional(12.0), THEME.text);
    }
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
            let color = if db > 0.0 {
                THEME.clip
            } else if db > -6.0 {
                Color32::from_rgb(230, 200, 80)
            } else {
                THEME.level
            };
            painter.rect_filled(Rect::from_min_max(Pos2::new(bar.left(), y_of(db)), bar.max), 2.0, color);
        }
        let y0 = y_of(0.0);
        painter.line_segment([Pos2::new(area.left() + 3.0, y0), Pos2::new(area.right() - 3.0, y0)], Stroke::new(1.0, THEME.label));
        painter.text(Pos2::new(area.center().x, rect.top() + 10.0), Align2::CENTER_TOP, title, FontId::proportional(12.0), THEME.label);
        let peak = values[..channels].iter().copied().fold(FLOOR_DB, f32::max);
        let text = if peak <= METER_MIN { "-∞".to_owned() } else { format!("{peak:.1}") };
        painter.text(Pos2::new(area.center().x, bars.bottom() + 6.0), Align2::CENTER_TOP, text, FontId::proportional(12.0), THEME.text);
    }
}

/// The three sections of controls along the bottom.
fn controls(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &TremoloParams, shared: &Shared) {
    let advanced = params.advanced_view.load(Ordering::Relaxed);
    let gap = 10.0;
    let cell = (rect.width() - 2.0 * gap) / 11.0;
    let mut left = rect.left();
    let mut section = |cells: f32| {
        let r = Rect::from_min_max(Pos2::new(left, rect.top()), Pos2::new(left + cells * cell, rect.bottom()));
        left = r.right() + gap;
        r
    };
    let lfo_rect = section(6.0);
    let mod_rect = section(3.0);
    let out_rect = section(2.0);
    let knob_area = |r: Rect, i: f32| Rect::from_min_size(Pos2::new(r.left() + cell * i, r.top() + 30.0), Vec2::new(cell, 84.0));

    for (r, title) in [(lfo_rect, "LFO"), (mod_rect, "MODULATION"), (out_rect, "OUTPUT")] {
        panel(ui.painter(), r, THEME.panel);
        ui.painter().text(r.left_top() + Vec2::new(12.0, 8.0), Align2::LEFT_TOP, title, FontId::proportional(12.0), THEME.label);
    }
    let stereo = stereo(shared);
    let pan = panning(params, shared);

    // The shapes, two rows of three.
    {
        let area = Rect::from_min_max(
            Pos2::new(lfo_rect.left() + 12.0, lfo_rect.top() + 34.0),
            Pos2::new(lfo_rect.left() + cell * 2.4, lfo_rect.top() + 100.0),
        );
        let current = params.shape.value();
        let (w, h) = ((area.width() - 8.0) / 3.0, 28.0);
        let shapes = [
            (ShapeParam::Sine, "SINE"),
            (ShapeParam::Triangle, "TRI"),
            (ShapeParam::Square, "SQUARE"),
            (ShapeParam::SawUp, "SAW UP"),
            (ShapeParam::SawDown, "SAW DN"),
            (ShapeParam::Random, "RANDOM"),
        ];
        for (i, (shape, text)) in shapes.into_iter().enumerate() {
            let r = Rect::from_min_size(area.min + Vec2::new((i % 3) as f32 * (w + 4.0), (i / 3) as f32 * (h + 8.0)), Vec2::new(w, h));
            let response = ui.put(r, egui::Button::selectable(current == shape, text).wrap_mode(egui::TextWrapMode::Extend));
            if response.on_hover_text(format!("The LFO's shape: {}", shape_hover(shape))).clicked() && current != shape {
                set(setter, &params.shape, shape);
            }
        }
    }

    let sync = params.sync.value();
    if sync {
        Knob::new(&params.division, "RATE").hover("The LFO's cycle as a note length at the host's tempo. A bar is four beats").show(
            ui,
            setter,
            &THEME,
            knob_area(lfo_rect, 2.6),
        );
    } else {
        Knob::new(&params.rate, "RATE").hover("The LFO's speed in cycles per second").show(ui, setter, &THEME, knob_area(lfo_rect, 2.6));
    }
    {
        let area = Rect::from_min_max(
            Pos2::new(lfo_rect.left() + cell * 3.6 + 4.0, lfo_rect.top() + 34.0),
            Pos2::new(lfo_rect.left() + cell * 4.6 - 4.0, lfo_rect.top() + 100.0),
        );
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
        child.spacing_mut().item_spacing = Vec2::new(4.0, 8.0);
        let w = area.width();
        if choice(&mut child, !sync, "Hz", "A free rate in Hz", w).clicked() && sync {
            set(setter, &params.sync, false);
        }
        if choice(&mut child, sync, "SYNC", "Lock the rate to the host's tempo, and the LFO to the song position while it plays", w)
            .clicked()
            && !sync
        {
            set(setter, &params.sync, true);
        }
    }
    if advanced {
        let smooths = params.shape.value().shape().uses_smoothing();
        Knob::new(&params.smooth, "SMOOTH")
            .hover("Rounds off the jumps of the square, the saws and the random steps. 100% turns the square into a sine")
            .active(smooths)
            .show(ui, setter, &THEME, knob_area(lfo_rect, 4.8));
    }

    Knob::new(&params.depth, "DEPTH").hover("How far the level (or the pan) moves. 0% leaves the sound untouched").show(
        ui,
        setter,
        &THEME,
        knob_area(mod_rect, 0.0),
    );
    if advanced {
        Knob::new(&params.stereo_phase, "STEREO")
            .hover("How far ahead the right channel's LFO runs of the left's. 180° makes the tremolo bounce between the sides")
            .active(stereo && !pan)
            .show(ui, setter, &THEME, knob_area(mod_rect, 1.0));
        Knob::new(&params.crossover, "CROSSOVER")
            .hover("Where the harmonic mode splits the lows from the highs")
            .active(params.harmonic.value())
            .show(ui, setter, &THEME, knob_area(mod_rect, 2.0));
    } else {
        simple_hidden_note(
            ui,
            params,
            Rect::from_min_max(
                Pos2::new(mod_rect.left() + cell, mod_rect.top() + 30.0),
                Pos2::new(mod_rect.right() - 12.0, mod_rect.bottom() - 10.0),
            ),
        );
    }

    Knob::new(&params.output, "OUTPUT").hover("The level after the tremolo").origin(0.0).show(ui, setter, &THEME, knob_area(out_rect, 0.5));
}

/// The simple view's warning about the advanced controls that are away from their defaults and
/// shape the sound. Clicking it opens the advanced view (ADR 0013).
fn simple_hidden_note(ui: &mut egui::Ui, params: &TremoloParams, rect: Rect) {
    let hidden = params.hidden_changes();
    if hidden.is_empty() {
        return;
    }
    let text = format!("Also set in Advanced: {}", hidden.join(", "));
    let label = egui::Label::new(RichText::new(text).size(11.0).color(WARNING)).wrap().sense(Sense::click());
    if ui.put(rect, label).on_hover_text("These controls are hidden here but still shape the sound. Click to show them").clicked() {
        params.advanced_view.store(true, Ordering::Relaxed);
    }
}

fn shape_hover(shape: ShapeParam) -> &'static str {
    match shape {
        ShapeParam::Sine => "smooth and even",
        ShapeParam::Triangle => "straight ramps up and down",
        ShapeParam::Square => "on and off, rounded by Smooth",
        ShapeParam::SawUp => "swells up, then drops",
        ShapeParam::SawDown => "jumps up, then fades",
        ShapeParam::Random => "a new level every cycle, gliding with Smooth",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use look::headless::Headless;

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, advanced, picture) in
            [(MIN_SIZE, false, "tremolo-simple"), (MIN_SIZE, true, "tremolo-smallest"), (WINDOW_SIZE, true, "tremolo")]
        {
            let plugin = crate::OpenTremolo::default();
            plugin.params.advanced_view.store(advanced, Ordering::Relaxed);
            let mut editor = TremoloEditor::new(plugin.params.clone(), plugin.shared.clone());
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            editor.gui = Some(window.gui());
            window.frame(vec![], |ui| editor.draw(ui));
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            let hidden = ["HARMONIC", "SMOOTH: ", "CROSSOVER: "].into_iter().filter(|_| advanced);
            for control in ["TREMOLO", "SINE", "SYNC", "RATE: ", "DEPTH: ", "OUTPUT: "].into_iter().chain(hidden) {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }
}
