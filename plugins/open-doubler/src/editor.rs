//! The window: the take and its copies in the stereo field, each dragged to its place, and every
//! control under them.

use crate::engine::{cuts, Playing, Settings, MAX_DELAY_MS, MAX_DETUNE_CENTS, VOICES};
use crate::presets::{KEPT, PRESETS};
use crate::voice::HARD_MS;
use crate::{DoublerParams, OpenDoubler, Shared, VoiceParams, LEVEL_DB};
use egui::{self, Align2, Color32, FontId, Id, Painter, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2};
use look::{at_right, fill_to, header, knob_row, panel, panel_title, set, title, toggle, Axis, HzLabels, InOutMeters, Knob, Plot, Theme};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use update_notice::{Product, Updates};
use user_presets::PresetMenu;

/// The family's look, in the plugin's own accent (ADR 0018 at the root).
const THEME: Theme = Theme::new(Color32::from_rgb(110, 200, 220));
/// Each voice's colour, in the picture and on its knobs.
const COLORS: [Color32; VOICES] =
    [THEME.accent, Color32::from_rgb(245, 165, 95), Color32::from_rgb(135, 210, 130), Color32::from_rgb(240, 140, 185)];

/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-doubler", name: "OpenDoubler", version: env!("CARGO_PKG_VERSION") };

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(860.0, 700.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(760.0, 620.0);
const GAP: f32 = 10.0;
const KNOB_ROW: f32 = 83.0;
const VOICE_HEIGHT: f32 = 34.0 + 2.0 * KNOB_ROW;
const SHARED_HEIGHT: f32 = 30.0 + KNOB_ROW;
const METERS_WIDTH: f32 = 116.0;

/// The radius of a voice at its quietest and at its loudest, and of the handle on its ring.
const RADIUS: (f32, f32) = (13.0, 27.0);
const HANDLE: f32 = 5.0;
/// How far round the ring the widest detune is, in degrees from the top.
const DETUNE_DEGREES: f32 = 135.0;
/// How far a drag of the handle goes before it's either sideways or up and down.
const DECIDED: f32 = 3.0;
/// How far the handle is dragged for the whole range.
const HANDLE_TRAVEL: f32 = 300.0;

pub type Editor = EguiEditor<DoublerEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<DoublerParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        DoublerEditor::new(params, shared),
    )
}

pub struct DoublerEditor {
    params: Arc<DoublerParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    presets: PresetMenu,
    /// The opt-in update notice (ADR 0017 at the repository's root).
    updates: Updates,
    levels: InOutMeters,
}

impl NiceEguiApp for DoublerEditor {
    fn build(
        &mut self,
        ctx: egui::Context,
        gui: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        THEME.apply(&ctx);
        self.gui = Some(gui);
        self.presets.refresh();
        // Only does anything if the user has turned the update check on.
        self.updates.start();
        Ok(())
    }

    fn editor_closed(&mut self) {
        self.gui = None;
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut nice_plug_egui::Frame) {
        self.draw(ui);
    }
}

impl DoublerEditor {
    fn new(params: Arc<DoublerParams>, shared: Arc<Shared>) -> Self {
        Self {
            presets: PresetMenu::new(OpenDoubler::NAME, OpenDoubler::CLAP_ID, &KEPT, params.user_preset.clone()),
            params,
            shared,
            gui: None,
            updates: Updates::new(PRODUCT),
            levels: InOutMeters::default(),
        }
    }

    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut Ui) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        let setter = &gui.param_setter();
        let (params, shared, presets) = (&*self.params, &*self.shared, &mut self.presets);
        let updates = &mut self.updates;
        self.levels.follow(&shared.levels, 24.0);
        let levels = &self.levels;
        ui.ctx().request_repaint();

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                header(ui, |ui| {
                    title(ui, &THEME, "OPEN DOUBLER");
                    ui.add_space(10.0);
                    presets.ui(ui, params, gui, &PRESETS);
                    at_right(ui, |ui| updates.menu(ui));
                });
                ui.add_space(8.0);
                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let (rest, shared_row) = full.split_top_bottom_at_y(full.bottom() - SHARED_HEIGHT);
                let (top, voices) = rest.split_top_bottom_at_y(rest.bottom() - VOICE_HEIGHT - GAP);
                let top = top.with_max_y(top.bottom() - GAP);
                let (picture, meters) = top.split_left_right_at_x(top.right() - METERS_WIDTH);
                field(ui, setter, picture.with_max_x(picture.right() - GAP), params, &shared.playing());
                levels.show(ui.painter(), &THEME, meters, -60.0..=0.0, &shared.levels);
                let voices = columns::<VOICES>(voices.with_max_y(voices.bottom() - GAP));
                for (i, (rect, voice)) in voices.into_iter().zip(params.each_voice()).enumerate() {
                    voice_controls(ui, setter, rect, i, voice);
                }
                shared_controls(ui, setter, shared_row, params, shared.sample_rate.load(Ordering::Relaxed));
            });
        });
    }
}

