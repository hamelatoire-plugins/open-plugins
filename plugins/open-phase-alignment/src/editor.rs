//! The window: both channels before and after, what's in use to line them up, and how Auto is getting on.

use crate::alignment::{Miss, MIN_CORRELATION};
use crate::view::{Listening, Shared, Together, SHOWN};
use crate::{Found, PhaseParams};
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui, Vec2};
use look::{header, knob_row, legend, on_off, panel, panel_title, title, toggle, Axis, Knob, Plot, Theme, KNOB_SIZE};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::Arc;

/// The family's look, in the plugin's own accent (ADR 0018 at the root). A is in the accent, and B in the
/// colour for below a knob's origin.
const THEME: Theme = Theme::new(Color32::from_rgb(110, 200, 220));

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(760.0, 480.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(660.0, 400.0);
const IN_USE_HEIGHT: f32 = 50.0;
const CONTROLS_HEIGHT: f32 = 118.0;
const GAP: f32 = 8.0;

/// A channel that peaks under this, -60 dB, is drawn smaller than the graph.
const QUIETEST_FULL: f32 = 1e-3;
/// Over this, the two add up as they should. Under 0 they cancel.
const IN_STEP: f32 = 0.7;
/// How well what Auto found matches, for it to be sure, and fairly sure.
const SURE: f32 = 0.8;
const FAIRLY_SURE: f32 = 0.6;

pub type Editor = EguiEditor<PhaseEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<PhaseParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        PhaseEditor::new(params, shared),
    )
}

pub struct PhaseEditor {
    params: Arc<PhaseParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
}

impl NiceEguiApp for PhaseEditor {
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

impl PhaseEditor {
    fn new(params: Arc<PhaseParams>, shared: Arc<Shared>) -> Self {
        Self { params, shared, gui: None }
    }

    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut Ui) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        let (params, shared) = (&*self.params, &*self.shared);
        ui.ctx().request_repaint();

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                header(ui, |ui| title(ui, &THEME, "OPEN PHASE ALIGNMENT"));
                ui.add_space(8.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let (top, controls) = full.split_top_bottom_at_y(full.bottom() - CONTROLS_HEIGHT);
                let (graphs, in_use) = top.with_max_y(top.bottom() - GAP).split_top_bottom_at_y(top.bottom() - GAP - IN_USE_HEIGHT);
                let (before, after) = graphs.with_max_y(graphs.bottom() - GAP).split_left_right_at_fraction(0.5);

                let [a, b, a_after, b_after] = shared.picture();
                // Each channel is drawn as high as the other, so it's their timing that shows, and by the same
                // amount before and after.
                let height = |waves: [&[f32]; 2]| waves.into_iter().flatten().fold(QUIETEST_FULL, |high, x| high.max(x.abs()));
                let heights = [height([&a, &a_after]), height([&b, &b_after])];
                let together = shared.together();
                let painter = ui.painter();
                draw_channels(
                    painter,
                    before.with_max_x(before.right() - GAP / 2.0),
                    "BEFORE",
                    [&a, &b],
                    heights,
                    together[0],
                    shared.shown_ms(),
                );
                draw_channels(
                    painter,
                    after.with_min_x(after.left() + GAP / 2.0),
                    "AFTER",
                    [&a_after, &b_after],
                    heights,
                    together[1],
                    shared.shown_ms(),
                );
                draw_in_use(painter, in_use, params, shared);
                draw_controls(ui, controls, &gui.param_setter(), params, shared);
            });
        });
    }
}

/// A and B over each other, with how they add up under them.
fn draw_channels(painter: &Painter, rect: Rect, name: &str, waves: [&[f32]; 2], heights: [f32; 2], together: Option<Together>, ms: f32) {
    panel(painter, rect, THEME.graph);
    panel_title(painter, &THEME, rect, name);
    legend(painter, &THEME, rect, 74.0, [("A", THEME.accent), ("B", THEME.negative)]);
    let small = FontId::proportional(11.0);
    painter.text(rect.right_top() + Vec2::new(-12.0, 8.0), Align2::RIGHT_TOP, format!("{ms:.0} ms"), small.clone(), THEME.dim);

    let area = Rect::from_min_max(rect.min + Vec2::new(12.0, 30.0), rect.max - Vec2::new(12.0, 34.0));
    let plot = Plot::new(area, Axis::linear(0.0, ms), Axis::linear(-1.0, 1.0));
    for line in (0..).map(|i| i as f32 * 10.0).take_while(|&at| at < ms) {
        painter.vline(plot.x_of(line), area.y_range(), Stroke::new(1.0, THEME.faint));
    }
    painter.hline(area.x_range(), plot.y_of(0.0), Stroke::new(1.0, THEME.grid));
    // B first, so A shows where they're the same.
    for (wave, height, color) in [(waves[1], heights[1], THEME.negative), (waves[0], heights[0], THEME.accent)] {
        let points = wave.iter().enumerate().map(|(i, x)| plot.at(i as f32 * ms / SHOWN as f32, x / height)).collect();
        painter.add(Shape::line(points, Stroke::new(1.5, color)));
    }

    let (reading, meaning, color) = together_text(together);
    let y = rect.bottom() - 17.0;
    let shown = painter.text(Pos2::new(rect.left() + 12.0, y), Align2::LEFT_CENTER, reading, FontId::proportional(17.0), color);
    painter.text(Pos2::new(shown.right() + 8.0, y + 1.0), Align2::LEFT_CENTER, "correlation", small, THEME.label);
    painter.text(Pos2::new(rect.right() - 12.0, y), Align2::RIGHT_CENTER, meaning, FontId::proportional(13.0), color);
}

