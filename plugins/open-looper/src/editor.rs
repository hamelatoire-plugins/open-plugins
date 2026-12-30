//! The window: the loop with the playing position, over the switches, what each would do now, and the knobs.

use crate::looper::Doing;
use crate::view::{Presses, Seen, Shared};
use crate::{LengthParam, LooperParams};
use egui::{Align2, Button, Color32, FontId, Painter, Pos2, Rect, Role, Sense, Stroke, Ui, Vec2, WidgetInfo};
use look::{
    at_right, choice, focus_outline, header, knob_row, legend, mix, panel, panel_title, set, title, waveform, InOutMeters, Knob, Theme,
    KNOB_SIZE,
};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::Arc;

/// The family's look, in the plugin's own accent (ADR 0018 at the root). The last overdub is in the colour
/// for below a knob's origin.
const THEME: Theme = Theme::new(Color32::from_rgb(200, 140, 245));

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(760.0, 490.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(660.0, 410.0);
const SWITCHES_HEIGHT: f32 = 62.0;
const KNOBS_HEIGHT: f32 = 118.0;
const METERS_WIDTH: f32 = 116.0;
const GAP: f32 = 8.0;
const FALL_DB_PER_SECOND: f32 = 30.0;
/// The quietest level the waveform shows, in dB.
const FLOOR_DB: f32 = -36.0;
/// How long a button that acts when it's pressed holds its switch on or off, at least, in seconds.
const PRESS_SECONDS: f64 = 0.1;

pub type Editor = EguiEditor<LooperEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<LooperParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        LooperEditor::new(params, shared),
    )
}

/// A button for a switch that acts when it's turned on, such as Undo. The button turns it on and lets go once
/// the engine has seen it, so the next click works too (ADR 0003).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Press {
    #[default]
    Idle,
    /// It was still on, from a session or automation, so it's turned off first. In egui's time.
    LettingGo(f64),
    On(f64),
}

impl Press {
    /// What the switch is to be set to now, if anything. `seen` is how the engine last had it.
    fn follow(&mut self, clicked: bool, on: bool, seen: bool, now: f64) -> Option<bool> {
        let (next, to) = match *self {
            Self::Idle if clicked && (on || seen) => (Self::LettingGo(now), false),
            Self::Idle if clicked => (Self::On(now), true),
            Self::LettingGo(since) if !seen && now - since >= PRESS_SECONDS => (Self::On(now), true),
            Self::On(since) if seen && now - since >= PRESS_SECONDS => (Self::Idle, false),
            _ => return None,
        };
        *self = next;
        Some(to)
    }
}

pub struct LooperEditor {
    params: Arc<LooperParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    levels: InOutMeters,
    undo: Press,
    redo: Press,
    clear: Press,
}

impl NiceEguiApp for LooperEditor {
    fn build(
        &mut self,
        ctx: egui::Context,
        gui: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        THEME.apply(&ctx);
        self.gui = Some(gui);
        (self.undo, self.redo, self.clear) = Default::default();
        Ok(())
    }

    fn editor_closed(&mut self) {
        self.gui = None;
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut nice_plug_egui::Frame) {
        self.draw(ui);
    }
}