/// `N` equal boxes across `rect`, with a gap between them.
fn columns<const N: usize>(rect: Rect) -> [Rect; N] {
    let width = (rect.width() - GAP * (N - 1) as f32) / N as f32;
    std::array::from_fn(|i| {
        let left = rect.left() + i as f32 * (width + GAP);
        Rect::from_min_size(Pos2::new(left, rect.top()), Vec2::new(width, rect.height()))
    })
}

/// How big a voice of this level is drawn.
fn radius(level_db: f32) -> f32 {
    let (from, to) = LEVEL_DB;
    RADIUS.0 + (RADIUS.1 - RADIUS.0) * ((level_db - from) / (to - from)).clamp(0.0, 1.0)
}

/// Where this detune is on a ring of `radius`: at the top in tune, clockwise when sharp.
fn on_ring(centre: Pos2, radius: f32, cents: f32) -> Pos2 {
    let angle = (cents / MAX_DETUNE_CENTS * DETUNE_DEGREES).to_radians();
    centre + radius * Vec2::new(angle.sin(), -angle.cos())
}

/// The stereo field: pan across, and the delay up from the take, which is in the middle at 0 ms.
/// Dragging a voice moves it. The handle on its ring goes sideways for the detune, and up and down
/// for the level. Everything here is on a knob too, which is what the keyboard reaches.
fn field(ui: &mut Ui, setter: &ParamSetter, rect: Rect, params: &DoublerParams, playing: &[Playing; VOICES]) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.graph);
    panel_title(&painter, &THEME, rect, "STEREO FIELD");
    let inside = Rect::from_min_max(rect.min + Vec2::new(54.0, 44.0), rect.max - Vec2::new(16.0, 40.0));
    let plot = Plot::new(inside, Axis::linear(-1.15, 1.15), Axis::linear(0.0, MAX_DELAY_MS));
    plot.y_lines(&painter, &THEME, [0.0, 25.0, 50.0, 75.0, 100.0], Some(0.0), |ms| format!("{ms:.0} ms"));
    for (pan, name) in [(-1.0, "LEFT"), (0.0, "MIDDLE"), (1.0, "RIGHT")] {
        let x = plot.x_of(pan);
        painter.vline(x, inside.y_range(), Stroke::new(1.0, THEME.grid));
        painter.text(Pos2::new(x, rect.bottom() - 8.0), Align2::CENTER_BOTTOM, name, FontId::proportional(10.0), THEME.dim);
    }
    let dry = params.settings().dry_db > crate::engine::DRY_OFF_DB;
    let take = plot.at(0.0, 0.0);
    painter.circle_filled(take, 13.0, if dry { THEME.text } else { THEME.panel });
    painter.circle_stroke(take, 13.0, Stroke::new(1.0, THEME.label));
    painter.text(take, Align2::CENTER_CENTER, "DRY", FontId::proportional(9.0), if dry { THEME.graph } else { THEME.label });

    let mut told = None;
    let drift = params.timing_drift.value();
    // The first voice is drawn last, on top.
    for i in (0..VOICES).rev() {
        let voice = params.each_voice()[i];
        let at = plot.at(voice.pan.value(), voice.delay.value());
        let ring = radius(voice.level.value());
        let handle_at = on_ring(at, ring, voice.detune.value());
        // Without the focus: the knobs have it.
        let sense = Sense::CLICK | Sense::DRAG;
        let body = ui.interact(Rect::from_center_size(at, Vec2::splat(2.0 * ring)), Id::unique(("voice", i)), sense);
        let handle = ui.interact(Rect::from_center_size(handle_at, Vec2::splat(4.0 * HANDLE)), Id::unique(("handle", i)), sense);
        move_voice(ui, setter, &body, &plot, voice);
        turn_handle(ui, setter, &handle, voice);
        let held = [&body, &handle].iter().any(|r| r.dragged());
        if held || (told.is_none() && (body.hovered() || handle.hovered())) {
            told = Some(i);
        }

        let on = voice.on.value();
        let color = if on { COLORS[i] } else { THEME.dim };
        painter.circle_filled(at, ring, THEME.graph);
        painter.circle_filled(at, ring, color.gamma_multiply(if on { 0.28 } else { 0.08 }));
        painter.circle_stroke(at, ring, Stroke::new(if handle.hovered() || body.hovered() { 2.0 } else { 1.0 }, color));
        painter.text(
            at,
            Align2::CENTER_CENTER,
            format!("{}", i + 1),
            FontId::proportional(13.0),
            if on { THEME.text } else { THEME.label },
        );
        if on {
            // Beside it, how far its timing goes and where it is now. Inside the ring, its pitch now.
            let x = at.x + ring + 7.0;
            let (delay, reach) = (voice.delay.value(), drift + HARD_MS as f32);
            painter.vline(x, plot.y_of(delay + reach)..=plot.y_of(delay - reach), Stroke::new(2.0, color.gamma_multiply(0.35)));
            painter.hline(x - 4.0..=x + 4.0, plot.y_of(playing[i].delay_ms), Stroke::new(2.0, color));
            let needle = [11.0, 6.0].map(|inside| on_ring(at, ring - inside, playing[i].cents));
            painter.line_segment(needle, Stroke::new(1.5, THEME.text));
        }
        painter.circle_filled(handle_at, HANDLE, color);
    }

    let (text, color) = match told {
        Some(i) => {
            let v = params.each_voice()[i];
            (format!("VOICE {}:  {}  ·  {}  ·  {}  ·  {}", i + 1, v.delay, v.pan, v.detune, v.level), COLORS[i])
        }
        None => ("Drag a voice to place it. Drag its handle sideways to detune it, up or down for its level".to_owned(), THEME.dim),
    };
    painter.text(rect.right_top() + Vec2::new(-12.0, 8.0), Align2::RIGHT_TOP, text, FontId::proportional(12.0), color);
}

