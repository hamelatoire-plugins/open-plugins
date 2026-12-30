//! The window: A and B to switch between, how loud each is, and the gain that matches B to A.

use crate::loudness::{Readings, MATCH_LIMIT_DB};
use crate::{ComparatorParams, Compare, View};
use egui::{Align2, Button, Color32, FontId, Painter, Pos2, Rect, RichText, Role, Sense, Stroke, Ui, Vec2, WidgetInfo};
use look::{focus_outline, header, level_meter, on_off, panel, panel_title, set, title, Axis, Falling, Theme, AMBER, BLUE};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::Arc;

/// The family's look, in the family's blue (ADR 0018 at the root).
const THEME: Theme = Theme::new(BLUE);
/// A's colour and B's, on their buttons and their bars.
const COLORS: [Color32; 2] = [BLUE, AMBER];

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(640.0, 400.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(520.0, 330.0);
const MATCH_HEIGHT: f32 = 84.0;
const METER_WIDTH: f32 = 64.0;
const GAP: f32 = 8.0;
const FALL_DB_PER_SECOND: f32 = 30.0;

/// The scale of the loudness bars, in LUFS.
const LOUDNESS: Axis = Axis::linear(-60.0, 0.0);
/// A sound counts as stopped once it has been too quiet to measure for this long, in seconds, so the gaps
/// between notes don't.
const STOPPED_SECONDS: f64 = 1.0;

pub type Editor = EguiEditor<ComparatorEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<ComparatorParams>, view: Arc<View>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        ComparatorEditor::new(params, view),
    )
}

pub struct ComparatorEditor {
    params: Arc<ComparatorParams>,
    view: Arc<View>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    output: [Falling; 2],
    /// When A and B were last loud enough to measure, in egui's time.
    played: [Option<f64>; 2],
}

impl NiceEguiApp for ComparatorEditor {
    fn build(
        &mut self,
        ctx: egui::Context,
        gui: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        THEME.apply(&ctx);
        self.gui = Some(gui);
        self.played = [None; 2];
        Ok(())
    }

    fn editor_closed(&mut self) {
        self.gui = None;
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut nice_plug_egui::Frame) {
        self.draw(ui);
    }
}

impl ComparatorEditor {
    fn new(params: Arc<ComparatorParams>, view: Arc<View>) -> Self {
        Self { params, view, gui: None, output: Default::default(), played: [None; 2] }
    }

    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut Ui) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        ui.ctx().request_repaint();
        let (now, dt) = ui.input(|i| (i.time, i.stable_dt.min(0.1)));
        let readings = self.view.loudness.load();
        for (played, loudness) in self.played.iter_mut().zip(readings.now) {
            if loudness.is_finite() {
                *played = Some(now);
            }
        }
        let playing = self.played.map(|at| at.is_some_and(|at| now - at < STOPPED_SECONDS));
        for (level, peak) in self.output.iter_mut().zip(&self.view.output) {
            level.follow(peak, dt * FALL_DB_PER_SECOND);
        }
        let (params, output) = (&*self.params, self.output.map(|level| level.0));

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                header(ui, |ui| title(ui, &THEME, "OPEN A/B COMPARATOR"));
                ui.add_space(8.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let (left, meter) = full.split_left_right_at_x(full.right() - METER_WIDTH);
                let left = left.with_max_x(left.right() - GAP);
                let (top, gain) = left.split_top_bottom_at_y(left.bottom() - MATCH_HEIGHT);
                let (buttons, loudness) = top.with_max_y(top.bottom() - GAP).split_top_bottom_at_fraction(0.42);

                draw_buttons(ui, buttons.with_max_y(buttons.bottom() - GAP), &gui.param_setter(), params);
                draw_loudness(ui.painter(), loudness, &readings, playing, params.level_match.value());
                draw_match(ui, gain, &gui.param_setter(), params, &readings, playing);
                panel(ui.painter(), meter, THEME.panel);
                let bars = Rect::from_min_max(meter.min + Vec2::new(8.0, 30.0), meter.max - Vec2::new(8.0, 28.0));
                level_meter(ui.painter(), &THEME, bars, -60.0..=6.0, "OUT", &output);
            });
        });
    }
}

