//! The window: the chirps the springs make of a click, and their level over the last seconds, over
//! every control. The chirps are drawn from the engine's own functions.

use crate::spring::{echo_db, echo_ms, top_hz, Settings, DRIP_HZ, RATTLE, SPRINGS};
use crate::{Shared, SpringParams};
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2};
use look::{fill_to, header, mix, panel, panel_title, title, trace, Axis, Falling, InOutMeters, Knob, Plot, Theme, FLOOR_DB};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::sync::Arc;

/// The family's look, in the plugin's own accent (ADR 0018 at the root).
const THEME: Theme = Theme::new(Color32::from_rgb(235, 170, 80)).with_negative(Color32::from_rgb(120, 175, 245));

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(820.0, 480.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(700.0, 400.0);
const CONTROLS_HEIGHT: f32 = 120.0;
const METERS_WIDTH: f32 = 116.0;
const GAP: f32 = 8.0;

/// The chirps' graph: ms across and Hz up.
const ECHOES_MS: f32 = 300.0;
const ECHOES_HZ: (f32, f32) = (100.0, 5_000.0);
/// An echo this far down is no longer drawn.
const ECHO_FLOOR_DB: f32 = -30.0;
/// The level's graph: how many seconds it goes back, and its scale in dB.
const HISTORY_SECONDS: f32 = 4.0;
const HISTORY_DB: (f32, f32) = (-60.0, 0.0);
const FALL_DB_PER_SECOND: f32 = 30.0;
/// The level's line falls fast enough for the shortest decay, and hides a low note's own swing.
const LINE_FALL_DB_PER_SECOND: f32 = 240.0;

pub type Editor = EguiEditor<SpringEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<SpringParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        SpringEditor::new(params, shared),
    )
}

/// The levels at one moment, in dB.
#[derive(Clone, Copy)]
struct Moment {
    /// Seconds since the one before it.
    after: f32,
    dry: f32,
    wet: f32,
}

pub struct SpringEditor {
    params: Arc<SpringParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    levels: InOutMeters,
    dry: Falling,
    wet: Falling,
    push: Falling,
    /// The last few seconds, the newest last.
    history: VecDeque<Moment>,
}

impl NiceEguiApp for SpringEditor {
    fn build(
        &mut self,
        ctx: egui::Context,
        gui: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        THEME.apply(&ctx);
        self.gui = Some(gui);
        Ok(())
    }

    fn editor_closed(&mut self) {
        self.gui = None;
        self.history.clear();
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut nice_plug_egui::Frame) {
        self.draw(ui);
    }
}

impl SpringEditor {
    fn new(params: Arc<SpringParams>, shared: Arc<Shared>) -> Self {
        Self {
            params,
            shared,
            gui: None,
            levels: InOutMeters::default(),
            dry: Falling::default(),
            wet: Falling::default(),
            push: Falling::default(),
            history: VecDeque::new(),
        }
    }

    /// Takes what the audio thread has left since the last frame, `seconds` ago.
    fn follow(&mut self, seconds: f32) {
        let fall = seconds * LINE_FALL_DB_PER_SECOND;
        self.dry.follow(&self.shared.dry, fall);
        self.wet.follow(&self.shared.wet, fall);
        self.push.follow(&self.shared.push, seconds * 2.0 * FALL_DB_PER_SECOND);
        self.history.push_back(Moment { after: seconds, dry: self.dry.0, wet: self.wet.0 });
        let mut kept: f32 = self.history.iter().map(|m| m.after).sum();
        while kept > HISTORY_SECONDS + 0.5 {
            kept -= self.history.pop_front().map_or(kept, |m| m.after);
        }
    }

    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut Ui) {
        let Some(gui) = self.gui.clone() else {
            return;
        };
        let seconds = self.levels.follow(&self.shared.levels, FALL_DB_PER_SECOND);
        self.follow(seconds);
        let (params, shared, levels, history) = (&*self.params, &*self.shared, &self.levels, &self.history);
        let push = if self.push.0 > FLOOR_DB { 10f32.powf(self.push.0 / 20.0) } else { 0.0 };
        ui.ctx().request_repaint();

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                header(ui, |ui| title(ui, &THEME, "OPEN SPRING REVERB"));
                ui.add_space(8.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let (top, controls) = full.split_top_bottom_at_y(full.bottom() - CONTROLS_HEIGHT);
                let (graphs, meters) = top.with_max_y(top.bottom() - GAP).split_left_right_at_x(top.right() - METERS_WIDTH);
                let (echoes, level) = graphs.with_max_x(graphs.right() - GAP).split_left_right_at_fraction(0.6);

                let settings = params.settings();
                let sample_rate = shared.sample_rate.load(Ordering::Relaxed).max(8_000.0);
                draw_echoes(ui.painter(), echoes, &settings, sample_rate, push);
                draw_level(ui.painter(), level.with_min_x(level.left() + GAP), settings.decay_s, history);
                panel(ui.painter(), meters, THEME.panel);
                let bars = Rect::from_min_max(meters.min + Vec2::new(6.0, 30.0), meters.max - Vec2::new(6.0, 28.0));
                levels.show(ui.painter(), &THEME, bars, -60.0..=6.0, &shared.levels);
                draw_controls(ui, controls, &gui.param_setter(), params);
            });
        });
    }
}