/// Drags a voice to another pan and delay, five times finer with Shift. A double click resets both.
fn move_voice(ui: &Ui, setter: &ParamSetter, response: &Response, plot: &Plot, voice: &VoiceParams) {
    if response.double_clicked() {
        set(setter, &voice.pan, voice.pan.default_plain_value());
        set(setter, &voice.delay, voice.delay.default_plain_value());
    } else if response.drag_started() {
        setter.begin_set_parameter(&voice.pan);
        setter.begin_set_parameter(&voice.delay);
        ui.data_mut(|d| d.insert_temp(response.id, plot.at(voice.pan.value(), voice.delay.value())));
    } else if response.dragged() {
        let moved = finer(ui, response.drag_delta());
        // Where the voice would be without the parameters' steps and ends.
        let at = ui.data_mut(|d| {
            let at = d.get_temp_mut_or(response.id, plot.at(voice.pan.value(), voice.delay.value()));
            *at += moved;
            *at
        });
        setter.set_parameter(&voice.pan, plot.x_value(at.x).clamp(-1.0, 1.0));
        let delay = plot.y.value((plot.rect.bottom() - at.y) / plot.rect.height());
        setter.set_parameter(&voice.delay, delay.clamp(crate::MIN_DELAY_MS, MAX_DELAY_MS));
    }
    if response.drag_stopped() {
        setter.end_set_parameter(&voice.pan);
        setter.end_set_parameter(&voice.delay);
    }
}

/// What a drag of the handle turned out to be, with how far it has gone or the value it has reached.
#[derive(Clone, Copy)]
enum Turning {
    Undecided(Vec2),
    /// Sideways, from 0 to 1 of the detune's range.
    Detune(f32),
    /// Up and down, from 0 to 1 of the level's range.
    Level(f32),
}