impl LooperEditor {
    fn new(params: Arc<LooperParams>, shared: Arc<Shared>) -> Self {
        Self { params, shared, gui: None, levels: InOutMeters::default(), undo: Press::Idle, redo: Press::Idle, clear: Press::Idle }
    }

    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut Ui) {
        let Some(gui) = self.gui.clone() else {
            return;
        };
        let (params, shared) = (self.params.clone(), self.shared.clone());
        self.levels.follow(&shared.levels, FALL_DB_PER_SECOND);
        ui.ctx().request_repaint();
        let (seen, host_tempo) = (shared.seen(), shared.host_tempo());

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                header(ui, |ui| {
                    title(ui, &THEME, "OPEN LOOPER");
                    at_right(ui, |ui| {
                        let text = match host_tempo {
                            Some(bpm) => format!("{bpm:.1} BPM, from the host"),
                            None => format!("No host tempo: {}", params.bpm),
                        };
                        ui.label(egui::RichText::new(text).size(12.0).color(THEME.label));
                    });
                });
                ui.add_space(8.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let (top, knobs) = full.split_top_bottom_at_y(full.bottom() - KNOBS_HEIGHT);
                let (graph, switches) = top.with_max_y(top.bottom() - GAP).split_top_bottom_at_y(top.bottom() - GAP - SWITCHES_HEIGHT);
                let (wave, meters) = graph.with_max_y(graph.bottom() - GAP).split_left_right_at_x(graph.right() - METERS_WIDTH);

                draw_loop(ui.painter(), wave.with_max_x(wave.right() - GAP), &params, &shared, &seen);
                self.levels.show(ui.painter(), &THEME, meters, -60.0..=6.0, &shared.levels);
                self.draw_switches(ui, switches, &gui.param_setter(), &params, &seen, shared.presses());
                draw_knobs(ui, knobs, &gui.param_setter(), &params, host_tempo.is_some());
            });
        });
    }

    fn draw_switches(&mut self, ui: &mut Ui, area: Rect, setter: &ParamSetter, params: &LooperParams, seen: &Seen, presses: Presses) {
        let width = (area.width() - 4.0 * GAP) / 5.0;
        let cell = |i: usize| Rect::from_min_size(area.min + Vec2::new(i as f32 * (width + GAP), 0.0), Vec2::new(width, area.height()));
        let has_loop = !matches!(seen.doing, Doing::Nothing | Doing::Waiting);

        let (record, play) = (params.record.value(), params.play.value());
        let hover = "Records a loop, or adds to the one that plays, for as long as it's on";
        if switch(ui, cell(0), "RECORD", record_text(record, play, seen), hover, record, true, THEME.clip) {
            set(setter, &params.record, !record);
        }
        let text = match (play, has_loop) {
            (true, true) => "Off stops the loop",
            (false, true) => "On plays the loop",
            (true, false) => "Plays the next loop",
            (false, false) => "Nothing will play",
        };
        if switch(ui, cell(1), "PLAY", text, "Off stops the loop and keeps it", play, true, THEME.level) {
            set(setter, &params.play, !play);
        }

        let now = ui.input(|i| i.time);
        let undo = if seen.can_undo { "Takes the overdub out" } else { "Nothing to undo" };
        let redo = if seen.can_redo { "Puts the overdub back" } else { "Nothing to redo" };
        let clear = if has_loop { "Deletes the loop" } else { "Nothing to clear" };
        let buttons = [
            (&mut self.undo, &params.undo, presses.undo, "UNDO", undo, seen.can_undo, "Takes out what you last added to the loop"),
            (&mut self.redo, &params.redo, presses.redo, "REDO", redo, seen.can_redo, "Puts back what Undo took out"),
            (&mut self.clear, &params.clear, presses.clear, "CLEAR", clear, has_loop, "Throws the loop away. Undo can't bring it back"),
        ];
        for (i, (press, param, seen, name, text, active, hover)) in buttons.into_iter().enumerate() {
            let lit = *press != Press::Idle;
            let clicked = switch(ui, cell(i + 2), name, text, hover, lit, active, THEME.accent);
            if let Some(to) = press.follow(clicked, param.value(), seen, now) {
                set(setter, param, to);
            }
        }
    }
}

/// What Record does now.
fn record_text(on: bool, play: bool, seen: &Seen) -> &'static str {
    match seen.doing {
        _ if on && seen.record_held => "Turn it off, then on",
        Doing::Nothing => "Records a loop",
        Doing::Waiting => "Starts on the bar line",
        Doing::Recording => "Off ends the loop",
        Doing::Finishing => "Ends on the bar line",
        Doing::Overdubbing => "Off stops adding",
        Doing::Playing | Doing::Stopped if !play => "Needs Play on to add",
        Doing::Playing | Doing::Stopped => "Adds to the loop",
    }
}