/// The correlation, what the two lose when they're summed, and a colour for both.
fn together_text(together: Option<Together>) -> (String, String, Color32) {
    let Some(Together { correlation, loss_db }) = together else {
        return ("—".to_owned(), "Needs sound on both".to_owned(), THEME.label);
    };
    let color = if correlation < 0.0 {
        THEME.clip
    } else if correlation < IN_STEP {
        THEME.warn
    } else {
        THEME.level
    };
    let mut reading = format!("{correlation:+.2}").replace('-', "−");
    if reading.ends_with("0.00") {
        reading = "0.00".to_owned();
    }
    let loss = -loss_db;
    let meaning = if loss < 0.05 {
        "Loses nothing in mono".to_owned()
    } else if loss > 30.0 {
        "Cancels in mono".to_owned()
    } else {
        format!("Loses {loss:.1} dB in mono")
    };
    (reading, meaning, color)
}

/// `"B waits 1.25 ms"`: which channel is held back.
fn delay_text(held_back_ms: f32) -> String {
    if held_back_ms.abs() < 0.005 {
        "None".to_owned()
    } else {
        format!("{} waits {:.2} ms", if held_back_ms > 0.0 { "B" } else { "A" }, held_back_ms.abs())
    }
}

/// The delay, the polarity and the phase that are heard now, whether they're Auto's or the controls'.
fn draw_in_use(painter: &Painter, rect: Rect, params: &PhaseParams, shared: &Shared) {
    panel(painter, rect, THEME.panel);
    let (held_back_ms, inverted) = shared.in_use();
    let degrees = params.phase.value();
    let phase = if degrees == 0.0 {
        "Not turned".to_owned()
    } else {
        let way = if degrees > 0.0 { "ahead" } else { "behind" };
        format!("B {:.0}° {way} at {:.0} Hz", degrees.abs(), params.phase_frequency.value())
    };
    let auto = params.auto.value();
    let names = if auto { ["DELAY, FROM AUTO", "POLARITY, FROM AUTO"] } else { ["DELAY IN USE", "POLARITY IN USE"] };
    let polarity = if inverted { "B is inverted" } else { "Not inverted" };
    let cells = [(names[0], delay_text(held_back_ms)), (names[1], polarity.to_owned()), ("PHASE IN USE", phase)];
    for (i, (name, value)) in cells.into_iter().enumerate() {
        let at = rect.min + Vec2::new(12.0 + i as f32 * rect.width() / 3.0, 7.0);
        painter.text(at, Align2::LEFT_TOP, name, FontId::proportional(11.0), THEME.label);
        painter.text(at + Vec2::new(0.0, 16.0), Align2::LEFT_TOP, value, FontId::proportional(16.0), THEME.text);
    }
}

/// What Auto is doing, in up to two lines, and a colour for them.
fn auto_text(on: bool, found: Option<Found>, matched: Option<f32>, listening: Listening) -> (String, Color32) {
    if !on {
        return ("Off. Turn it on to find the delay and the polarity from one second of sound.".to_owned(), THEME.label);
    }
    let percent = |x: f32| format!("{:.0}%", 100.0 * x.abs());
    if let Some(found) = found {
        let what = format!(
            "Found: {}, {}.",
            delay_text(found.delay_ms).replace("None", "no delay"),
            if found.invert { "inverted" } else { "not inverted" }
        );
        let (sure, color) = match matched.map(f32::abs) {
            None => ("It's from before, so how sure it was isn't known.".to_owned(), THEME.text),
            Some(x) if x >= SURE => (format!("Sure: they match {}.", percent(x)), THEME.level),
            Some(x) if x >= FAIRLY_SURE => (format!("Fairly sure: they match {}.", percent(x)), THEME.level),
            Some(x) => (format!("Not very sure: they only match {}.", percent(x)), THEME.warn),
        };
        return (format!("{what}\n{sure}"), color);
    }
    let now = if listening.progress > 0.0 { "Listening" } else { "Waiting for sound" };
    match listening.miss {
        None if listening.progress > 0.0 => ("Listening for one second.\nIt changes nothing until it's sure.".to_owned(), THEME.text),
        None => ("Waiting for sound.\nBoth channels need some, from the same source.".to_owned(), THEME.text),
        Some(Miss::Quiet) => (format!("Found nothing: a channel is too quiet.\n{now} again."), THEME.warn),
        Some(Miss::Unlike(best)) => {
            (format!("Found nothing: they only match {}, under {}.\n{now} again.", percent(best), percent(MIN_CORRELATION)), THEME.warn)
        }
    }
}

