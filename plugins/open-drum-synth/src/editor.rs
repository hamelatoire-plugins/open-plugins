//! The GUI for the six MIDI drums. Nothing here runs on the audio thread.

use crate::voice::Drum;
use crate::{DrumParams, DrumSynth, DrumSynthParams};
use egui::{self, Align2, FontId, Pos2, Rect, RichText, Sense, Vec2};
use look::{at_right, header, panel, panel_title, title, Knob, Theme, BLUE};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::Arc;
use update_notice::{Product, Updates};

/// The family's blue, shared with plugins that have no separate accent (root ADR 0018).
const THEME: Theme = Theme::new(BLUE);
/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-drum-synth", name: "OpenDrumSynth", version: env!("CARGO_PKG_VERSION") };
const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(1200.0, 520.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(1000.0, 460.0);

pub type Editor = EguiEditor<DrumEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<DrumSynthParams>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        DrumEditor { params, gui: None, updates: Updates::new(PRODUCT) },
    )
}

pub struct DrumEditor {
    params: Arc<DrumSynthParams>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    /// The opt-in update notice (ADR 0017 at the root).
    updates: Updates,
}

impl NiceEguiApp for DrumEditor {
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

impl DrumEditor {
    fn new(params: Arc<DrumSynthParams>) -> Self {
        Self { params, gui: None, updates: Updates::new(PRODUCT) }
    }

    /// The whole window. Apart from `ui`, so the headless window check can draw it too.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        let setter = &gui.param_setter();
        let params = &*self.params;

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                top_bar(ui, &mut self.updates);
                ui.add_space(8.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let gap = 8.0;
                let column_width = (full.width() - gap * 6.0) / 7.0;
                for (index, drum) in Drum::ALL.into_iter().enumerate() {
                    let rect = Rect::from_min_size(
                        Pos2::new(full.left() + index as f32 * (column_width + gap), full.top()),
                        Vec2::new(column_width, full.height()),
                    );
                    drum_panel(ui, setter, rect, drum, params.drum(drum));
                }
                let output_rect = Rect::from_min_size(
                    Pos2::new(full.left() + 6.0 * (column_width + gap), full.top()),
                    Vec2::new(column_width, full.height()),
                );
                output_panel(ui, setter, output_rect, params);
            });
        });
    }
}

fn top_bar(ui: &mut egui::Ui, updates: &mut Updates) {
    header(ui, |ui| {
        title(ui, &THEME, "OPEN DRUM SYNTH");
        ui.add_space(12.0);
        ui.label(RichText::new("SIX DRUMS · GENERAL MIDI NOTES").color(THEME.label));
        at_right(ui, |ui| {
            updates.menu(ui);
        });
    });
}

fn output_panel(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &DrumSynthParams) {
    panel(ui.painter(), rect, THEME.panel);
    panel_title(ui.painter(), &THEME, rect, "OUTPUT");
    let area = Rect::from_min_max(rect.min + Vec2::new(8.0, 30.0), rect.max - Vec2::new(8.0, 8.0));
    Knob::new(&params.volume, "VOLUME").hover("Output level after all six drum voices").origin(1.0).show(ui, setter, &THEME, area);
}

fn drum_panel(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, drum: Drum, params: &DrumParams) {
    let (name, note) = drum_name_and_note(drum);
    panel(ui.painter(), rect, THEME.panel);
    panel_title(ui.painter(), &THEME, rect, name);
    ui.painter().text(Pos2::new(rect.left() + 12.0, rect.top() + 27.0), Align2::LEFT_TOP, note, FontId::proportional(11.0), THEME.label);

    let gap = 3.0;
    let top = rect.top() + 46.0;
    let height = ((rect.bottom() - top - 8.0 - gap * 3.0) / 4.0).min(80.0);
    let knobs = [
        (&params.tune, "TUNE", "Pitch shift for the next hit, in semitones", 0.0),
        (&params.decay, "DECAY", "Length multiplier for the next hit", 1.0),
        (&params.level, "LEVEL", "Level of this drum, also scaled by MIDI velocity", 1.0),
        (&params.pan, "PAN", "Turns one side down; the middle stays at full level", 0.0),
    ];
    for (index, (param, label, hover, origin)) in knobs.into_iter().enumerate() {
        let area =
            Rect::from_min_size(Pos2::new(rect.left() + 8.0, top + index as f32 * (height + gap)), Vec2::new(rect.width() - 16.0, height));
        let spoken = format!("{} {label}", name.to_ascii_lowercase());
        Knob::new(param, label).hover(hover).origin(origin).spoken(&spoken).show(ui, setter, &THEME, area);
    }
}

fn drum_name_and_note(drum: Drum) -> (&'static str, &'static str) {
    match drum {
        Drum::Kick => ("KICK", "C2 · MIDI 36"),
        Drum::Snare => ("SNARE", "D2 · MIDI 38"),
        Drum::Clap => ("CLAP", "D#2 · MIDI 39"),
        Drum::ClosedHat => ("CLOSED HAT", "F#2 · MIDI 42"),
        Drum::OpenHat => ("OPEN HAT", "A#2 · MIDI 46"),
        Drum::Tom => ("TOM", "A2 · MIDI 45"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use look::headless::Headless;

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, picture) in [(MIN_SIZE, "drum-synth-smallest"), (WINDOW_SIZE, "drum-synth")] {
            let plugin = DrumSynth::default();
            let mut editor = DrumEditor::new(plugin.params.clone());
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            editor.gui = Some(window.gui());
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);

            let names = window.tab_through(|ui| editor.draw(ui));
            for name in [
                "VOLUME:",
                "kick TUNE:",
                "kick DECAY:",
                "kick LEVEL:",
                "kick PAN:",
                "snare TUNE:",
                "snare DECAY:",
                "snare LEVEL:",
                "snare PAN:",
                "clap TUNE:",
                "clap DECAY:",
                "clap LEVEL:",
                "clap PAN:",
                "closed hat TUNE:",
                "closed hat DECAY:",
                "closed hat LEVEL:",
                "closed hat PAN:",
                "open hat TUNE:",
                "open hat DECAY:",
                "open hat LEVEL:",
                "open hat PAN:",
                "tom TUNE:",
                "tom DECAY:",
                "tom LEVEL:",
                "tom PAN:",
            ] {
                assert!(names.iter().any(|found| found.starts_with(name)), "{name} isn't among {names:?}");
            }
            assert!(window.crowded().is_empty(), "{:?}", window.crowded());
        }
    }
}