/// Drags the detune sideways or the level up and down, whichever way the drag starts, so setting one
/// leaves the other alone. A double click resets both.
fn turn_handle(ui: &Ui, setter: &ParamSetter, response: &Response, voice: &VoiceParams) {
    let undecided = Turning::Undecided(Vec2::ZERO);
    let mut turning = ui.data(|d| d.get_temp(response.id)).unwrap_or(undecided);
    if response.double_clicked() {
        set(setter, &voice.detune, voice.detune.default_plain_value());
        set(setter, &voice.level, voice.level.default_plain_value());
    } else if response.dragged() {
        let delta = finer(ui, response.drag_delta());
        turning = match turning {
            Turning::Undecided(moved) if (moved + delta).length() < DECIDED => Turning::Undecided(moved + delta),
            Turning::Undecided(moved) if (moved + delta).x.abs() > (moved + delta).y.abs() => {
                setter.begin_set_parameter(&voice.detune);
                Turning::Detune(voice.detune.unmodulated_normalized_value())
            }
            Turning::Undecided(_) => {
                setter.begin_set_parameter(&voice.level);
                Turning::Level(voice.level.unmodulated_normalized_value())
            }
            Turning::Detune(value) => {
                let value = (value + delta.x / HANDLE_TRAVEL).clamp(0.0, 1.0);
                setter.set_parameter_normalized(&voice.detune, value);
                Turning::Detune(value)
            }
            Turning::Level(value) => {
                let value = (value - delta.y / HANDLE_TRAVEL).clamp(0.0, 1.0);
                setter.set_parameter_normalized(&voice.level, value);
                Turning::Level(value)
            }
        };
        ui.data_mut(|d| d.insert_temp(response.id, turning));
    }
    if response.drag_stopped() {
        match turning {
            Turning::Undecided(_) => {}
            Turning::Detune(_) => setter.end_set_parameter(&voice.detune),
            Turning::Level(_) => setter.end_set_parameter(&voice.level),
        }
        ui.data_mut(|d| d.insert_temp(response.id, undecided));
    }
}

/// A drag, a fifth as far with Shift.
fn finer(ui: &Ui, delta: Vec2) -> Vec2 {
    if ui.input(|i| i.modifiers.shift) {
        delta / 5.0
    } else {
        delta
    }
}

/// A voice's switch and its four knobs.
fn voice_controls(ui: &mut Ui, setter: &ParamSetter, rect: Rect, i: usize, voice: &VoiceParams) {
    panel(ui.painter(), rect, THEME.panel);
    let switch = Rect::from_min_size(rect.min + Vec2::splat(6.0), Vec2::new(rect.width() - 12.0, 22.0));
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt(("switch", i)).max_rect(switch));
    child.vertical_centered_justified(|ui| {
        toggle(ui, setter, &THEME, &voice.on, &format!("VOICE {}", i + 1), "Turns this copy on or off", COLORS[i])
    });
    let (on, color) = (voice.on.value(), COLORS[i]);
    let spoken = ["delay", "detune", "level", "pan"].map(|what| format!("VOICE {} {what}", i + 1));
    let knob = |param, name, spoken, hover| Knob::new(param, name).spoken(spoken).hover(hover).color(color).active(on);
    let row = |n: f32| {
        let top = rect.top() + 34.0 + n * KNOB_ROW;
        Rect::from_min_max(Pos2::new(rect.left() + 6.0, top), Pos2::new(rect.right() - 6.0, top + KNOB_ROW))
    };
    let delay =
        knob(&voice.delay, "DELAY", &spoken[0], "How far behind the take this copy is. It moves up to 8 ms around it while it is detuned");
    let detune = knob(&voice.detune, "DETUNE", &spoken[1], "How far out of tune this copy is, up to a semitone (100 ct) either way");
    let level = knob(&voice.level, "LEVEL", &spoken[2], "How loud this copy is");
    let pan = knob(&voice.pan, "PAN", &spoken[3], "Where this copy is, from left to right");
    // Left and flat are no less this voice's than right and sharp.
    let theme = THEME.with_negative(color);
    knob_row(ui, setter, &theme, row(0.0), [delay, detune.from_zero()]);
    knob_row(ui, setter, &theme, row(1.0), [level, pan.from_zero()]);
}

