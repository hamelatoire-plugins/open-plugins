//! The window: the bank's file, its instruments to pick from, what MIDI does, and the effects and level.
//! Nothing here runs on the audio thread.

use crate::loader::{file_name, Loader, Preset, Status};
use crate::{SoundFontParams, SoundFontPlayer, Task};
use egui::{
    self, Align, Align2, Button, Color32, FontId, Label, Layout, Pos2, Rect, RichText, Role, ScrollArea, Sense, Spinner, TextEdit,
    TextWrapMode, UiBuilder, Vec2, WidgetInfo,
};
use file_picker::{neighbour, Dialog, FilePicker};
use look::{at_right, header, knob_row, panel, panel_title, title, FileAction, FileRow, Knob, Theme};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use update_notice::{Product, Updates};

/// The family's look, in this plugin's green (ADR 0018 at the root).
const THEME: Theme = Theme::new(Color32::from_rgb(103, 176, 153));
/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-soundfont-player", name: "Open SoundFont Player", version: env!("CARGO_PKG_VERSION") };
const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(620.0, 360.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(520.0, 300.0);
const DIALOG: Dialog = Dialog { title: "Load a SoundFont bank", filter: "SoundFont 2 banks", extensions: &["sf2", "SF2"] };

const GAP: f32 = 8.0;
const FILE_HEIGHT: f32 = 58.0;
const MIDI_HEIGHT: f32 = 30.0;
const SOUND_WIDTH: f32 = 180.0;
/// A knob with its name and value.
const KNOB_HEIGHT: f32 = 80.0;
/// One instrument in the list.
const ROW_HEIGHT: f32 = 22.0;
/// SoundFont banks from here up hold drum kits, which the synth plays only on MIDI channel 10.
const DRUM_BANK: u16 = 128;

pub type Editor = EguiEditor<SoundFontEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(
    state: Arc<EguiEditorState>,
    params: Arc<SoundFontParams>,
    loader: Arc<Loader>,
    executor: AsyncExecutor<SoundFontPlayer>,
) -> Option<Editor> {
    create_egui_editor(
        state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        SoundFontEditor::new(params, loader, executor),
    )
}

pub struct SoundFontEditor {
    params: Arc<SoundFontParams>,
    loader: Arc<Loader>,
    executor: AsyncExecutor<SoundFontPlayer>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    picker: FilePicker,
    /// The opt-in update notice (ADR 0017 at the root).
    updates: Updates,
    /// What the listed instruments' names or numbers contain.
    filter: String,
    /// Scrolls the list to the selected instrument on the next frame that shows it.
    reveal: bool,
}

/// What the window has to show for the saved path.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Bank<'a> {
    Empty,
    Loading,
    Failed(&'a str),
    Ready,
}

impl<'a> Bank<'a> {
    /// `requested` is the loader's count. Until its status answers that request for that path, what
    /// it says is about an older one.
    fn of(path: &str, requested: u32, status: &'a Status) -> Self {
        if path.is_empty() {
            Self::Empty
        } else if status.path != path || status.request != requested {
            Self::Loading
        } else {
            status.error.as_deref().map_or(Self::Ready, Self::Failed)
        }
    }
}

impl NiceEguiApp for SoundFontEditor {
    fn build(
        &mut self,
        ctx: egui::Context,
        gui: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        THEME.apply(&ctx);
        self.gui = Some(gui);
        self.reveal = true;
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

impl SoundFontEditor {
    fn new(params: Arc<SoundFontParams>, loader: Arc<Loader>, executor: AsyncExecutor<SoundFontPlayer>) -> Self {
        Self {
            params,
            loader,
            executor,
            gui: None,
            picker: FilePicker::default(),
            updates: Updates::new(PRODUCT),
            filter: String::new(),
            reveal: true,
        }
    }

    /// Saves the path in the plugin's state and loads it on the background thread.
    fn load(&mut self, path: String) {
        self.loader.request(path);
        self.filter.clear();
        self.reveal = true;
        self.executor.execute_background(Task::Load);
    }

    /// What a click in the file's row asks for.
    fn act(&mut self, action: FileAction, path: &str) {
        match action {
            FileAction::Open => self.picker.open((), DIALOG, path),
            FileAction::Step(direction) => {
                if let Some(path) = neighbour(Path::new(path), DIALOG.extensions, direction) {
                    self.load(path.to_string_lossy().into_owned());
                }
            }
            FileAction::Clear => self.load(String::new()),
        }
    }

    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let Some(gui) = self.gui.clone() else {
            return;
        };
        let setter = &gui.param_setter();
        ui.ctx().request_repaint();
        // Free the bank the audio thread last replaced.
        self.loader.mailbox.collect();
        if let Some(((), path)) = self.picker.take() {
            self.load(path.to_string_lossy().into_owned());
        }
        let path = lock(&self.params.path).clone();
        let status = lock(&self.loader.status).clone();
        let bank = Bank::of(&path, self.loader.requested.load(Ordering::Acquire), &status);

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                header(ui, |ui| {
                    title(ui, &THEME, "OPEN SOUNDFONT PLAYER");
                    at_right(ui, |ui| self.updates.menu(ui));
                });
                ui.add_space(6.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let file = full.with_max_y(full.top() + FILE_HEIGHT);
                let midi = full.with_min_y(full.bottom() - MIDI_HEIGHT);
                let middle = Rect::from_x_y_ranges(full.x_range(), file.bottom() + GAP..=midi.top() - GAP);
                let sound = middle.with_min_x(middle.right() - SOUND_WIDTH);
                let instruments = middle.with_max_x(sound.left() - GAP);

                if let Some(action) = file_row(ui, file, bank, &path, &status, self.picker.is_open()) {
                    self.act(action, &path);
                }
                panel(ui.painter(), instruments, THEME.panel);
                panel_title(ui.painter(), &THEME, instruments, "INSTRUMENT");
                if bank == Bank::Ready && !status.presets.is_empty() {
                    self.instruments(ui, instruments, &status.presets);
                } else if no_instruments(ui, instruments, bank, &path) {
                    self.load(path.clone());
                }
                sound_panel(ui, setter, sound, &self.params);
                midi_strip(ui, midi, bank == Bank::Ready && is_drum_kit(self.params.preset.load(Ordering::Relaxed)));
            });
        });
    }

    /// The bank's instruments, with a filter and buttons that step through the ones it leaves.
    fn instruments(&mut self, ui: &mut egui::Ui, rect: Rect, presets: &[Preset]) {
        let mut selected = self.params.preset.load(Ordering::Relaxed);
        // Each in its place, so Tab goes along them from the left.
        let control = |right: f32, width: f32| Rect::from_min_size(Pos2::new(right - width, rect.top() + 5.0), Vec2::new(width, 22.0));
        let next_at = control(rect.right() - 8.0, 26.0);
        let previous_at = control(next_at.left() - 4.0, 26.0);
        let filter_at = control(previous_at.left() - 4.0, 84.0);
        let edit = ui.put(filter_at, TextEdit::singleline(&mut self.filter).hint_text("Filter").align(Align2::LEFT_CENTER));
        edit.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, "Filter the instruments"));
        let previous = step_button(ui, previous_at, "◀", "The previous instrument");
        let next = step_button(ui, next_at, "▶", "The next instrument");
        self.reveal |= edit.changed();

        let wanted = self.filter.trim().to_lowercase();
        let shown: Vec<&Preset> = presets.iter().filter(|preset| preset_text(preset).to_lowercase().contains(&wanted)).collect();
        if !wanted.is_empty() {
            let count = format!("{} of {}", shown.len(), presets.len());
            let at = filter_at.left_center() - Vec2::new(8.0, 0.0);
            ui.painter().text(at, Align2::RIGHT_CENTER, count, FontId::proportional(12.0), THEME.dim);
        }

        let mut at = shown.iter().position(|preset| preset_id(preset) == selected);
        if (previous || next) && !shown.is_empty() {
            let to = match at {
                Some(i) if next => (i + 1).min(shown.len() - 1),
                Some(i) => i.saturating_sub(1),
                None => 0,
            };
            selected = preset_id(shown[to]);
            self.params.preset.store(selected, Ordering::Relaxed);
            at = Some(to);
            self.reveal = true;
        }

        let list = Rect::from_min_max(rect.min + Vec2::new(8.0, 32.0), rect.max - Vec2::new(8.0, 8.0));
        panel(ui.painter(), list, THEME.graph);
        if shown.is_empty() {
            ui.painter().text(list.center(), Align2::CENTER_CENTER, "No instrument matches", FontId::proportional(13.0), THEME.label);
            return;
        }
        let list = list.shrink(3.0);
        let mut child = ui.new_child(UiBuilder::new().max_rect(list));
        child.spacing_mut().item_spacing.y = 0.0;
        let mut area = ScrollArea::vertical().auto_shrink(false);
        if std::mem::take(&mut self.reveal) {
            let row = at.unwrap_or(0) as f32;
            let furthest = (shown.len() as f32 * ROW_HEIGHT - list.height()).max(0.0);
            area = area.vertical_scroll_offset(((row + 0.5) * ROW_HEIGHT - list.height() / 2.0).clamp(0.0, furthest));
        }
        area.show_rows(&mut child, ROW_HEIGHT, shown.len(), |ui, rows| {
            for preset in &shown[rows] {
                let id = preset_id(preset);
                let button = Button::selectable(id == selected, preset_text(preset))
                    .min_size(Vec2::new(ui.available_width(), ROW_HEIGHT))
                    .wrap_mode(TextWrapMode::Truncate);
                if ui.add(button).on_hover_text(preset_hover(preset)).clicked() {
                    self.params.preset.store(id, Ordering::Relaxed);
                }
            }
        });
    }
}

