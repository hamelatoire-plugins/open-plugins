use crate::analyzer::Range;
use crate::{PitchToMidiParams, Shared, NO_NOTE};
use egui::{self, Align2, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use look::{choice, panel, panel_title, set, title, toggle, Knob, Theme, BLUE};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{create_egui_editor, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use update_notice::{Product, Updates};

/// The family's look, in the family's blue (ADR 0018 at the root).
const THEME: Theme = Theme::new(BLUE);
/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-pitch-to-midi", name: "OpenPitchToMIDI", version: env!("CARGO_PKG_VERSION") };

/// The lowest level the meter shows.
const METER_FLOOR_DB: f32 = -80.0;

/// How to play a synth from here in Ableton Live, where the notes don't reach one by themselves (ADR 0014).
const LIVE_STEPS: [&str; 4] = [
    "Put this plugin on your guitar's audio track, and set the track's Monitor to In.",
    "Add a MIDI track with a synth on it, and set its Monitor to In.",
    "On the MIDI track, under MIDI From, choose the guitar's track. In the menu below it, choose Pitch to MIDI.",
    "Play. To record the notes, arm the MIDI track.",
];
const OTHER_HOSTS: &str = "Other hosts: send this plugin's MIDI output to a synth's track. The host has to take MIDI from an audio effect.";
const NO_SOUND: &str = "If Sending lights up above but the synth is silent, check the MIDI track's MIDI From and Monitor. To hear only the synth, turn on Mute guitar.";

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(480.0, 448.0);

pub type Editor = EguiEditor<PitchToMidiEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<PitchToMidiParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::non_resizable()),
        PitchToMidiEditor::new(params, shared),
    )
}

pub struct PitchToMidiEditor {
    params: Arc<PitchToMidiParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    /// The opt-in update notice (ADR 0017 at the repository's root).
    updates: Updates,
    /// Whether the setup steps are shown in place of the controls.
    setup: bool,
}

impl NiceEguiApp for PitchToMidiEditor {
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

impl PitchToMidiEditor {
    fn new(params: Arc<PitchToMidiParams>, shared: Arc<Shared>) -> Self {
        Self { params, shared, gui: None, updates: Updates::new(PRODUCT), setup: false }
    }

    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        let setter = &gui.param_setter();
        let (params, shared) = (&*self.params, &*self.shared);

        // The readouts follow the audio, so draw every frame.
        ui.ctx().request_repaint();
        let heard = shared.heard.load(Ordering::Relaxed);
        let sending = shared.sending.load(Ordering::Relaxed);
        let level_db = shared.level_db.load(Ordering::Relaxed);
        let frame_ms = shared.frame_seconds.load(Ordering::Relaxed) * 1000.0;

        egui::CentralPanel::default().frame(egui::Frame::default().fill(THEME.background).inner_margin(14.0)).show(ui, |ui| {
            ui.horizontal(|ui| {
                title(ui, &THEME, "OPEN PITCH TO MIDI");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    self.updates.menu(ui);
                    let hover = "How to play a synth from this plugin, in Ableton Live and other hosts";
                    if ui.selectable_label(self.setup, "Setup").on_hover_text(hover).clicked() {
                        self.setup = !self.setup;
                    }
                });
            });
            ui.add_space(4.0);
            notes_display(ui, (heard >= 0.0).then_some(heard), sending, params.fine_tuning.value());
            ui.add_space(8.0);
            level_meter(ui, level_db, params.gate.value());
            ui.add_space(8.0);
            if self.setup {
                self.setup = !setup_steps(ui);
            } else {
                controls(ui, setter, params, frame_ms);
            }
        });
    }
}

