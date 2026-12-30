//! The window: the sound that would be held, or the loop that is, over the switch and the knobs.

use crate::view::{Shared, STEPS};
use crate::{FreezeBoard, FreezeParams};
use egui::{Align2, Button, Color32, FontId, Painter, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui, Vec2};
use look::{choice, header, panel, panel_title, set, title, InOutMeters, Knob, Theme, KNOB_SIZE};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use notes::note_name;
use std::sync::atomic::Ordering;
use std::sync::Arc;

/// The family's look, in the plugin's own accent (ADR 0018 at the root).
const THEME: Theme = Theme::new(Color32::from_rgb(110, 200, 220));

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(720.0, 420.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(620.0, 340.0);
const CONTROLS_HEIGHT: f32 = 120.0;
const METERS_WIDTH: f32 = 116.0;
const GAP: f32 = 8.0;
const FALL_DB_PER_SECOND: f32 = 30.0;

/// A sound that peaks under this, about -40 dB, is drawn smaller than the graph.
const QUIETEST_FULL: f32 = 0.01;
/// A loop that peaks under this, -80 dB, holds nothing to hear.
const SILENCE: f32 = 1e-4;

pub type Editor = EguiEditor<FreezeEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<FreezeBoard>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        FreezeEditor::new(params, shared),
    )
}

pub struct FreezeEditor {
    params: Arc<FreezeBoard>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    levels: InOutMeters,
}

impl NiceEguiApp for FreezeEditor {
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

impl FreezeEditor {
    fn new(params: Arc<FreezeBoard>, shared: Arc<Shared>) -> Self {
        Self { params, shared, gui: None, levels: InOutMeters::default() }
    }

    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut Ui) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        let (params, shared) = (&self.params.freeze, &*self.shared);
        self.levels.follow(&shared.levels, FALL_DB_PER_SECOND);
        let levels = &self.levels;
        ui.ctx().request_repaint();

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                header(ui, |ui| title(ui, &THEME, "OPEN FREEZE"));
                ui.add_space(8.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let (top, controls) = full.split_top_bottom_at_y(full.bottom() - CONTROLS_HEIGHT);
                let (wave, meters) = top.with_max_y(top.bottom() - GAP).split_left_right_at_x(top.right() - METERS_WIDTH);

                draw_wave(ui.painter(), wave.with_max_x(wave.right() - GAP), params, shared);
                panel(ui.painter(), meters, THEME.panel);
                let bars = Rect::from_min_max(meters.min + Vec2::new(6.0, 30.0), meters.max - Vec2::new(6.0, 28.0));
                levels.show(ui.painter(), &THEME, bars, -60.0..=6.0, &shared.levels);
                draw_controls(ui, controls, &gui.param_setter(), params);
            });
        });
    }
}

