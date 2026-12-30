//! The window: the grains over the buffer they read, their pitch and place between the speakers, and the
//! controls.

use crate::grains::{Playing, MAX_DELAY_S, MAX_GRAINS, MAX_PITCH_ST, SPREAD_S};
use crate::view::{Grains, Shared, STEP_S};
use crate::GranularParams;
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use look::{at_right, fill_to, header, knob_row, legend, mix, panel, panel_title, title, waveform, Axis, InOutMeters, Knob, Plot, Theme};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::Arc;

/// The family's look, in the plugin's own accent (ADR 0018 at the root). The feedback is in the colour for
/// below a knob's origin.
const THEME: Theme = Theme::new(Color32::from_rgb(110, 200, 220));

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(760.0, 490.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(660.0, 410.0);
const CONTROLS_HEIGHT: f32 = 118.0;
const METERS_WIDTH: f32 = 116.0;
const PAN_WIDTH: f32 = 128.0;
const BUFFER_HEIGHT: f32 = 0.3;
const GAP: f32 = 8.0;
const FALL_DB_PER_SECOND: f32 = 30.0;
/// The quietest level the buffer's picture shows, in dB.
const FLOOR_DB: f32 = -48.0;
/// The points along a grain's shape: enough for the shortest fade of the longest grain.
const SHAPE_POINTS: usize = 80;
/// The spans the time axis can have, in seconds, and the step between its lines.
const SPANS: [(f32, f32); 4] = [(0.5, 0.1), (1.0, 0.2), (2.0, 0.5), (3.0, 0.5)];

pub type Editor = EguiEditor<GranularEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<GranularParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        GranularEditor::new(params, shared),
    )
}

pub struct GranularEditor {
    params: Arc<GranularParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    levels: InOutMeters,
    grains: Grains,
}

impl NiceEguiApp for GranularEditor {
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
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut nice_plug_egui::Frame) {
        self.draw(ui);
    }
}

impl GranularEditor {
    fn new(params: Arc<GranularParams>, shared: Arc<Shared>) -> Self {
        Self { params, shared, gui: None, levels: InOutMeters::default(), grains: Grains::default() }
    }

    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut Ui) {
        let Some(gui) = self.gui.clone() else {
            return;
        };
        let (params, shared) = (self.params.clone(), self.shared.clone());
        self.levels.follow(&shared.levels, FALL_DB_PER_SECOND);
        self.grains = shared.grains().unwrap_or(self.grains);
        ui.ctx().request_repaint();

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                header(ui, |ui| {
                    title(ui, &THEME, "OPEN GRANULAR DELAY");
                    at_right(ui, |ui| {
                        let text = overlap_text(params.grain.value(), params.density.value());
                        ui.label(egui::RichText::new(text).size(12.0).color(THEME.label));
                    });
                });
                ui.add_space(8.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let (top, controls) = full.split_top_bottom_at_y(full.bottom() - CONTROLS_HEIGHT);
                let (graphs, meters) = top.with_max_y(top.bottom() - GAP).split_left_right_at_x(top.right() - METERS_WIDTH);
                let (time, pan) = graphs.with_max_x(graphs.right() - GAP).split_left_right_at_x(graphs.right() - GAP - PAN_WIDTH);

                draw_time(ui.painter(), time.with_max_x(time.right() - GAP), &params, &shared, &self.grains);
                draw_pitch_and_pan(ui.painter(), pan, &self.grains, shared.is_stereo());
                self.levels.show(ui.painter(), &THEME, meters, -60.0..=6.0, &shared.levels);
                draw_controls(ui, controls, &gui.param_setter(), &params);
            });
        });
    }
}

/// How many grains overlap, or how long the gaps between them are.
fn overlap_text(grain_ms: f32, density_hz: f32) -> String {
    let overlap = grain_ms * 0.001 * density_hz;
    if overlap < 1.0 {
        format!("{:.0} ms of silence between grains", 1_000.0 / density_hz - grain_ms)
    } else {
        format!("{overlap:.1} grains at a time")
    }
}

/// Where the grains start from, in seconds: the delay as the engine takes it, never less than a grain.
fn delay_s(params: &GranularParams) -> f32 {
    params.delay.value().clamp(0.0, MAX_DELAY_S).max(params.grain.value() * 0.001)
}

