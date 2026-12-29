use crate::lfo::{shape_value, Shape, DEFAULT_TEMPO};
use crate::presets::{KEPT, PRESETS};
use crate::tremolo::{tremolo_gain, Optical};
use crate::{ModeParam, OpenTremolo, ShapeParam, Shared, TremoloParams, FLOOR_DB};
use egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape as Path, Stroke, Vec2};
use look::{at_right, choice, header, in_out_meters, panel, set, title, together, Knob, Theme};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;
use update_notice::{Product, Updates};
use user_presets::PresetMenu;

/// The family's look, in the plugin's own accent (ADR 0018 at the root).
const THEME: Theme = Theme::new(Color32::from_rgb(235, 170, 80)).with_negative(Color32::from_rgb(120, 175, 245));
/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-tremolo", name: "OpenTremolo", version: env!("CARGO_PKG_VERSION") };
const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(1040.0, 600.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(1000.0, 560.0);

/// The row of controls along the bottom.
const CONTROLS_HEIGHT: f32 = 124.0;
/// The meters, and the output's knob under them.
const OUTPUT_WIDTH: f32 = 120.0;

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
                let bottom = Rect::from_min_max(Pos2::new(full.left(), full.bottom() - CONTROLS_HEIGHT), full.max);
                let top = Rect::from_min_max(full.min, Pos2::new(full.right(), bottom.top() - gap));
                let meters_rect = Rect::from_min_max(Pos2::new(top.right() - OUTPUT_WIDTH, top.top()), top.max);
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
        ui.add_space(10.0);
        let mode = params.mode.value();
        for (m, text, hover) in [
            (ModeParam::Tremolo, "TREMOLO", "The level goes up and down"),
            (ModeParam::Pan, "AUTO-PAN", "The sound moves between the left and the right. On a mono track it works as a tremolo"),
        ] {
            if choice(ui, mode == m, text, hover, 74.0).clicked() && mode != m {
                set(setter, &params.mode, m);
            }
        }
        ui.add_space(10.0);
        together(ui, "preset", |ui| {
            presets.ui(ui, params, gui, &PRESETS);
            updates.menu(ui);
        });
        at_right(ui, |ui| {
            let tempo = shared.tempo.load(Ordering::Relaxed);
            let playing = shared.playing.load(Ordering::Relaxed);
            let color = if playing { THEME.accent } else { THEME.label };
            if tempo > 0.0 {
                ui.label(RichText::new(format!("{tempo:.1} BPM")).color(color));
            } else {
                // Short enough to stay on the header's one row at the smallest size.
                ui.label(RichText::new("120 BPM (no host)").color(color)).on_hover_text("The host gives no tempo, so SYNC runs at 120 BPM");
            }
        });
    });
}