fn step_button(ui: &mut egui::Ui, rect: Rect, text: &str, hover: &str) -> bool {
    let response = ui.put(rect, Button::new(text)).on_hover_text(hover);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, hover));
    response.clicked()
}

fn file_row(ui: &mut egui::Ui, rect: Rect, bank: Bank, path: &str, status: &Status, dialog_open: bool) -> Option<FileAction> {
    let loading = format!("Loading {}…", file_name(Path::new(path)));
    let details = match status.presets.len() {
        1 => "1 instrument".to_owned(),
        n => format!("{n} instruments"),
    };
    FileRow {
        load: ("Load bank…", "Choose a SoundFont 2 file (.sf2)"),
        clear: "Unload the bank, so the plugin is silent",
        empty: if bank == Bank::Loading {
            (&loading, "A large bank can take a moment")
        } else {
            ("No bank loaded", "Load one to hear the plugin")
        },
        path,
        step: "file in this folder",
        name: if matches!(bank, Bank::Failed(_) | Bank::Ready) { &status.name } else { "" },
        details: &details,
        error: status.error.as_deref(),
        dialog_open,
    }
    .show(ui, &THEME, rect, |_| (), |_| ())
}

/// What the instruments' panel says while it has none to list. Returns whether to load the bank
/// again.
fn no_instruments(ui: &mut egui::Ui, rect: Rect, bank: Bank, path: &str) -> bool {
    let inner = Rect::from_min_max(rect.min + Vec2::new(12.0, 30.0), rect.max - Vec2::new(12.0, 8.0));
    let mut child = ui.new_child(UiBuilder::new().max_rect(inner).layout(Layout::top_down(Align::Min)));
    let ui = &mut child;
    ui.spacing_mut().item_spacing.y = 4.0;
    let heading = |ui: &mut egui::Ui, text: &str, color| ui.label(RichText::new(text).size(15.0).color(color));
    let note = |ui: &mut egui::Ui, text: &str| ui.label(RichText::new(text).color(THEME.label));
    match bank {
        Bank::Empty => {
            heading(ui, "Load a bank to play", THEME.text);
            note(ui, "Its instruments are listed here. Use any SoundFont 2 file (.sf2): the plugin comes without one.");
        }
        Bank::Loading => {
            ui.horizontal(|ui| {
                ui.add(Spinner::new().size(16.0).color(THEME.accent));
                heading(ui, "Reading the bank…", THEME.text);
            });
        }
        Bank::Failed(error) => {
            heading(ui, "This bank couldn't be loaded", THEME.clip);
            // Wrapped here, since the file's row cuts a long one short.
            ui.add(Label::new(RichText::new(error).color(THEME.text)).wrap());
            ui.add(Label::new(RichText::new(path).size(12.0).color(THEME.label)).truncate()).on_hover_text(path);
            let hover = "Load the same file again, once it's back in its place";
            return ui.add_sized([80.0, 22.0], Button::new("Try again")).on_hover_text(hover).clicked();
        }
        Bank::Ready => {
            heading(ui, "This bank has no instruments", THEME.text);
            note(ui, "Load another one.");
        }
    }
    false
}

