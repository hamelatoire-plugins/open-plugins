//! The window: a pad for each drum, with its sound drawn on it and its controls below, and the
//! output. Nothing here runs on the audio thread.

use crate::voice::{Drum, Hit, Voice};
use crate::{DrumParams, DrumSynthParams, Shared};
use egui::{self, Align2, Color32, FontId, Mesh, Pos2, Rect, Response, RichText, Role, Sense, Shape, Stroke, StrokeKind, Vec2, WidgetInfo};
use look::{at_right, focus_outline, header, level_meter, mix, panel, panel_title, title, Knob, Theme, BLUE};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use update_notice::{Product, Updates};

/// The family's blue, shared with plugins that have no separate accent (root ADR 0018).
const THEME: Theme = Theme::new(BLUE);
/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-drum-synth", name: "OpenDrumSynth", version: env!("CARGO_PKG_VERSION") };
const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(1040.0, 460.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(860.0, 400.0);

/// The time a pad shows. It's the same on all six, so their lengths compare.
const SHOWN_SECONDS: f32 = 0.4;
/// The columns a pad's picture is made of, and the sample rate it's drawn at.
const COLUMNS: usize = 200;
const PICTURE_RATE: f32 = 48_000.0;
/// How long a pad's light takes to fall to about a third.
const LIGHT_SECONDS: f32 = 0.12;
/// The output meter's scale, and how fast it falls.
const METER_DB: std::ops::RangeInclusive<f32> = -48.0..=6.0;
const METER_FALL_DB: f32 = 30.0;
/// The velocity of a pad played from the keyboard, and of a click at a pad's bottom edge. A click
/// at the top edge is at full velocity.
const KEY_VELOCITY: f32 = 0.8;
const LOWEST_CLICK: f32 = 0.25;
const GAP: f32 = 8.0;
/// A knob with its name and value, and the space under them.
const KNOB_HEIGHT: f32 = 88.0;

pub type Editor = EguiEditor<DrumEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<DrumSynthParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        DrumEditor::new(params, shared),
    )
}

pub struct DrumEditor {
    params: Arc<DrumSynthParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    /// The opt-in update notice (ADR 0017 at the root).
    updates: Updates,
    /// In the order of [`Drum::ALL`].
    pads: [Pad; 6],
    output_db: [f32; 2],
}

/// What one drum's pad shows.
struct Pad {
    /// The hit in the picture, which is drawn again when Tune or Decay changes it.
    hit: Hit,
    /// The lowest and highest sample in each column.
    picture: Vec<[f32; 2]>,
    /// How brightly it's lit, 0 to 1.
    light: f32,
}

impl Pad {
    fn new(drum: Drum) -> Self {
        let hit = Hit::default();
        Self { hit, picture: picture(drum, &hit), light: 0.0 }
    }
}

