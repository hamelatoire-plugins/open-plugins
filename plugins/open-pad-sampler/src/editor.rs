use crate::chop;
use crate::kit::{LevelsMode, LevelsValues};
use crate::pad::{note_name, pad_name, FilterMode, PadValues, PlayMode, AUX_OUTPUTS, BANKS, BANK_PADS, CHOKE_GROUPS, PADS};
use crate::presets::PRESETS;
use crate::user_presets::{Choice, PresetMenu};
use crate::wave::{columns, View};
use crate::{PadSamplerParams, Shared};
use egui::{self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Role, Sense, Stroke, StrokeKind, Vec2, WidgetInfo};
use file_picker::neighbour;
use look::{choice, section, title, toggle, Theme};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::widgets::ParamSlider;
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use samples::{Sample, EXTENSIONS};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Instant;
use update_notice::{Product, Updates};

/// The family's look, in the plugin's own accent (ADR 0018 at the root).
const THEME: Theme = Theme::new(Color32::from_rgb(240, 150, 60)).with_negative(Color32::from_rgb(72, 176, 235));
/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-pad-sampler", name: "OpenPadSampler", version: env!("CARGO_PKG_VERSION") };
const PAD: Color32 = Color32::from_rgb(38, 46, 58);
const PAD_LOADED: Color32 = Color32::from_rgb(48, 60, 76);
const WAVE: Color32 = Color32::from_rgb(110, 200, 220);

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(1140.0, 650.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(1100.0, 620.0);
/// The narrowest the right-hand side gets: the pads take the rest of the width, up to the
/// window's height.
const SIDE_WIDTH: f32 = 594.0;
/// How long the status line shows what happened, and what went wrong, in seconds.
const MESSAGE_SECONDS: f32 = 8.0;
const ERROR_SECONDS: f32 = 30.0;
/// The size of a trim marker's tab, and how far from its line a drag still takes hold of it.
const TAB: f32 = 14.0;
/// The height of the bar that scrolls a zoomed waveform.
const SCROLL_BAR: f32 = 8.0;

pub type Editor = EguiEditor<PadSamplerEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<PadSamplerParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        PadSamplerEditor::new(params, shared),
    )
}

/// What a dialog and the file work behind it finished with.
enum Done {
    Sample(usize, Result<Sample, String>),
    KitLoaded(Result<PathBuf, String>),
    KitSaved(Result<PathBuf, String>),
}

/// The waveform marker being dragged.
#[derive(Clone, Copy, PartialEq)]
enum Marker {
    Start,
    End,
}

/// Where a sample's slices start and end, as fractions of its length.
type Slices = Vec<(f32, f32)>;

/// What the slices were worked out from, to do it again only when it changes.
#[derive(Clone, Copy, PartialEq)]
struct SliceSettings {
    count: usize,
    /// The sensitivity, or `None` for an even grid.
    transients: Option<f32>,
    part: (f32, f32),
}

/// The last chop. The pad it started from then plays only its first slice, so chopping it again
/// starts over from the part that was chopped rather than from that slice.
struct LastChop {
    pad: usize,
    sample: Weak<Sample>,
    part: (f32, f32),
    first: (f32, f32),
}

/// Whether `weak` is this very sample.
fn same(weak: &Weak<Sample>, sample: &Arc<Sample>) -> bool {
    std::ptr::eq(weak.as_ptr(), Arc::as_ptr(sample))
}

pub struct PadSamplerEditor {
    params: Arc<PadSamplerParams>,
    shared: Arc<Shared>,
    gui: Option<GuiContext>,
    /// The opt-in update notice (ADR 0017 at the repository's root).
    updates: Updates,
    /// The bank the grid shows, from 0 (A) to 3 (D).
    bank: usize,
    /// The pad the right-hand side edits.
    selected: usize,
    /// The pad being held down with the mouse.
    pressed: Option<usize>,
    /// The pad being dragged onto another, to copy it.
    dragging: Option<usize>,
    /// The marker being dragged, and how far it is from the pointer.
    marker: Option<(Marker, f32)>,
    /// The part of the waveform that shows, and the pad and sample it's for.
    view: View,
    viewed: (usize, Weak<Sample>),
    /// The waveform's columns, and what they were worked out from.
    columns: Vec<(f32, f32)>,
    columns_of: (Weak<Sample>, View, usize),
    /// The height of everything under the waveform when the simple and the advanced view were
    /// last drawn: it takes the rest.
    under_waveform: [f32; 2],
    /// The preset menu for the selected pad's sound.
    presets: PresetMenu,
    jobs: Arc<Mutex<Vec<Done>>>,
    /// A dialog is open or a file is loading.
    busy: Arc<AtomicBool>,
    /// The last thing that happened, and whether it was an error.
    message: Option<(String, bool, Instant)>,
    chop_slices: usize,
    chop_transients: bool,
    chop_sensitivity: f32,
    /// Shows the slices on the waveform before they're made.
    preview_slices: bool,
    /// The pointer was on the chop controls in the last frame, which shows the slices too.
    chop_hovered: bool,
    slices: Slices,
    slices_of: (Weak<Sample>, Option<SliceSettings>),
    last_chop: Option<LastChop>,
}

/// Runs a dialog and the file work after it. Dialogs block, so on Windows and Linux they run on
/// their own thread and the host stays responsive. macOS only allows dialogs on the main thread,
/// which is where the editor runs there; the work after it still gets a thread.
fn run_dialog<D, W>(busy: &Arc<AtomicBool>, jobs: &Arc<Mutex<Vec<Done>>>, dialog: D, work: W)
where
    D: FnOnce() -> Option<PathBuf> + Send + 'static,
    W: FnOnce(PathBuf) -> Done + Send + 'static,
{
    if busy.swap(true, Ordering::AcqRel) {
        return;
    }
    let busy = busy.clone();
    let jobs = jobs.clone();
    let finish = move |picked: Option<PathBuf>| {
        if let Some(path) = picked {
            let done = work(path);
            if let Ok(mut jobs) = jobs.lock() {
                jobs.push(done);
            }
        }
        busy.store(false, Ordering::Release);
    };
    if cfg!(target_os = "macos") {
        let picked = dialog();
        std::thread::spawn(move || finish(picked));
    } else {
        std::thread::spawn(move || finish(dialog()));
    }
}

impl PadSamplerEditor {
    fn say(&mut self, text: impl Into<String>, error: bool) {
        self.message = Some((text.into(), error, Instant::now()));
    }

    fn sample_folder(&self) -> Option<PathBuf> {
        let sample = self.params.kit.sample(self.selected)?;
        Path::new(&sample.path).parent().filter(|p| p.is_dir()).map(Path::to_owned)
    }

    fn open_sample_dialog(&self, pad: usize) {
        let folder = self.sample_folder();
        run_dialog(
            &self.busy,
            &self.jobs,
            move || {
                let mut dialog = rfd::FileDialog::new()
                    .set_title(format!("Load a sample on pad {}", pad_name(pad)))
                    .add_filter("WAV, AIFF and FLAC", EXTENSIONS);
                if let Some(folder) = folder {
                    dialog = dialog.set_directory(folder);
                }
                dialog.pick_file()
            },
            move |path| Done::Sample(pad, Sample::load(&path)),
        );
    }

    fn open_kit_dialog(&self) {
        let params = self.params.clone();
        run_dialog(
            &self.busy,
            &self.jobs,
            || rfd::FileDialog::new().set_title("Open a kit folder").pick_folder(),
            move |path| Done::KitLoaded(params.kit.load_folder(&path).map(|_| path)),
        );
    }

    fn save_kit_dialog(&self) {
        let params = self.params.clone();
        run_dialog(
            &self.busy,
            &self.jobs,
            || rfd::FileDialog::new().set_title("Save the kit: choose or make an empty folder").pick_folder(),
            move |path| Done::KitSaved(params.kit.save_folder(&path).map(|_| path)),
        );
    }

    /// Loads the previous or next audio file in the selected sample's folder.
    fn step_sample(&mut self, direction: isize) {
        let Some(sample) = self.params.kit.sample(self.selected) else { return };
        let Some(path) = neighbour(Path::new(&sample.path), EXTENSIONS, direction) else { return };
        let pad = self.selected;
        match Sample::load(&path) {
            Ok(sample) => self.put_sample(pad, sample),
            Err(e) => self.say(format!("{}: {e}", path.display()), true),
        }
    }