/// The springs' colours: those of the left side, and those of the right.
const SIDES: [Color32; 2] = [THEME.accent, Color32::from_rgb(250, 228, 190)];

/// The names of what's drawn, each after its colour, along a graph's title line.
fn legend(painter: &Painter, rect: Rect, mut left: f32, names: &[(&str, Color32)]) {
    for &(name, color) in names {
        painter.circle_filled(Pos2::new(left + 3.0, rect.top() + 15.0), 3.5, color);
        let at = Pos2::new(left + 10.0, rect.top() + 8.0);
        left = painter.text(at, Align2::LEFT_TOP, name, FontId::proportional(12.0), THEME.label).right() + 12.0;
    }
}

/// What the springs make of a click: each line is one echo from one spring, when each pitch of it
/// arrives, and the fainter it is the quieter. The drip's pushes are lines of their own, which light
/// up when a note starts.
fn draw_echoes(painter: &Painter, rect: Rect, s: &Settings, sample_rate: f32, push: f32) {
    panel(painter, rect, THEME.graph);
    panel_title(painter, &THEME, rect, "A CLICK'S ECHOES");
    let inner = Rect::from_min_max(rect.min + Vec2::new(38.0, 34.0), rect.max - Vec2::new(12.0, 22.0));
    let plot = Plot::new(inner, Axis::linear(0.0, ECHOES_MS), Axis::log(ECHOES_HZ.0, ECHOES_HZ.1));
    plot.y_lines(painter, &THEME, [100.0, 200.0, 500.0, 1_000.0, 2_000.0, 5_000.0], Some(100.0), |hz| match hz {
        5_000.0 => "5 kHz".to_owned(),
        hz if hz >= 1_000.0 => format!("{:.0}k", hz / 1_000.0),
        hz => format!("{hz:.0}"),
    });
    for k in 0..=6 {
        let ms = 50.0 * k as f32;
        painter.vline(plot.x_of(ms), inner.y_range(), Stroke::new(1.0, THEME.faint));
        let (align, text) = match k {
            0 => (Align2::LEFT_TOP, "0 ms".to_owned()),
            6 => (Align2::RIGHT_TOP, format!("{ms:.0}")),
            _ => (Align2::CENTER_TOP, format!("{ms:.0}")),
        };
        painter.text(Pos2::new(plot.x_of(ms), inner.bottom() + 5.0), align, text, FontId::proportional(10.0), THEME.dim);
    }

    // One echo's line, `late` ms later than the springs alone would have it.
    let line = |spring: usize, echo: usize, late: f32, from_hz: f32, width: f32, color: Color32, strength: f32| {
        let points = (0..=60).map(|i| {
            let hz = plot.y.value(i as f32 / 60.0);
            let ms = echo_ms(s, spring, echo, hz, sample_rate) + late;
            let light = strength * (1.0 - echo_db(s, spring, echo, hz, sample_rate) / ECHO_FLOOR_DB);
            // In steps, so a line is a few pieces and not sixty.
            let light = (light.min(1.0) * 16.0).round() / 16.0;
            let shown = (from_hz..top_hz(sample_rate)).contains(&hz) && light > 0.0 && ms <= ECHOES_MS;
            // Opaque, since the pieces overlap where they join.
            shown.then(|| (plot.at(ms, hz), mix(THEME.graph, color, light)))
        });
        trace(painter, width, points);
    };
    if s.drip > 0.0 {
        for spring in 0..SPRINGS {
            for (ms, gain) in RATTLE {
                let strength = s.drip.sqrt() * gain.abs() * (0.45 + 0.55 * push);
                line(spring, 0, ms, DRIP_HZ, if ms == 0.0 { 5.0 } else { 2.0 }, THEME.negative, strength);
            }
        }
    }
    let echoes = (ECHOES_MS / echo_ms(s, 0, 0, 0.0, sample_rate)) as usize;
    // The last first, so a loud echo is drawn over a faint one.
    for echo in (0..echoes).rev() {
        for spring in 0..SPRINGS {
            line(spring, echo, 0.0, 0.0, 1.8, SIDES[spring / 2], 1.0);
        }
    }
    let names = [("left", SIDES[0]), ("right", SIDES[1]), ("drip", THEME.negative)];
    legend(painter, rect, rect.left() + 128.0, &names[..if s.drip > 0.0 { 3 } else { 2 }]);
}