/// A hit as the plugin plays it, before Level and Pan.
fn picture(drum: Drum, hit: &Hit) -> Vec<[f32; 2]> {
    let mut voice = Voice::new(drum, PICTURE_RATE);
    voice.trigger(hit);
    let samples = (SHOWN_SECONDS * PICTURE_RATE) as usize / COLUMNS;
    let mut last = 0.0;
    (0..COLUMNS)
        .map(|_| {
            // From the last column's end, so a steep wave has no gaps.
            let mut ends = [last, last];
            for _ in 0..samples {
                last = voice.next_sample();
                ends = [last.min(ends[0]), last.max(ends[1])];
            }
            ends
        })
        .collect()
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
    fn new(params: Arc<DrumSynthParams>, shared: Arc<Shared>) -> Self {
        Self { params, shared, gui: None, updates: Updates::new(PRODUCT), pads: Drum::ALL.map(Pad::new), output_db: [*METER_DB.start(); 2] }
    }

    /// The whole window. Apart from `ui`, so the headless window check can draw it too.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let Some(gui) = self.gui.clone() else {
            return;
        };
        let setter = &gui.param_setter();
        self.follow(ui.input(|i| i.stable_dt).min(0.1));
        // The pads' lights and the meter move by themselves.
        ui.ctx().request_repaint();

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                top_bar(ui, &mut self.updates);
                ui.add_space(GAP);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let output = full.with_min_x(full.right() - 100.0);
                let width = (output.left() - full.left()) / 6.0;
                for drum in Drum::ALL {
                    let left = full.left() + drum as usize as f32 * width;
                    let rect = Rect::from_x_y_ranges(left..=left + width - GAP, full.y_range());
                    self.drum_panel(ui, setter, rect, drum);
                }
                self.output_panel(ui, setter, output);
            });
        });
    }

    /// Takes the levels from the audio thread and lets the shown ones fall, `seconds` after the
    /// last frame.
    fn follow(&mut self, seconds: f32) {
        for (pad, peak) in self.pads.iter_mut().zip(&self.shared.drum_peaks) {
            // The square root, or the hats would hardly light theirs.
            let now = peak.swap(0.0, Ordering::Relaxed).clamp(0.0, 1.0).sqrt();
            pad.light = now.max(pad.light * (-seconds / LIGHT_SECONDS).exp());
        }
        for (shown, peak) in self.output_db.iter_mut().zip(&self.shared.output_peaks) {
            let now = util::gain_to_db(peak.swap(0.0, Ordering::Relaxed));
            *shown = now.max(*shown - METER_FALL_DB * seconds).max(*METER_DB.start());
        }
    }

    fn drum_panel(&mut self, ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, drum: Drum) {
        panel(ui.painter(), rect, THEME.panel);
        let knobs_top = rect.bottom() - 2.0 * KNOB_HEIGHT;
        self.pad(ui, Rect::from_min_max(rect.min, Pos2::new(rect.right(), knobs_top - 10.0)).shrink(5.0), drum);

        let DrumParams { tune, decay, level, pan } = self.params.drum(drum);
        let knobs = [
            (tune, "TUNE", "Pitch, in semitones, from the next hit", 0.0),
            (decay, "DECAY", "How long it rings, from the next hit", 1.0),
            (level, "LEVEL", "This drum's level", 1.0),
            (pan, "PAN", "Turns one side down. The middle is at full level on both", 0.0),
        ];
        let size = Vec2::new(rect.width() / 2.0, KNOB_HEIGHT);
        for (i, (param, label, hover, origin)) in knobs.into_iter().enumerate() {
            let at = Pos2::new(rect.left() + (i % 2) as f32 * size.x, knobs_top + (i / 2) as f32 * size.y);
            let spoken = format!("{} {label}", name(drum).to_ascii_lowercase());
            Knob::new(param, label).hover(hover).origin(origin).spoken(&spoken).show(ui, setter, &THEME, Rect::from_min_size(at, size));
        }
    }

    /// The drum's sound, to click and to watch.
    fn pad(&mut self, ui: &mut egui::Ui, rect: Rect, drum: Drum) {
        let response = ui.interact(rect, ui.scope_id().with(("pad", drum as usize)), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("play {}", name(drum).to_ascii_lowercase())));
        if let Some(velocity) = struck(ui, rect, &response) {
            self.shared.clicks[drum as usize].store(velocity, Ordering::Relaxed);
        }

        let pad = &mut self.pads[drum as usize];
        let hit = self.params.drum(drum).hit(1.0);
        if pad.hit != hit {
            (pad.hit, pad.picture) = (hit, picture(drum, &hit));
        }

        let painter = ui.painter();
        painter.rect_filled(rect, 5.0, mix(THEME.graph, THEME.lit(THEME.accent), pad.light * 0.8));
        let edge = if response.hovered() { THEME.label } else { THEME.grid };
        painter.rect_stroke(rect, 5.0, Stroke::new(1.0, mix(edge, THEME.accent, pad.light)), StrokeKind::Inside);
        focus_outline(ui, &response, rect, 5.0);

        let wave = Rect::from_min_max(rect.min + Vec2::new(8.0, 30.0), rect.max - Vec2::new(8.0, 26.0));
        draw_picture(painter, wave, &pad.picture, mix(THEME.accent, Color32::WHITE, pad.light * 0.7));
        let note_color = mix(THEME.label, Color32::WHITE, pad.light);
        painter.text(rect.min + Vec2::new(9.0, 8.0), Align2::LEFT_TOP, name(drum), FontId::proportional(14.0), THEME.text);
        painter.text(
            rect.left_bottom() + Vec2::new(9.0, -8.0),
            Align2::LEFT_BOTTOM,
            note_name(drum),
            FontId::proportional(12.0),
            note_color,
        );
        painter.text(rect.max - Vec2::new(9.0, 8.0), Align2::RIGHT_BOTTOM, drum.note(), FontId::proportional(12.0), note_color);
    }

    fn output_panel(&self, ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect) {
        panel(ui.painter(), rect, THEME.panel);
        panel_title(ui.painter(), &THEME, rect, "OUTPUT");
        // On the lower row of the drums' knobs.
        let knob = rect.with_min_y(rect.bottom() - KNOB_HEIGHT);
        let meter =
            Rect::from_min_max(Pos2::new(rect.center().x - 22.0, rect.top() + 52.0), Pos2::new(rect.center().x + 22.0, knob.top() - 34.0));
        level_meter(ui.painter(), &THEME, meter, METER_DB, "PEAK", &self.output_db);
        Knob::new(&self.params.volume, "VOLUME").hover("The level of all six drums together").origin(1.0).show(ui, setter, &THEME, knob);
    }
}

