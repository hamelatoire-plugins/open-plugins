//! The window: the track's loudness against its target, the gain over the same 15 seconds with a
//! fader that follows it, and the controls.

use crate::rider::{Reading, State, READINGS_PER_SECOND};
use crate::{History, ReferenceParam, RiderParams, SHOWN_READINGS};
use egui::{self, Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Stroke, Vec2};
use look::{at_right, choice, fill_to, header, knob_row, panel, panel_title, set, title, trace, Axis, Knob, Plot, Theme};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::Arc;
use update_notice::{Product, Updates};

/// The family's look, in the plugin's own accent (ADR 0018 at the root).
const THEME: Theme = Theme::new(Color32::from_rgb(240, 130, 165));

/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-level-rider", name: "OpenLevelRider", version: env!("CARGO_PKG_VERSION") };

const CONTROLS_HEIGHT: f32 = 100.0;
const GAP: f32 = 10.0;
/// The column at the right with the fader.
const FADER_WIDTH: f32 = 86.0;

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(760.0, 520.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(660.0, 440.0);

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<RiderParams>, history: Arc<History>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        RiderEditor::new(params, history),
    )
}

pub type Editor = EguiEditor<RiderEditor>;

pub struct RiderEditor {
    params: Arc<RiderParams>,
    history: Arc<History>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    /// The opt-in update notice (ADR 0017 at the repository's root).
    updates: Updates,
}

impl NiceEguiApp for RiderEditor {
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
        Ok(())
    }

    fn editor_closed(&mut self) {
        self.gui = None;
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut nice_plug_egui::Frame) {
        self.draw(ui);
    }
}

impl RiderEditor {
    fn new(params: Arc<RiderParams>, history: Arc<History>) -> Self {
        Self { params, history, gui: None, updates: Updates::new(PRODUCT) }
    }

    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        let setter = &gui.param_setter();
        let params = &*self.params;
        let updates = &mut self.updates;
        let ride: Vec<(usize, Reading)> = self.history.shown().collect();
        ui.ctx().request_repaint();

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                header(ui, |ui| {
                    title(ui, &THEME, "OPEN LEVEL RIDER");
                    at_right(ui, |ui| updates.menu(ui));
                });
                ui.add_space(8.0);
                let full = ui.available_rect_before_wrap();
                let (graphs, bottom) = full.split_top_bottom_at_y(full.bottom() - CONTROLS_HEIGHT - GAP);
                let (graphs, side) = graphs.split_left_right_at_x(graphs.right() - FADER_WIDTH - GAP);
                let (top, below) = graphs.split_top_bottom_at_fraction(0.56);
                loudness_graph(ui.painter(), top, params, &ride);
                gain_graph(ui.painter(), below.with_min_y(below.top() + GAP), params, &ride);
                fader(ui.painter(), side.with_min_x(side.left() + GAP), params, ride.last().map_or(0.0, |(_, r)| r.gain_db));
                controls(ui, setter, bottom.with_min_y(bottom.top() + GAP), params);
                ui.allocate_rect(full, Sense::hover());
            });
        });
    }
}

/// How long ago a reading was, in seconds, as the graphs' x axis has it.
fn seconds_ago(back: usize) -> f32 {
    back as f32 / READINGS_PER_SECOND as f32
}

fn time_axis() -> Axis {
    Axis::linear(seconds_ago(SHOWN_READINGS), 0.0)
}

/// The box of a graph with its title, and the part its curves go in.
fn graph(painter: &Painter, rect: Rect, name: &str, y: Axis) -> Plot {
    panel(painter, rect, THEME.graph);
    panel_title(painter, &THEME, rect, name);
    Plot::new(Rect::from_min_max(rect.min + Vec2::new(40.0, 32.0), rect.max - Vec2::new(12.0, 10.0)), time_axis(), y)
}

/// A graph's legend or status, at the right of its title line.
fn note(painter: &Painter, rect: Rect, texts: &[(&str, Color32)]) {
    let mut right = rect.right() - 12.0;
    for (text, color) in texts.iter().rev() {
        let drawn = painter.text(Pos2::new(right, rect.top() + 8.0), Align2::RIGHT_TOP, *text, FontId::proportional(12.0), *color);
        right = drawn.left() - 14.0;
    }
}