/// While it's off, the last quarter of a second heard, which is about what switching it on would hold.
/// While it's on, the loop, as high as it's heard, with a line at each of the note's cycles and one
/// where each layer is playing.
fn draw_wave(painter: &Painter, rect: Rect, params: &FreezeParams, shared: &Shared) {
    panel(painter, rect, THEME.graph);
    let inner = Rect::from_min_max(rect.min + Vec2::new(12.0, 34.0), rect.max - Vec2::new(12.0, 12.0));
    let holding = shared.holding.load(Ordering::Relaxed);
    let wave = if holding { shared.held.from(0) } else { shared.heard.from(shared.next.load(Ordering::Relaxed)) };
    let peak = wave.iter().fold(0.0f32, |peak, &(low, high)| peak.max(-low).max(high));
    let title_line = |x: f32, align: Align2, text: String, color: Color32| {
        painter.text(Pos2::new(x, rect.top() + 8.0), align, text, FontId::proportional(12.0), color).right()
    };
    let (left, right) = (rect.left() + 12.0, rect.right() - 12.0);

    let mut height = 0.5 * inner.height() / peak.max(QUIETEST_FULL);
    let mut color = THEME.dim;
    if holding && peak < SILENCE {
        title_line(left, Align2::LEFT_TOP, "HOLDING SILENCE".to_owned(), THEME.warn);
        title_line(right, Align2::RIGHT_TOP, "Play a note, then switch it off and on".to_owned(), THEME.label);
    } else if holding {
        let (seconds, hz) = (shared.loop_seconds.load(Ordering::Relaxed), shared.note_hz.load(Ordering::Relaxed));
        let cycles = (seconds * hz).round().max(1.0) as usize;
        for cycle in 1..cycles {
            let x = inner.left() + inner.width() * cycle as f32 / cycles as f32;
            painter.vline(x, inner.y_range(), Stroke::new(1.0, THEME.grid));
        }
        let note = note_name((69.0 + 12.0 * (hz / 440.0).log2()).round() as i32);
        let said = title_line(left, Align2::LEFT_TOP, "HOLDING".to_owned(), THEME.accent);
        title_line(said + 10.0, Align2::LEFT_TOP, format!("{note}, {hz:.1} Hz"), THEME.text);
        let text = format!("{cycles} {} in {:.0} ms", if cycles == 1 { "cycle" } else { "cycles" }, seconds * 1000.0);
        title_line(right, Align2::RIGHT_TOP, text, THEME.label);
        height *= params.level.value() * shared.swelled.load(Ordering::Relaxed);
        color = THEME.accent;
    } else {
        title_line(left, Align2::LEFT_TOP, "LISTENING".to_owned(), THEME.label);
        title_line(right, Align2::RIGHT_TOP, "Freeze holds the last quarter of a second".to_owned(), THEME.dim);
    }

    let width = inner.width() / STEPS as f32;
    let mut line = Vec::with_capacity(2 * STEPS);
    let mut last = 0.0;
    for (i, (low, high)) in wave.into_iter().enumerate() {
        // Both ends of each step, the nearer to the step before it first, so the line never doubles back.
        let ends = if (low - last).abs() < (high - last).abs() { [low, high] } else { [high, low] };
        last = ends[1];
        let x = inner.left() + i as f32 * width;
        line.extend([(0.25, ends[0]), (0.75, ends[1])].map(|(part, y)| Pos2::new(x + part * width, inner.center().y - y * height)));
    }
    painter.add(Shape::line(line, Stroke::new(1.5, color)));

    if holding && peak >= SILENCE {
        let head = |position: &AtomicF32, color: Color32| {
            let x = inner.left() + inner.width() * position.load(Ordering::Relaxed);
            painter.vline(x, inner.y_range(), Stroke::new(2.0, color));
        };
        if params.octave.value() > 0.0 {
            head(&shared.octave_position, THEME.negative);
        }
        head(&shared.position, Color32::WHITE);
    }
}