/// How many steps the LFO's curve is drawn in.
const CURVE_STEPS: usize = 400;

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
    let block = params.block_settings();
    let steady = block.steady_lows;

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
        if steady && band == 0 {
            return if pan { 0.0 } else { 1.0 };
        }
        let v = if band == 1 && block.harmonic { -v } else { v };
        if pan {
            s.depth * v
        } else {
            tremolo_gain(v, s.depth)
        }
    };
    let position = shared.position();
    // The LFO's values over the cycle a position is in, as the engine works them out.
    let cycle_values = |position: f64| -> Vec<f32> {
        let cycle = position.floor();
        let at = |i: usize| cycle + i as f64 / CURVE_STEPS as f64;
        if !block.optical {
            return (0..=CURVE_STEPS).map(|i| shape_value(shape, at(i), s.smooth)).collect();
        }
        let tempo = shared.tempo.load(Ordering::Relaxed) as f64;
        let hz = block.rate.hz(if tempo > 0.0 { tempo } else { DEFAULT_TEMPO });
        let mut optical = Optical::settled(shape, cycle, s.smooth, hz, (hz * CURVE_STEPS as f64) as f32);
        (0..=CURVE_STEPS).map(|i| optical.value(shape, at(i), s.smooth)).collect()
    };
    let curve = |values: &[f32], band: usize| -> Vec<Pos2> {
        let point = |(i, &v): (usize, &f32)| Pos2::new(plot.left() + i as f32 / CURVE_STEPS as f32 * plot.width(), y_of(effect(v, band)));
        values.iter().enumerate().map(point).collect()
    };
    let bands: &[(usize, Color32)] = if block.splits() { &[(1, THEME.negative), (0, THEME.accent)] } else { &[(0, THEME.accent)] };
    // The right channel runs `offset` ahead, so it can be in the next cycle.
    let offset = if stereo && !pan { s.offset as f64 } else { 0.0 };
    let left = cycle_values(position);
    let right = if offset > 0.0 { cycle_values(position + offset) } else { left.clone() };
    let channels: &[(f64, bool)] = if stereo && !pan { &[(offset, true), (0.0, false)] } else { &[(0.0, false)] };
    for &(band, color) in bands {
        if shape == Shape::Random && offset > 0.0 {
            // Each channel goes through its own cycle's random values.
            painter.add(Path::line(curve(&right, band), Stroke::new(1.2, color.gamma_multiply(0.35))));
        }
        painter.add(Path::line(curve(&left, band), Stroke::new(2.2, color)));
        for &(ahead, is_right) in channels {
            let p = position + ahead;
            let x = plot.left() + p.rem_euclid(1.0) as f32 * plot.width();
            let values = if is_right { &right } else { &left };
            let v = values[((p.rem_euclid(1.0) * CURVE_STEPS as f64).round() as usize).min(CURVE_STEPS)];
            let pos = Pos2::new(x, y_of(effect(v, band)));
            if is_right {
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
        format!("{}{}   {}", params.shape, if block.optical { ", optical" } else { "" }, rate),
        FontId::proportional(12.0),
        THEME.text,
    );
    let mut legend = String::new();
    if stereo && !pan {
        legend.push_str("dot: left   ring: right");
    }
    if block.splits() {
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
    let split = shared.split.load(Ordering::Relaxed) > 0.0 || params.block_settings().splits();
    let bars = Rect::from_min_max(rect.min + Vec2::new(12.0, 32.0), rect.max - Vec2::new(12.0, 28.0));
    let column = bars.width() / channels as f32;
    // `c` is a channel: it places the column and names it, and indexes the second level of `gain`.
    #[allow(clippy::needless_range_loop)]
    for c in 0..channels {
        let area = Rect::from_min_size(Pos2::new(bars.left() + column * c as f32, bars.top()), Vec2::new(column, bars.height()));
        let bands: &[(usize, Color32)] = if split { &[(0, THEME.accent), (1, THEME.negative)] } else { &[(0, THEME.accent)] };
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
    in_out_meters(&painter, &THEME, bars, METER_MIN..=METER_MAX, &meters.input[..channels], &meters.output[..channels]);
}

/// The three sections of controls along the bottom.
fn controls(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &TremoloParams, shared: &Shared) {
    let gap = 10.0;
    let out_rect = Rect::from_min_max(Pos2::new(rect.right() - OUTPUT_WIDTH, rect.top()), rect.max);
    // The LFO's shapes take 2.6 cells, the band switches 1.3, and everything else one.
    let cell = (out_rect.left() - rect.left() - 2.0 * gap) / 11.1;
    let lfo_rect = Rect::from_min_max(rect.min, Pos2::new(rect.left() + 6.7 * cell, rect.bottom()));
    let mod_rect = Rect::from_min_max(Pos2::new(lfo_rect.right() + gap, rect.top()), Pos2::new(out_rect.left() - gap, rect.bottom()));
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

    // How the LFO moves the level: itself, or through a lamp and a photocell.
    {
        let optical = params.optical.value();
        let area = Rect::from_min_size(Pos2::new(lfo_rect.left() + cell * 2.6, lfo_rect.top() + 34.0), Vec2::new(cell - 4.0, 66.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
        child.spacing_mut().item_spacing = Vec2::new(4.0, 8.0);
        let w = area.width();
        if choice(&mut child, !optical, "DIRECT", "The level follows the LFO's shape exactly", w).clicked() && optical {
            set(setter, &params.optical, false);
        }
        let hover = "The LFO lights a lamp and a photocell turns the level down, as in an old amp's tremolo: quick dips and slow swells, shallower at fast rates";
        if choice(&mut child, optical, "OPTICAL", hover, w).clicked() && !optical {
            set(setter, &params.optical, true);
        }
    }

    let smooths = params.shape.value().shape().uses_smoothing();
    Knob::new(&params.smooth, "SMOOTH")
        .hover("Rounds off the jumps of the square, the saws and the random steps. 100% turns the square into a sine")
        .active(smooths)
        .show(ui, setter, &THEME, knob_area(lfo_rect, 3.6));

    let sync = params.sync.value();
    let area = knob_area(lfo_rect, 4.6);
    if sync {
        let hover = "The LFO's cycle as a note length at the host's tempo. A bar is four beats";
        Knob::new(&params.division, "RATE").hover(hover).show(ui, setter, &THEME, area);
    } else {
        Knob::new(&params.rate, "RATE").hover("The LFO's speed in cycles per second").show(ui, setter, &THEME, area);
    }
    {
        let area = Rect::from_min_size(Pos2::new(lfo_rect.left() + cell * 5.6 + 2.0, lfo_rect.top() + 34.0), Vec2::new(cell - 4.0, 66.0));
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

    let hover = "How far the level (or the pan) moves. 0% leaves the sound untouched";
    Knob::new(&params.depth, "DEPTH").hover(hover).show(ui, setter, &THEME, knob_area(mod_rect, 0.0));
    Knob::new(&params.stereo_phase, "STEREO")
        .hover("How far ahead the right channel's LFO runs of the left's. 180° makes the tremolo bounce between the sides")
        .active(stereo && !pan)
        .show(ui, setter, &THEME, knob_area(mod_rect, 1.0));
    // The harmonic and steady lows switches, beside the crossover they turn on.
    let harmonic = params.harmonic.value();
    let area = Rect::from_min_size(Pos2::new(mod_rect.left() + cell * 2.0 + 2.0, mod_rect.top() + 34.0), Vec2::new(1.3 * cell - 4.0, 66.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
    child.spacing_mut().item_spacing = Vec2::new(4.0, 8.0);
    let hover = "Split the sound at the crossover: the lows and the highs move in opposite directions";
    if choice(&mut child, harmonic, "HARMONIC", hover, area.width()).clicked() {
        set(setter, &params.harmonic, !harmonic);
    }
    let steady = params.steady_lows.value();
    let hover = "Hold everything below the crossover still, so a bass or a low chord stays solid while the top moves";
    if choice(&mut child, steady, "STEADY LOWS", hover, area.width()).clicked() {
        set(setter, &params.steady_lows, !steady);
    }
    Knob::new(&params.crossover, "CROSSOVER")
        .hover("Where Harmonic and Steady lows split the lows from the highs")
        .active(harmonic || steady)
        .show(ui, setter, &THEME, knob_area(mod_rect, 3.35));

    let area = Rect::from_min_size(out_rect.min + Vec2::new(0.0, 30.0), Vec2::new(OUTPUT_WIDTH, 84.0));
    Knob::new(&params.output, "OUTPUT").hover("The level after the tremolo").origin(0.0).show(ui, setter, &THEME, area);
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
    use conformance::{sound, Host};
    use look::headless::Headless;

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, picture) in [(MIN_SIZE, "tremolo-smallest"), (WINDOW_SIZE, "tremolo")] {
            let plugin = crate::OpenTremolo::default();
            let mut editor = TremoloEditor::new(plugin.params.clone(), plugin.shared.clone());
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            editor.gui = Some(window.gui());
            window.frame(vec![], |ui| editor.draw(ui));
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
            // SAFETY: the plugin outlives the calls, and nothing else reads its parameters meanwhile.
            unsafe {
                plugin.params.optical.as_ptr()._internal_set_normalized_value(1.0);
                plugin.params.steady_lows.as_ptr()._internal_set_normalized_value(1.0);
            }
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(&format!("{picture}-optical-steady"));
            let names = window.tab_through(|ui| editor.draw(ui));
            for control in [
                "TREMOLO",
                "SINE",
                "OPTICAL",
                "SMOOTH: ",
                "RATE: ",
                "SYNC",
                "DEPTH: ",
                "HARMONIC",
                "STEADY LOWS",
                "CROSSOVER: ",
                "OUTPUT: ",
            ] {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }

    /// The README's and the website's picture: the two bands of the harmonic mode, on both channels.
    #[test]
    fn the_window_shows_the_harmonic_mode() {
        if std::env::var_os("LOOK_PICTURES").is_none() {
            return;
        }
        let mut host = Host::<crate::OpenTremolo>::new(crate::OpenTremolo::AUDIO_IO_LAYOUTS[0], 48_000.0);
        let (params, shared) = (host.plugin.params.clone(), host.plugin.shared.clone());
        host.set_plain(&params.shape, ShapeParam::Square);
        host.set_plain(&params.harmonic, true);
        host.set_plain(&params.rate, 3.0);
        host.set_plain(&params.depth, 0.7);
        host.set_plain(&params.smooth, 0.45);
        host.set_plain(&params.stereo_phase, 90.0);
        assert!(host.activate());
        let song = |t| [0.6, 0.65].map(|level| level * (sound::drums(t) + sound::bass(t)));
        host.perform(2.0, song);
        let mut editor = TremoloEditor::new(params.clone(), shared.clone());
        let mut window = Headless::new(WINDOW_SIZE.width, WINDOW_SIZE.height);
        THEME.apply(window.ctx());
        editor.gui = Some(window.gui());
        for _ in 0..27 {
            host.perform(1.0 / 60.0, song);
            window.frame(vec![], |ui| editor.draw(ui));
        }
        window.picture("tremolo-playing");
    }
}