/// The track's loudness as it comes in and as it goes out, the target and the hold level.
fn loudness_graph(painter: &Painter, rect: Rect, params: &RiderParams, ride: &[(usize, Reading)]) {
    let plot = graph(painter, rect, "LOUDNESS, LUFS", Axis::linear(-60.0, 0.0));
    note(painter, rect, &[("IN", THEME.label), ("OUT", THEME.accent), ("TARGET", THEME.text), ("HOLD BELOW", THEME.warn)]);
    plot.y_lines(painter, &THEME, [-48.0, -36.0, -24.0, -12.0, 0.0], None, |db| format!("{db:.0}"));

    let at = |back: usize, lufs: f32| plot.at(seconds_ago(back), lufs.max(-60.0));
    let out: Vec<Pos2> = ride.iter().map(|&(back, r)| at(back, r.track_lufs + r.gain_db)).collect();
    fill_to(painter, &out, plot.rect.bottom(), THEME.accent.gamma_multiply(0.15));
    trace(painter, 1.5, ride.iter().map(|&(back, r)| Some((at(back, r.track_lufs), THEME.label))));
    trace(painter, 2.0, out.iter().map(|&at| Some((at, THEME.accent))));
    trace(painter, 1.5, ride.iter().map(|&(back, r)| r.target_lufs.map(|target| (at(back, target), THEME.text))));

    let hold = plot.y_of(params.hold_below.value());
    painter.extend(egui::Shape::dashed_line(
        &[Pos2::new(plot.rect.left(), hold), Pos2::new(plot.rect.right(), hold)],
        Stroke::new(1.0, THEME.warn),
        6.0,
        5.0,
    ));
}

/// A whole number of 6 dB above and below 0 that has all of the range in it.
fn gain_axis(params: &RiderParams) -> Axis {
    let most = (params.range.value() / 6.0).ceil().max(1.0) * 6.0;
    Axis::linear(-most, most)
}

fn gain_lines(painter: &Painter, plot: &Plot) {
    let most = plot.y.value(1.0);
    plot.y_lines(painter, &THEME, [-most, -most / 2.0, 0.0, most / 2.0, most], Some(0.0), |db| format!("{db:+.0}").replace("+0", "0"));
}

/// The gain over time: in the accent while it follows the track, grey while it holds.
fn gain_graph(painter: &Painter, rect: Rect, params: &RiderParams, ride: &[(usize, Reading)]) {
    let plot = graph(painter, rect, "GAIN, dB", gain_axis(params));
    let state = ride.last().map_or(State::Silent, |(_, r)| r.state);
    let (text, color) = match state {
        State::Riding => ("RIDING", THEME.accent),
        State::Silent => ("HOLDING: SILENCE", THEME.label),
        State::Unsteady => ("HOLDING: THE LEVEL IS MOVING", THEME.label),
        State::NoMix => ("WAITING FOR A MIX IN THE SIDECHAIN", THEME.warn),
    };
    note(painter, rect, &[(text, color)]);
    gain_lines(painter, &plot);

    let points: Vec<Pos2> = ride.iter().map(|&(back, r)| plot.at(seconds_ago(back), r.gain_db)).collect();
    fill_to(painter, &points, plot.y_of(0.0), THEME.accent.gamma_multiply(0.15));
    let colors = ride.iter().map(|(_, r)| if r.state == State::Riding { THEME.accent } else { THEME.label });
    trace(painter, 2.0, points.iter().zip(colors).map(|(&at, color)| Some((at, color))));
}

/// The gain now, as the fader a hand would be on.
fn fader(painter: &Painter, rect: Rect, params: &RiderParams, gain_db: f32) {
    panel(painter, rect, THEME.panel);
    painter.text(rect.center_top() + Vec2::new(0.0, 8.0), Align2::CENTER_TOP, "FADER", FontId::proportional(12.0), THEME.label);
    let shown = Rect::from_min_max(rect.min + Vec2::new(36.0, 44.0), rect.max - Vec2::new(10.0, 44.0));
    let plot = Plot::new(shown, time_axis(), gain_axis(params));
    gain_lines(painter, &plot);

    let x = shown.center().x;
    let (zero, now) = (plot.y_of(0.0), plot.y_of(gain_db));
    painter.rect_filled(Rect::from_center_size(shown.center(), Vec2::new(4.0, shown.height())), 2.0, THEME.graph);
    painter.rect_filled(Rect::from_x_y_ranges(x - 2.0..=x + 2.0, zero.min(now)..=zero.max(now)), 2.0, THEME.accent);
    let cap = Rect::from_center_size(Pos2::new(x, now), Vec2::new(28.0, 14.0));
    painter.rect_filled(cap, 3.0, Color32::from_gray(70));
    painter.hline(cap.x_range().shrink(4.0), now, Stroke::new(2.0, Color32::WHITE));

    let text = format!("{gain_db:+.1} dB").replace("-0.0", "0.0").replace("+0.0", "0.0");
    painter.text(rect.center_bottom() - Vec2::new(0.0, 10.0), Align2::CENTER_BOTTOM, text, FontId::proportional(13.0), THEME.text);
}

