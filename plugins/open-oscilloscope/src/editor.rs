use crate::history::Outline;
use crate::view::{Held, Picture, View, BEFORE};
use crate::{Beats, Channel, Hold, OscilloscopeParams, Shared, Slope, Source};
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, RichText, Sense, Stroke, Ui, UiBuilder, Vec2};
use look::{at_right, choice, choices, header, panel, title, toggle, trace, Axis, Knob, Plot, Theme, BLUE};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::Arc;
use update_notice::{Product, Updates};

/// The family's look, in the family's blue (ADR 0018 at the root). The sidechain is its amber, which
/// colour-blind eyes tell from it.
const THEME: Theme = Theme::new(BLUE);
/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-oscilloscope", name: "OpenOscilloscope", version: env!("CARGO_PKG_VERSION") };

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(900.0, 560.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(760.0, 440.0);
/// How much of its colour the last pass keeps while Tempo draws the next.
const OLD_PASS: f32 = 0.45;

pub type Editor = EguiEditor<OscilloscopeEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<OscilloscopeParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        OscilloscopeEditor::new(params, shared),
    )
}

pub struct OscilloscopeEditor {
    params: Arc<OscilloscopeParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    /// The opt-in update notice (ADR 0017 at the repository's root).
    updates: Updates,
    view: View,
    paused: bool,
}

impl NiceEguiApp for OscilloscopeEditor {
    fn build(
        &mut self,
        ctx: egui::Context,
        gui: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        THEME.apply(&ctx);
        self.gui = Some(gui);
        self.view.restart(&self.shared.ring);
        self.paused = false;
        // Only does anything if the user has turned the update check on.
        self.updates.start();
        Ok(())
    }

    fn editor_closed(&mut self) {
        self.gui = None;
        self.view = View::new();
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut nice_plug_egui::Frame) {
        self.draw(ui);
    }
}

impl OscilloscopeEditor {
    fn new(params: Arc<OscilloscopeParams>, shared: Arc<Shared>) -> Self {
        Self { params, shared, gui: None, updates: Updates::new(PRODUCT), view: View::new(), paused: false }
    }

    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut Ui) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        let setter = &gui.param_setter();
        let params = &*self.params;
        ui.ctx().request_repaint();
        if !self.paused {
            self.view.listen(&self.shared, &params.settings());
        }

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                header(ui, |ui| {
                    title(ui, &THEME, "OPEN OSCILLOSCOPE");
                    at_right(ui, |ui| {
                        self.updates.menu(ui);
                        let pause = if self.paused { "▶ Resume" } else { "⏸ Pause" };
                        if choice(ui, self.paused, pause, "Freezes the picture. The sound goes on.", 0.0).clicked() {
                            self.paused = !self.paused;
                            if !self.paused {
                                self.view.restart(&self.shared.ring);
                            }
                        }
                        let hover = "Draws the sidechain over the track";
                        toggle(ui, setter, &THEME, &params.sidechain, "Show sidechain", hover, THEME.negative);
                    });
                });
                ui.add_space(4.0);
                choices_row(ui, setter, params);
                ui.add_space(6.0);
                knobs(ui, setter, params);
                ui.add_space(8.0);
                let (area, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
                // Two columns to a point: one to a pixel on most screens.
                let columns = (2.0 * area.width()).max(2.0) as usize;
                let picture = self.view.picture(&self.shared, &params.settings(), columns);
                graph(ui.painter(), area, params, &picture, self.paused);
            });
        });
    }
}

/// Greys out controls that do nothing now. They still work.
fn dimmed<R>(ui: &mut Ui, active: bool, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope(|ui| {
        if !active {
            ui.multiply_opacity(0.55);
        }
        add(ui)
    })
    .inner
}