fn sound_panel(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &SoundFontParams) {
    panel(ui.painter(), rect, THEME.panel);
    panel_title(ui.painter(), &THEME, rect, "SOUND");
    // Centred in the room under the title.
    let top = rect.top() + 24.0 + ((rect.height() - 24.0 - KNOB_HEIGHT) / 2.0).max(4.0);
    let knobs = [
        Knob::new(&params.reverb, "REVERB").hover("Reverb added to every instrument. At 0% only what the bank itself sets is left"),
        Knob::new(&params.chorus, "CHORUS").hover("Chorus added to every instrument. At 0% only what the bank itself sets is left"),
        Knob::new(&params.volume, "LEVEL").hover("The output level, after the effects").origin(1.0),
    ];
    knob_row(ui, setter, &THEME, rect.with_min_y(top).shrink2(Vec2::new(4.0, 0.0)), knobs);
}

/// What the plugin answers, or the channel a drum kit needs.
fn midi_strip(ui: &mut egui::Ui, rect: Rect, drum_kit: bool) {
    panel(ui.painter(), rect, THEME.panel);
    let mut child =
        ui.new_child(UiBuilder::new().max_rect(rect.shrink2(Vec2::new(12.0, 0.0))).layout(Layout::left_to_right(Align::Center)));
    child.label(RichText::new("MIDI").size(12.0).color(THEME.label));
    child.add_space(6.0);
    let (text, color) = if drum_kit {
        ("This is a drum kit: play it on MIDI channel 10", THEME.warn)
    } else {
        ("Velocity, pitch bend, mod wheel and sustain  ·  Channel 10 is for drum kits", THEME.text)
    };
    child.add(Label::new(RichText::new(text).size(12.0).color(color)).truncate()).on_hover_text(
        "The instrument plays on every MIDI channel but 10, which plays the bank's drum kits (bank 128). \
         A program change picks another instrument for its own channel, and the list doesn't follow it. \
         CC 91 and CC 93 set their channel's reverb and chorus until the knob moves",
    );
}