/// The velocity a pad was just struck at, by the mouse or by Space or Enter.
fn struck(ui: &egui::Ui, rect: Rect, response: &Response) -> Option<f32> {
    // On the press, not the release, so it plays as the finger lands.
    if response.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed()) {
        let y = response.interact_pointer_pos()?.y;
        return Some(egui::remap_clamp(y, rect.y_range(), 1.0..=LOWEST_CLICK));
    }
    (response.clicked() && !response.clicked_by(egui::PointerButton::Primary)).then_some(KEY_VELOCITY)
}

fn top_bar(ui: &mut egui::Ui, updates: &mut Updates) {
    header(ui, |ui| {
        title(ui, &THEME, "OPEN DRUM SYNTH");
        ui.add_space(12.0);
        ui.label(RichText::new("Click a pad to play it: higher up is louder").color(THEME.label));
        at_right(ui, |ui| {
            updates.menu(ui);
        });
    });
}

/// A pad's picture across `area`, which full scale fills from top to bottom.
fn draw_picture(painter: &egui::Painter, area: Rect, picture: &[[f32; 2]], color: Color32) {
    // One mesh, because bars drawn one by one show their seams.
    let mut mesh = Mesh::default();
    let width = area.width() / picture.len() as f32;
    let y = |sample: f32| area.center().y - sample.clamp(-1.0, 1.0) * area.height() / 2.0;
    for (i, [low, high]) in picture.iter().enumerate() {
        let left = area.left() + i as f32 * width;
        // At least a point high, so silence is a line.
        mesh.add_colored_rect(Rect::from_x_y_ranges(left..=left + width, y(*high) - 0.5..=y(*low) + 0.5), color);
    }
    painter.add(Shape::mesh(mesh));
}

fn name(drum: Drum) -> &'static str {
    match drum {
        Drum::Kick => "KICK",
        Drum::Snare => "SNARE",
        Drum::Clap => "CLAP",
        Drum::ClosedHat => "CLOSED HAT",
        Drum::OpenHat => "OPEN HAT",
        Drum::Tom => "TOM",
    }
}