fn draw_controls(ui: &mut Ui, area: Rect, setter: &ParamSetter, params: &PhaseParams, shared: &Shared) {
    let mut left = area.left();
    let mut section = |part: f32, name: &str| {
        let rect = Rect::from_min_size(Pos2::new(left, area.top()), Vec2::new(part * (area.width() - 2.0 * GAP), area.height()));
        left = rect.right() + GAP;
        panel(ui.painter(), rect, THEME.panel);
        panel_title(ui.painter(), &THEME, rect, name);
        rect
    };
    let (auto, time, phase) = (section(0.42, "AUTO"), section(0.28, "BY HAND"), section(0.3, "PHASE OF THE LOWS"));

    let on = params.auto.value();
    let switch = Rect::from_min_size(Pos2::new(auto.right() - 136.0, auto.top() + 7.0), Vec2::new(124.0, 22.0));
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt("auto").max_rect(switch));
    on_off(&mut child, setter, &params.auto, "Finds the delay and the polarity, once. To search again, turn it off and on");

    let (found, listening) = (params.found.get(), shared.listening());
    let (text, color) = auto_text(on, found, shared.matched(), listening);
    let below = Rect::from_min_max(auto.min + Vec2::new(12.0, 42.0), auto.max - Vec2::new(12.0, 18.0));
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt("status").max_rect(below));
    child.add(egui::Label::new(RichText::new(text).size(13.0).color(color)).wrap());
    if on && found.is_none() {
        let bar = Rect::from_min_max(Pos2::new(auto.left() + 12.0, auto.bottom() - 14.0), auto.max - Vec2::new(12.0, 10.0));
        ui.painter().rect_filled(bar, 2.0, THEME.graph);
        let progress = listening.progress.clamp(0.0, 1.0);
        ui.painter().rect_filled(bar.with_max_x(bar.left() + progress * bar.width()), 2.0, THEME.accent);
    }

    // Auto's own replace these two while it's on, but they can still be set.
    let (knob, invert) = time.with_min_y(time.top() + 30.0).split_left_right_at_fraction(0.48);
    let hover = "How far B is held back behind A. Auto's own is used while Auto is on";
    Knob::new(&params.delay, "DELAY").hover(hover).active(!on).show(ui, setter, &THEME, knob);
    let button = Rect::from_min_size(invert.min + Vec2::new(4.0, KNOB_SIZE / 2.0 - 11.0), Vec2::new(invert.width() - 8.0, 22.0));
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt("invert").max_rect(button));
    if on {
        child.set_opacity(0.6);
    }
    let hover = "Flips B's polarity. Auto's own is used while Auto is on";
    toggle(&mut child, setter, &THEME, &params.invert, "Invert B", hover, THEME.accent);

    let turns = params.phase.value() != 0.0;
    let knobs = [
        Knob::new(&params.phase, "PHASE").origin(0.0).hover("How far B's lows are turned: ahead of A, or below 0, behind it"),
        Knob::new(&params.phase_frequency, "FREQUENCY")
            .spoken("Phase frequency")
            .hover("Where the turn is exactly Phase. It grows below, and fades out above")
            .active(turns),
    ];
    knob_row(ui, setter, &THEME, phase.with_min_y(phase.top() + 30.0), knobs);
}

#[cfg(test)]
mod tests {
    use super::*;
    use look::headless::Headless;
    use std::f32::consts::TAU;

    const CONTROLS: [&str; 6] = ["Auto: ON", "Auto: OFF", "DELAY: ", "Invert B", "PHASE: ", "Phase frequency: "];

    /// A plucked bass note with its overtones.
    fn note(i: f32) -> f32 {
        (1..=6).map(|k| k as f32).map(|k| (TAU * 55.0 * k * i / 48_000.0 + 0.6 * k).sin() / k).sum::<f32>() * 0.3
    }

    /// The note through an amp: later, upside down, and with its lows ahead by 40 degrees at 100 Hz.
    fn amp(i: f32) -> f32 {
        let harmonic = |k: f32| {
            let ahead = 2.0 * (100.0 * 20.0f32.to_radians().tan() / (55.0 * k)).atan();
            (TAU * 55.0 * k * (i - 110.0) / 48_000.0 + 0.6 * k + ahead).sin() / k
        };
        -0.15 * (1..=6).map(|k| harmonic(k as f32)).sum::<f32>() + 0.02 * other(i)
    }