/// The two sounds, each as large as fits, with the one that's heard lit in its colour.
fn draw_buttons(ui: &mut Ui, area: Rect, setter: &ParamSetter, params: &ComparatorParams) {
    let width = (area.width() - GAP) / 2.0;
    let sounds = [(Compare::A, "A", "The track"), (Compare::B, "B", "The sidechain")];
    for (i, (value, name, what)) in sounds.into_iter().enumerate() {
        let rect = Rect::from_min_size(area.min + Vec2::new(i as f32 * (width + GAP), 0.0), Vec2::new(width, area.height()));
        let heard = params.compare.value() == value;
        let fill = if heard { THEME.lit(COLORS[i]) } else { THEME.panel };
        let response = ui.put(rect, Button::selectable(heard, "").fill(fill).corner_radius(6.0));
        response.widget_info(|| WidgetInfo::selected(Role::Button, true, heard, format!("Compare: {name}, {}", what.to_lowercase())));
        focus_outline(ui, &response, rect, 6.0);
        let (color, quiet) = if heard { (Color32::WHITE, Color32::WHITE) } else { (COLORS[i], THEME.label) };
        let middle = rect.center().y;
        ui.painter().text(Pos2::new(rect.left() + 18.0, middle), Align2::LEFT_CENTER, name, FontId::proportional(40.0), color);
        let at = Pos2::new(rect.left() + 60.0, middle);
        ui.painter().text(at - Vec2::new(0.0, 1.0), Align2::LEFT_BOTTOM, what, FontId::proportional(14.0), color);
        let state = if heard { "You hear this" } else { "Click to hear it" };
        ui.painter().text(at + Vec2::new(0.0, 3.0), Align2::LEFT_TOP, state, FontId::proportional(12.0), quiet);
        if response.on_hover_text("Which of the two you hear").clicked() && !heard {
            set(setter, &params.compare, value);
        }
    }
}

/// How loud A and B are, as the match goes by them: a bar each, and an arrow from B's own loudness to where
/// the match takes it.
fn draw_loudness(painter: &Painter, rect: Rect, readings: &Readings, playing: [bool; 2], level_match: bool) {
    panel(painter, rect, THEME.graph);
    panel_title(painter, &THEME, rect, "LOUDNESS");
    let last = Pos2::new(rect.right() - 12.0, rect.top() + 8.0);
    painter.text(last, Align2::RIGHT_TOP, "LUFS, over the last 3 seconds", FontId::proportional(11.0), THEME.dim);

    let bars = Rect::from_min_max(rect.min + Vec2::new(34.0, 30.0), rect.max - Vec2::new(78.0, 20.0));
    let x_of = |lufs: f32| bars.left() + LOUDNESS.position(lufs).clamp(0.0, 1.0) * bars.width();
    for lufs in [-60.0, -48.0, -36.0, -24.0, -12.0, 0.0] {
        painter.vline(x_of(lufs), bars.y_range(), Stroke::new(1.0, THEME.faint));
        let at = Pos2::new(x_of(lufs), bars.bottom() + 4.0);
        painter.text(at, Align2::CENTER_TOP, minus(format!("{lufs:.0}")), FontId::proportional(10.0), THEME.dim);
    }
    let height = (bars.height() - 6.0) / 2.0;
    for i in 0..2 {
        let bar = Rect::from_min_size(bars.min + Vec2::new(0.0, i as f32 * (height + 6.0)), Vec2::new(bars.width(), height));
        let middle = bar.center().y;
        painter.text(Pos2::new(rect.left() + 12.0, middle), Align2::LEFT_CENTER, ["A", "B"][i], FontId::proportional(16.0), COLORS[i]);
        painter.rect_filled(bar, 2.0, THEME.panel);
        // Dimmer while it's silent, since the reading is then from before.
        let strength = if playing[i] && readings.average.is_some() { 0.75 } else { 0.4 };
        // Until both have played there's no average, only what each does now.
        let loudness = readings.average.map_or(readings.now[i], |average| average[i]);
        let (text, color, size) = if loudness.is_finite() {
            painter.rect_filled(bar.with_max_x(x_of(loudness)), 2.0, COLORS[i].gamma_multiply(strength));
            (minus(format!("{loudness:.1}")), if playing[i] { THEME.text } else { THEME.dim }, 16.0)
        } else {
            ("silent".to_owned(), THEME.label, 13.0)
        };
        painter.text(Pos2::new(rect.right() - 12.0, middle), Align2::RIGHT_CENTER, text, FontId::proportional(size), color);
    }
    if let Some([a, b]) = readings.average {
        painter.vline(x_of(a), bars.y_range(), Stroke::new(1.5, COLORS[0]));
        let y = bars.bottom() - height / 2.0;
        let (from, to) = (x_of(b), x_of(b + 20.0 * readings.gain.log10()));
        if level_match && (to - from).abs() > 6.0 {
            let (line, tip) = (Stroke::new(1.5, Color32::WHITE), Pos2::new(to, y));
            painter.line_segment([Pos2::new(from, y), tip], line);
            for side in [-5.0, 5.0] {
                painter.line_segment([tip + Vec2::new(-6.0 * (to - from).signum(), side), tip], line);
            }
        }
    }
}