/// The note heard on the left, to a tenth of a cent with the fine tuning, and the note sent on the right.
fn notes_display(ui: &mut egui::Ui, heard: Option<f32>, sending: i32, fine: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 104.0), Sense::hover());
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.panel);
    let (left, right) = rect.split_left_right_at_fraction(0.5);

    painter.text(left.center_top() + Vec2::new(0.0, 8.0), Align2::CENTER_TOP, "Heard", FontId::proportional(13.0), THEME.label);
    match heard {
        Some(midi) => {
            let note = midi.round() as i32;
            painter.text(
                left.center() + Vec2::new(0.0, 6.0),
                Align2::CENTER_CENTER,
                notes::note_name(note),
                FontId::proportional(40.0),
                THEME.text,
            );
            painter.text(
                left.center_bottom() - Vec2::new(0.0, 8.0),
                Align2::CENTER_BOTTOM,
                format!("{:+.*} cents", usize::from(fine), (midi - note as f32) * 100.0),
                FontId::monospace(13.0),
                THEME.label,
            );
        }
        None => {
            painter.text(left.center() + Vec2::new(0.0, 6.0), Align2::CENTER_CENTER, "Play a note", FontId::proportional(18.0), THEME.dim);
        }
    }

    painter.line_segment(
        [right.left_top() + Vec2::new(0.0, 14.0), right.left_bottom() - Vec2::new(0.0, 14.0)],
        Stroke::new(1.0_f32, THEME.grid),
    );

    let live = sending != NO_NOTE;
    painter.text(right.center_top() + Vec2::new(0.0, 8.0), Align2::CENTER_TOP, "Sending", FontId::proportional(13.0), THEME.label);
    painter.circle_filled(right.right_top() + Vec2::new(-16.0, 16.0), 5.0, if live { THEME.level } else { THEME.grid });
    if live {
        painter.text(
            right.center() + Vec2::new(0.0, 6.0),
            Align2::CENTER_CENTER,
            notes::note_name(sending),
            FontId::proportional(40.0),
            THEME.level,
        );
        painter.text(
            right.center_bottom() - Vec2::new(0.0, 8.0),
            Align2::CENTER_BOTTOM,
            format!("MIDI note {sending}"),
            FontId::monospace(13.0),
            THEME.label,
        );
    } else {
        painter.text(right.center() + Vec2::new(0.0, 6.0), Align2::CENTER_CENTER, "-", FontId::proportional(40.0), THEME.dim);
    }
}

/// The input level, with a tick at the gate threshold.
fn level_meter(ui: &mut egui::Ui, level_db: f32, gate_db: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 10.0), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 3.0, THEME.graph);
    let x_for = |db: f32| rect.left() + ((db - METER_FLOOR_DB) / -METER_FLOOR_DB).clamp(0.0, 1.0) * rect.width();
    let color = if level_db > -3.0 {
        THEME.clip
    } else if level_db >= gate_db {
        THEME.label
    } else {
        THEME.off
    };
    painter.rect_filled(Rect::from_min_max(rect.min, Pos2::new(x_for(level_db), rect.bottom())), 3.0, color);
    let gate_x = x_for(gate_db);
    painter.line_segment([Pos2::new(gate_x, rect.top() - 2.0), Pos2::new(gate_x, rect.bottom() + 2.0)], Stroke::new(2.0_f32, THEME.level));
}

/// The steps to reach a synth, under the readouts so they show whether notes are heard and sent.
/// Returns whether "Back to the controls" was clicked.
fn setup_steps(ui: &mut egui::Ui) -> bool {
    let rect = ui.available_rect_before_wrap();
    panel(ui.painter(), rect, THEME.panel);
    panel_title(ui.painter(), &THEME, rect, "SETUP IN ABLETON LIVE");
    let inside = Rect::from_min_max(rect.min + Vec2::new(12.0, 32.0), rect.max - Vec2::new(12.0, 10.0));
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inside));
    for (i, step) in LIVE_STEPS.iter().enumerate() {
        ui.horizontal_top(|ui| {
            ui.label(egui::RichText::new(format!("{}.", i + 1)).color(THEME.accent));
            ui.add(egui::Label::new(egui::RichText::new(*step).color(THEME.text)).wrap());
        });
    }
    ui.add_space(4.0);
    for note in [NO_SOUND, OTHER_HOSTS] {
        ui.add(egui::Label::new(egui::RichText::new(note).color(THEME.label).size(12.0)).wrap());
    }
    ui.add_space(4.0);
    ui.button("Back to the controls").clicked()
}