/// A large button with its name, and under it what pressing it does now. Returns whether it was clicked.
#[allow(clippy::too_many_arguments)] // Each is one thing to draw, and all differ between the five.
fn switch(ui: &mut Ui, rect: Rect, name: &str, text: &str, hover: &str, on: bool, active: bool, color: Color32) -> bool {
    let fill = if on { THEME.lit(color) } else { THEME.panel };
    let response = ui.put(rect, Button::selectable(on, "").fill(fill).corner_radius(6.0));
    response.widget_info(|| WidgetInfo::selected(Role::Button, active, on, format!("{name}: {text}")));
    focus_outline(ui, &response, rect, 6.0);
    let [strong, quiet] = match (on, active) {
        (true, _) => [Color32::WHITE; 2],
        (false, true) => [THEME.text, THEME.label],
        (false, false) => [THEME.dim; 2],
    };
    let center = rect.center();
    ui.painter().text(center - Vec2::new(0.0, 1.0), Align2::CENTER_BOTTOM, name, FontId::proportional(17.0), strong);
    ui.painter().text(center + Vec2::new(0.0, 5.0), Align2::CENTER_TOP, text, FontId::proportional(11.5), quiet);
    response.on_hover_text(hover).clicked()
}

/// The state's name, its colour, and what there is to say about it.
fn state(seen: &Seen, params: &LooperParams) -> (&'static str, Color32, String) {
    let bars = |n: u32| if n == 1 { "1 bar".to_owned() } else { format!("{n} bars") };
    let length = || format!("{}, {:.1} s", bars(seen.bars), seen.seconds);
    match seen.doing {
        Doing::Nothing => ("EMPTY", THEME.label, String::new()),
        Doing::Waiting => ("WAITING", THEME.warn, "Recording starts on the next bar line".to_owned()),
        Doing::Recording => {
            let bar = ((seen.position * seen.bars as f32) as u32 + 1).min(seen.bars);
            ("RECORDING", THEME.clip, format!("Bar {bar} of {}", seen.bars))
        }
        Doing::Finishing => ("RECORDING", THEME.clip, format!("Ends after {}", bars(seen.bars))),
        Doing::Overdubbing => ("OVERDUBBING", THEME.negative, length()),
        Doing::Playing if seen.own_tempo => ("PLAYING", THEME.level, format!("{}, not at the song's tempo", length())),
        Doing::Playing => ("PLAYING", THEME.level, length()),
        Doing::Stopped if params.play.value() => ("STOPPED", THEME.label, length()),
        Doing::Stopped => ("STOPPED", THEME.label, format!("{}, kept until you clear it", length())),
    }
}