fn draw_controls(ui: &mut Ui, area: Rect, setter: &ParamSetter, params: &FreezeParams) {
    // The switch is as wide as one and a half knobs, and so are the octave layer's two choices.
    let cell = (area.width() - 3.0 * GAP) / 7.0;
    let mut left = area.left();
    let mut section = |cells: f32, name: &str| {
        let rect = Rect::from_min_size(Pos2::new(left, area.top()), Vec2::new(cells * cell, area.height()));
        left = rect.right() + GAP;
        panel(ui.painter(), rect, THEME.panel);
        panel_title(ui.painter(), &THEME, rect, name);
        rect
    };
    let switch = section(1.5, "FREEZE");
    let (held, octave, dry) = (section(2.0, "HELD SOUND"), section(2.5, "OCTAVE LAYER"), section(1.0, "PLAYING"));

    let on = params.on.value();
    let button = Rect::from_min_max(switch.min + Vec2::new(12.0, 32.0), switch.max - Vec2::splat(12.0));
    let text = RichText::new(if on { "ON" } else { "OFF" }).size(20.0);
    let hover = "Holds the sound you've just played for as long as it's on";
    let response = ui.put(button, Button::selectable(on, text).fill(if on { THEME.lit(THEME.accent) } else { THEME.grid }));
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, "Freeze"));
    if response.on_hover_text(hover).clicked() {
        set(setter, &params.on, !on);
    }

    let mut knob = |section: Rect, i: usize, knob: Knob<FloatParam>| {
        let at = Rect::from_min_size(section.min + Vec2::new(i as f32 * cell, 30.0), Vec2::new(cell, area.height() - 30.0));
        knob.show(ui, setter, &THEME, at);
    };
    knob(held, 0, Knob::new(&params.level, "LEVEL").hover("The level of the held sound"));
    knob(held, 1, Knob::new(&params.swell, "SWELL").hover("How long the held sound takes to swell in"));
    let hover = "The level of the octave layer, which plays the same loop an octave down or up";
    knob(octave, 0, Knob::new(&params.octave, "LEVEL").spoken("Octave level").hover(hover));

    let column = Rect::from_min_max(octave.min + Vec2::new(cell, 32.0 + KNOB_SIZE / 2.0 - 25.0), octave.max - Vec2::new(12.0, 0.0));
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt("octave").max_rect(column));
    child.spacing_mut().item_spacing.y = 6.0;
    if params.octave.value() == 0.0 {
        // It does nothing now, but can still be set.
        child.set_opacity(0.6);
    }
    let up = params.octave_up.value();
    for (value, name, hover) in [(true, "Octave up", "The layer is an octave up"), (false, "Octave down", "The layer is an octave down")] {
        if choice(&mut child, up == value, name, hover, column.width()).clicked() && up != value {
            set(setter, &params.octave_up, value);
        }
    }
    let mut knob = |section: Rect, knob: Knob<FloatParam>| {
        knob.show(ui, setter, &THEME, section.with_min_y(section.top() + 30.0));
    };
    knob(dry, Knob::new(&params.dry, "DRY").hover("The level of what you play over the held sound"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::freeze::{Freeze, Settings};
    use crate::view::Watch;
    use look::headless::Headless;
    use std::f32::consts::TAU;

    /// An A that's just been plucked, and held if the settings say so.
    fn play(shared: &Shared, settings: &Settings, level: f32) {
        const SR: f32 = 48_000.0;
        let (mut engine, mut watch) = (Freeze::new(SR), Watch::new(SR));
        let note = |i: usize| (1..=7).map(|k| (TAU * 55.0 * (k * i) as f32 / SR + k as f32).sin() / k as f32).sum::<f32>() * level;
        for i in 0..36_000 {
            // It's switched on after half a second.
            engine.set(&Settings { on: settings.on && i >= 24_000, ..*settings });
            watch.hear(shared, note(i));
            engine.process(&mut [note(i); 2], 2);
        }
        watch.tell(shared, &engine);
    }

    /// Also draws the README's picture, with a note held.
    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, picture, on, octave, level) in [
            (MIN_SIZE, "freeze-smallest", true, 0.4, 0.3),
            (WINDOW_SIZE, "freeze", true, 0.4, 0.3),
            (WINDOW_SIZE, "freeze-listening", false, 0.0, 0.3),
            (MIN_SIZE, "freeze-listening-smallest", false, 0.0, 0.3),
            (MIN_SIZE, "freeze-silence-smallest", true, 0.0, 0.0),
        ] {
            let plugin = crate::OpenFreeze::default();
            let (params, shared) = (plugin.params.clone(), plugin.shared.clone());
            let mut editor = FreezeEditor::new(params.clone(), shared.clone());
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            let gui = window.gui();
            gui.param_setter().set_parameter(&params.freeze.on, on);
            gui.param_setter().set_parameter(&params.freeze.octave, octave);
            play(&shared, &params.freeze.settings(), level);
            editor.gui = Some(gui);
            for _ in 0..2 {
                shared.levels.store([level, 0.8 * level], [1.4 * level, 1.3 * level]);
                // As if no time had passed, so a slow machine draws the same picture.
                editor.levels = InOutMeters::default();
                window.frame(vec![], |ui| editor.draw(ui));
            }
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            for control in ["Freeze", "LEVEL: ", "SWELL: ", "Octave level: ", "Octave up", "Octave down", "DRY: "] {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }
}
