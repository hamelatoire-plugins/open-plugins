//! The window: the speed switch, the knobs, and a picture of the horn's turn.

use crate::{RotaryParams, Shared, SpeedParam};
use egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use look::{at_right, choice, header, panel, panel_title, set, title, Knob, Theme};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::f32::consts::TAU;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use update_notice::{Product, Updates};

/// The family's look, in the plugin's own accent (ADR 0018 at the root).
const THEME: Theme = Theme::new(Color32::from_rgb(200, 140, 245));

/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-rotary-speaker", name: "OpenRotarySpeaker", version: env!("CARGO_PKG_VERSION") };

const KNOBS_HEIGHT: f32 = 100.0;

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(640.0, 400.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(560.0, 360.0);

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<RotaryParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        RotaryEditor::new(params, shared),
    )
}

pub type Editor = EguiEditor<RotaryEditor>;

pub struct RotaryEditor {
    params: Arc<RotaryParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    /// The opt-in update notice (ADR 0017 at the repository's root).
    updates: Updates,
}

impl NiceEguiApp for RotaryEditor {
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

impl RotaryEditor {
    fn new(params: Arc<RotaryParams>, shared: Arc<Shared>) -> Self {
        Self { params, shared, gui: None, updates: Updates::new(PRODUCT) }
    }

    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        let setter = &gui.param_setter();
        let (params, shared) = (&*self.params, &*self.shared);
        let updates = &mut self.updates;
        ui.ctx().request_repaint();

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                header(ui, |ui| {
                    title(ui, &THEME, "OPEN ROTARY SPEAKER");
                    at_right(ui, |ui| updates.menu(ui));
                });
                ui.add_space(8.0);
                let full = ui.available_rect_before_wrap();
                let top = Rect::from_min_max(full.min, Pos2::new(full.right(), full.bottom() - KNOBS_HEIGHT - 10.0));
                rotors(ui, setter, top, params, shared);
                knobs(ui, setter, Rect::from_min_max(Pos2::new(full.left(), top.bottom() + 10.0), full.max), params);
                ui.allocate_rect(full, Sense::hover());
            });
        });
    }
}

/// The speed switch, and a dot on a circle for the horn's turn: the picture the speed moves.
fn rotors(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &RotaryParams, shared: &Shared) {
    panel(ui.painter(), rect, THEME.panel);
    panel_title(ui.painter(), &THEME, rect, "SPEED");
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(rect.min + Vec2::new(12.0, 32.0), rect.max)));
    child.vertical(|ui| {
        let speed = params.speed.value();
        for (value, text, hover) in [
            (SpeedParam::Stop, "STOP", "Slows both rotors to a stop"),
            (SpeedParam::Slow, "SLOW", "Turns the rotors slowly: a gentle chorus"),
            (SpeedParam::Fast, "FAST", "Turns the rotors fast: a tremolo"),
        ] {
            if choice(ui, speed == value, text, hover, 80.0).clicked() && speed != value {
                set(setter, &params.speed, value);
            }
        }
    });

    let painter = ui.painter();
    let center = rect.center();
    let radius = rect.height() * 0.36;
    painter.circle_filled(center, radius + 12.0, THEME.graph);
    painter.circle_stroke(center, radius, Stroke::new(1.0, THEME.grid));
    let phase = shared.horn_phase.load(Ordering::Relaxed) * TAU;
    painter.circle_filled(center + Vec2::angled(phase) * radius, 5.0, THEME.accent);
}

fn knobs(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &RotaryParams) {
    panel(ui.painter(), rect, THEME.panel);
    let knobs = [
        (&params.horn, "HORN", "How far the horn swings in level and pitch"),
        (&params.drum, "BASS ROTOR", "How far the bass rotor swings the lows"),
        (&params.crossover, "CROSSOVER", "Where the bass rotor hands over to the horn"),
        (&params.mix, "MIX", "The effect against the dry signal. 0% is the input untouched"),
        (&params.output, "OUTPUT", "The level after the mix"),
    ];
    let cell = rect.width() / knobs.len() as f32;
    for (i, (param, label, hover)) in knobs.into_iter().enumerate() {
        let area = Rect::from_min_size(Pos2::new(rect.left() + cell * i as f32, rect.top() + 12.0), Vec2::new(cell, 84.0));
        Knob::new(param, label).hover(hover).from_zero().show(ui, setter, &THEME, area);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use look::headless::Headless;

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, picture) in [(MIN_SIZE, "rotary-speaker-smallest"), (WINDOW_SIZE, "rotary-speaker")] {
            let plugin = crate::OpenRotarySpeaker::default();
            let mut editor = RotaryEditor::new(plugin.params.clone(), plugin.shared.clone());
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            editor.gui = Some(window.gui());
            window.frame(vec![], |ui| editor.draw(ui));
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            for control in ["Update menu", "SLOW", "HORN: ", "BASS ROTOR: ", "CROSSOVER: ", "MIX: ", "OUTPUT: "] {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }
}