/// The loop's waveform with its bars and beats, the last overdub in another colour, and where it's playing.
fn draw_loop(painter: &Painter, rect: Rect, params: &LooperParams, shared: &Shared, seen: &Seen) {
    panel(painter, rect, THEME.graph);
    let (name, color, detail) = state(seen, params);
    let small = FontId::proportional(12.0);
    let said = painter.text(rect.min + Vec2::new(12.0, 6.0), Align2::LEFT_TOP, name, FontId::proportional(15.0), color);
    let detail = painter.text(Pos2::new(rect.right() - 12.0, rect.top() + 8.0), Align2::RIGHT_TOP, detail, small, THEME.label);
    let area = Rect::from_min_max(rect.min + Vec2::new(12.0, 32.0), rect.max - Vec2::new(12.0, 20.0));
    let empty = |first: String, second: &str| {
        painter.text(area.center() - Vec2::new(0.0, 2.0), Align2::CENTER_BOTTOM, first, FontId::proportional(16.0), THEME.text);
        painter.text(area.center() + Vec2::new(0.0, 6.0), Align2::CENTER_TOP, second, FontId::proportional(12.0), THEME.label);
    };
    let upcoming = params.length.value().bars();
    match seen.doing {
        Doing::Nothing => {
            let most = if upcoming == 1 { "1 bar".to_owned() } else { format!("up to {upcoming} bars") };
            return empty(format!("Turn Record on to record {most}"), "While the song plays, it starts on the next bar line");
        }
        Doing::Waiting => return empty("Get ready".to_owned(), "Turn Record off to call it off"),
        _ => {}
    }

    let x_of = |position: f32| area.left() + position * area.width();
    let beats = seen.beats.max(1.0);
    for beat in 1..beats.ceil() as u32 {
        painter.vline(x_of(beat as f32 / beats), area.y_range(), Stroke::new(1.0, THEME.faint));
    }
    for bar in 0..seen.bars {
        let x = x_of(bar as f32 / seen.bars as f32);
        painter.vline(x, area.y_range(), Stroke::new(1.0, THEME.grid));
        let at = Pos2::new(x + 1.0, area.bottom() + 4.0);
        painter.text(at, Align2::LEFT_TOP, format!("{}", bar + 1), FontId::proportional(10.0), THEME.dim);
    }

    // What both have is the loop's own. What only one has came with the last overdub: heard, or taken out.
    let wave = shared.wave();
    let level = if seen.doing == Doing::Stopped { 0.6 } else { 1.0 };
    let own = mix(THEME.graph, THEME.accent, level);
    let apart = mix(THEME.graph, THEME.negative, if seen.can_redo { 0.5 * level } else { level });
    let more = wave.iter().map(|&[with, without]| match with >= without {
        true => (with, apart),
        // Feedback has worn the loop down here, and undoing it brings this back.
        false if seen.can_redo => (without, own),
        false => (without, THEME.off),
    });
    if seen.can_undo || seen.can_redo {
        waveform(painter, area, FLOOR_DB, more);
        let between = Rect::from_min_max(Pos2::new(said.right(), rect.top()), Pos2::new(detail.left() - 8.0, rect.bottom()));
        let last = if seen.can_redo { "Overdub, taken out" } else { "Last overdub" };
        legend(painter, &THEME, between, 16.0, [("Loop", own), (last, apart)]);
    }
    waveform(painter, area, FLOOR_DB, wave.iter().map(|&[with, without]| (with.min(without), own)));

    let color = match seen.doing {
        Doing::Recording | Doing::Finishing => THEME.clip,
        Doing::Stopped => return,
        _ => Color32::WHITE,
    };
    painter.vline(x_of(seen.position), area.y_range(), Stroke::new(2.0, color));
}