    /// A sound with nothing in common with the note.
    fn other(i: f32) -> f32 {
        0.3 * (TAU * 137.0 * i / 48_000.0).sin()
    }

    struct Case {
        picture: &'static str,
        auto: bool,
        /// By hand: the delay in ms, the polarity and the phase.
        by_hand: (f32, bool, f32),
        /// How long it plays, in seconds, and B for a time in samples.
        seconds: f32,
        b: fn(f32) -> f32,
        /// What Auto's text starts with.
        said: &'static str,
    }

    /// Also draws the README's picture, with Auto lining up an amp that's late and upside down.
    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        let close: fn(f32) -> f32 = |i| 0.5 * note(i - 60.0);
        let cases = [
            Case { picture: "", auto: true, by_hand: (0.0, false, -40.0), seconds: 3.0, b: amp, said: "Found: A waits" },
            Case { picture: "-by-hand", auto: false, by_hand: (2.3, true, 45.0), seconds: 1.0, b: close, said: "Off." },
            Case { picture: "-silent", auto: true, by_hand: (0.0, false, 0.0), seconds: 0.0, b: close, said: "Waiting" },
            Case { picture: "-listening", auto: true, by_hand: (0.0, false, 0.0), seconds: 0.6, b: amp, said: "Listening" },
            Case { picture: "-unlike", auto: true, by_hand: (0.0, false, 0.0), seconds: 1.5, b: other, said: "Found nothing: they only" },
            Case { picture: "-quiet", auto: true, by_hand: (0.0, false, 0.0), seconds: 1.5, b: |_| 0.0, said: "Found nothing: a channel" },
        ];
        // At the same time, since drawing takes a while.
        std::thread::scope(|scope| {
            for (size, suffix) in [(WINDOW_SIZE, ""), (MIN_SIZE, "-smallest")] {
                for case in &cases {
                    scope.spawn(move || draw_state(size, &format!("phase{}{suffix}", case.picture), case));
                }
            }
        });
    }

    fn draw_state(size: LogicalSize<f32>, picture: &str, case: &Case) {
        let mut window = Headless::new(size.width, size.height);
        THEME.apply(window.ctx());
        let (mut plugin, gui) = (crate::PhaseAlignment::default(), window.gui());
        let (params, setter) = (plugin.params.clone(), gui.param_setter());
        setter.set_parameter(&params.auto, case.auto);
        setter.set_parameter(&params.delay, case.by_hand.0);
        setter.set_parameter(&params.invert, case.by_hand.1);
        setter.set_parameter(&params.phase, case.by_hand.2);
        crate::tests::play_through(&mut plugin, (case.seconds * 48_000.0) as usize, |i| [note(i as f32), (case.b)(i as f32)]);

        let mut editor = PhaseEditor::new(params.clone(), plugin.shared.clone());
        editor.gui = Some(gui);
        let shared = &plugin.shared;
        let said = auto_text(case.auto, params.found.get(), shared.matched(), shared.listening()).0;
        assert!(said.starts_with(case.said), "{picture}: {said}");
        for _ in 0..2 {
            window.frame(vec![], |ui| editor.draw(ui));
        }
        window.picture(picture);
        let names = window.tab_through(|ui| editor.draw(ui));
        for control in CONTROLS {
            assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
        }
    }

    #[test]
    fn what_auto_found_comes_with_how_sure_it_was() {
        let quiet = Listening { progress: 0.0, miss: None };
        let said = |matched| auto_text(true, Some(Found { delay_ms: 1.25, invert: true }), matched, quiet).0;
        assert_eq!(said(Some(-0.92)), "Found: B waits 1.25 ms, inverted.\nSure: they match 92%.");
        assert!(said(Some(0.65)).contains("Fairly sure") && said(Some(0.45)).contains("Not very sure"));
        assert!(said(None).contains("isn't known"));
    }

    #[test]
    fn the_readings_are_in_words_too() {
        let said = |correlation, loss_db| together_text(Some(Together { correlation, loss_db }));
        assert_eq!((said(0.999, -0.002).0, said(0.999, -0.002).1), ("+1.00".to_owned(), "Loses nothing in mono".to_owned()));
        assert_eq!(said(-0.5, -6.02).1, "Loses 6.0 dB in mono");
        assert_eq!((said(-1.0, -60.0).0, said(-1.0, -60.0).1), ("−1.00".to_owned(), "Cancels in mono".to_owned()));
        assert_eq!([0.0, 0.4, -0.4].map(delay_text), ["None", "B waits 0.40 ms", "A waits 0.40 ms"]);
    }
}