/// What holds the picture, then what's drawn.
fn choices_row(ui: &mut Ui, setter: &ParamSetter, params: &OscilloscopeParams) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Hold still by").color(THEME.label));
        let options = [
            (Hold::Pitch, "Starts at the same place in every period of the note"),
            (Hold::Level, "Starts where the sound crosses the level"),
            (Hold::Tempo, "Draws each beat at its place in the song"),
        ];
        choices(ui, setter, &params.hold, &options);
        ui.add_space(10.0);
        dimmed(ui, params.hold.value() != Hold::Tempo, |ui| {
            ui.label(RichText::new("of the").color(THEME.label));
            let options = [
                (Source::Track, "Finds the pitch or the level in the track"),
                (Source::Sidechain, "Finds the pitch or the level in the sidechain"),
            ];
            choices(ui, setter, &params.from, &options);
        });
        at_right(ui, |ui| {
            // Right to left, so in reverse.
            let options = [
                (Channel::Side, "Half of left minus right"),
                (Channel::Right, "The right channel"),
                (Channel::Left, "The left channel"),
                (Channel::Mid, "Half of left plus right"),
            ];
            choices(ui, setter, &params.channel, &options);
            ui.label(RichText::new("Show").color(THEME.label));
        });
    });
}

fn knobs(ui: &mut Ui, setter: &ParamSetter, params: &OscilloscopeParams) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 62.0), Sense::hover());
    panel(ui.painter(), rect, THEME.panel);
    let hold = params.hold.value();
    // The parts' left edges, as shares of the width at the smallest size.
    let part = |from: f32, to: f32| {
        let x = |at: f32| rect.left() + at / 740.0 * rect.width();
        Rect::from_min_max(Pos2::new(x(from), rect.top() + 7.0), Pos2::new(x(to), rect.bottom() - 7.0))
    };

    let time = "How much sound the picture shows, with Pitch and Level";
    Knob::new(&params.time, "TIME").hover(time).active(hold != Hold::Tempo).beside().show(ui, setter, &THEME, part(10.0, 120.0));
    let mut beats = ui.new_child(UiBuilder::new().max_rect(part(126.0, 330.0)));
    dimmed(&mut beats, hold == Hold::Tempo, |ui| {
        ui.spacing_mut().item_spacing = Vec2::new(2.0, 4.0);
        ui.label(RichText::new("BEATS").size(13.0).color(THEME.text));
        let hover = "How many beats the picture shows, with Tempo";
        let options = [Beats::Quarter, Beats::Half, Beats::One, Beats::Two, Beats::Three, Beats::Four, Beats::Eight];
        ui.horizontal(|ui| choices(ui, setter, &params.beats, &options.map(|beats| (beats, hover))));
    });
    let level = "The level that starts the picture, with Level";
    let held = hold == Hold::Level;
    Knob::new(&params.level, "LEVEL").hover(level).origin(0.0).active(held).beside().show(ui, setter, &THEME, part(338.0, 432.0));
    let mut slopes = ui.new_child(UiBuilder::new().max_rect(part(436.0, 494.0)));
    dimmed(&mut slopes, held, |ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        choices(ui, setter, &params.slope, &[(Slope::Rising, "On the way up"), (Slope::Falling, "On the way down")]);
    });
    let zoom = "Magnifies the track in the picture. The sound doesn't change.";
    Knob::new(&params.zoom, "TRACK").hover(zoom).spoken("Track zoom").beside().show(ui, setter, &THEME, part(502.0, 596.0));
    let sidechain = params.sidechain.value();
    Knob::new(&params.sidechain_zoom, "SIDECHAIN")
        .hover("Magnifies the sidechain in the picture")
        .spoken("Sidechain zoom")
        .color(THEME.negative)
        .active(sidechain)
        .beside()
        .show(ui, setter, &THEME, part(604.0, 736.0));
}