    /// Puts a freshly loaded sample on a pad, with the whole sample played.
    fn put_sample(&mut self, pad: usize, sample: Sample) {
        let name = sample.name.clone();
        self.params.kit.set_sample(pad, Some(Arc::new(sample)));
        let mut values = self.params.kit.pads[pad].get();
        values.start = 0.0;
        values.end = 1.0;
        self.params.kit.pads[pad].set(&values);
        self.say(format!("{name} on {}", pad_name(pad)), false);
    }

    fn finish_jobs(&mut self) {
        let done: Vec<Done> = self.jobs.lock().map(|mut j| std::mem::take(&mut *j)).unwrap_or_default();
        for job in done {
            match job {
                Done::Sample(pad, Ok(sample)) => self.put_sample(pad, sample),
                Done::Sample(_, Err(e)) => self.say(e, true),
                Done::KitLoaded(Ok(path)) => {
                    let warnings = self.params.kit.take_warnings();
                    if warnings.is_empty() {
                        self.say(format!("Opened the kit {}", path.display()), false);
                    } else {
                        self.say(format!("Opened the kit, but: {}", warnings.join("; ")), true);
                    }
                }
                Done::KitLoaded(Err(e)) | Done::KitSaved(Err(e)) => self.say(e, true),
                Done::KitSaved(Ok(path)) => self.say(format!("Saved the kit in {}", path.display()), false),
            }
        }
        // A project that opened with missing samples says so.
        let warnings = self.params.kit.take_warnings();
        if !warnings.is_empty() {
            self.say(format!("Some samples couldn't be restored: {}", warnings.join("; ")), true);
        }
    }

    /// Copies a pad's sample and settings onto another, keeping the target's MIDI note.
    fn copy_pad(&mut self, from: usize, to: usize) {
        let kit = &self.params.kit;
        let note = kit.pads[to].get().note;
        kit.pads[to].set(&PadValues { note, ..kit.pads[from].get() });
        kit.set_sample(to, kit.sample(from));
        self.say(format!("Copied {} to {}", pad_name(from), pad_name(to)), false);
    }

    /// The part of a pad's sample that chopping it cuts up: what the pad plays, or what the last
    /// chop cut up while the pad still has that chop's first slice.
    fn part_to_chop(&self, pad: usize, sample: &Arc<Sample>, values: &PadValues) -> (f32, f32) {
        let trim = (values.start, values.end);
        match &self.last_chop {
            Some(last) if last.pad == pad && same(&last.sample, sample) && last.first == trim => last.part,
            _ => trim,
        }
    }

    /// Works out the slices that chopping the selected pad would make, into `self.slices`.
    fn find_slices(&mut self, sample: &Arc<Sample>, values: &PadValues) {
        let settings = SliceSettings {
            count: self.chop_slices.min(PADS - self.selected),
            transients: self.chop_transients.then_some(self.chop_sensitivity),
            part: self.part_to_chop(self.selected, sample, values),
        };
        if same(&self.slices_of.0, sample) && self.slices_of.1 == Some(settings) {
            return;
        }
        self.slices = match settings.transients {
            Some(sensitivity) => chop::transients(sample, settings.count, sensitivity, settings.part),
            None => chop::grid(settings.count, settings.part),
        };
        self.slices_of = (Arc::downgrade(sample), Some(settings));
    }

    /// Spreads the part of its sample the selected pad plays over pads, one slice each, from the
    /// selected pad on.
    fn chop(&mut self) {
        let Some(sample) = self.params.kit.sample(self.selected) else { return };
        let base = self.params.kit.pads[self.selected].get();
        let part = self.part_to_chop(self.selected, &sample, &base);
        self.find_slices(&sample, &base);
        let kit = &self.params.kit;
        let slices = &self.slices;
        let changes: Vec<_> = (0..slices.len()).map(|i| (self.selected + i, Some(sample.clone()))).collect();
        for (i, &(start, end)) in slices.iter().enumerate() {
            let pad = self.selected + i;
            let note = kit.pads[pad].get().note;
            kit.pads[pad].set(&PadValues { note, start, end, reverse: false, ..base });
        }
        kit.set_samples(&changes);
        self.last_chop = Some(LastChop { pad: self.selected, sample: Arc::downgrade(&sample), part, first: slices[0] });
        let last = self.selected + slices.len() - 1;
        self.say(format!("{} slices on {} to {}", slices.len(), pad_name(self.selected), pad_name(last)), false);
    }
}

/// The shared look, with what this window changes in it.
fn apply_style(ctx: &egui::Context) {
    THEME.apply(ctx);
    let mut style = (*ctx.global_style()).clone();
    style.visuals.slider_trailing_fill = true;
    style.spacing.slider_width = 110.0;
    ctx.set_global_style(style);
}

impl NiceEguiApp for PadSamplerEditor {
    fn build(
        &mut self,
        ctx: egui::Context,
        gui: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        apply_style(&ctx);
        self.gui = Some(gui);
        // Only does anything if the user has turned the update check on.
        self.updates.start();
        self.presets.refresh();
        Ok(())
    }

    fn editor_closed(&mut self) {
        self.gui = None;
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut nice_plug_egui::Frame) {
        self.draw(ui);
    }
}

impl PadSamplerEditor {
    fn new(params: Arc<PadSamplerParams>, shared: Arc<Shared>) -> Self {
        Self {
            params,
            shared,
            gui: None,
            updates: Updates::new(PRODUCT),
            bank: 0,
            selected: 0,
            pressed: None,
            dragging: None,
            marker: None,
            view: View::default(),
            viewed: (0, Weak::new()),
            columns: Vec::new(),
            columns_of: (Weak::new(), View::default(), 0),
            under_waveform: [230.0, 390.0],
            presets: PresetMenu::new(<crate::PadSampler as Plugin>::NAME, <crate::PadSampler as ClapPlugin>::CLAP_ID),
            jobs: Arc::new(Mutex::new(Vec::new())),
            busy: Arc::new(AtomicBool::new(false)),
            message: None,
            chop_slices: 16,
            chop_transients: true,
            chop_sensitivity: 0.5,
            preview_slices: false,
            chop_hovered: false,
            slices: Vec::new(),
            slices_of: (Weak::new(), None),
            last_chop: None,
        }
    }

    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let Some(gui) = self.gui.clone() else {
            return;
        };
        let setter = &gui.param_setter();
        ui.ctx().request_repaint();
        self.params.kit.collect();
        self.finish_jobs();

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                self.top_bar(ui);
                ui.add_space(8.0);
                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let grid_side = (full.height() - 70.0).min(full.width() - 12.0 - SIDE_WIDTH);
                let grid_rect = Rect::from_min_size(full.min, Vec2::new(grid_side, grid_side));
                let controls_rect =
                    Rect::from_min_size(Pos2::new(full.left(), grid_rect.bottom() + 10.0), Vec2::new(grid_rect.width(), 30.0));
                let status_rect =
                    Rect::from_min_size(Pos2::new(full.left(), controls_rect.bottom() + 6.0), Vec2::new(grid_rect.width(), 24.0));
                let side = Rect::from_min_max(Pos2::new(grid_rect.right() + 12.0, full.top()), full.max);
                self.pad_grid(ui, grid_rect);
                self.output_controls(ui, setter, controls_rect);
                self.status_line(ui, status_rect);
                self.pad_editor(ui, side);
            });
        });
    }
}