/// The state's name, its colour, and what there is to say about it.
fn state(params: &GranularParams, sounding: bool) -> (&'static str, Color32, String) {
    let (feedback, grain) = (params.feedback.value(), params.grain.value());
    if params.mix.value() <= 0.0 {
        return ("MIX IS AT 0%", THEME.warn, "You don't hear the grains".to_owned());
    }
    if !sounding {
        return ("SILENT", THEME.label, "Nothing to play back yet".to_owned());
    }
    let detail = if params.delay.value() * 1_000.0 < grain - 0.5 {
        format!("Delay is held at one grain, {grain:.0} ms")
    } else if feedback > 0.0 {
        // The grains are averaged and the lows are cut, so it can only be more.
        format!("Each repeat is at least {:.1} dB quieter", -20.0 * feedback.log10())
    } else {
        String::new()
    };
    ("PLAYING", THEME.level, detail)
}

/// The grains on the time behind the input, now at the right, each over the stretch of the buffer it plays.
fn draw_time(painter: &Painter, rect: Rect, params: &GranularParams, shared: &Shared, grains: &Grains) {
    panel(painter, rect, THEME.graph);
    let (delay, spread) = (delay_s(params), params.spread.value() * SPREAD_S);
    let furthest = delay + spread + params.grain.value() * 0.001 + 0.03;
    let (span, line) = SPANS.into_iter().find(|(span, _)| *span >= furthest).unwrap_or(SPANS[SPANS.len() - 1]);
    let history = shared.history((span / STEP_S).round() as usize);
    let sounding = history.iter().flatten().any(|&peak| peak > 0.001);

    let (name, color, detail) = state(params, sounding);
    let said = painter.text(rect.min + Vec2::new(12.0, 6.0), Align2::LEFT_TOP, name, FontId::proportional(15.0), color);
    let names = [("Grain", THEME.accent), ("Input", THEME.label), ("Feedback", THEME.negative)];
    legend(painter, &THEME, rect.with_min_x(said.right()), 18.0, names);
    let end = rect.right_bottom() - Vec2::new(12.0, 7.0);
    painter.text(end, Align2::RIGHT_BOTTOM, detail, FontId::proportional(12.0), THEME.text);

    let area = Rect::from_min_max(rect.min + Vec2::new(12.0, 48.0), rect.max - Vec2::new(12.0, 42.0));
    let plot = Plot::new(area, Axis::linear(span, 0.0), Axis::linear(0.0, 1.0));
    let (lanes, buffer) = area.split_top_bottom_at_fraction(1.0 - BUFFER_HEIGHT);
    let lanes = lanes.with_max_y(lanes.bottom() - 6.0);

    // Where the next grains start: the delay, and as far behind it as Spread scatters them.
    let (from, to) = (plot.x_of(delay + spread), plot.x_of(delay));
    painter.rect_filled(Rect::from_x_y_ranges(from..=to, area.y_range()), 0.0, mix(THEME.graph, THEME.accent, 0.13));
    for i in 0..=(span / line).round() as usize {
        let (seconds, x) = (i as f32 * line, plot.x_of(i as f32 * line));
        painter.vline(x, area.y_range(), Stroke::new(1.0, THEME.faint));
        let (text, align) = match i {
            0 => ("now".to_owned(), Align2::RIGHT_TOP),
            _ if x < area.left() + 1.0 => (format!("{seconds} s ago"), Align2::LEFT_TOP),
            _ => (format!("{seconds:.1} s"), Align2::CENTER_TOP),
        };
        painter.text(Pos2::new(x, area.bottom() + 4.0), align, text, FontId::proportional(10.0), THEME.dim);
    }
    painter.vline(to, area.y_range(), Stroke::new(1.5, THEME.accent));
    let label = |x: f32, align: Align2, text: &str| {
        painter.text(Pos2::new(x, area.top() - 3.0), align, text, FontId::proportional(10.0), THEME.accent);
    };
    label(to + 3.0, Align2::LEFT_BOTTOM, "DELAY");
    if to - from > 48.0 {
        label(to - 6.0, Align2::RIGHT_BOTTOM, "SPREAD");
    }

    draw_buffer(painter, buffer, &history);
    let count = lane_count(params);
    let height = (lanes.height() / count as f32).min(40.0);
    let clipped = painter.with_clip_rect(area.intersect(painter.clip_rect()));
    for grain in grains.iter() {
        // The first lanes are at the bottom, by the buffer.
        let bottom = lanes.bottom() - (grain.number as usize % count) as f32 * height;
        draw_grain(&clipped, &plot, grain, bottom, height - 2.0, buffer);
    }
}