/// The picture, with its scales, a line that says what holds it, and which line is which.
fn graph(painter: &Painter, area: Rect, params: &OscilloscopeParams, picture: &Picture, paused: bool) {
    panel(painter, area, THEME.panel);
    let rect = Rect::from_min_max(area.min + Vec2::new(44.0, 32.0), area.max - Vec2::new(14.0, 22.0));
    painter.rect_filled(rect, 2.0, THEME.graph);
    let hold = params.hold.value();
    let zooms = [&params.zoom, &params.sidechain_zoom].map(|zoom| util::db_to_gain(zoom.value()));

    let y = Axis::linear(-100.0 / zooms[0], 100.0 / zooms[0]);
    let x = match hold {
        Hold::Pitch => Axis::linear(0.0, params.time.value()),
        Hold::Level => Axis::linear(-BEFORE as f32 * params.time.value(), (1.0 - BEFORE as f32) * params.time.value()),
        Hold::Tempo => Axis::linear(0.0, params.beats.value().count() as f32),
    };
    let plot = Plot::new(rect, x, y);
    let marks = [-1.0, -0.5, 0.0, 0.5, 1.0].map(|part| part * 100.0 / zooms[0]);
    plot.y_lines(painter, &THEME, marks, Some(0.0), percent);
    if hold == Hold::Tempo {
        beat_lines(painter, &plot, params.beats.value().count() as f32);
    } else {
        time_lines(painter, &plot);
    }

    let sidechain = params.sidechain.value();
    let colors = [THEME.accent, THEME.negative];
    let shown = [true, sidechain && picture.sounds(1)];
    for signal in [0, 1] {
        if shown[signal] {
            draw_line(painter, rect, &picture.lines[signal], zooms[signal], colors[signal], picture.playhead);
        }
    }
    if hold == Hold::Level {
        let from = params.settings().from;
        let level = Plot::new(rect, x, Axis::linear(-100.0 / zooms[from], 100.0 / zooms[from])).at(0.0, params.level.value());
        painter.hline(rect.x_range(), level.y, Stroke::new(1.0, colors[from].gamma_multiply(0.6)));
        painter.circle_stroke(level, 4.0, Stroke::new(1.5, THEME.text));
    }
    if let Some(playhead) = picture.playhead {
        painter.vline(rect.left() + playhead * rect.width(), rect.y_range(), Stroke::new(1.0, THEME.text));
    }

    let line = area.top() + 16.0;
    let mut left = rect.left();
    for (signal, name) in ["Track", "Sidechain"].into_iter().enumerate() {
        if signal == 1 && !sidechain {
            break;
        }
        let quiet = if picture.sounds(signal) { "" } else { ", silent" };
        let color = if quiet.is_empty() { colors[signal] } else { THEME.dim };
        let text = painter.text(Pos2::new(left, line), Align2::LEFT_CENTER, format!("{name}{quiet}"), FontId::proportional(13.0), color);
        left = text.right() + 16.0;
    }
    let (text, color) = if paused { ("Paused".to_owned(), THEME.warn) } else { (held_text(hold, picture.held), THEME.label) };
    painter.text(Pos2::new(rect.right(), line), Align2::RIGHT_CENTER, text, FontId::proportional(13.0), color);
}

/// What holds the picture, or why nothing does.
fn held_text(hold: Hold, held: Held) -> String {
    match (hold, held) {
        (_, Held::Pitch(hz)) => format!("Held by the pitch, {hz:.1} Hz"),
        (Hold::Pitch, Held::Crossing) => "No clear pitch: held where it crosses zero".into(),
        (Hold::Pitch, _) => "No clear pitch: showing the newest sound".into(),
        (_, Held::Crossing) => "Held by the level".into(),
        (_, Held::Nothing) => "Nothing crosses the level: showing the newest sound".into(),
        (_, Held::Song) => "Held by the song's tempo".into(),
        (_, Held::OwnBeats) => "The song isn't playing: the beats run by themselves".into(),
    }
}

/// `"50%"`, or `"0.8%"` when zoomed in far.
fn percent(value: f32) -> String {
    if value == 0.0 || value.abs() >= 9.95 {
        format!("{value:.0}%")
    } else {
        format!("{value:.1}%")
    }
}