impl PadSamplerEditor {
    /// Whether the window shows every control (ADR 0019).
    fn advanced(&self) -> bool {
        self.params.advanced_view.load(Ordering::Relaxed)
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let params = self.params.clone();
        ui.horizontal(|ui| {
            title(ui, &THEME, "OPEN PAD SAMPLER");
            ui.add_space(6.0);
            let advanced = self.advanced();
            for (text, value, hover) in [
                ("SIMPLE", false, "The main controls only. The hidden ones keep working as set"),
                ("ADVANCED", true, "Every control: 16 levels, chopping, the pitch and filter envelopes, outputs and MIDI notes too"),
            ] {
                if choice(ui, advanced == value, text, hover, 0.0).clicked() {
                    params.advanced_view.store(value, Ordering::Relaxed);
                }
            }
            ui.add_space(6.0);
            for bank in 0..BANKS {
                let text = ((b'A' + bank as u8) as char).to_string();
                if choice(
                    ui,
                    self.bank == bank,
                    &text,
                    &format!("Bank {}: pads {} to {}", (b'A' + bank as u8) as char, pad_name(bank * 16), pad_name(bank * 16 + 15)),
                    30.0,
                )
                .clicked()
                {
                    self.bank = bank;
                    self.selected = bank * BANK_PADS + self.selected % BANK_PADS;
                }
            }
            if advanced {
                ui.add_space(6.0);
                self.levels_controls(ui);
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.updates.menu(ui);
                if ui.button("Save kit…").on_hover_text("Save the kit as a folder: kit.json and the samples").clicked() {
                    self.save_kit_dialog();
                }
                if ui.button("Open kit…").on_hover_text("Open a kit folder saved here").clicked() {
                    self.open_kit_dialog();
                }
            });
        });
    }

    /// The 16 levels switch and what the levels change.
    fn levels_controls(&mut self, ui: &mut egui::Ui) {
        let params = self.params.clone();
        let mut levels = params.kit.levels();
        let was = levels;
        if choice(
            ui,
            levels.enabled,
            "16 LEVELS",
            "Spread the selected pad's sound over the 16 pads of this bank, by velocity or by tune",
            92.0,
        )
        .clicked()
        {
            levels = if levels.enabled {
                LevelsValues { enabled: false, ..levels }
            } else {
                LevelsValues { enabled: true, source: self.selected, bank: self.bank, ..levels }
            };
        }
        egui::ComboBox::from_id_salt("levels-mode")
            .width(84.0)
            .selected_text(match levels.mode {
                LevelsMode::Velocity => "Velocity",
                LevelsMode::Tune => "Tune",
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut levels.mode, LevelsMode::Velocity, "Velocity");
                ui.selectable_value(&mut levels.mode, LevelsMode::Tune, "Tune");
            });
        if levels.enabled {
            ui.label(
                RichText::new(format!("{} on bank {}", pad_name(levels.source), (b'A' + levels.bank as u8) as char)).color(THEME.label),
            );
        }
        if levels != was {
            params.kit.set_levels(levels);
        }
    }

    /// Volume, voices and full level, below the pads.
    fn output_controls(&mut self, ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect) {
        let params = self.params.clone();
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center)));
        let ui = &mut child;
        toggle(ui, setter, &THEME, &params.full_level, "FULL LEVEL", "Play every note at full velocity", THEME.accent);
        ui.add_space(8.0);
        ui.label(RichText::new("Voices").color(THEME.label));
        ui.add(ParamSlider::for_param(&params.voices, setter).with_width(60.0));
        ui.add_space(8.0);
        ui.label(RichText::new("Volume").color(THEME.label));
        ui.add(ParamSlider::for_param(&params.volume, setter).with_width(90.0));
    }

    fn pad_grid(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let params = self.params.clone();
        let kit = &params.kit;
        let levels = kit.levels();
        let gap = 8.0;
        let size = (rect.width() - gap * 3.0) / 4.0;
        let pointer = ui.ctx().pointer_latest_pos();
        let mut hovered_pad = None;
        let mut pad_rects = [Rect::NOTHING; BANK_PADS];
        for (i, slot) in pad_rects.iter_mut().enumerate() {
            // Pad 1 is at the bottom left and pad 16 at the top right.
            let (row, col) = (3 - i / 4, i % 4);
            *slot = Rect::from_min_size(rect.min + Vec2::new(col as f32 * (size + gap), row as f32 * (size + gap)), Vec2::splat(size));
        }
        for (i, &r) in pad_rects.iter().enumerate() {
            let pad = self.bank * BANK_PADS + i;
            let response = ui.interact(r, ui.make_persistent_id(("pad", pad)), Sense::click_and_drag());
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, pad_name(pad)));
            if pointer.is_some_and(|p| r.contains(p)) {
                hovered_pad = Some(pad);
            }
            if response.is_pointer_button_down_on() && self.pressed.is_none() && ui.input(|i| i.pointer.primary_pressed()) {
                let y = pointer.map_or(0.5, |p| (p.y - r.top()) / r.height());
                let velocity = (1.0 - y).clamp(0.0, 1.0) * 0.75 + 0.25;
                self.shared.press_velocity[pad].store(velocity, Ordering::Relaxed);
                self.shared.presses[pad].fetch_add(1, Ordering::AcqRel);
                self.pressed = Some(pad);
                self.selected = pad;
            }
            if response.drag_started() {
                self.dragging = Some(pad);
            }
            response.context_menu(|ui| {
                if ui.button("Load sample…").clicked() {
                    self.open_sample_dialog(pad);
                    ui.close();
                }
                if ui.button("Clear").clicked() {
                    self.params.kit.set_sample(pad, None);
                    ui.close();
                }
                if ui.button("Reset settings").clicked() {
                    self.params.kit.pads[pad].set(&PadValues::for_pad(pad));
                    ui.close();
                }
            });
            if response.double_clicked() && kit.sample(pad).is_none() {
                self.open_sample_dialog(pad);
            }
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            if let Some(pad) = self.pressed.take() {
                self.shared.releases[pad].fetch_add(1, Ordering::AcqRel);
            }
            if let Some(from) = self.dragging.take() {
                if let Some(to) = hovered_pad.filter(|&to| to != from) {
                    self.copy_pad(from, to);
                    self.selected = to;
                }
            }
        }

        let painter = ui.painter_at(rect.expand(2.0));
        for (i, &r) in pad_rects.iter().enumerate() {
            let pad = self.bank * BANK_PADS + i;
            let values = kit.pads[pad].get();
            let layer = levels.layer(pad);
            let sound = layer.map_or(pad, |l| l.0);
            let sample = kit.sample(sound);
            let lit = self.shared.pad_voices[pad].load(Ordering::Relaxed) > 0;
            let fill = if lit {
                THEME.accent
            } else if sample.is_some() {
                PAD_LOADED
            } else {
                PAD
            };
            painter.rect_filled(r, CornerRadius::same(6), fill);
            if pad == self.selected {
                painter.rect_stroke(r, CornerRadius::same(6), Stroke::new(2.0, THEME.text), StrokeKind::Inside);
            } else if self.dragging.is_some() && hovered_pad == Some(pad) {
                painter.rect_stroke(r, CornerRadius::same(6), Stroke::new(2.0, WAVE), StrokeKind::Inside);
            }
            let text = if lit { THEME.background } else { THEME.text };
            let label = if lit { THEME.background } else { THEME.label };
            painter.text(r.left_top() + Vec2::new(8.0, 6.0), Align2::LEFT_TOP, pad_name(pad), FontId::proportional(14.0), text);
            painter.text(
                r.right_top() + Vec2::new(-8.0, 7.0),
                Align2::RIGHT_TOP,
                note_name(values.note),
                FontId::proportional(11.0),
                label,
            );
            if let Some(sample) = &sample {
                let name = Path::new(&sample.name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                let name = ellipsize(&name, (r.width() / 7.0) as usize);
                painter.text(r.left_bottom() + Vec2::new(8.0, -7.0), Align2::LEFT_BOTTOM, name, FontId::proportional(12.0), text);
            }
            let mut tags = Vec::new();
            if let Some((_, velocity, semitones)) = layer {
                tags.push(match velocity {
                    Some(v) => format!("vel {}", (v * 127.0).round()),
                    None => format!("{semitones:+} st"),
                });
            } else {
                if values.choke > 0 {
                    tags.push(format!("choke {}", values.choke));
                }
                if values.output > 0 {
                    tags.push(output_name(values.output).to_owned());
                }
            }
            if !tags.is_empty() {
                painter.text(r.left_top() + Vec2::new(8.0, 26.0), Align2::LEFT_TOP, tags.join(" · "), FontId::proportional(10.5), label);
            }
        }
        if let (Some(from), Some(p)) = (self.dragging, pointer) {
            if hovered_pad != Some(from) {
                ui.painter().text(
                    p + Vec2::new(12.0, 0.0),
                    Align2::LEFT_CENTER,
                    format!("copy {}", pad_name(from)),
                    FontId::proportional(12.0),
                    WAVE,
                );
            }
        }
    }

    fn status_line(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let painter = ui.painter_at(rect);
        let voices = self.shared.voices.load(Ordering::Relaxed);
        let aux = self.shared.aux_outputs.load(Ordering::Relaxed);
        let right = format!("{voices} voices{}", if aux == 0 { " · stereo only" } else { "" });
        painter.text(rect.right_center(), Align2::RIGHT_CENTER, right, FontId::proportional(12.0), THEME.label);
        if self
            .message
            .as_ref()
            .is_some_and(|(_, error, at)| at.elapsed().as_secs_f32() > if *error { ERROR_SECONDS } else { MESSAGE_SECONDS })
        {
            self.message = None;
        }
        let (text, color) = match &self.message {
            Some((text, error, _)) => (ellipsize(text, (rect.width() / 7.5) as usize), if *error { THEME.clip } else { THEME.label }),
            None => ("Click to play · drag a pad onto another to copy it · right-click for more".to_owned(), THEME.dim),
        };
        painter.text(rect.left_center(), Align2::LEFT_CENTER, text, FontId::proportional(12.0), color);
    }

    fn pad_editor(&mut self, ui: &mut egui::Ui, rect: Rect) {
        ui.painter().rect_filled(rect, CornerRadius::same(6), THEME.panel);
        let inner = rect.shrink(12.0);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
        let ui = &mut child;
        let pad = self.selected;
        let params = self.params.clone();
        let kit = &params.kit;
        let sample = kit.sample(pad);

        ui.horizontal(|ui| {
            ui.label(RichText::new(pad_name(pad)).size(16.0).strong().color(THEME.accent));
            let name = sample.as_ref().map_or("No sample".to_owned(), |s| s.name.clone());
            ui.label(RichText::new(ellipsize(&name, 34)).size(14.0).color(THEME.text))
                .on_hover_text(sample.as_ref().map_or(String::new(), |s| s.path.clone()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_enabled(sample.is_some(), egui::Button::new("Clear")).clicked() {
                    kit.set_sample(pad, None);
                }
                if ui.add_enabled(sample.is_some(), egui::Button::new("▶")).on_hover_text("The next file in the folder").clicked() {
                    self.step_sample(1);
                }
                if ui.add_enabled(sample.is_some(), egui::Button::new("◀")).on_hover_text("The previous file in the folder").clicked() {
                    self.step_sample(-1);
                }
                let busy = self.busy.load(Ordering::Relaxed);
                if ui.add_enabled(!busy, egui::Button::new("Load…")).on_hover_text("Load a WAV, AIFF or FLAC file").clicked() {
                    self.open_sample_dialog(pad);
                }
            });
        });
        ui.add_space(6.0);

        let mut values = kit.pads[pad].get();
        let before = values;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Preset").color(THEME.label));
            match self.presets.ui(ui, &before, &PRESETS) {
                Some(Choice::Factory(i)) => values = before.with_sound_of(&PRESETS[i].values()),
                Some(Choice::User(sound)) => values = before.with_sound_of(&sound),
                None => {}
            }
        });
        ui.add_space(4.0);
        let advanced = self.advanced();
        // The waveform takes the height the controls under it leave.
        let height = (ui.available_height() - self.under_waveform[advanced as usize]).max(90.0);
        let wave_rect = Rect::from_min_size(ui.cursor().min, Vec2::new(ui.available_width(), height));
        ui.allocate_rect(wave_rect, Sense::hover());
        self.waveform(ui, wave_rect, sample.as_ref(), &mut values);
        self.waveform_controls(ui, wave_rect.width(), sample.as_deref(), &mut values);
        ui.add_space(6.0);

        let defaults = PadValues::default();
        let column_width = (ui.available_width() - 16.0) / 2.0;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(column_width);
                section(ui, &THEME, "SOUND");
                egui::Grid::new("sound").num_columns(2).spacing([10.0, 3.0]).show(ui, |ui| {
                    row(ui, "Tune", &mut values.tune, defaults.tune, |v| egui::Slider::new(v, -36.0..=36.0).step_by(1.0).suffix(" st"));
                    if advanced {
                        row(ui, "Fine", &mut values.cents, defaults.cents, |v| {
                            egui::Slider::new(v, -100.0..=100.0).step_by(1.0).suffix(" ct")
                        });
                    }
                    row(ui, "Level", &mut values.level_db, defaults.level_db, |v| {
                        egui::Slider::new(v, -60.0..=12.0).step_by(0.1).suffix(" dB")
                    });
                    row(ui, "Pan", &mut values.pan, defaults.pan, |v| {
                        egui::Slider::new(v, -1.0..=1.0).custom_formatter(|v, _| pan_text(v as f32))
                    });
                    if advanced {
                        row(ui, "Velocity", &mut values.velocity, defaults.velocity, |v| {
                            egui::Slider::new(v, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                        })
                        .on_hover_text("How much the velocity changes the level");
                    }
                });
                ui.add_space(6.0);
                section(ui, &THEME, "FILTER");
                egui::Grid::new("filter").num_columns(2).spacing([10.0, 3.0]).show(ui, |ui| {
                    ui.label(RichText::new("Type").color(THEME.label));
                    ui.horizontal(|ui| {
                        for mode in FilterMode::ALL {
                            ui.selectable_value(&mut values.filter, mode, mode.name());
                        }
                    });
                    ui.end_row();
                    let on = values.filter != FilterMode::Off;
                    ui.label(RichText::new("Cutoff").color(THEME.label));
                    ui.add_enabled_ui(on, |ui| {
                        slider(ui, &mut values.cutoff, defaults.cutoff, |v| {
                            egui::Slider::new(v, 20.0..=20_000.0).logarithmic(true).custom_formatter(|v, _| hz_text(v as f32))
                        })
                    });
                    ui.end_row();
                    if advanced {
                        ui.label(RichText::new("Resonance").color(THEME.label));
                        ui.add_enabled_ui(on, |ui| {
                            slider(ui, &mut values.resonance, defaults.resonance, |v| {
                                egui::Slider::new(v, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                            })
                        });
                        ui.end_row();
                        ui.label(RichText::new("Velocity").color(THEME.label))
                            .on_hover_text("How far the softest notes lower the cutoff: softer is darker with a low-pass");
                        ui.add_enabled_ui(on, |ui| {
                            slider(ui, &mut values.filter_velocity, defaults.filter_velocity, |v| {
                                egui::Slider::new(v, -8.0..=8.0).step_by(0.1).custom_formatter(|v, _| octaves_text(v as f32))
                            })
                        });
                        ui.end_row();
                        ui.label(RichText::new("Envelope").color(THEME.label))
                            .on_hover_text("How far above the cutoff each note starts, before it settles on it, or below it");
                        ui.add_enabled_ui(on, |ui| {
                            slider(ui, &mut values.filter_env, defaults.filter_env, |v| {
                                egui::Slider::new(v, -8.0..=8.0).step_by(0.1).custom_formatter(|v, _| octaves_text(v as f32))
                            })
                        });
                        ui.end_row();
                        ui.label(RichText::new("Env decay").color(THEME.label)).on_hover_text("How long the cutoff takes to settle");
                        ui.add_enabled_ui(on && values.filter_env != 0.0, |ui| {
                            slider(ui, &mut values.filter_env_ms, defaults.filter_env_ms, |v| {
                                egui::Slider::new(v, 1.0..=5_000.0).logarithmic(true).custom_formatter(|v, _| ms_text(v as f32))
                            })
                        });
                        ui.end_row();
                    }
                });
            });
            ui.add_space(16.0);
            ui.vertical(|ui| {
                ui.set_width(column_width);
                section(ui, &THEME, "AMP ENVELOPE");
                egui::Grid::new("envelope").num_columns(2).spacing([10.0, 3.0]).show(ui, |ui| {
                    row(ui, "Attack", &mut values.attack_ms, defaults.attack_ms, |v| {
                        egui::Slider::new(v, 0.0..=2000.0).logarithmic(true).custom_formatter(|v, _| ms_text(v as f32))
                    });
                    if advanced {
                        row(ui, "Decay", &mut values.decay_ms, defaults.decay_ms, |v| {
                            egui::Slider::new(v, 1.0..=10_000.0).logarithmic(true).custom_formatter(|v, _| ms_text(v as f32))
                        });
                        row(ui, "Sustain", &mut values.sustain, defaults.sustain, |v| {
                            egui::Slider::new(v, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                        });
                    }
                    row(ui, "Release", &mut values.release_ms, defaults.release_ms, |v| {
                        egui::Slider::new(v, 1.0..=10_000.0).logarithmic(true).custom_formatter(|v, _| ms_text(v as f32))
                    })
                    .on_hover_text("Gate mode only: how long the sound fades after the note ends");
                });
                ui.add_space(6.0);
                if advanced {
                    section(ui, &THEME, "PITCH ENVELOPE");
                    egui::Grid::new("pitch-envelope").num_columns(2).spacing([10.0, 3.0]).show(ui, |ui| {
                        row(ui, "Amount", &mut values.pitch_env, defaults.pitch_env, |v| {
                            egui::Slider::new(v, -48.0..=48.0).step_by(1.0).max_decimals(0).suffix(" st")
                        })
                        .on_hover_text("How far above its pitch each note starts, before it settles on it: a drop adds punch to a kick");
                        ui.label(RichText::new("Decay").color(THEME.label)).on_hover_text("How long the pitch takes to settle");
                        ui.add_enabled_ui(values.pitch_env != 0.0, |ui| {
                            slider(ui, &mut values.pitch_env_ms, defaults.pitch_env_ms, |v| {
                                egui::Slider::new(v, 1.0..=5_000.0).logarithmic(true).custom_formatter(|v, _| ms_text(v as f32))
                            })
                        });
                        ui.end_row();
                    });
                    ui.add_space(6.0);
                }
                section(ui, &THEME, "PLAYBACK");
                egui::Grid::new("playback").num_columns(2).spacing([10.0, 3.0]).show(ui, |ui| {
                    ui.label(RichText::new("Mode").color(THEME.label));
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut values.mode, PlayMode::OneShot, "One shot")
                            .on_hover_text("Plays to the end whatever the note's length");
                        ui.selectable_value(&mut values.mode, PlayMode::Gate, "Gate").on_hover_text("Plays while the note is held");
                        if ui.selectable_label(values.reverse, "Reverse").on_hover_text("Plays the sample backwards").clicked() {
                            values.reverse = !values.reverse;
                        }
                    });
                    ui.end_row();
                    ui.label(RichText::new("Choke").color(THEME.label))
                        .on_hover_text("A pad in a group cuts off the others in it, like a closed hi-hat an open one");
                    egui::ComboBox::from_id_salt("choke")
                        .width(90.0)
                        .selected_text(if values.choke == 0 { "Off".to_owned() } else { format!("Group {}", values.choke) })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut values.choke, 0, "Off");
                            for g in 1..=CHOKE_GROUPS {
                                ui.selectable_value(&mut values.choke, g, format!("Group {g}"));
                            }
                        });
                    ui.end_row();
                    if advanced {
                        ui.label(RichText::new("Output").color(THEME.label));
                        egui::ComboBox::from_id_salt("output")
                            .width(90.0)
                            .selected_text(output_name(values.output))
                            .show_ui(ui, |ui| {
                                for o in 0..=AUX_OUTPUTS as u8 {
                                    ui.selectable_value(&mut values.output, o, output_name(o));
                                }
                            })
                            .response
                            .on_hover_text("Aux outputs need the multi-out layout in the host. Without it, every pad plays through Main");
                        ui.end_row();
                        ui.label(RichText::new("MIDI note").color(THEME.label));
                        ui.add(
                            egui::DragValue::new(&mut values.note)
                                .range(0..=127)
                                .custom_formatter(|v, _| format!("{} ({})", note_name(v as u8), v as u8)),
                        );
                        ui.end_row();
                    }
                });
            });
        });
        if values != before {
            kit.pads[pad].set(&values);
        }

        ui.add_space(8.0);
        if advanced {
            let chop = ui.scope(|ui| self.chop_controls(ui, pad, sample.as_ref()));
            self.chop_hovered = chop.response.contains_pointer();
        } else {
            self.hidden_note(ui, pad, &values);
        }
        self.under_waveform[advanced as usize] = ui.min_rect().bottom() - wave_rect.bottom();
    }

    /// In the simple view, says which hidden controls are away from their defaults and still
    /// shaping the sound. Clicking it opens the advanced view.
    fn hidden_note(&self, ui: &mut egui::Ui, pad: usize, values: &PadValues) {
        let mut hidden = values.hidden_changes(pad);
        if self.params.kit.levels().enabled {
            hidden.insert(0, "16 levels");
        }
        let (text, color, hover) = if hidden.is_empty() {
            let text = "Envelopes, chopping, 16 levels, outputs and MIDI notes are in Advanced".to_owned();
            (text, THEME.label, "Click to show every control".to_owned())
        } else {
            let names = hidden.join(", ");
            let hover = format!("Hidden here but still shaping the sound: {names}. Click to show them");
            (format!("Also set in Advanced: {names}"), THEME.accent, hover)
        };
        let label = egui::Label::new(RichText::new(text).size(12.0).color(color)).truncate().sense(Sense::click());
        if ui.add(label).on_hover_text(hover).clicked() {
            self.params.advanced_view.store(true, Ordering::Relaxed);
        }
    }

    fn chop_controls(&mut self, ui: &mut egui::Ui, pad: usize, sample: Option<&Arc<Sample>>) {
        ui.horizontal(|ui| {
            section(ui, &THEME, "CHOP");
            ui.add_space(4.0);
            if choice(ui, self.preview_slices, "Preview", "Show the slices on the waveform before making them", 0.0).clicked() {
                self.preview_slices = !self.preview_slices;
            }
            if let Some(sample) = sample.filter(|_| self.shows_slices()) {
                self.find_slices(sample, &self.params.kit.pads[pad].get());
                let count = self.slices.len();
                let text = if count == 1 {
                    format!("1 slice, on {}", pad_name(pad))
                } else {
                    format!("{count} slices, on {} to {}", pad_name(pad), pad_name(pad + count - 1))
                };
                ui.label(RichText::new(text).size(11.0).color(THEME.label));
            }
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("Slices").color(THEME.label));
            ui.add(egui::DragValue::new(&mut self.chop_slices).range(2..=64));
            ui.selectable_value(&mut self.chop_transients, false, "Even grid");
            ui.selectable_value(&mut self.chop_transients, true, "Transients");
            ui.add_enabled_ui(self.chop_transients, |ui| {
                slider(ui, &mut self.chop_sensitivity, 0.5, |v| egui::Slider::new(v, 0.0..=1.0).show_value(false).text("sensitivity"));
            });
            let available = PADS - pad;
            if ui
                .add_enabled(sample.is_some(), egui::Button::new("Chop to pads"))
                .on_hover_text(format!(
                    "Spread the part between the markers over up to {} pads from {} on, one slice each, with this pad's settings. \
                     Replaces what's on them",
                    self.chop_slices.min(available),
                    pad_name(pad)
                ))
                .clicked()
            {
                self.chop();
            }
        });
    }

    /// Whether the waveform shows where chopping would cut.
    fn shows_slices(&self) -> bool {
        self.advanced() && (self.preview_slices || self.chop_hovered)
    }

    /// The row under the waveform: the file's format, the trim in seconds and the zoom.
    fn waveform_controls(&mut self, ui: &mut egui::Ui, width: f32, sample: Option<&Sample>, values: &mut PadValues) {
        let Some(sample) = sample else {
            ui.label(RichText::new("Load a sample, or right-click a pad").size(11.0).color(THEME.label));
            return;
        };
        let (seconds, frames) = (sample.seconds(), sample.frames());
        ui.horizontal(|ui| {
            let channels = if sample.stereo { "stereo" } else { "mono" };
            let length = seconds * (values.end - values.start) as f64;
            let text = format!("{:.0} Hz · {channels} · {length:.3} s of {seconds:.3} s", sample.sample_rate);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let button = |ui: &mut egui::Ui, text: &str, name: &str| {
                    let response = ui.small_button(text).on_hover_text(name);
                    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
                    response.clicked()
                };
                if button(ui, "Trim", "Zoom to the part between the markers") {
                    self.view.show(values.start, values.end, frames);
                }
                if button(ui, "All", "Show the whole sample") {
                    self.view = View::default();
                }
                if button(ui, "+", "Zoom in (or turn the mouse wheel)") {
                    self.view.zoom(0.5, 0.5, frames);
                }
                if button(ui, "−", "Zoom out (or turn the mouse wheel)") {
                    self.view.zoom(2.0, 0.5, frames);
                }
                ui.add_space(4.0);
                // A point of dragging moves a marker by a point of the waveform.
                let speed = self.view.len * seconds / width as f64;
                let gap = min_gap(sample);
                let field = |ui: &mut egui::Ui, place: &mut f32, range: std::ops::RangeInclusive<f32>, hover: &str| {
                    let mut at = *place as f64 * seconds;
                    let range = *range.start() as f64 * seconds..=*range.end() as f64 * seconds;
                    let field = egui::DragValue::new(&mut at).range(range).speed(speed).fixed_decimals(4).suffix(" s");
                    if ui.add(field).on_hover_text(hover).changed() {
                        *place = (at / seconds) as f32;
                    }
                };
                // Laid out from the right.
                field(ui, &mut values.end, (values.start + gap).min(1.0)..=1.0, "Where the pad stops: drag, or click to type");
                ui.label(RichText::new("End").size(11.0).color(THEME.label));
                field(ui, &mut values.start, 0.0..=(values.end - gap).max(0.0), "Where the pad starts: drag, or click to type");
                ui.label(RichText::new("Start").size(11.0).color(THEME.label));
                // In the room that's left, shortened if a long sample's numbers need it.
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(RichText::new(text).size(11.0).color(THEME.label)).truncate());
                });
            });
        });
    }

    /// The waveform, with the start and end markers to drag and the playhead. The wheel zooms it.
    fn waveform(&mut self, ui: &mut egui::Ui, rect: Rect, sample: Option<&Arc<Sample>>, values: &mut PadValues) {
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, CornerRadius::same(4), THEME.graph);
        let Some(sample) = sample else {
            painter.text(rect.center(), Align2::CENTER_CENTER, "Empty pad", FontId::proportional(13.0), THEME.dim);
            return;
        };
        if self.viewed.0 != self.selected || !same(&self.viewed.1, sample) {
            self.viewed = (self.selected, Arc::downgrade(sample));
            self.view = View::default();
            self.marker = None;
        }
        let response = ui.interact(rect, ui.make_persistent_id("waveform"), Sense::click_and_drag());
        self.zoom_with_wheel(ui, rect, &response, sample.frames());
        let scrolling = self.scroll_bar(ui, rect);
        let view = self.view;
        let x_of = |place: f32| rect.left() + view.across(place) * rect.width();
        let place_of = |x: f32| view.place((x - rect.left()) / rect.width());

        if response.drag_started() {
            if let Some(p) = ui.input(|i| i.pointer.press_origin()) {
                let (start, end) = (x_of(values.start), x_of(values.end));
                // The tabs point inwards, so each belongs to the marker at its outer edge.
                let (to_start, to_end) = (p.x - start, end - p.x);
                let on_start_tab = (0.0..=TAB).contains(&to_start) && p.y < rect.top() + TAB * 1.5;
                let on_end_tab = (0.0..=TAB).contains(&to_end) && p.y > rect.bottom() - SCROLL_BAR - TAB * 1.5;
                let marker = if on_start_tab || (!on_end_tab && to_start.abs() <= to_end.abs()) { Marker::Start } else { Marker::End };
                let from = if marker == Marker::Start { start } else { end };
                // Taking hold of a marker doesn't move it. Further away, it jumps to the pointer.
                self.marker = Some((marker, if (p.x - from).abs() <= TAB { from - p.x } else { 0.0 }));
            }
        }
        if response.dragged() {
            if let (Some((marker, offset)), Some(p)) = (self.marker, response.interact_pointer_pos()) {
                let place = place_of(p.x + offset);
                match marker {
                    Marker::Start => values.start = place.min(values.end - min_gap(sample)).max(0.0),
                    Marker::End => values.end = place.max(values.start + min_gap(sample)).min(1.0),
                }
            }
        }
        if response.drag_stopped() {
            self.marker = None;
        }
        if response.double_clicked() {
            values.start = 0.0;
            values.end = 1.0;
        }
        let response = response.on_hover_text("Drag the markers to trim. Double-click to play the whole sample. Turn the wheel to zoom");
        if response.hovered() && !scrolling {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }

        self.draw_wave(ui, &painter, rect, sample, values);
        // Shade what's trimmed off.
        let shade = Color32::from_black_alpha(110);
        painter.rect_filled(Rect::from_min_max(rect.min, Pos2::new(x_of(values.start).max(rect.left()), rect.bottom())), 0.0, shade);
        painter.rect_filled(Rect::from_min_max(Pos2::new(x_of(values.end).min(rect.right()), rect.top()), rect.max), 0.0, shade);
        if self.shows_slices() {
            self.find_slices(sample, values);
            for &(start, _) in self.slices.iter().skip(1) {
                painter.vline(x_of(start), rect.y_range(), Stroke::new(1.0, THEME.text.gamma_multiply(0.7)));
            }
        }

        // The start's tab is at the top and the end's above the scroll bar, so that they never
        // cover each other, and both point inwards, so that they show at the sample's ends.
        for (place, label, side, y) in
            [(values.start, "S", 0.5, rect.top() + TAB / 2.0), (values.end, "E", -0.5, rect.bottom() - SCROLL_BAR - TAB / 2.0)]
        {
            let x = x_of(place);
            painter.vline(x, rect.y_range(), Stroke::new(2.0, THEME.accent));
            let tab = Rect::from_center_size(Pos2::new(x + side * TAB, y), Vec2::splat(TAB));
            painter.rect_filled(tab, CornerRadius::same(2), THEME.accent);
            if rect.contains_rect(tab.shrink(1.0)) {
                painter.text(tab.center(), Align2::CENTER_CENTER, label, FontId::proportional(10.0), THEME.background);
            }
        }
        if values.reverse {
            painter.text(rect.right_top() + Vec2::new(-6.0, 4.0), Align2::RIGHT_TOP, "REVERSE", FontId::proportional(10.0), THEME.accent);
        }
        let playhead = self.shared.playheads[self.levels_source(self.selected)].load(Ordering::Relaxed);
        if playhead >= 0.0 {
            painter.vline(x_of(playhead), rect.y_range(), Stroke::new(1.0, THEME.text));
        }
    }

    /// The wheel zooms around the pointer, and scrolls with Shift or sideways.
    fn zoom_with_wheel(&mut self, ui: &egui::Ui, rect: Rect, response: &egui::Response, frames: usize) {
        let Some(pointer) = response.hover_pos() else { return };
        let (wheel, pinch) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta()));
        if wheel.x.abs() > wheel.y.abs() {
            self.view.scroll(-(wheel.x / rect.width()) as f64);
        } else if wheel.y != 0.0 || pinch != 1.0 {
            let across = ((pointer.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
            self.view.zoom((-wheel.y as f64 * 0.004).exp() / pinch as f64, across, frames);
        }
    }

    /// The bar along the bottom of a zoomed waveform, which shows the part in view and scrolls it.
    /// Returns whether the pointer is on it.
    fn scroll_bar(&mut self, ui: &mut egui::Ui, rect: Rect) -> bool {
        if !self.view.zoomed() {
            return false;
        }
        let bar = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - SCROLL_BAR), rect.max);
        let response = ui.interact(bar, ui.make_persistent_id("waveform-scroll"), Sense::drag());
        response.widget_info(|| WidgetInfo::labeled(Role::ScrollBar, true, "Scroll the waveform"));
        if response.dragged() {
            self.view.scroll((response.drag_delta().x / bar.width()) as f64 / self.view.len);
        }
        response.hovered() || response.dragged()
    }

    fn draw_wave(&mut self, ui: &egui::Ui, painter: &egui::Painter, rect: Rect, sample: &Arc<Sample>, values: &PadValues) {
        let view = self.view;
        // One column per pixel of the screen.
        let count = ((rect.width() * ui.ctx().pixels_per_point()).round() as usize).max(1);
        if !same(&self.columns_of.0, sample) || (self.columns_of.1, self.columns_of.2) != (view, count) {
            self.columns = columns(sample, view, count);
            self.columns_of = (Arc::downgrade(sample), view, count);
        }
        let peak_max = sample.peaks.iter().copied().fold(1e-6, f32::max);
        let scale = if peak_max < 0.25 { 0.25 / peak_max } else { 1.0 }.min(16.0);
        let (middle, half) = (rect.center().y, rect.height() * 0.45);
        let width = rect.width() / count as f32;
        let mut mesh = egui::Mesh::default();
        for (i, &(low, high)) in self.columns.iter().enumerate() {
            let y_of = |level: f32| middle - (level * scale).clamp(-1.0, 1.0) * half;
            // Thick enough to see where the wave is flat, or a line when zoomed in.
            let (top, bottom) = (y_of(high) - 0.75, y_of(low) + 0.75);
            let left = rect.left() + i as f32 * width;
            let place = view.place((i as f32 + 0.5) / count as f32);
            let color = if place >= values.start && place <= values.end { WAVE } else { WAVE.gamma_multiply(0.25) };
            mesh.add_colored_rect(Rect::from_min_max(Pos2::new(left, top), Pos2::new(left + width, bottom)), color);
        }
        painter.add(mesh);
        if view.zoomed() {
            let bar = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - SCROLL_BAR), rect.max);
            painter.rect_filled(bar, CornerRadius::ZERO, THEME.panel);
            // Wide enough to see at the closest zoom.
            let shown = (view.len as f32 * bar.width()).max(12.0);
            let at = (view.start / (1.0 - view.len)) as f32 * (bar.width() - shown);
            let thumb = Rect::from_min_size(bar.min + Vec2::new(at, 1.0), Vec2::new(shown, SCROLL_BAR - 2.0));
            painter.rect_filled(thumb, CornerRadius::same(3), THEME.label);
        }
    }

    /// The pad whose sound a pad plays: itself, or the source with 16 levels.
    fn levels_source(&self, pad: usize) -> usize {
        self.params.kit.levels().layer(pad).map_or(pad, |l| l.0)
    }
}