/// Enough lanes for the grains that overlap, so two that play at once are never in the same one.
fn lane_count(params: &GranularParams) -> usize {
    let overlap = params.grain.value() * 0.001 * params.density.value();
    (overlap.ceil() as usize + 1).clamp(3, MAX_GRAINS)
}

/// What's in the buffer: the input above the line, and what the feedback has added below it.
fn draw_buffer(painter: &Painter, rect: Rect, history: &[[f32; 2]]) {
    let (above, below) = rect.split_top_bottom_at_fraction(0.5);
    for (i, (half, color)) in [(above, THEME.label), (below, THEME.negative)].into_iter().enumerate() {
        // Each one's own half of a waveform that's mirrored about the line.
        let half = painter.with_clip_rect(half.intersect(painter.clip_rect()));
        waveform(&half, rect, FLOOR_DB, history.iter().map(|peaks| (peaks[i], mix(THEME.graph, color, 0.8))));
    }
    painter.hline(rect.x_range(), rect.center().y, Stroke::new(1.0, THEME.grid));
}

/// One grain: as wide as the stretch it plays, as high as its fades have it there, filled as far as it has
/// played, with a line down to where it reads the buffer.
fn draw_grain(painter: &Painter, plot: &Plot, grain: &Playing, bottom: f32, height: f32, buffer: Rect) {
    // How far behind the input the part it plays at an age is now.
    let x_of = |age: f32| plot.x_of(grain.delay_s + (grain.age_s - age) * grain.rate);
    let shape = |from: f32, to: f32| -> Vec<Pos2> {
        let point = |i: usize| {
            let age = from + (to - from) * i as f32 / SHAPE_POINTS as f32;
            Pos2::new(x_of(age), bottom - grain.level(age) * height)
        };
        (0..=SHAPE_POINTS).map(point).collect()
    };
    let level = grain.level(grain.age_s);
    fill_to(painter, &shape(0.0, grain.length_s), bottom, THEME.accent.gamma_multiply(0.22));
    fill_to(painter, &shape(0.0, grain.age_s.min(grain.length_s)), bottom, THEME.accent.gamma_multiply(0.6));
    painter.add(egui::Shape::line(shape(0.0, grain.length_s), Stroke::new(1.0, THEME.accent)));
    let x = plot.x_of(grain.delay_s);
    painter.vline(x, bottom..=buffer.bottom(), Stroke::new(1.0, Color32::WHITE.gamma_multiply(0.12 + 0.3 * level)));
    painter.vline(x, bottom - height..=bottom, Stroke::new(2.0, Color32::WHITE));
}

/// Each grain's pitch and where it is between the speakers, as large as it is loud.
fn draw_pitch_and_pan(painter: &Painter, rect: Rect, grains: &Grains, stereo: bool) {
    panel(painter, rect, THEME.graph);
    panel_title(painter, &THEME, rect, "PITCH AND PAN");
    let area = Rect::from_min_max(rect.min + Vec2::new(36.0, 40.0), rect.max - Vec2::new(14.0, 26.0));
    let plot = Plot::new(area, Axis::linear(-1.0, 1.0), Axis::linear(-MAX_PITCH_ST, MAX_PITCH_ST));
    plot.y_lines(painter, &THEME, [-12.0, -6.0, 0.0, 6.0, 12.0], Some(0.0), |st| if st > 0.0 { format!("+{st}") } else { format!("{st}") });
    painter.vline(area.center().x, area.y_range(), Stroke::new(1.0, THEME.grid));
    let below = area.bottom() + 6.0;
    let sides = if stereo { [("L", area.left()), ("R", area.right())] } else { [("", area.left()), ("mono", area.center().x)] };
    for (side, x) in sides {
        painter.text(Pos2::new(x, below), Align2::CENTER_TOP, side, FontId::proportional(10.0), THEME.dim);
    }
    for grain in grains.iter() {
        let level = grain.level(grain.age_s);
        // The engine's pan is positive on the left.
        let at = plot.at(if stereo { -grain.pan } else { 0.0 }, 12.0 * grain.rate.max(1e-3).log2());
        painter.circle(at, 2.0 + 4.0 * level, THEME.accent.gamma_multiply(0.25 + 0.45 * level), Stroke::new(1.0, THEME.accent));
    }
}