/// The match's switch, what B is turned by now, and why.
fn draw_match(ui: &mut Ui, rect: Rect, setter: &ParamSetter, params: &ComparatorParams, readings: &Readings, playing: [bool; 2]) {
    panel(ui.painter(), rect, THEME.panel);
    panel_title(ui.painter(), &THEME, rect, "LEVEL MATCH");
    let column = Rect::from_min_size(rect.min + Vec2::new(12.0, 40.0), Vec2::new(124.0, 24.0));
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt("match").max_rect(column));
    on_off(&mut child, setter, &params.level_match, "Turns B to A's loudness. Off, you hear B at its own level");

    let gain_db = 20.0 * readings.gain.log10();
    let (value, text, color) = match_text(params.level_match.value(), readings, playing);
    let left = column.right() + 20.0;
    let shown = if value { signed(gain_db) } else { "—".to_owned() };
    let at = Pos2::new(left, rect.top() + 28.0);
    ui.painter().text(
        at,
        Align2::LEFT_CENTER,
        format!("B  {shown}"),
        FontId::proportional(24.0),
        if value { THEME.text } else { THEME.dim },
    );
    let below = Rect::from_min_max(Pos2::new(left, rect.top() + 46.0), rect.max - Vec2::new(10.0, 4.0));
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt("why").max_rect(below));
    child.add(egui::Label::new(RichText::new(text).size(12.0).color(color)).wrap());
}

/// Whether there's a gain to show, what to say about it, and in which colour.
fn match_text(on: bool, readings: &Readings, playing: [bool; 2]) -> (bool, String, Color32) {
    let missing = match playing {
        [true, true] => None,
        [false, true] => Some("A is silent"),
        [true, false] => Some("B is silent"),
        [false, false] => Some("both are silent"),
    };
    let Some([a, b]) = readings.average else {
        let text = match missing {
            None => "Measuring.".to_owned(),
            Some("B is silent") => "Not measured yet: B is silent. Route a track to the sidechain.".to_owned(),
            Some(missing) => format!("Not measured yet: {missing}."),
        };
        return (false, text, THEME.warn);
    };
    let apart = a - b;
    if !on {
        let text = if apart.abs() < 0.05 {
            "Off. They're equally loud.".to_owned()
        } else {
            let (size, which) = (apart.abs(), if apart > 0.0 { "quieter" } else { "louder" });
            format!("Off, so B is heard at its own level, {size:.1} dB {which} than A.")
        };
        return (true, text, THEME.label);
    }
    if apart.abs() > MATCH_LIMIT_DB {
        let which = if apart > 0.0 { "quieter" } else { "louder" };
        return (true, format!("The most it can do. B is still {:.1} dB {which} than A.", apart.abs() - MATCH_LIMIT_DB), THEME.warn);
    }
    match missing {
        Some(missing) => (true, format!("Kept from when both played: {missing}."), THEME.label),
        None => (true, "B is matched to A.".to_owned(), THEME.label),
    }
}

/// `"+6.2 dB"`, and `"0.0 dB"` with no sign.
fn signed(db: f32) -> String {
    let text = minus(format!("{db:+.1} dB"));
    if &text[text.len() - 6..] == "0.0 dB" && db.abs() < 0.05 {
        "0.0 dB".to_owned()
    } else {
        text
    }
}