/// The shortest a pad's trim gets, one frame, as a fraction of the sample.
fn min_gap(sample: &Sample) -> f32 {
    1.0 / sample.frames().max(1) as f32
}

/// A slider that a double click on its bar sets back to `default`, as the family's knobs do. Its
/// number is still clicked to type in.
fn slider<F>(ui: &mut egui::Ui, value: &mut f32, default: f32, make: F) -> egui::Response
where
    F: for<'a> FnOnce(&'a mut f32) -> egui::Slider<'a>,
{
    let response = ui.add(make(value));
    let bar = Rect::from_min_size(response.rect.min, Vec2::new(ui.spacing().slider_width, response.rect.height()));
    // egui's slider only senses drags, so its response never says it was double-clicked.
    let on_bar = response.contains_pointer() && ui.input(|i| i.pointer.interact_pos().is_some_and(|p| bar.contains(p)));
    if ui.is_enabled() && on_bar && ui.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary)) {
        *value = default;
    }
    response
}

fn row<F>(ui: &mut egui::Ui, label: &str, value: &mut f32, default: f32, make: F) -> egui::Response
where
    F: for<'a> FnOnce(&'a mut f32) -> egui::Slider<'a>,
{
    ui.label(RichText::new(label).color(THEME.label)).on_hover_text("Double-click the slider to reset it");
    let response = slider(ui, value, default, make);
    ui.end_row();
    response
}