fn draw_knobs(ui: &mut Ui, area: Rect, setter: &ParamSetter, params: &LooperParams, host_tempo: bool) {
    let (new, sound) = area.split_left_right_at_fraction(0.53);
    let new = new.with_max_x(new.right() - GAP);
    panel(ui.painter(), new, THEME.panel);
    panel_title(ui.painter(), &THEME, new, "NEXT LOOP, AT MOST");
    panel(ui.painter(), sound, THEME.panel);
    panel_title(ui.painter(), &THEME, sound, "SOUND");

    let (lengths, tempo) = new.split_left_right_at_x(new.right() - 96.0);
    let row = Rect::from_min_size(lengths.min + Vec2::new(12.0, 30.0 + KNOB_SIZE / 2.0 - 11.0), Vec2::new(lengths.width() - 12.0, 22.0));
    let mut child =
        ui.new_child(egui::UiBuilder::new().id_salt("length").max_rect(row).layout(egui::Layout::left_to_right(egui::Align::Min)));
    child.spacing_mut().item_spacing.x = 4.0;
    let width = (row.width() - 12.0) / 4.0;
    let current = params.length.value();
    for value in [LengthParam::One, LengthParam::Two, LengthParam::Four, LengthParam::Eight] {
        let name = LengthParam::variants()[value.to_index()];
        if choice(&mut child, current == value, name, "The most bars the next loop records", width).clicked() && current != value {
            set(setter, &params.length, value);
        }
    }
    let tempo = tempo.with_min_y(tempo.top() + 30.0);
    let hover = "The tempo when the host gives none, in 4/4";
    Knob::new(&params.bpm, "TEMPO").spoken("Tempo without a host").hover(hover).active(!host_tempo).show(ui, setter, &THEME, tempo);

    let knobs = [
        Knob::new(&params.feedback, "FEEDBACK").hover("How much of the loop stays on each pass while you add to it"),
        Knob::new(&params.mix, "MIX").hover("The loop against the input while it plays. At 50% both are at full level").origin(0.5),
        Knob::new(&params.gain, "GAIN").hover("The output level").origin(0.0),
    ];
    knob_row(ui, setter, &THEME, sound.with_min_y(sound.top() + 30.0), knobs);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::looper::{Controls, Gains, Looper, Song};
    use crate::view::Watch;
    use egui::{Key, Modifiers};
    use look::headless::Headless;

    const SR: f32 = 48_000.0;
    /// One bar at 120 BPM.
    const BAR: usize = 96_000;

    /// A bass line in eighth notes, each dying away, or a higher part between its notes.
    fn part(i: usize, over: bool) -> f32 {
        let eighth = BAR / 8;
        let (note, at) = (i / eighth, (i % eighth) as f32 / SR);
        let hz = if over { [0.0, 330.0, 0.0, 392.0] } else { [55.0, 82.4, 65.4, 55.0] }[(note + note / 4) % 4];
        0.5 * (-at * if over { 14.0 } else { 9.0 }).exp() * (std::f32::consts::TAU * hz * at).sin()
    }

    /// The switches that are on, for how many bars, and the part that's played, if any.
    type Stretch = (&'static str, f32, Option<bool>);

    /// Plays these stretches through the engine, telling the window.
    fn play(params: &LooperParams, shared: &Shared, gui: &GuiContext, stretches: &[Stretch], tempo: f64) {
        let mut engine = Looper::new(SR, params.controls(None, None));
        let (mut watch, mut time) = (Watch::default(), 0);
        for &(switches, bars, heard) in stretches {
            let setter = gui.param_setter();
            for (param, name) in [(&params.record, "record"), (&params.undo, "undo"), (&params.redo, "redo"), (&params.clear, "clear")] {
                setter.set_parameter(param, switches.contains(name));
            }
            setter.set_parameter(&params.play, !switches.contains("stop"));
            let end = time + (bars * BAR as f32) as usize;
            while time < end {
                let controls = Controls { tempo_bpm: tempo, ..params.controls(Some(tempo), None) };
                let beats_per_sample = tempo / 60.0 / SR as f64;
                // Half a beat before a bar line, so there's something to wait for.
                let beats = time as f64 * beats_per_sample + 3.5;
                engine.begin_block(controls, Some(Song { beats, beats_per_sample, bar_start: 0.0 }));
                for i in time..time + 480 {
                    let x = heard.map_or(0.0, |over| part(i, over));
                    engine.process_frame([x; 2], &Gains { dry: 1.0, wet: 1.0, feedback: 1.0 });
                }
                shared.tell_controls(&controls, true);
                watch.tell(shared, &engine, 480);
                time += 480;
            }
        }
        shared.levels.store([0.35, 0.3], [0.5, 0.45]);
    }

    const CONTROLS: [&str; 13] = [
        "RECORD: ",
        "PLAY: ",
        "UNDO: ",
        "REDO: ",
        "CLEAR: ",
        "1 bar",
        "2 bars",
        "4 bars",
        "8 bars",
        "Tempo without a host: ",
        "FEEDBACK: ",
        "MIX: ",
        "GAIN: ",
    ];

    /// Also draws the README's picture, with an overdub on a loop of two bars.
    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        const SOME: Option<bool> = Some(false);
        const OVER: Option<bool> = Some(true);
        let recorded = ("record", 2.125, SOME);
        let added = ("record", 1.6, OVER);
        let cases: [(&str, &[Stretch], &str); 10] = [
            ("", &[recorded, added], "OVERDUBBING"),
            ("-empty", &[], "EMPTY"),
            ("-waiting", &[("record", 0.05, None)], "WAITING"),
            ("-recording", &[("record", 1.4, SOME)], "RECORDING"),
            ("-finishing", &[("record", 0.7, SOME), ("", 0.1, SOME)], "RECORDING"),
            ("-playing", &[("record", 2.1, SOME), ("", 0.8, None)], "PLAYING"),
            ("-undone", &[recorded, added, ("undo", 0.6, None)], "PLAYING"),
            ("-stopped", &[recorded, added, ("stop", 0.6, None)], "STOPPED"),
            ("-held", &[recorded, added, ("record undo", 0.6, None)], "PLAYING"),
            ("-cleared", &[recorded, ("clear", 0.1, None)], "EMPTY"),
        ];
        // At the same time, since drawing takes a while.
        std::thread::scope(|scope| {
            for (size, suffix) in [(WINDOW_SIZE, ""), (MIN_SIZE, "-smallest")] {
                for (name, stretches, doing) in cases {
                    scope.spawn(move || {
                        let plugin = crate::OpenLooper::default();
                        let (params, shared) = (plugin.params.clone(), plugin.shared.clone());
                        let mut editor = LooperEditor::new(params.clone(), shared.clone());
                        let mut window = Headless::new(size.width, size.height);
                        THEME.apply(window.ctx());
                        let gui = window.gui();
                        gui.param_setter().set_parameter(&params.length, LengthParam::Two);
                        play(&params, &shared, &gui, stretches, 120.0);
                        editor.gui = Some(gui);
                        assert_eq!(state(&shared.seen(), &params).0, doing, "{name}");
                        for _ in 0..2 {
                            window.frame(vec![], |ui| editor.draw(ui));
                            // As if no time had passed, so a slow machine draws the same picture.
                            editor.levels = InOutMeters::default();
                            shared.levels.store([0.35, 0.3], [0.5, 0.45]);
                        }
                        window.picture(&format!("looper{name}{suffix}"));
                        let names = window.tab_through(|ui| editor.draw(ui));
                        for control in CONTROLS {
                            assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
                        }
                    });
                }
            }
        });
    }

    #[test]
    fn a_button_turns_its_switch_on_until_the_engine_has_seen_it() {
        let mut press = Press::Idle;
        assert_eq!(press.follow(false, false, false, 0.0), None);
        assert_eq!(press.follow(true, false, false, 1.0), Some(true));
        // The host's audio is stopped, so the engine hasn't seen it.
        assert_eq!(press.follow(false, true, false, 5.0), None);
        assert_eq!(press.follow(false, true, true, 5.1), Some(false));
        // Pressed again before the engine has seen it off: that comes first.
        assert_eq!(press.follow(true, false, true, 5.2), Some(false));
        assert_eq!(press.follow(false, false, true, 5.4), None);
        assert_eq!(press.follow(false, false, false, 5.5), Some(true));
        assert_eq!(press.follow(false, true, true, 5.55), None, "a tap lasts long enough for any block");
        assert_eq!(press.follow(false, true, true, 5.7), Some(false));
    }

    #[test]
    fn undo_works_from_the_keyboard_when_a_session_left_its_switch_on() {
        let plugin = crate::OpenLooper::default();
        let (params, shared) = (plugin.params.clone(), plugin.shared.clone());
        let mut editor = LooperEditor::new(params.clone(), shared.clone());
        let mut window = Headless::new(MIN_SIZE.width, MIN_SIZE.height);
        let gui = window.gui();
        gui.param_setter().set_parameter(&params.undo, true);
        editor.gui = Some(gui);
        let mut turned_on = 0;
        let mut frame = |window: &mut Headless, editor: &mut LooperEditor| {
            let before = params.undo.value();
            window.frame(vec![], |ui| editor.draw(ui));
            turned_on += (!before && params.undo.value()) as usize;
            shared.tell_controls(&params.controls(None, None), false);
        };
        frame(&mut window, &mut editor);
        while !window.focused().is_some_and(|name| name.starts_with("UNDO")) {
            window.press(Key::Tab, Modifiers::NONE, |ui| editor.draw(ui));
        }
        window.press(Key::Space, Modifiers::NONE, |ui| editor.draw(ui));
        (0..30).for_each(|_| frame(&mut window, &mut editor));
        assert_eq!((turned_on, params.undo.value()), (1, false));
    }
}