fn draw_controls(ui: &mut Ui, area: Rect, setter: &ParamSetter, params: &GranularParams) {
    let unit = (area.width() - 2.0 * GAP) / 8.0;
    let (grains, rest) = area.split_left_right_at_x(area.left() + 4.0 * unit);
    let rest = rest.with_min_x(rest.left() + GAP);
    let (delay, sound) = rest.split_left_right_at_x(rest.left() + 3.0 * unit);
    let sound = sound.with_min_x(sound.left() + GAP);
    for (rect, name) in [(grains, "GRAINS"), (delay, "DELAY"), (sound, "SOUND")] {
        panel(ui.painter(), rect, THEME.panel);
        panel_title(ui.painter(), &THEME, rect, name);
    }
    let knobs = |rect: Rect| rect.with_min_y(rect.top() + 30.0);
    let row = [
        Knob::new(&params.grain, "GRAIN").hover("The length of each grain"),
        Knob::new(&params.density, "DENSITY").hover("How many grains start each second. Few short ones leave gaps"),
        Knob::new(&params.pitch, "PITCH").hover("The pitch of the grains").origin(0.0),
        Knob::new(&params.spread, "SPREAD").hover("Scatters the grains, up to half a second further back, and pans them apart"),
    ];
    knob_row(ui, setter, &THEME, knobs(grains), row);
    let row = [
        Knob::new(&params.delay, "DELAY").hover("How far back the grains play from. Never less than one grain"),
        Knob::new(&params.feedback, "FEEDBACK").hover("How much of the grains goes back in, to repeat").color(THEME.negative),
        Knob::new(&params.tone, "TONE")
            .hover("Takes the lows below this out of each repeat")
            .color(THEME.negative)
            .active(params.feedback.value() > 0.0),
    ];
    knob_row(ui, setter, &THEME, knobs(delay), row);
    let row = [Knob::new(&params.mix, "MIX").hover("The grains against the dry sound. At 50% both are at full level").origin(0.5)];
    knob_row(ui, setter, &THEME, knobs(sound), row);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grains::{GranularDelay, Settings};
    use crate::view::History;
    use look::headless::Headless;
    use nice_plug::params::InternalParamMut;

    const SR: f32 = 48_000.0;

    /// Plucked notes, each dying away.
    fn plucks(i: usize) -> f32 {
        let note = i / 16_000;
        let at = (i % 16_000) as f32 / SR;
        0.6 * (-at * 7.0).exp() * (std::f32::consts::TAU * [55.0, 82.4, 65.4, 73.4][note % 4] * at).sin()
    }

    fn set_to(param: &FloatParam, value: f32) {
        // SAFETY: nothing else uses the parameters while a test sets one.
        unsafe { param._internal_set_plain_value(value) };
    }

    #[test]
    fn grains_that_play_at_once_have_lanes_of_their_own() {
        let params = GranularParams::default();
        for (grain, density) in [(80.0, 1.0), (150.0, 8.0), (400.0, 40.0), (333.0, 17.3)] {
            set_to(&params.grain, grain);
            set_to(&params.density, density);
            let mut engine = GranularDelay::new(SR);
            let settings = Settings { grain_ms: grain, density_hz: density, ..Settings::default() };
            let lanes = lane_count(&params);
            for i in 0..48_000 {
                engine.process(&settings, &mut [0.0; 2]);
                if i % 97 == 0 {
                    let numbers: Vec<_> = engine.playing().map(|grain| grain.number).collect();
                    let apart = numbers.iter().max().unwrap_or(&0) - numbers.iter().min().unwrap_or(&0);
                    assert!((apart as usize) < lanes, "{numbers:?} in {lanes} lanes");
                }
            }
        }
    }

    /// Also draws the README's picture.
    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        type Turn = fn(&GranularParams);
        // Whether anything is played, on how many channels, and what the window says.
        let cases: [(&str, Turn, bool, usize, &str); 8] = [
            (
                "",
                |p| {
                    set_to(&p.grain, 180.0);
                    set_to(&p.density, 22.0);
                    set_to(&p.pitch, 7.0);
                    set_to(&p.spread, 0.6);
                    set_to(&p.feedback, 0.45);
                },
                true,
                2,
                "PLAYING",
            ),
            ("-defaults", |p| set_to(&p.mix, 0.0), true, 2, "MIX IS AT 0%"),
            ("-silent", |_| {}, false, 2, "SILENT"),
            ("-clean", |p| set_to(&p.spread, 0.0), true, 1, "PLAYING"),
            (
                "-dense",
                |p| {
                    set_to(&p.grain, 400.0);
                    set_to(&p.density, 40.0);
                    set_to(&p.pitch, -12.0);
                    set_to(&p.spread, 1.0);
                    set_to(&p.feedback, 0.9);
                    set_to(&p.delay, 2.0);
                },
                true,
                2,
                "PLAYING",
            ),
            (
                "-gaps",
                |p| {
                    set_to(&p.grain, 80.0);
                    set_to(&p.density, 4.0);
                    set_to(&p.pitch, 12.0);
                    set_to(&p.delay, 0.6);
                },
                true,
                2,
                "PLAYING",
            ),
            ("-shortest", |p| set_to(&p.delay, 0.0), true, 2, "PLAYING"),
            (
                "-near-and-wide",
                |p| {
                    set_to(&p.grain, 80.0);
                    set_to(&p.delay, 0.0);
                    set_to(&p.density, 30.0);
                    set_to(&p.spread, 1.0);
                },
                true,
                2,
                "PLAYING",
            ),
        ];
        let controls = ["GRAIN: ", "DENSITY: ", "PITCH: ", "SPREAD: ", "DELAY: ", "FEEDBACK: ", "TONE: ", "MIX: "];
        // At the same time, since drawing takes a while.
        std::thread::scope(|scope| {
            for (size, suffix) in [(WINDOW_SIZE, ""), (MIN_SIZE, "-smallest")] {
                for (name, turn, heard, channels, says) in cases {
                    scope.spawn(move || {
                        let plugin = crate::OpenGranularDelay::default();
                        let (params, shared) = (plugin.params.clone(), plugin.shared.clone());
                        set_to(&params.mix, 0.5);
                        turn(&params);
                        shared.set_channels(channels);
                        let settings = Settings {
                            mix: params.mix.value(),
                            grain_ms: params.grain.value(),
                            density_hz: params.density.value(),
                            pitch_st: params.pitch.value(),
                            spread: params.spread.value(),
                            feedback: params.feedback.value(),
                            low_cut_hz: params.tone.value(),
                            delay_s: params.delay.value(),
                        };
                        let (mut engine, mut history) = (GranularDelay::new(SR), History::new(SR));
                        for i in 0..153_600 {
                            let x = if heard { plucks(i) } else { 0.0 };
                            engine.process(&settings, &mut [x; 2][..channels]);
                            history.push(&shared, engine.written());
                        }
                        shared.tell(&engine);
                        let mut editor = GranularEditor::new(params.clone(), shared.clone());
                        let mut window = Headless::new(size.width, size.height);
                        THEME.apply(window.ctx());
                        editor.gui = Some(window.gui());
                        for _ in 0..2 {
                            // As if no time had passed, so a slow machine draws the same picture.
                            editor.levels = InOutMeters::default();
                            if heard {
                                shared.levels.store([0.45, 0.45], [0.55, 0.5]);
                            }
                            window.frame(vec![], |ui| editor.draw(ui));
                        }
                        assert_eq!(state(&params, heard).0, says, "{name}");
                        window.picture(&format!("granular-delay{name}{suffix}"));
                        if size.width > MIN_SIZE.width {
                            return;
                        }
                        let names = window.tab_through(|ui| editor.draw(ui));
                        for control in controls {
                            assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
                        }
                    });
                }
            }
        });
    }
}