/// The drift, the cuts with their response, and the levels.
fn shared_controls(ui: &mut Ui, setter: &ParamSetter, rect: Rect, params: &DoublerParams, sample_rate: f32) {
    let side = 176.0;
    let (drift, rest) = rect.split_left_right_at_x(rect.left() + side);
    let (tone, levels) = rest.split_left_right_at_x(rest.right() - side);
    let tone = tone.shrink2(Vec2::new(GAP, 0.0));
    let (tone_knobs, graph) = tone.split_left_right_at_x(tone.left() + 160.0);
    for (rect, name) in [(drift, "DRIFT"), (tone, "CUTS, FOR THE VOICES"), (levels, "LEVELS")] {
        panel(ui.painter(), rect, THEME.panel);
        panel_title(ui.painter(), &THEME, rect, name);
    }
    let knobs = |rect: Rect| rect.with_min_y(rect.top() + 28.0);
    let timing =
        Knob::new(&params.timing_drift, "TIMING").hover("How far each copy wanders from its delay, either way, as a second take would");
    let pitch = Knob::new(&params.pitch_drift, "PITCH").hover("How far each copy wanders from its detune, either way");
    knob_row(ui, setter, &THEME, knobs(drift), [timing, pitch]);
    let low =
        Knob::new(&params.low_cut, "LOW CUT").hover("Takes the low end out of the copies, so it stays with the take and steady in mono");
    let high = Knob::new(&params.high_cut, "HIGH CUT").hover("Takes the top end off the copies, so they sit behind the take");
    knob_row(ui, setter, &THEME, knobs(tone_knobs), [low, high]);
    let dry = Knob::new(&params.dry, "DRY").hover("The take itself, with no latency. Turn it all the way down on a send").origin(0.0);
    let voices = Knob::new(&params.voices, "VOICES").hover("All the copies together").from_zero();
    knob_row(ui, setter, &THEME, knobs(levels), [dry, voices]);
    response(ui.painter(), graph, &params.settings(), sample_rate);
}