fn controls(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &RiderParams) {
    panel(ui.painter(), rect, THEME.panel);
    panel_title(ui.painter(), &THEME, rect, "HOLD THE TRACK AT");
    let current = params.reference.value();
    let (left, right) = rect.split_left_right_at_x(rect.left() + 150.0);
    let choices = Rect::from_min_max(left.min + Vec2::new(12.0, 30.0), left.max);
    ui.new_child(egui::UiBuilder::new().max_rect(choices)).vertical(|ui| {
        for (option, text, hover) in [
            (ReferenceParam::Level, "A SET LEVEL", "Holds the track at the loudness Target sets"),
            (
                ReferenceParam::Mix,
                "ABOVE THE MIX",
                "Holds the track Distance above the mix. Send the mix, without this track, to the sidechain",
            ),
        ] {
            if choice(ui, current == option, text, hover, 126.0).clicked() && current != option {
                set(setter, &params.reference, option);
            }
        }
    });

    let above_mix = current == ReferenceParam::Mix;
    let knobs = [
        Knob::new(&params.target, "TARGET")
            .hover("How loud the track should be, as a meter's momentary loudness shows it")
            .active(!above_mix),
        Knob::new(&params.distance, "DISTANCE")
            .hover("How far above the mix the track should be. Below zero, under it")
            .from_zero()
            .active(above_mix),
        Knob::new(&params.range, "RANGE").hover("The furthest the gain goes, up or down"),
        Knob::new(&params.speed, "SPEED").hover("How fast the gain turns up. It turns down twice as fast"),
        Knob::new(&params.hold_below, "HOLD BELOW")
            .hover("While the track is quieter than this, the gain stays where it is. Set it between the breaths and the quietest phrase")
            .color(THEME.warn),
    ];
    knob_row(ui, setter, &THEME, right.with_min_y(right.top() + 12.0), knobs);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rider::Rider;
    use look::headless::Headless;

    /// Plays 17 seconds of three phrases, loud, quiet and medium, with breaths between them, over
    /// a steady mix if `mix`.
    fn play(plugin: &crate::OpenLevelRider, mix: bool) {
        const RATE: f32 = 48_000.0;
        let mut rider = Rider::new(RATE);
        let settings = plugin.params.settings();
        let mut noise = 1_u32;
        for i in 0..(17.0 * RATE) as usize {
            let t = i as f32 / RATE;
            noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let level = [0.22, 0.0, 0.06, 0.0, 0.12][[0.0, 6.0, 6.8, 11.4, 12.2].iter().rposition(|&start| t >= start).unwrap_or(0)];
            let phrase = 1.0 + 0.35 * (t * 1.9).sin();
            let syllable = (0.5 - 0.5 * (std::f32::consts::TAU * 3.5 * t).cos()).powf(0.7);
            let voice: f32 = (1..8).map(|h| (std::f32::consts::TAU * 180.0 * h as f32 * t).sin() / h as f32).sum();
            let x = level * phrase * syllable * voice + 0.004 * (noise as f32 / u32::MAX as f32 - 0.5);
            let band = 0.13 * (std::f32::consts::TAU * 330.0 * t).sin();
            let band = [band; 2];
            if let (_, Some(reading)) = rider.process(&settings, &[x, x], if mix { &band } else { &[] }) {
                plugin.history.push(reading);
            }
        }
    }

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        let pictures = [
            (MIN_SIZE, ReferenceParam::Level, false, "level-rider-smallest"),
            (WINDOW_SIZE, ReferenceParam::Level, false, "level-rider"),
            (WINDOW_SIZE, ReferenceParam::Mix, true, "level-rider-mix"),
            (MIN_SIZE, ReferenceParam::Mix, false, "level-rider-no-mix"),
        ];
        for (size, reference, mix, picture) in pictures {
            let plugin = crate::OpenLevelRider::default();
            let mut editor = RiderEditor::new(plugin.params.clone(), plugin.history.clone());
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            let gui = window.gui();
            set(&gui.param_setter(), &plugin.params.reference, reference);
            editor.gui = Some(gui);
            play(&plugin, mix);
            window.frame(vec![], |ui| editor.draw(ui));
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            for control in ["Update menu", "A SET LEVEL", "ABOVE THE MIX", "TARGET: ", "DISTANCE: ", "RANGE: ", "SPEED: ", "HOLD BELOW: "] {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }

    #[test]
    fn the_gain_graph_has_room_for_the_whole_range() {
        let window = Headless::new(100.0, 100.0);
        let params = RiderParams::default();
        for (range, most) in [(0.0, 6.0), (6.0, 6.0), (6.1, 12.0), (18.0, 18.0)] {
            set(&window.gui().param_setter(), &params.range, range);
            assert_eq!(gain_axis(&params), Axis::linear(-most, most));
        }
    }
}