/// A signal's line, magnified. What's right of `playhead` is from the pass before, and dimmer.
fn draw_line(painter: &Painter, rect: Rect, line: &Outline, zoom: f32, color: Color32, playhead: Option<f32>) {
    let plot = Plot::new(rect, Axis::linear(0.0, 1.0), Axis::linear(-1.0, 1.0));
    let old = color.gamma_multiply(OLD_PASS);
    let points = line
        .iter()
        .map(|point| point.map(|(x, y)| (plot.at(x, y * zoom), if playhead.is_some_and(|playhead| x > playhead) { old } else { color })));
    trace(painter, 1.5, points);
}

/// A line at round times, at most ten of them.
fn time_lines(painter: &Painter, plot: &Plot) {
    let (from, to) = (plot.x.value(0.0), plot.x.value(1.0));
    let step = round_step(to - from);
    let first = (from / step).ceil() as i32;
    for i in first..=(to / step + 1e-3).floor() as i32 {
        let ms = i as f32 * step;
        let text = if step < 1.0 { format!("{ms:.1} ms") } else { format!("{ms:.0} ms") };
        x_line(painter, plot, ms, i == 0, &text);
    }
}

/// The least of 1, 2 and 5 times a power of ten that divides `range` into ten parts or fewer.
fn round_step(range: f32) -> f32 {
    let power = 10.0_f32.powf((range / 10.0).log10().floor());
    [1.0, 2.0, 5.0, 10.0].map(|m| m * power).into_iter().find(|step| range / step <= 10.0 + 1e-3).unwrap_or(range)
}

/// A line at each beat, and at each quarter of one while there's room.
fn beat_lines(painter: &Painter, plot: &Plot, beats: f32) {
    let step = if beats <= 4.0 { 0.25 } else { 0.5 };
    for i in 0..(beats / step) as i32 {
        let beat = i as f32 * step;
        let whole = beat.fract() == 0.0;
        let text = match (whole, beats <= 1.0) {
            (true, _) => format!("beat {:.0}", beat + 1.0),
            (false, true) => format!("+{beat}"),
            (false, false) => String::new(),
        };
        x_line(painter, plot, beat, whole, &text);
    }
}