/// The input's level and the springs' over the last seconds, and how fast Decay lets them fall.
fn draw_level(painter: &Painter, rect: Rect, decay_s: f32, history: &VecDeque<Moment>) {
    panel(painter, rect, THEME.graph);
    panel_title(painter, &THEME, rect, "LEVEL");
    let inner = Rect::from_min_max(rect.min + Vec2::new(34.0, 34.0), rect.max - Vec2::new(12.0, 22.0));
    let plot = Plot::new(inner, Axis::linear(-HISTORY_SECONDS, 0.0), Axis::linear(HISTORY_DB.0, HISTORY_DB.1));
    plot.y_lines(painter, &THEME, [0.0, -12.0, -24.0, -36.0, -48.0, -60.0], Some(-60.0), |db| format!("{db:.0}"));
    for (seconds, align, text) in [
        (-4.0, Align2::LEFT_TOP, "-4 s"),
        (-3.0, Align2::CENTER_TOP, "-3"),
        (-2.0, Align2::CENTER_TOP, "-2"),
        (-1.0, Align2::CENTER_TOP, "-1"),
        (0.0, Align2::RIGHT_TOP, "now"),
    ] {
        painter.vline(plot.x_of(seconds), inner.y_range(), Stroke::new(1.0, THEME.faint));
        painter.text(Pos2::new(plot.x_of(seconds), inner.bottom() + 5.0), align, text, FontId::proportional(10.0), THEME.dim);
    }

    let mut ago = 0.0;
    let (mut dry, mut wet) = (Vec::new(), Vec::new());
    for moment in history.iter().rev() {
        if ago > HISTORY_SECONDS {
            break;
        }
        dry.push(plot.at(-ago, moment.dry));
        wet.push(plot.at(-ago, moment.wet));
        ago += moment.after;
    }
    dry.reverse();
    wet.reverse();
    fill_to(painter, &wet, inner.bottom(), THEME.accent.gamma_multiply(0.16));
    painter.add(Shape::line(dry, Stroke::new(1.5, THEME.label)));
    painter.add(Shape::line(wet, Stroke::new(2.0, THEME.accent)));
    // The slope to compare the tail with, from the graph's top left corner.
    let end = decay_s.min(HISTORY_SECONDS);
    let slope = [plot.at(-HISTORY_SECONDS, 0.0), plot.at(end - HISTORY_SECONDS, -60.0 * end / decay_s)];
    painter.extend(Shape::dashed_line(&slope, Stroke::new(1.0, THEME.text), 4.0, 4.0));
    legend(painter, rect, rect.left() + 58.0, &[("dry", THEME.label), ("springs", THEME.accent), ("decay", THEME.text)]);
}