/// With middle C as C4.
fn note_name(drum: Drum) -> String {
    let note = drum.note();
    format!("{}{}", util::KEYS[note as usize % 12], note / 12 - 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DrumSynth;
    use egui::{Event, Key, Modifiers, PointerButton};
    use look::headless::Headless;

    /// An open window on a new plugin, with its first frame drawn.
    fn open(size: LogicalSize<f32>) -> (DrumEditor, Headless) {
        let plugin = DrumSynth::default();
        let mut editor = DrumEditor::new(plugin.params.clone(), plugin.shared.clone());
        let mut window = Headless::new(size.width, size.height);
        THEME.apply(window.ctx());
        editor.gui = Some(window.gui());
        window.frame(vec![], |ui| editor.draw(ui));
        (editor, window)
    }

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, picture) in [(MIN_SIZE, "drum-synth-smallest"), (WINDOW_SIZE, "drum-synth")] {
            let (mut editor, mut window) = open(size);
            window.picture(picture);

            let names = window.tab_through(|ui| editor.draw(ui));
            for name in [
                "VOLUME:",
                "play kick",
                "play snare",
                "play clap",
                "play closed hat",
                "play open hat",
                "play tom",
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

    #[test]
    fn a_pad_plays_on_the_press_louder_higher_up_and_from_the_keyboard() {
        let (mut editor, mut window) = open(WINDOW_SIZE);
        let shared = editor.shared.clone();
        let mut clicked = |window: &mut Headless, y: f32, pressed: bool| {
            let pos = Pos2::new(60.0, y);
            let button = Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
            window.frame(vec![Event::PointerMoved(pos)], |ui| editor.draw(ui));
            window.frame(vec![button], |ui| editor.draw(ui));
            shared.clicks.each_ref().map(|click| click.swap(0.0, Ordering::Relaxed))
        };
        let high = clicked(&mut window, 80.0, true);
        assert_eq!(clicked(&mut window, 80.0, false), [0.0; 6], "the release played too");
        let low = clicked(&mut window, 220.0, true);
        clicked(&mut window, 220.0, false);
        assert!(high[0] > low[0] && low[0] >= LOWEST_CLICK, "{high:?} then {low:?}");
        assert_eq!(high[1..], [0.0; 5]);

        while window.focused() != Some("play snare") {
            window.press(Key::Tab, Modifiers::NONE, |ui| editor.draw(ui));
        }
        window.press(Key::Space, Modifiers::NONE, |ui| editor.draw(ui));
        let keyed = shared.clicks.each_ref().map(|click| click.load(Ordering::Relaxed));
        assert_eq!(keyed, [0.0, KEY_VELOCITY, 0.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn a_pad_lights_with_its_drum_and_goes_dark_again() {
        let (mut editor, mut window) = open(WINDOW_SIZE);
        let dark = window.png();
        editor.shared.drum_peaks[Drum::Tom as usize].store(0.8, Ordering::Relaxed);
        for peak in &editor.shared.output_peaks {
            peak.store(0.8, Ordering::Relaxed);
        }
        window.frame(vec![], |ui| editor.draw(ui));
        window.picture("drum-synth-playing");
        assert!(editor.pads[Drum::Tom as usize].light > 0.8 && editor.pads[Drum::Kick as usize].light == 0.0);
        editor.follow(3.0);
        window.frame(vec![], |ui| editor.draw(ui));
        assert!(window.png() == dark, "it's still lit after three seconds");
    }

    #[test]
    fn a_pads_picture_follows_tune_and_decay() {
        let (hit, end) = (Hit::default(), COLUMNS - 1);
        for drum in Drum::ALL {
            let usual = picture(drum, &hit);
            assert!(picture(drum, &Hit { tune: 2.0, ..hit }) != usual, "{drum:?} ignores Tune");
            let energy = |shape: &[[f32; 2]]| shape.iter().map(|[low, high]| high - low).sum::<f32>();
            assert!(energy(&picture(drum, &Hit { decay: 4.0, ..hit })) > 1.3 * energy(&usual), "{drum:?} ignores Decay");
            assert!(usual[..end].iter().flatten().all(|x| x.abs() <= 1.05), "{drum:?} is cut off");
        }
    }
}