fn output_name(output: u8) -> &'static str {
    const NAMES: [&str; AUX_OUTPUTS + 1] =
        ["Main", "Out 3-4", "Out 5-6", "Out 7-8", "Out 9-10", "Out 11-12", "Out 13-14", "Out 15-16", "Out 17-18"];
    NAMES[(output as usize).min(AUX_OUTPUTS)]
}

fn ellipsize(text: &str, max: usize) -> String {
    let max = max.max(4);
    if text.chars().count() <= max {
        text.to_owned()
    } else {
        format!("{}…", text.chars().take(max - 1).collect::<String>())
    }
}

fn pan_text(pan: f32) -> String {
    let percent = (pan * 100.0).round();
    if percent == 0.0 {
        "C".into()
    } else if percent < 0.0 {
        format!("{:.0} L", -percent)
    } else {
        format!("{percent:.0} R")
    }
}

fn hz_text(hz: f32) -> String {
    if hz >= 1000.0 {
        format!("{:.2} kHz", hz / 1000.0)
    } else {
        format!("{hz:.0} Hz")
    }
}

fn octaves_text(octaves: f32) -> String {
    if octaves == 0.0 {
        "Off".into()
    } else {
        format!("{octaves:+.1} oct")
    }
}

fn ms_text(ms: f32) -> String {
    if ms >= 1000.0 {
        format!("{:.2} s", ms / 1000.0)
    } else if ms < 10.0 {
        format!("{ms:.1} ms")
    } else {
        format!("{ms:.0} ms")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use conformance::sound;
    use look::headless::Headless;

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        const BOTH: [&str; 11] =
            ["SIMPLE", "ADVANCED", "A", "FULL LEVEL", "A1", "Load…", "One shot", "Reverse", "Save kit", "Zoom in", "Zoom to the part"];
        const ADVANCED: [&str; 4] = ["16 LEVELS", "Even grid", "Preview", "Chop to pads"];
        for (size, advanced, picture) in [(MIN_SIZE, false, "pad-sampler-simple-smallest"), (MIN_SIZE, true, "pad-sampler-smallest")] {
            // With a sample, since an empty pad has no zoom or trim controls.
            let mut editor = with_clicks(&[0.0, 0.5]);
            editor.params.advanced_view.store(advanced, Ordering::Relaxed);
            let mut window = Headless::new(size.width, size.height);
            apply_style(window.ctx());
            editor.gui = Some(window.gui());
            window.frame(vec![], |ui| editor.draw(ui));
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            let has = |control: &str| names.iter().any(|name| name.starts_with(control));
            for control in BOTH {
                assert!(has(control), "{control} isn't among {names:?}");
            }
            for control in ADVANCED {
                assert_eq!(has(control), advanced, "{control}, with the advanced view {advanced}: {names:?}");
            }
        }
    }

    #[test]
    fn everything_at_once_fits_at_the_smallest_size() {
        let mut editor = with_clicks(&[0.0]);
        let params = editor.params.clone();
        params.kit.set_levels(LevelsValues { enabled: true, source: 63, bank: 3, ..LevelsValues::default() });
        params.kit.pads[0].set(&PadValues {
            note: 127,
            cents: -100.0,
            level_db: -59.9,
            pan: -0.99,
            velocity: 0.5,
            filter: FilterMode::LowPass,
            resonance: 1.0,
            filter_velocity: -8.0,
            filter_env: -8.0,
            attack_ms: 2_000.0,
            decay_ms: 10_000.0,
            sustain: 0.5,
            release_ms: 10_000.0,
            pitch_env: -48.0,
            output: 8,
            choke: 16,
            ..PadValues::for_pad(0)
        });
        for advanced in [false, true] {
            params.advanced_view.store(advanced, Ordering::Relaxed);
            let mut window = Headless::new(MIN_SIZE.width, MIN_SIZE.height);
            apply_style(window.ctx());
            editor.gui = Some(window.gui());
            for _ in 0..3 {
                window.frame(vec![], |ui| editor.draw(ui));
            }
            window.picture(if advanced { "pad-sampler-full" } else { "pad-sampler-simple-full" });
        }
    }

    /// An editor whose first pad has one second of `hits` clicks at 48 kHz.
    fn with_clicks(hits: &[f32]) -> PadSamplerEditor {
        let plugin = crate::PadSampler::default();
        let mut left = vec![0.0_f32; 48_000];
        for &hit in hits {
            let start = (hit * 48_000.0) as usize;
            for (n, x) in left[start..].iter_mut().take(4_000).enumerate() {
                *x += (n as f32 * 0.4).sin() * (-(n as f32) / 800.0).exp();
            }
        }
        plugin.params.kit.set_sample(0, Some(Arc::new(Sample::from_frames("Loop.wav", 48_000.0, left, None))));
        PadSamplerEditor::new(plugin.params.clone(), plugin.shared.clone())
    }

    fn button(at: Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }
    }

    const WAVE_RECT: Rect = Rect { min: Pos2::new(20.0, 20.0), max: Pos2::new(520.0, 150.0) };

    /// Draws only the waveform of the first pad for a frame, then keeps the trim, as the window does.
    fn draw_waveform(window: &mut Headless, editor: &mut PadSamplerEditor, events: Vec<egui::Event>) -> PadValues {
        let sample = editor.params.kit.sample(0);
        let mut values = editor.params.kit.pads[0].get();
        window.frame(events, |ui| editor.waveform(ui, WAVE_RECT, sample.as_ref(), &mut values));
        editor.params.kit.pads[0].set(&values);
        values
    }

    #[test]
    fn a_marker_is_dragged_by_its_tab_without_jumping() {
        let (mut window, mut editor) = (Headless::new(600.0, 200.0), with_clicks(&[0.0]));
        draw_waveform(&mut window, &mut editor, vec![]);
        // Ten points into the end's tab, which points inwards from the right edge.
        let from = Pos2::new(510.0, 135.0);
        draw_waveform(&mut window, &mut editor, vec![egui::Event::PointerMoved(from)]);
        draw_waveform(&mut window, &mut editor, vec![button(from, true)]);
        for x in [500.0, 480.0, 460.0] {
            draw_waveform(&mut window, &mut editor, vec![egui::Event::PointerMoved(Pos2::new(x, 135.0))]);
        }
        let values = draw_waveform(&mut window, &mut editor, vec![button(Pos2::new(460.0, 135.0), false)]);
        assert_eq!(values.start, 0.0);
        assert!((values.end - 0.9).abs() < 1e-4, "50 of 500 points gave {}", values.end);
    }

    #[test]
    fn the_wheel_zooms_around_the_pointer_and_another_pad_shows_whole() {
        let (mut window, mut editor) = (Headless::new(600.0, 200.0), with_clicks(&[0.0]));
        let at = Pos2::new(145.0, 80.0);
        draw_waveform(&mut window, &mut editor, vec![egui::Event::PointerMoved(at)]);
        draw_waveform(&mut window, &mut editor, vec![]);
        let wheel = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: Vec2::new(0.0, 200.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: egui::Modifiers::NONE,
        };
        draw_waveform(&mut window, &mut editor, vec![wheel]);
        for _ in 0..30 {
            draw_waveform(&mut window, &mut editor, vec![]);
        }
        assert!(editor.view.len < 0.6, "{:?}", editor.view);
        assert!((editor.view.place(0.25) - 0.25).abs() < 1e-3, "{:?}", editor.view);
        editor.params.kit.set_sample(1, editor.params.kit.sample(0));
        editor.selected = 1;
        draw_waveform(&mut window, &mut editor, vec![]);
        assert_eq!(editor.view, View::default());
    }

    #[test]
    fn a_double_click_on_a_slider_resets_it() {
        let mut window = Headless::new(300.0, 60.0);
        let (mut value, mut bar) = (0.9_f32, Rect::NOTHING);
        let mut frame = |events, value: &mut f32| {
            window.frame(events, |ui| bar = slider(ui, value, 0.25, |v| egui::Slider::new(v, 0.0..=1.0)).rect);
            bar.left_center() + Vec2::new(50.0, 0.0)
        };
        let at = frame(vec![], &mut value);
        frame(vec![egui::Event::PointerMoved(at)], &mut value);
        for pressed in [true, false] {
            frame(vec![button(at, pressed)], &mut value);
        }
        assert_ne!(value, 0.25, "one click only moves it");
        for pressed in [true, false] {
            frame(vec![button(at, pressed)], &mut value);
        }
        frame(vec![], &mut value);
        assert_eq!(value, 0.25);
    }

    #[test]
    fn chopping_cuts_the_trimmed_part_and_can_be_done_again() {
        let mut editor = with_clicks(&[0.0, 0.25, 0.5, 0.75]);
        let params = editor.params.clone();
        let kit = &params.kit;
        let trim = |pad: usize| (kit.pads[pad].get().start, kit.pads[pad].get().end);
        kit.pads[0].set(&PadValues { start: 0.5, end: 1.0, ..PadValues::for_pad(0) });
        (editor.chop_transients, editor.chop_slices) = (false, 4);
        editor.chop();
        assert_eq!([trim(0), trim(3)], [(0.5, 0.625), (0.875, 1.0)]);

        // Again, with another number of slices: the same half, not the first pad's slice of it.
        editor.chop_slices = 2;
        editor.chop();
        assert_eq!([trim(0), trim(1)], [(0.5, 0.75), (0.75, 1.0)]);

        // The user has moved the trim since, so that's what is chopped.
        kit.pads[0].set(&PadValues { start: 0.0, end: 0.5, ..kit.pads[0].get() });
        editor.chop();
        assert_eq!([trim(0), trim(1)], [(0.0, 0.25), (0.25, 0.5)]);
    }

    #[test]
    fn a_long_sample_s_numbers_fit_at_the_smallest_size() {
        // Ten minutes, the longest that loads, at a rate low enough to be quick.
        let sample = Sample::from_frames("Long.wav", 1_000.0, vec![0.1; 600_000], Some(vec![0.1; 600_000]));
        let mut editor = with_clicks(&[0.0]);
        editor.params.kit.set_sample(0, Some(Arc::new(sample)));
        editor.preview_slices = true;
        editor.params.advanced_view.store(true, Ordering::Relaxed);
        let mut window = Headless::new(MIN_SIZE.width, MIN_SIZE.height);
        apply_style(window.ctx());
        editor.gui = Some(window.gui());
        for _ in 0..3 {
            window.frame(vec![], |ui| editor.draw(ui));
        }
        assert_eq!(window.crowded(), Vec::<String>::new());
    }

    #[test]
    fn a_message_gives_way_to_the_hint() {
        let plugin = crate::PadSampler::default();
        let mut editor = PadSamplerEditor::new(plugin.params.clone(), plugin.shared.clone());
        let mut window = Headless::new(600.0, 40.0);
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 24.0));
        for (error, seconds) in [(false, MESSAGE_SECONDS), (true, ERROR_SECONDS)] {
            for (age, shown) in [(seconds - 1.0, true), (seconds + 1.0, false)] {
                let Some(then) = Instant::now().checked_sub(std::time::Duration::from_secs_f32(age)) else { continue };
                editor.message = Some(("Kick on A01".into(), error, then));
                window.frame(vec![], |ui| editor.status_line(ui, rect));
                assert_eq!(editor.message.is_some(), shown, "{age} s old, error: {error}");
            }
        }
    }

    /// The README's and the website's picture: a drum kit on the first bank, with the kick selected.
    #[test]
    fn the_window_shows_a_drum_kit() {
        if std::env::var_os("LOOK_PICTURES").is_none() {
            return;
        }
        const RATE: f32 = 44_100.0;
        let plugin = crate::PadSampler::default();
        let kit = &plugin.params.kit;
        let noise = |t: f64| f64::from(sound::noise(t));
        let tone = |hz: f64, t: f64| (std::f64::consts::TAU * hz * t).sin();
        let kick = move |t: f64| tone(1.0, 50.0 * t + 4.0 * (1.0 - (-30.0 * t).exp())) * (-9.0 * t).exp();
        type Sound = Box<dyn Fn(f64) -> f64>;
        let sounds: [(&str, Sound); 6] = [
            ("Kick.wav", Box::new(kick)),
            ("Snare.wav", Box::new(move |t| (0.5 * noise(t) + 0.4 * tone(185.0, t)) * (-14.0 * t).exp())),
            ("Hat Closed.wav", Box::new(move |t| 0.5 * noise(t) * (-60.0 * t).exp())),
            ("Hat Open.wav", Box::new(move |t| 0.5 * noise(t) * (-9.0 * t).exp())),
            ("Clap.wav", Box::new(move |t| 0.7 * noise(t) * (-20.0 * t).exp())),
            ("Tom.wav", Box::new(move |t| 0.8 * tone(110.0, t) * (-8.0 * t).exp())),
        ];
        for (pad, (name, play)) in sounds.into_iter().enumerate() {
            let frames = (0..RATE as usize / 2).map(|i| play(i as f64 / f64::from(RATE)) as f32).collect();
            kit.set_sample(pad, Some(Arc::new(Sample::from_frames(name, RATE, frames, None))));
            let mut values = PadValues::for_pad(pad);
            match pad {
                0 => (values.level_db, values.pitch_env, values.pitch_env_ms) = (-1.5, 12.0, 80.0),
                2 | 3 => values.choke = 1,
                5 => values.output = 2,
                _ => {}
            }
            kit.pads[pad].set(&values);
        }
        plugin.shared.aux_outputs.store(AUX_OUTPUTS as u32, Ordering::Relaxed);
        let mut editor = PadSamplerEditor::new(plugin.params.clone(), plugin.shared.clone());
        let mut window = Headless::new(WINDOW_SIZE.width, WINDOW_SIZE.height);
        apply_style(window.ctx());
        editor.gui = Some(window.gui());
        for (advanced, picture) in [(false, "pad-sampler-kit-simple"), (true, "pad-sampler-kit")] {
            editor.params.advanced_view.store(advanced, Ordering::Relaxed);
            window.frame(vec![], |ui| editor.draw(ui));
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
        }
        (editor.preview_slices, editor.chop_transients) = (true, false);
        editor.view = View { start: 0.02, len: 0.1 };
        for _ in 0..2 {
            window.frame(vec![], |ui| editor.draw(ui));
        }
        window.picture("pad-sampler-zoomed");
    }
}