fn draw_controls(ui: &mut Ui, area: Rect, setter: &ParamSetter, params: &SpringParams) {
    let cell = (area.width() - 2.0 * GAP) / 7.0;
    let sections = [
        (
            "SPRINGS",
            vec![
                Knob::new(&params.decay, "DECAY").hover("How long the tail takes to fall by 60 dB"),
                Knob::new(&params.tension, "TENSION").hover("Low is a soft, dark tank with short chirps, high a bright, chirpy one"),
                Knob::new(&params.drip, "DRIP").hover("How much the springs rattle when a note starts"),
            ],
        ),
        (
            "TONE",
            vec![
                Knob::new(&params.low_cut, "LOW CUT").hover("Takes lows out of the springs' sound, 12 dB per octave"),
                Knob::new(&params.high_cut, "HIGH CUT").hover("Takes highs out of the springs' sound, 12 dB per octave"),
            ],
        ),
        (
            "OUTPUT",
            vec![
                Knob::new(&params.mix, "MIX").hover("The springs against the dry sound. At 50% both are at full level"),
                Knob::new(&params.output, "OUTPUT").hover("The level after the mix").from_zero(),
            ],
        ),
    ];
    let mut left = area.left();
    for (name, knobs) in sections {
        let rect = Rect::from_min_size(Pos2::new(left, area.top()), Vec2::new(knobs.len() as f32 * cell, area.height()));
        left = rect.right() + GAP;
        panel(ui.painter(), rect, THEME.panel);
        panel_title(ui.painter(), &THEME, rect, name);
        for (i, knob) in knobs.into_iter().enumerate() {
            let at = Rect::from_min_size(rect.min + Vec2::new(i as f32 * cell, 30.0), Vec2::new(cell, area.height() - 30.0));
            knob.show(ui, setter, &THEME, at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spring::Spring;
    use look::headless::Headless;
    use std::f32::consts::TAU;

    const SR: f32 = 48_000.0;

    /// Four seconds of plucked notes through the engine: each frame's peaks of the input, of the
    /// springs and of the drip's push.
    fn play(settings: &Settings) -> Vec<[f32; 3]> {
        let mut engine = Spring::new(SR);
        let samples = (SR / 60.0) as usize;
        let frame = |frame: usize| {
            let mut dry = 0.0f32;
            for i in frame * samples..(frame + 1) * samples {
                // A note every 1.4 seconds, each shorter than the springs' tail.
                let t = (i as f32 / SR - 0.2).rem_euclid(1.4);
                let x: f32 = (1..=6).map(|k| (TAU * 196.0 * k as f32 * t).sin() / k as f32).sum::<f32>() * 0.4 * (-9.0 * t).exp();
                let x = if (i as f32) < 0.2 * SR { 0.0 } else { x };
                dry = dry.max(x.abs());
                engine.process(settings, &mut [x; 2]);
            }
            let (wet, push) = engine.take_peaks();
            [dry, wet, push]
        };
        (0..240).map(frame).collect()
    }

    /// Also draws the README's picture, with notes playing.
    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        let played = play(&Settings::default());
        for (size, picture, tension, drip, decay) in [
            (MIN_SIZE, "spring-reverb-smallest", 0.5, 0.3, 2.0),
            (WINDOW_SIZE, "spring-reverb", 0.5, 0.3, 2.0),
            (MIN_SIZE, "spring-reverb-tight-smallest", 1.0, 1.0, 8.0),
            (WINDOW_SIZE, "spring-reverb-slack", 0.0, 0.0, 0.3),
        ] {
            let plugin = crate::OpenSpringReverb::default();
            let (params, shared) = (plugin.params.clone(), plugin.shared.clone());
            shared.sample_rate.store(SR, Ordering::Relaxed);
            let mut editor = SpringEditor::new(params.clone(), shared);
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            let gui = window.gui();
            let setter = gui.param_setter();
            for (param, value) in [(&params.tension, tension), (&params.drip, drip), (&params.decay, decay)] {
                setter.set_parameter(param, value);
            }
            for [dry, wet, push] in &played {
                editor.shared.dry.store(*dry);
                editor.shared.wet.store(*wet);
                editor.shared.push.store(*push);
                editor.follow(1.0 / 60.0);
            }
            editor.gui = Some(gui);
            for _ in 0..2 {
                // The last levels hold while the pictures are drawn.
                if let Some([dry, wet, push]) = played.last() {
                    editor.shared.dry.store(*dry);
                    editor.shared.wet.store(*wet);
                    editor.shared.push.store(push.max(0.6));
                }
                editor.shared.levels.store([0.3, 0.24], [0.42, 0.5]);
                // As if no time had passed, so a slow machine draws the same picture.
                editor.levels = InOutMeters::default();
                window.frame(vec![], |ui| editor.draw(ui));
            }
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            for control in ["DECAY: ", "TENSION: ", "DRIP: ", "LOW CUT: ", "HIGH CUT: ", "MIX: ", "OUTPUT: "] {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }
}