/// A line down at `value`, with its name under it, kept between the plot's ends.
fn x_line(painter: &Painter, plot: &Plot, value: f32, strong: bool, text: &str) {
    let x = plot.x_of(value);
    painter.vline(x, plot.rect.y_range(), Stroke::new(1.0, if strong { THEME.grid } else { THEME.faint }));
    let align = if x > plot.rect.right() - 16.0 { Align2::RIGHT_TOP } else { Align2::CENTER_TOP };
    painter.text(Pos2::new(x, plot.rect.bottom() + 5.0), align, text, FontId::proportional(10.0), THEME.dim);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::feed::Frame;
    use conformance::sound;
    use look::headless::Headless;
    use look::set;

    /// Draws frames while two signals play at 48 kHz and 120 BPM.
    fn play(shared: &Shared, frames: usize, sound: impl Fn(f64) -> [f32; 2], mut draw: impl FnMut()) {
        shared.in_song.store(true, std::sync::atomic::Ordering::Relaxed);
        for n in 0..frames * 800 {
            let t = n as f64 / 48_000.0;
            shared.ring.push(Frame { signals: sound(t), beat: t * 2.0 });
            if n % 800 == 799 {
                draw();
            }
        }
    }

    /// A bass and, in the sidechain, the same bass through another path: late and duller.
    fn two_basses(t: f64) -> [f32; 2] {
        let note = |t: f64| 1.4 * sound::note(55.0, t, t + 0.02, 0.4);
        [note(t), 0.7 * (0..24).map(|i| note(t - 0.0012 - i as f64 / 24_000.0)).sum::<f32>() / 24.0]
    }

    /// Drums, and in the sidechain the bass that plays with them.
    fn drums_and_bass(t: f64) -> [f32; 2] {
        [sound::drums(t), 0.6 * sound::bass(t)]
    }

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, name) in [(MIN_SIZE, "-smallest"), (WINDOW_SIZE, "")] {
            for (hold, picture) in [(Hold::Pitch, "pitch"), (Hold::Level, "level"), (Hold::Tempo, "tempo")] {
                let plugin = crate::Oscilloscope::default();
                let mut editor = OscilloscopeEditor::new(plugin.params.clone(), plugin.shared.clone());
                let mut window = Headless::new(size.width, size.height);
                THEME.apply(window.ctx());
                let gui = window.gui();
                let (setter, params) = (gui.param_setter(), &plugin.params);
                set(&setter, &params.hold, hold);
                set(&setter, &params.time, if hold == Hold::Level { 200.0 } else { 40.0 });
                set(&setter, &params.level, 30.0);
                set(&setter, &params.beats, Beats::Four);
                drop(setter);
                editor.gui = Some(gui);
                let sound = if hold == Hold::Pitch { two_basses } else { drums_and_bass };
                // Long enough for a whole pass of four beats in the picture.
                let frames = if std::env::var_os("LOOK_PICTURES").is_some() { 170 } else { 12 };
                play(&plugin.shared, frames, sound, || window.frame(vec![], |ui| editor.draw(ui)));
                window.picture(&format!("oscilloscope-{picture}{name}"));
                let names = window.tab_through(|ui| editor.draw(ui));
                let controls =
                    ["⏸ Pause", "Pitch", "Level", "Tempo", "Track", "Sidechain", "Mid", "Left", "Right", "Side", "TIME: ", "1/4"];
                let more = ["8", "LEVEL: ", "Rising", "Falling", "Show sidechain", "Track zoom: ", "Sidechain zoom: "];
                for control in controls.into_iter().chain(more) {
                    assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
                }
            }
        }
    }

    #[test]
    fn the_longest_messages_and_the_widest_zoom_still_fit() {
        for (hold, time, zoom) in [(Hold::Pitch, 1.0, 48.0), (Hold::Level, 1_000.0, 13.0), (Hold::Tempo, 333.3, 0.0)] {
            for beats in [Beats::Quarter, Beats::One, Beats::Three, Beats::Eight] {
                let plugin = crate::Oscilloscope::default();
                let mut editor = OscilloscopeEditor::new(plugin.params.clone(), plugin.shared.clone());
                let mut window = Headless::new(MIN_SIZE.width, MIN_SIZE.height);
                let gui = window.gui();
                let (setter, params) = (gui.param_setter(), &plugin.params);
                set(&setter, &params.hold, hold);
                set(&setter, &params.time, time);
                set(&setter, &params.zoom, zoom);
                set(&setter, &params.sidechain_zoom, zoom);
                set(&setter, &params.level, -100.0);
                set(&setter, &params.beats, beats);
                drop(setter);
                editor.gui = Some(gui);
                (0..3).for_each(|_| window.frame(vec![], |ui| editor.draw(ui)));
                assert_eq!(window.crowded(), Vec::<String>::new(), "{hold:?}, {beats:?}");
            }
        }
    }

    #[test]
    fn a_time_axis_has_round_steps_and_never_more_than_ten() {
        assert_eq!([1.0, 20.0, 40.0, 333.0, 1_000.0].map(round_step), [0.1, 2.0, 5.0, 50.0, 100.0]);
        for ms in 10..10_000 {
            let range = ms as f32 / 10.0;
            assert!((4.0..=10.01).contains(&(range / round_step(range))), "{range} ms in steps of {}", round_step(range));
        }
    }

    #[test]
    fn pausing_freezes_the_picture_and_resuming_starts_a_new_one() {
        let plugin = crate::Oscilloscope::default();
        let mut editor = OscilloscopeEditor::new(plugin.params.clone(), plugin.shared.clone());
        let mut window = Headless::new(MIN_SIZE.width, MIN_SIZE.height);
        editor.gui = Some(window.gui());
        play(&plugin.shared, 30, two_basses, || window.frame(vec![], |ui| editor.draw(ui)));
        editor.paused = true;
        window.frame(vec![], |ui| editor.draw(ui));
        let frozen = window.png();
        play(&plugin.shared, 30, drums_and_bass, || window.frame(vec![], |ui| editor.draw(ui)));
        assert!(window.png() == frozen, "the picture moved");
    }
}