/// A preset as the plugin's state saves it.
fn preset_id(preset: &Preset) -> u32 {
    (u32::from(preset.bank) << 8) | u32::from(preset.program)
}

fn is_drum_kit(id: u32) -> bool {
    id >> 8 >= u32::from(DRUM_BANK)
}

fn preset_text(preset: &Preset) -> String {
    format!("{:03}:{:03}  {}", preset.bank, preset.program, preset.name)
}

fn preset_hover(preset: &Preset) -> String {
    let channel = if preset.bank >= DRUM_BANK { ". A drum kit: play it on MIDI channel 10" } else { "" };
    format!("Bank {}, program {}{channel}", preset.bank, preset.program)
}

fn lock<T>(mutex: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use look::headless::Headless;

    /// An editor in a window of its own, drawn after `prepare` has set what there is to show.
    fn window(size: LogicalSize<f32>, prepare: impl FnOnce(&SoundFontPlayer)) -> (Headless, SoundFontEditor) {
        let plugin = SoundFontPlayer::default();
        prepare(&plugin);
        let executor = AsyncExecutor::new(Arc::new(|_| ()), Arc::new(|_| ()));
        let mut editor = SoundFontEditor::new(plugin.params.clone(), plugin.loader.clone(), executor);
        let mut window = Headless::new(size.width, size.height);
        THEME.apply(window.ctx());
        editor.gui = Some(window.gui());
        // The list settles where it was scrolled to on the second frame.
        for _ in 0..3 {
            window.frame(vec![], |ui| editor.draw(ui));
        }
        (window, editor)
    }

    /// A made-up bank, as the loader leaves it: no SoundFont is in the repository (ADR 0024).
    fn with_a_bank(plugin: &SoundFontPlayer) {
        let names = [
            "Grand Piano",
            "Bright Piano",
            "Electric Piano",
            "Harpsichord",
            "Vibraphone",
            "Church Organ",
            "Nylon Guitar",
            "Fingered Bass",
            "String Ensemble",
            "Flute",
        ];
        let mut presets: Vec<Preset> =
            names.iter().zip(0..).map(|(name, program)| Preset { bank: 0, program, name: (*name).to_owned() }).collect();
        presets.push(Preset { bank: DRUM_BANK, program: 0, name: "Standard Drum Kit".to_owned() });
        *lock(&plugin.params.path) = "/banks/Example bank.sf2".to_owned();
        let path = lock(&plugin.params.path).clone();
        *lock(&plugin.loader.status) = Status { path, name: "Example bank.sf2".to_owned(), presets, ..Status::default() };
        plugin.params.preset.store(2, Ordering::Relaxed);
    }

    fn with_a_missing_bank(plugin: &SoundFontPlayer) {
        *lock(&plugin.params.path) = "/no such folder/Gone.sf2".to_owned();
        plugin.loader.run();
    }

    #[test]
    fn every_control_is_reached_from_the_keyboard_with_and_without_a_bank() {
        type Case = (&'static str, fn(&SoundFontPlayer), &'static [&'static str]);
        let cases: [Case; 3] = [
            ("empty", |_| (), &["Load bank…", "LEVEL: "]),
            ("failed", with_a_missing_bank, &["Load bank…", "Clear", "Try again", "LEVEL: "]),
            (
                "bank",
                with_a_bank,
                &[
                    "Load bank…",
                    "Filter the instruments",
                    "The next instrument",
                    "000:002  Electric Piano",
                    "REVERB: ",
                    "CHORUS: ",
                    "LEVEL: ",
                ],
            ),
        ];
        for (size, suffix) in [(MIN_SIZE, "-smallest"), (WINDOW_SIZE, "")] {
            for (name, prepare, controls) in cases {
                let (mut window, mut editor) = window(size, prepare);
                window.picture(&format!("soundfont-player-{name}{suffix}"));
                let names = window.tab_through(|ui| editor.draw(ui));
                for control in controls {
                    assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
                }
            }
        }
    }

    #[test]
    fn a_bank_is_loading_until_the_loader_answers_its_request() {
        let plugin = SoundFontPlayer::default();
        let loader = &plugin.loader;
        let is = |expected: fn(Bank) -> bool| {
            let path = lock(&plugin.params.path).clone();
            expected(Bank::of(&path, loader.requested.load(Ordering::Acquire), &lock(&loader.status)))
        };
        assert!(is(|bank| bank == Bank::Empty));
        // The second has the first one's file name, and the third is a second try.
        for path in ["/no such folder/Piano.sf2", "/another one/Piano.sf2", "/another one/Piano.sf2"] {
            loader.request(path.to_owned());
            assert!(is(|bank| bank == Bank::Loading), "{path} shows an older load");
            loader.run();
            assert!(is(|bank| matches!(bank, Bank::Failed(_))), "{path} isn't answered");
        }
        loader.request(String::new());
        assert!(is(|bank| bank == Bank::Empty));
    }
}