/// What the two cuts let through.
fn response(painter: &Painter, rect: Rect, settings: &Settings, sample_rate: f32) {
    let inside = Rect::from_min_max(rect.min + Vec2::new(30.0, 12.0), rect.max - Vec2::new(12.0, 26.0));
    painter.rect_filled(inside, 3.0, THEME.graph);
    let plot = Plot::new(inside, Axis::log(20.0, 20_000.0), Axis::linear(-24.0, 6.0));
    plot.y_lines(painter, &THEME, [-24.0, -12.0, 0.0], Some(0.0), |db| format!("{db:.0}"));
    plot.hz_lines(painter, &THEME, HzLabels::Decades);
    let filters = cuts(sample_rate, settings.cut_hz());
    let points = plot.curve(120, |hz| filters.iter().map(|cut| cut.magnitude_db(sample_rate, hz)).sum());
    fill_to(painter, &points, inside.bottom(), THEME.accent.gamma_multiply(0.12));
    painter.add(egui::Shape::line(points, Stroke::new(1.5, THEME.accent)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton};
    use look::headless::{Gesture, Headless};

    fn open(plugin: &OpenDoubler, size: LogicalSize<f32>) -> (DoublerEditor, Headless) {
        let mut editor = DoublerEditor::new(plugin.params.clone(), plugin.shared.clone());
        let mut window = Headless::new(size.width, size.height);
        THEME.apply(window.ctx());
        editor.gui = Some(window.gui());
        window.frame(vec![], |ui| editor.draw(ui));
        window.frame(vec![], |ui| editor.draw(ui));
        (editor, window)
    }

    /// Plays a few seconds of a made-up strummed chord, for the meters and the voices' drift.
    fn play(plugin: &OpenDoubler) {
        let mut engine = crate::engine::Doubler::new(48_000.0);
        engine.set(&plugin.params.settings());
        engine.reset();
        let mut peaks = [[0.0f32; 2]; 2];
        for i in 0..70_000 {
            let t = i as f32 / 48_000.0;
            let strum = (-3.0 * (t % 0.5)).exp() * 0.12;
            let x: f32 = [110.0, 164.8, 220.0, 277.2].iter().map(|hz| strum * (std::f32::consts::TAU * (hz * t).fract()).sin()).sum();
            let out = engine.process([x, x]);
            for side in 0..2 {
                peaks[0][side] = peaks[0][side].max(x.abs());
                peaks[1][side] = peaks[1][side].max(out[side].abs());
            }
        }
        plugin.shared.levels.store(peaks[0], peaks[1]);
        plugin.shared.show(engine.playing());
    }

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, preset, picture) in [
            (MIN_SIZE, 0, "doubler-smallest"),
            (WINDOW_SIZE, 0, "doubler"),
            (WINDOW_SIZE, 5, "doubler-small-group"),
            (MIN_SIZE, 2, "doubler-smallest-four"),
        ] {
            let plugin = OpenDoubler::default();
            PRESETS[preset].apply(&*plugin.params, &Headless::new(1.0, 1.0).gui(), &KEPT);
            play(&plugin);
            let (mut editor, mut window) = open(&plugin, size);
            window.picture(picture);
            if picture != "doubler-smallest" {
                continue;
            }
            let names = window.tab_through(|ui| editor.draw(ui));
            let voices = (1..=4).flat_map(|i| ["", " delay: ", " detune: ", " level: ", " pan: "].map(|what| format!("VOICE {i}{what}")));
            let others = ["Update menu", "TIMING: ", "PITCH: ", "LOW CUT: ", "HIGH CUT: ", "DRY: ", "VOICES: "].map(str::to_owned);
            for control in voices.chain(others) {
                assert!(names.iter().any(|name| name.starts_with(&control)), "{control} isn't among {names:?}");
            }
        }
    }

    /// Drags from `from` by `by`, in steps, and returns what the host was asked for.
    fn drag(editor: &mut DoublerEditor, window: &mut Headless, from: Pos2, by: Vec2) -> Vec<Gesture> {
        window.take_gestures();
        let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        window.frame(vec![Event::PointerMoved(from)], |ui| editor.draw(ui));
        window.frame(vec![button(from, true)], |ui| editor.draw(ui));
        for step in 1..=20 {
            window.frame(vec![Event::PointerMoved(from + by * step as f32 / 20.0)], |ui| editor.draw(ui));
        }
        window.frame(vec![button(from + by, false)], |ui| editor.draw(ui));
        window.take_gestures()
    }

    /// Where the first voice is drawn at the default size, found by dragging it.
    fn first_voice(params: &DoublerParams, window: &Headless) -> (Pos2, Pos2) {
        let at = window.ctx().read_response(Id::unique(("voice", 0usize))).map(|r| r.rect.center()).unwrap();
        (at, on_ring(at, radius(params.voice_1.level.value()), params.voice_1.detune.value()))
    }

    #[test]
    fn dragging_a_voice_moves_its_pan_and_its_delay_and_nothing_else() {
        let plugin = OpenDoubler::default();
        let (mut editor, mut window) = open(&plugin, WINDOW_SIZE);
        let before = plugin.params.settings();
        let (at, _) = first_voice(&plugin.params, &window);
        let gestures = drag(&mut editor, &mut window, at, Vec2::new(120.0, -80.0));
        let mut after = plugin.params.settings();
        assert!(after.voices[0].pan > before.voices[0].pan + 0.2 && after.voices[0].delay_ms > before.voices[0].delay_ms + 15.0);
        (after.voices[0].pan, after.voices[0].delay_ms) = (before.voices[0].pan, before.voices[0].delay_ms);
        assert_eq!(after, before);
        let count = |which: fn(&Gesture) -> bool| gestures.iter().filter(|g| which(g)).count();
        assert_eq!((count(|g| matches!(g, Gesture::Begin)), count(|g| matches!(g, Gesture::End))), (2, 2));
    }

    #[test]
    fn a_voice_stays_in_the_field_however_far_it_is_dragged() {
        let plugin = OpenDoubler::default();
        let (mut editor, mut window) = open(&plugin, WINDOW_SIZE);
        let (at, _) = first_voice(&plugin.params, &window);
        drag(&mut editor, &mut window, at, Vec2::new(-400.0, 900.0));
        let voice = plugin.params.settings().voices[0];
        assert_eq!((voice.pan, voice.delay_ms), (-1.0, 10.0));
    }

    #[test]
    fn the_handle_turns_the_detune_sideways_or_the_level_up_and_down() {
        for (by, detuned) in [(Vec2::new(60.0, 8.0), true), (Vec2::new(8.0, 60.0), false)] {
            let plugin = OpenDoubler::default();
            let (mut editor, mut window) = open(&plugin, WINDOW_SIZE);
            let before = plugin.params.settings();
            let (_, handle) = first_voice(&plugin.params, &window);
            drag(&mut editor, &mut window, handle, by);
            let mut after = plugin.params.settings();
            if detuned {
                assert!(after.voices[0].detune_cents > before.voices[0].detune_cents + 20.0);
                after.voices[0].detune_cents = before.voices[0].detune_cents;
            } else {
                assert!(after.voices[0].level_db < before.voices[0].level_db - 4.0);
                after.voices[0].level_db = before.voices[0].level_db;
            }
            assert_eq!(after, before);
        }
    }
}