fn controls(ui: &mut egui::Ui, setter: &ParamSetter, params: &PitchToMidiParams, frame_ms: f32) {
    let full = ui.available_rect_before_wrap();
    let range_rect = Rect::from_min_size(full.min, Vec2::new(full.width(), 96.0));
    panel(ui.painter(), range_rect, THEME.panel);
    panel_title(ui.painter(), &THEME, range_rect, "RANGE");
    ui.painter().text(
        range_rect.right_top() + Vec2::new(-12.0, 8.0),
        Align2::RIGHT_TOP,
        format!("Notes sound about {frame_ms:.0} ms after the pluck"),
        FontId::proportional(12.0),
        THEME.dim,
    );
    // Two to a row, since the four names are wider than the window.
    let choices = Rect::from_min_max(range_rect.min + Vec2::new(12.0, 32.0), range_rect.max - Vec2::new(12.0, 8.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(choices));
    let width = (choices.width() - child.spacing().item_spacing.x) / 2.0;
    let range = params.range.value();
    for row in [[Range::BassFromB0, Range::BassFromD1], [Range::GuitarFromB1, Range::GuitarFromD2]] {
        child.horizontal(|ui| {
            for option in row {
                let name = Range::variants()[option.to_index()];
                if choice(ui, range == option, name, "The lowest note to listen for. A higher one answers sooner", width).clicked()
                    && range != option
                {
                    set(setter, &params.range, option);
                }
            }
        });
    }

    let knobs_rect = Rect::from_min_size(range_rect.left_bottom() + Vec2::new(0.0, 8.0), Vec2::new(full.width(), 160.0));
    panel(ui.painter(), knobs_rect, THEME.panel);
    let cell = knobs_rect.width() / 5.0;
    let area = |i: usize| Rect::from_min_size(knobs_rect.min + Vec2::new(cell * i as f32, 10.0), Vec2::new(cell, 84.0));
    Knob::new(&params.gate, "GATE").hover("The input level below which nothing plays").show(ui, setter, &THEME, area(0));
    Knob::new(&params.velocity_sensitivity, "VELOCITY")
        .hover("How much the pluck's loudness sets the velocity. At 0% every note has the same one")
        .show(ui, setter, &THEME, area(1));
    Knob::new(&params.transpose, "TRANSPOSE").hover("Moves the notes sent, in semitones").origin(0).show(ui, setter, &THEME, area(2));
    Knob::new(&params.channel, "CHANNEL").hover("The MIDI channel the notes are sent on").show(ui, setter, &THEME, area(3));
    Knob::new(&params.bend_range, "BEND RANGE")
        .hover("The synth's pitch bend range, which must match for bends to land in tune")
        .active(params.pitch_bend.value())
        .show(ui, setter, &THEME, area(4));

    let rows = Rect::from_min_max(Pos2::new(knobs_rect.left() + 12.0, knobs_rect.bottom() - 58.0), knobs_rect.max);
    let mut rows = ui.new_child(egui::UiBuilder::new().max_rect(rows));
    rows.horizontal(|ui| {
        for (param, text, hover) in [
            (&params.retrigger, "Retrigger on re-pluck", "Sends a new note when the sounding one is plucked again"),
            (&params.mute, "Mute guitar", "Silences the guitar, so only the synth is heard"),
            (&params.pitch_bend, "Send pitch bend", "Sends pitch bend that follows bends and vibrato"),
        ] {
            toggle(ui, setter, &THEME, param, text, hover, THEME.accent);
        }
    });
    rows.horizontal(|ui| {
        let guard = "Stops a low note with a weak fundamental from playing an octave high. Mute the low strings: one still ringing under its octave can be read instead";
        let fine = "Takes a stiff string's sharpness off a note held for half a second, in the readout and in the pitch bend";
        for (param, text, hover) in [(&params.octave_guard, "Octave guard", guard), (&params.fine_tuning, "Fine tuning", fine)] {
            toggle(ui, setter, &THEME, param, text, hover, THEME.accent);
        }
    });
    ui.allocate_rect(full, Sense::hover());
}

#[cfg(test)]
mod tests {
    use super::*;
    use conformance::{sound, Host};
    use look::headless::Headless;

    #[test]
    fn every_control_is_reached_from_the_keyboard() {
        let plugin = crate::PitchToMidi::default();
        let mut editor = PitchToMidiEditor::new(plugin.params.clone(), plugin.shared.clone());
        let mut window = Headless::new(WINDOW_SIZE.width, WINDOW_SIZE.height);
        THEME.apply(window.ctx());
        editor.gui = Some(window.gui());
        window.frame(vec![], |ui| editor.draw(ui));
        window.frame(vec![], |ui| editor.draw(ui));
        window.picture("pitch-to-midi");
        let names = window.tab_through(|ui| editor.draw(ui));
        for control in ["GATE: ", "VELOCITY: ", "TRANSPOSE: ", "CHANNEL: ", "BEND RANGE: ", "Retrigger", "Octave guard", "Fine tuning"] {
            assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
        }
    }

    #[test]
    fn the_setup_steps_fit_and_lead_back_to_the_controls() {
        let plugin = crate::PitchToMidi::default();
        let mut editor = PitchToMidiEditor::new(plugin.params.clone(), plugin.shared.clone());
        let mut window = Headless::new(WINDOW_SIZE.width, WINDOW_SIZE.height);
        THEME.apply(window.ctx());
        editor.gui = Some(window.gui());
        let mut names = window.tab_through(|ui| editor.draw(ui));
        assert!(names.iter().any(|name| name == "Setup"), "Setup isn't among {names:?}");

        editor.setup = true;
        window.frame(vec![], |ui| editor.draw(ui));
        window.frame(vec![], |ui| editor.draw(ui));
        assert_eq!(window.crowded(), Vec::<String>::new());
        window.picture("pitch-to-midi-setup");
        names = window.tab_through(|ui| editor.draw(ui));
        assert!(!names.iter().any(|name| name.starts_with("GATE")), "the controls are still there: {names:?}");

        // Tab on to the button, and press it.
        for _ in 0..names.len() {
            window.press(egui::Key::Tab, egui::Modifiers::NONE, |ui| editor.draw(ui));
            if window.focused() == Some("Back to the controls") {
                break;
            }
        }
        window.press(egui::Key::Enter, egui::Modifiers::NONE, |ui| editor.draw(ui));
        assert!(!editor.setup);
    }

    /// The README's and the website's picture: a note being played.
    #[test]
    fn the_window_shows_a_note() {
        if std::env::var_os("LOOK_PICTURES").is_none() {
            return;
        }
        let mut host = Host::<crate::PitchToMidi>::new(crate::PitchToMidi::AUDIO_IO_LAYOUTS[0], 48_000.0);
        let (params, shared) = (host.plugin.params.clone(), host.plugin.shared.clone());
        host.set_plain(&params.pitch_bend, true);
        assert!(host.activate());
        let pluck = |t| [0.5 * sound::note(110.3, t, t, 0.6); 2];
        host.perform(1.0, pluck);
        let mut editor = PitchToMidiEditor::new(params.clone(), shared.clone());
        let mut window = Headless::new(WINDOW_SIZE.width, WINDOW_SIZE.height);
        THEME.apply(window.ctx());
        editor.gui = Some(window.gui());
        for _ in 0..2 {
            host.perform(1.0 / 60.0, pluck);
            window.frame(vec![], |ui| editor.draw(ui));
        }
        window.picture("pitch-to-midi-playing");
    }
}