fn minus(text: String) -> String {
    text.replace('-', "−")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loudness::Matcher;
    use egui::{Key, Modifiers};
    use look::headless::Headless;

    /// Plays two tones into a matcher, at these levels, and hands the window what it sees.
    fn play(view: &View, levels: [f32; 2], on: bool, matcher: &mut Matcher) {
        for i in 0..24_000 {
            let tone = (std::f32::consts::TAU * 1_000.0 * i as f32 / 48_000.0).sin();
            let [a, b] = levels.map(|level| [level * tone; 2]);
            matcher.process(a, b, on);
        }
        view.loudness.store(matcher.readings());
    }

    /// Also draws the README's picture, with B quieter than A.
    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        type Case = (&'static str, Compare, bool, &'static [[f32; 2]]);
        let cases: [Case; 8] = [
            ("", Compare::B, true, &[[0.2, 0.08]]),
            ("-a", Compare::A, true, &[[0.2, 0.08]]),
            ("-off", Compare::B, false, &[[0.1, 0.4]]),
            ("-nothing", Compare::A, true, &[]),
            ("-no-sidechain", Compare::B, true, &[[0.2, 0.0]]),
            ("-limit", Compare::B, true, &[[0.6, 0.008]]),
            ("-kept", Compare::A, true, &[[0.2, 0.08], [0.2, 0.0]]),
            ("-loud", Compare::B, true, &[[0.1, 0.7]]),
        ];
        // At the same time, since drawing takes a while.
        std::thread::scope(|scope| {
            for (size, suffix) in [(WINDOW_SIZE, ""), (MIN_SIZE, "-smallest")] {
                for (name, compare, on, played) in cases {
                    scope.spawn(move || draw_state(size, &format!("comparator{name}{suffix}"), compare, on, played));
                }
            }
        });
    }

    fn draw_state(size: LogicalSize<f32>, picture: &str, compare: Compare, on: bool, played: &[[f32; 2]]) {
        let plugin = crate::ComparatorPlugin::default();
        let (params, view) = (plugin.params.clone(), plugin.view.clone());
        let mut editor = ComparatorEditor::new(params.clone(), view.clone());
        let mut window = Headless::new(size.width, size.height);
        THEME.apply(window.ctx());
        let gui = window.gui();
        gui.param_setter().set_parameter(&params.compare, compare);
        gui.param_setter().set_parameter(&params.level_match, on);
        editor.gui = Some(gui);
        let mut matcher = Matcher::new(48_000.0);
        for levels in played {
            play(&view, *levels, on, &mut matcher);
            let heard = if compare == Compare::A { levels[0] } else { levels[1] * matcher.readings().gain };
            view.output.iter().for_each(|peak| peak.store(heard));
        }
        for _ in 0..2 {
            window.frame(vec![], |ui| editor.draw(ui));
        }
        window.picture(picture);
        // The last one is the window's corner, which egui gives no name.
        let names = window.tab_through(|ui| editor.draw(ui));
        assert_eq!(names, ["Compare: A, the track", "Compare: B, the sidechain", "Level Match: ON", "Level Match: OFF", ""]);
    }

    #[test]
    fn the_keyboard_switches_between_a_and_b() {
        let plugin = crate::ComparatorPlugin::default();
        let mut editor = ComparatorEditor::new(plugin.params.clone(), plugin.view.clone());
        let mut window = Headless::new(MIN_SIZE.width, MIN_SIZE.height);
        editor.gui = Some(window.gui());
        window.frame(vec![], |ui| editor.draw(ui));
        for key in [Key::Tab, Key::Tab, Key::Space] {
            window.press(key, Modifiers::NONE, |ui| editor.draw(ui));
        }
        assert_eq!(plugin.params.compare.value(), Compare::B);
    }

    #[test]
    fn the_text_says_whether_there_is_a_match_and_why_not() {
        let readings = |average| Readings { average, now: [-20.0; 2], gain: 1.0 };
        let said = |on, average, playing| match_text(on, &readings(average), playing);
        for (playing, reason) in [([true, false], "B is silent"), ([false, true], "A is silent"), ([false, false], "both are silent")] {
            let (value, text, _) = said(true, None, playing);
            assert!(!value && text.contains("Not measured yet") && text.contains(reason), "{text}");
        }
        assert_eq!(said(true, Some([-20.0, -26.0]), [true; 2]).1, "B is matched to A.");
        assert!(said(true, Some([-20.0, -50.0]), [true; 2]).1.contains("still 6.0 dB quieter"));
        assert!(said(false, Some([-20.0, -14.0]), [true; 2]).1.contains("6.0 dB louder than A"));
        assert!(said(true, Some([-20.0, -26.0]), [true, false]).1.contains("B is silent"));
    }

    #[test]
    fn a_gain_of_nothing_has_no_sign() {
        assert_eq!([0.0, -0.01, 6.24, -7.96, 10.0, -20.0].map(signed), ["0.0 dB", "0.0 dB", "+6.2 dB", "−8.0 dB", "+10.0 dB", "−20.0 dB"]);
    }
}
