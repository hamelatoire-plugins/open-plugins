//! The rows of steps that play samples, as the window shows them (ADR 0016).
//!
//! Files are read and decoded on a thread of their own, never on the audio thread, and a dialog
//! never blocks the host where the system allows it ([`FilePicker`]).

use super::{cell_fill, cell_rect, label, step_at, PLAYHEAD, THEME};
use crate::pattern::{pitch_to_raw, tools, Lane, MAX_STEPS};
use crate::rows::{RowLane, Rows, CHOKE_GROUPS, MAX_LEVEL_DB, MIN_LEVEL_DB, ROWS};
use crate::scale::Scale;
use crate::sequencer::lane_step;
use crate::{Shared, StepSequencerParams, STOPPED};
use egui::{
    Align, Align2, Button, Color32, DragValue, FontId, Key, Label, Layout, Pos2, Rect, Response, RichText, Role, Sense, Stroke, StrokeKind,
};
use egui::{ScrollArea, TextEdit, Ui, UiBuilder, Vec2, WidgetInfo};
use file_picker::{neighbour, Dialog, FilePicker};
use look::{choice, focus_outline, keep_arrows, lit_choice, mix, panel};
use samples::{Sample, EXTENSIONS};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// The colours a row can have, which the session saves by number: change one and every session
/// shows it, but never reorder them. None is the playhead's yellow.
const COLOURS: [Color32; ROWS] = [
    Color32::from_rgb(236, 84, 160),
    Color32::from_rgb(240, 160, 70),
    Color32::from_rgb(62, 201, 195),
    Color32::from_rgb(72, 176, 235),
    Color32::from_rgb(90, 200, 130),
    Color32::from_rgb(164, 208, 80),
    Color32::from_rgb(167, 139, 250),
    Color32::from_rgb(240, 110, 90),
    Color32::from_rgb(150, 205, 255),
    Color32::from_rgb(150, 225, 190),
    Color32::from_rgb(245, 155, 190),
    Color32::from_rgb(208, 165, 122),
    Color32::from_rgb(125, 135, 245),
    Color32::from_rgb(180, 190, 115),
    Color32::from_rgb(210, 110, 225),
    Color32::from_rgb(172, 182, 194),
];
const COLOUR_NAMES: [&str; ROWS] = [
    "Pink", "Orange", "Teal", "Blue", "Green", "Lime", "Purple", "Coral", "Sky", "Mint", "Rose", "Tan", "Indigo", "Olive", "Magenta",
    "Grey",
];

const DIALOG: Dialog = Dialog { title: "Load a sample", filter: "WAV, AIFF and FLAC", extensions: EXTENSIONS };

/// The longest name the window takes, which fits its field.
const NAME_LENGTH: usize = 24;
/// Seven rows fit in the smallest window, and more scroll.
const ROW_HEIGHT: f32 = 34.0;
/// The selected row's height while it shows values, so they can be drawn with some precision.
const OPEN_HEIGHT: f32 = 120.0;
const GAP: f32 = 4.0;
/// The width of a row's name, switches and length.
const HEAD_WIDTH: f32 = 244.0;
/// The room for the values over the bars of the selected row.
const VALUE_TEXT: f32 = 15.0;
/// The room for the scroll bar, at the right of the steps.
const SCROLL_BAR: f32 = 10.0;

/// What the rows view shows and is doing. None of it is saved.
pub struct RowsView {
    selected: usize,
    lane: RowLane,
    /// The selected row was just added, so the list scrolls to it.
    reveal: bool,
    picker: FilePicker<usize>,
    /// The last file chosen, for the folder a dialog opens in.
    last_path: String,
    /// The rows whose files are being read.
    loading: Arc<[AtomicBool; ROWS]>,
    /// Whether to say what happens in Logic. A field, so the tests draw both on any system.
    macos: bool,
    /// Where the rows scroll, for the tests.
    #[cfg(test)]
    view: Rect,
    /// Where each row's steps were last drawn, for the tests to click on.
    #[cfg(test)]
    cells: [Rect; ROWS],
}

impl Default for RowsView {
    fn default() -> Self {
        Self {
            selected: 0,
            lane: RowLane::On,
            reveal: false,
            picker: FilePicker::default(),
            last_path: String::new(),
            loading: Arc::new(std::array::from_fn(|_| AtomicBool::new(false))),
            macos: cfg!(target_os = "macos"),
            #[cfg(test)]
            view: Rect::NOTHING,
            #[cfg(test)]
            cells: [Rect::NOTHING; ROWS],
        }
    }
}

/// Marks a row's file as read when dropped, so that not even a panic in a decoder leaves the row
/// loading forever.
struct Loading(Arc<[AtomicBool; ROWS]>, usize);

impl Drop for Loading {
    fn drop(&mut self) {
        self.0[self.1].store(false, Ordering::Release);
    }
}

fn lane_name(lane: RowLane) -> &'static str {
    match lane {
        RowLane::On => "On/Off",
        other => other.lane().name(),
    }
}

fn lane_help(lane: RowLane) -> &'static str {
    match lane {
        RowLane::On => "Which steps play the sample",
        RowLane::Velocity => "How hard each step plays, 1 to 127. Half is about 12 dB quieter",
        RowLane::Pitch => "Semitones above or below the recorded pitch",
        RowLane::Chance => "The chance that a step plays. The Seed decides, so it plays the same way every time",
        RowLane::Ratchet => "Repeats the sample up to 8 times within its step",
    }
}

/// Names a number field or menu for the keyboard's focus and screen readers, since egui gives it
/// only its value.
fn named(response: Response, role: Role, name: &str) -> Response {
    response.widget_info(|| WidgetInfo::labeled(role, true, name));
    response
}

/// The row's own name, or its file's without the extension, or its number.
fn row_name(rows: &Rows, row: usize, sample: Option<&Sample>) -> String {
    let name = rows.name(row);
    if !name.trim().is_empty() {
        return name;
    }
    match sample.and_then(|sample| Path::new(&sample.name).file_stem()) {
        Some(stem) => stem.to_string_lossy().into_owned(),
        None => format!("Row {}", row + 1),
    }
}

fn colour(rows: &Rows, row: usize) -> Color32 {
    COLOURS[rows.settings(row).colour as usize % ROWS]
}

/// What the view says about where the samples can't be heard. The plugin can't tell that it runs
/// as an Audio Unit, so on macOS it always says what happens in Logic.
fn notes(audible: bool, macos: bool) -> Vec<&'static str> {
    let mut notes = Vec::new();
    if !audible {
        notes.push("The host gave this plugin no audio output, so the rows only send MIDI here.");
    }
    if macos {
        notes.push(
            "In Logic's MIDI FX slot, samples make no sound. Put Open Pad Sampler in the instrument slot below: the rows play its first 16 pads.",
        );
    }
    notes
}

impl RowsView {
    /// Reads a file into a row on a thread of its own. Does nothing while the row's last one is read.
    fn load(&mut self, params: &Arc<StepSequencerParams>, row: usize, path: PathBuf) {
        self.last_path = path.to_string_lossy().into_owned();
        if self.loading[row].swap(true, Ordering::AcqRel) {
            return;
        }
        let (params, loading) = (params.clone(), Loading(self.loading.clone(), row));
        std::thread::spawn(move || {
            let _loading = loading;
            // The row keeps the error, and the window shows it there.
            let _ = params.rows.load_sample(row, &path);
        });
    }

    fn is_loading(&self, row: usize) -> bool {
        self.loading[row].load(Ordering::Acquire)
    }

    /// The whole view, below the settings of the pattern.
    pub fn show(&mut self, ui: &mut Ui, area: Rect, params: &Arc<StepSequencerParams>, shared: &Shared, pattern: usize) {
        if let Some((row, path)) = self.picker.take() {
            self.load(params, row, path);
        }
        let rows = &params.rows;
        if !rows.exists(self.selected) {
            self.selected = (0..ROWS).find(|&row| rows.exists(row)).unwrap_or(0);
        }

        let notes = notes(shared.audible.load(Ordering::Relaxed), self.macos);
        let notes_top = area.bottom() - notes.len() as f32 * 16.0;
        let bar = Rect::from_min_size(area.min, Vec2::new(area.width(), 38.0));
        let details = Rect::from_min_max(Pos2::new(area.left(), notes_top - 86.0), Pos2::new(area.right(), notes_top - 4.0));
        let list = Rect::from_min_max(Pos2::new(area.left(), bar.bottom() + 6.0), Pos2::new(area.right(), details.top() - 6.0));

        self.bar(ui, bar, rows, pattern);
        if rows.exists(self.selected) {
            self.list(ui, list, params, shared, pattern);
            self.details(ui, details, params, shared, pattern);
        } else {
            panel(ui.painter(), Rect::from_min_max(list.min, details.max), THEME.panel);
            let centre = list.union(details).center();
            let line = |y: f32, text: &str, size: f32, color| {
                ui.painter().text(centre + Vec2::new(0.0, y), Align2::CENTER_CENTER, text, FontId::proportional(size), color);
            };
            line(-12.0, "No rows yet", 17.0, THEME.text);
            line(12.0, "Add a row, load a sample into it, then click the steps it plays on.", 13.0, THEME.label);
        }
        for (i, note) in notes.iter().enumerate() {
            let at = Pos2::new(area.left() + 2.0, notes_top + 8.0 + 16.0 * i as f32);
            ui.painter().text(at, Align2::LEFT_CENTER, note, FontId::proportional(11.0), THEME.label);
        }
    }

    /// Which value the steps show, and what applies to every row.
    fn bar(&mut self, ui: &mut Ui, rect: Rect, rows: &Rows, pattern: usize) {
        panel(ui.painter(), rect, THEME.panel);
        let mut child = ui.new_child(UiBuilder::new().id_salt("rows bar").max_rect(rect.shrink2(Vec2::new(10.0, 0.0))));
        child.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            label(ui, "SHOW");
            for lane in RowLane::ALL {
                if choice(ui, self.lane == lane, lane_name(lane), lane_help(lane), 0.0).clicked() {
                    self.lane = lane;
                }
            }
            ui.add_space(14.0);
            let count = (0..ROWS).filter(|&row| rows.exists(row)).count();
            let add = ui.add_enabled(count < ROWS, Button::new("+ Add row"));
            if add.on_hover_text("Adds a row for one more sample").on_disabled_hover_text("There are 16 rows, the most there can be").clicked() {
                self.selected = rows.add().unwrap_or(self.selected);
                self.reveal = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let hover = "Each hit also sends its row's MIDI note, on channel 10, to play another drum plugin. Turn it off if a synth plays them as pitches";
                if choice(ui, rows.midi(), "Send MIDI", hover, 0.0).clicked() {
                    rows.set_midi(!rows.midi());
                }
                if count > 0 {
                    ui.add_space(8.0);
                    let mut length = rows.length(pattern, self.selected);
                    let field = ui.add(DragValue::new(&mut length).range(1..=MAX_STEPS).speed(0.1).suffix(" steps"));
                    let field = named(field, Role::SpinButton, "All rows: length");
                    if field.on_hover_text("Sets every row to this many steps in this pattern").changed() {
                        (0..ROWS).for_each(|row| rows.set_length(pattern, row, length));
                    }
                    label(ui, "ALL ROWS");
                }
            });
        });
    }

    /// The step numbers, and the rows under them, which scroll when they don't fit.
    fn list(&mut self, ui: &mut Ui, area: Rect, params: &Arc<StepSequencerParams>, shared: &Shared, pattern: usize) {
        let rows = &params.rows;
        let existing: Vec<usize> = (0..ROWS).filter(|&row| rows.exists(row)).collect();
        let columns = existing.iter().map(|&row| rows.length(pattern, row)).max().unwrap_or(16);
        let steps = (area.left() + HEAD_WIDTH + 6.0)..=(area.right() - SCROLL_BAR);
        let column_width = (steps.end() - steps.start()) / columns as f32;
        for step in (0..columns).filter(|step| step % 4 == 0 || column_width > 22.0) {
            let at = Pos2::new(steps.start() + column_width * (step as f32 + 0.5), area.top() + 7.0);
            let color = if step % 4 == 0 { THEME.label } else { THEME.dim };
            ui.painter().text(at, Align2::CENTER_CENTER, (step + 1).to_string(), FontId::proportional(10.0), color);
        }

        let now = shared.step.load(Ordering::Relaxed);
        let heard = rows.heard();
        let view = Rect::from_min_max(area.min + Vec2::new(0.0, 16.0), area.max);
        #[cfg(test)]
        {
            self.view = view;
        }
        let mut child = ui.new_child(UiBuilder::new().id_salt("rows list").max_rect(view));
        ScrollArea::vertical().auto_shrink(false).show(&mut child, |ui| {
            ui.spacing_mut().item_spacing.y = GAP;
            for row in existing {
                let open = self.lane != RowLane::On && row == self.selected;
                let height = if open { OPEN_HEIGHT } else { ROW_HEIGHT };
                let (rect, _) = ui.allocate_exact_size(Vec2::new(area.width(), height), Sense::hover());
                if row == self.selected && std::mem::take(&mut self.reveal) {
                    ui.scroll_to_rect(rect, None);
                }
                let sample = rows.sample(row);
                let name = row_name(rows, row, sample.as_deref());
                self.head(ui, Rect::from_min_size(rect.min, Vec2::new(HEAD_WIDTH, height)), rows, pattern, row, &name, sample.as_deref());
                let playhead = (now != STOPPED).then(|| {
                    let (direction, seed) = (params.direction.value(), params.seed.value() as u32);
                    lane_step(direction, now, rows.length(pattern, row), seed)
                });
                let cells = Rect::from_x_y_ranges(steps.clone(), rect.y_range());
                self.steps(ui, cells, rows, pattern, row, &name, Steps { columns, playhead, heard: heard[row] });
            }
        });
    }

    /// A row's name, file, mute, solo and length. A click selects it.
    #[allow(clippy::too_many_arguments)]
    fn head(&mut self, ui: &mut Ui, rect: Rect, rows: &Rows, pattern: usize, row: usize, name: &str, sample: Option<&Sample>) {
        let color = colour(rows, row);
        let selected = row == self.selected;
        let response = ui.interact(rect, ui.scope_id().with(("row", row)), Sense::click());
        response.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, format!("{name}, row")));
        if response.clicked() {
            self.selected = row;
        }
        let fill = if selected { mix(THEME.panel, color, 0.22) } else { THEME.panel };
        panel(ui.painter(), rect, fill);
        ui.painter().rect_filled(Rect::from_min_size(rect.min, Vec2::new(5.0, rect.height())), 2.0, color);
        if response.gained_focus() {
            ui.scroll_to_rect(rect, None);
        }
        focus_outline(ui, &response, rect, 6.0);

        let problem = rows.problem(row);
        let (file, file_color) = match (self.is_loading(row), &problem, sample) {
            (true, ..) => ("Loading…", THEME.label),
            (_, Some(problem), _) => (problem.as_str(), THEME.clip),
            (_, _, Some(sample)) => (sample.name.as_str(), THEME.label),
            _ => ("No sample", THEME.label),
        };
        let inner = Rect::from_min_size(rect.min, Vec2::new(rect.width(), ROW_HEIGHT));
        let texts = Rect::from_min_max(inner.min + Vec2::new(13.0, 3.0), Pos2::new(inner.right() - 108.0, inner.bottom() - 2.0));
        let mut child = ui.new_child(UiBuilder::new().id_salt(("row texts", row)).max_rect(texts));
        child.spacing_mut().item_spacing.y = 1.0;
        child.add(Label::new(RichText::new(name).size(13.0).color(THEME.text)).selectable(false).truncate());
        child.add(Label::new(RichText::new(file).size(11.0).color(file_color)).selectable(false).truncate());

        let switches = Rect::from_min_max(Pos2::new(inner.right() - 102.0, inner.top()), inner.max - Vec2::new(6.0, 0.0));
        let mut child = ui.new_child(UiBuilder::new().id_salt(("row switches", row)).max_rect(switches));
        child.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            let mut settings = rows.settings(row);
            let mute = lit_choice(ui, &THEME, THEME.clip, settings.mute, "M", "Mute: this row neither sounds nor sends MIDI");
            mute.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, settings.mute, format!("{name}: mute")));
            let solo = lit_choice(ui, &THEME, THEME.warn, settings.solo, "S", "Solo: only the soloed rows play");
            solo.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, settings.solo, format!("{name}: solo")));
            if mute.clicked() || solo.clicked() {
                settings.mute ^= mute.clicked();
                settings.solo ^= solo.clicked();
                rows.set_settings(row, settings);
            }
            let mut length = rows.length(pattern, row);
            let field = ui.add_sized([36.0, 20.0], DragValue::new(&mut length).range(1..=MAX_STEPS).speed(0.1));
            let field = named(field, Role::SpinButton, &format!("{name}: length"));
            let hover = "How many steps this row plays in this pattern before it starts again";
            if field.on_hover_text(hover).changed() {
                rows.set_length(pattern, row, length);
            }
        });
    }

    /// A row's steps: switches, or the values of the lane shown, which only the selected row's can
    /// be drawn in.
    #[allow(clippy::too_many_arguments)]
    fn steps(&mut self, ui: &mut Ui, rect: Rect, rows: &Rows, pattern: usize, row: usize, name: &str, shown: Steps) {
        let Steps { columns, playhead, heard } = shown;
        let row_lane = self.lane;
        let lane = row_lane.lane();
        let length = rows.length(pattern, row);
        let (min, max) = lane.range();
        let open = rect.height() > ROW_HEIGHT;
        let values = if open { Rect::from_min_max(rect.min + Vec2::new(0.0, VALUE_TEXT), rect.max) } else { rect };
        let set = |step: usize, value: u8| rows.set_step(pattern, row, row_lane, step, value);
        let get = |step: usize| rows.step(pattern, row, row_lane, step);

        #[cfg(test)]
        {
            self.cells[row] = rect;
        }
        let id = ui.scope_id().with(("row steps", row));
        let response = ui.interact(rect, id, Sense::click_and_drag());
        response.widget_info(|| WidgetInfo::labeled(Role::Slider, true, format!("{name}: {}", lane_name(row_lane))));
        // `None` until a press on this row, so a press that selects a row doesn't also draw in it.
        let drawn: Option<u8> = ui.data(|d| d.get_temp(id));
        if response.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down()) {
            let pressed = ui.input(|i| i.pointer.primary_pressed());
            if let Some(pos) = response.interact_pointer_pos() {
                let step = step_at(rect, columns, pos);
                let mut paint = drawn;
                if pressed {
                    // The first step pressed decides whether the drag turns steps on or off.
                    let editable = row_lane == RowLane::On || open;
                    paint = (editable && step < length).then(|| u8::from(get(step) == 0));
                    self.selected = row;
                }
                if let (Some(on), true) = (paint, step < length) {
                    let up = ((values.bottom() - pos.y) / values.height()).clamp(0.0, 1.0);
                    set(step, if row_lane == RowLane::On { on } else { (min as f32 + up * (max - min) as f32).round() as u8 });
                }
                ui.data_mut(|d| match paint {
                    Some(on) => {
                        d.insert_temp(id, on);
                    }
                    None => d.remove::<u8>(id),
                });
            }
        } else if drawn.is_some() {
            ui.data_mut(|d| d.remove::<u8>(id));
        }
        if response.secondary_clicked() && (row_lane == RowLane::On || open) {
            if let Some(step) = response.interact_pointer_pos().map(|pos| step_at(rect, columns, pos)).filter(|step| *step < length) {
                set(step, lane.default_value());
            }
        }

        // From the keyboard, the left and right arrows choose a step, and the others change it.
        let mut cursor = None;
        if response.has_focus() {
            keep_arrows(ui, id);
            let cursor_id = id.with("cursor");
            let presses = |key| ui.input(|i| i.num_presses(key) as i32);
            let from: usize = ui.data(|d| d.get_temp(cursor_id)).unwrap_or(0);
            let moved = presses(Key::ArrowRight) - presses(Key::ArrowLeft);
            let step = (from as i32 + moved).clamp(0, length as i32 - 1) as usize;
            ui.data_mut(|d| d.insert_temp(cursor_id, step));
            let change = presses(Key::ArrowUp) - presses(Key::ArrowDown) + 10 * (presses(Key::PageUp) - presses(Key::PageDown));
            if change != 0 {
                set(step, (get(step) as i32 + change).clamp(min as i32, max as i32) as u8);
            }
            if presses(Key::Delete) + presses(Key::Backspace) > 0 {
                set(step, lane.default_value());
            }
            if row_lane == RowLane::On && response.clicked() && response.interact_pointer_pos().is_none() {
                set(step, u8::from(get(step) == 0));
            }
            cursor = Some(step);
        }

        let hovered = response.hover_pos().map(|pos| step_at(rect, columns, pos));
        let color = if heard { colour(rows, row) } else { mix(THEME.panel, colour(rows, row), 0.4) };
        let painter = ui.painter();
        let y_of = |raw: u8| values.bottom() - (raw - min) as f32 / (max - min) as f32 * values.height();
        let zero = if lane == Lane::Pitch { y_of(pitch_to_raw(0)) } else { values.bottom() };
        for step in 0..columns {
            let cell = cell_rect(rect, columns, step);
            painter.rect_filled(cell, 3.0, cell_fill(step, length));
            if step < length {
                let raw = get(step);
                let on = rows.step(pattern, row, RowLane::On, step) != 0;
                if row_lane == RowLane::On {
                    if on {
                        painter.rect_filled(cell, 3.0, color);
                    }
                } else {
                    let y = y_of(raw);
                    let bar = Rect::from_x_y_ranges(cell.x_range(), y.min(zero)..=y.max(zero).max(y.min(zero) + 2.0));
                    // The value of a step that is off does nothing.
                    painter.rect_filled(bar, 2.0, if on { color } else { mix(cell_fill(step, length), color, 0.3) });
                    if open && (cell.width() > 28.0 || hovered == Some(step)) {
                        let text_color = if hovered == Some(step) { THEME.text } else { THEME.label };
                        let at = Pos2::new(cell.center().x, rect.top() + 2.0);
                        painter.text(at, Align2::CENTER_TOP, lane.format(raw), FontId::proportional(11.0), text_color);
                    }
                }
            }
            if playhead == Some(step) {
                painter.rect_stroke(cell, 3.0, Stroke::new(2.0, PLAYHEAD), StrokeKind::Inside);
            }
            if cursor == Some(step) {
                painter.rect_stroke(cell, 3.0, Stroke::new(1.5, Color32::WHITE), StrokeKind::Inside);
            }
        }
        if row_lane != RowLane::On && !open {
            response.on_hover_text("Click to open this row, then draw its values");
        }
    }

    /// The selected row's sample and settings, and the tools for the lane shown.
    fn details(&mut self, ui: &mut Ui, rect: Rect, params: &Arc<StepSequencerParams>, shared: &Shared, pattern: usize) {
        panel(ui.painter(), rect, THEME.panel);
        let rows = &params.rows;
        let row = self.selected;
        let inner = rect.shrink2(Vec2::new(10.0, 9.0));
        let mut line = |salt: &str, y: f32, add: &mut dyn FnMut(&mut Ui)| {
            let area = Rect::from_min_size(inner.min + Vec2::new(0.0, y), Vec2::new(inner.width(), 28.0));
            let mut child = ui.new_child(UiBuilder::new().id_salt((salt, row)).max_rect(area));
            child.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                add(ui);
            });
        };
        line("sample", 0.0, &mut |ui| self.sample_line(ui, params, shared, row));
        line("settings", 36.0, &mut |ui| {
            settings_line(ui, rows, row, self.loading[row].load(Ordering::Acquire));
            ui.add_space(8.0);
            self.tools(ui, rows, pattern, row);
        });
    }

    fn sample_line(&mut self, ui: &mut Ui, params: &Arc<StepSequencerParams>, shared: &Shared, row: usize) {
        let rows = &params.rows;
        let sample = rows.sample(row);
        let loading = self.is_loading(row);

        let mut name = rows.name(row);
        let hint = row_name(rows, row, sample.as_deref());
        let edit = TextEdit::singleline(&mut name).hint_text(hint).char_limit(NAME_LENGTH).desired_width(170.0);
        if named(ui.add(edit.text_color(colour(rows, row))), Role::TextInput, "Row name")
            .on_hover_text("The row's name. Empty, it takes its file's")
            .changed()
        {
            rows.set_name(row, &name);
        }
        ui.add_space(4.0);

        let load = ui.add_enabled(!loading && !self.picker.is_open(), Button::new("Load sample…"));
        if load.on_hover_text("Choose a WAV, AIFF or FLAC file. It's saved inside the session, 32 MB at most for all rows").clicked() {
            let current = sample.as_ref().map(|s| s.path.clone()).filter(|path| !path.is_empty());
            self.picker.open(row, DIALOG, &current.unwrap_or_else(|| self.last_path.clone()));
        }
        // From a file that wouldn't load, on past it, so that one doesn't end the walk.
        let current = match rows.problem(row) {
            Some(_) if !self.last_path.is_empty() => Some(self.last_path.clone()),
            _ => sample.as_ref().map(|s| s.path.clone()).filter(|path| !path.is_empty()),
        };
        for (arrow, direction, hover) in [("◀", -1, "The previous file in this folder"), ("▶", 1, "The next file in this folder")] {
            if ui.add_enabled(!loading && current.is_some(), Button::new(arrow)).on_hover_text(hover).clicked() {
                let current = PathBuf::from(current.clone().unwrap_or_default());
                // With its folder gone, loading the file again says so.
                let next = neighbour(&current, EXTENSIONS, direction).unwrap_or(current);
                self.load(params, row, next);
            }
        }
        let audible = shared.audible.load(Ordering::Relaxed) && !params.bypass.value();
        if ui.add_enabled(audible && sample.is_some(), Button::new("Play")).on_hover_text("Hear the sample once").clicked() {
            shared.audition.fetch_or(1 << row, Ordering::Relaxed);
        }
        let unload = ui.add_enabled(!loading && (sample.is_some() || rows.problem(row).is_some()), Button::new("Unload"));
        if unload.on_hover_text("Takes the sample out and keeps the row, which still sends its MIDI").clicked() {
            rows.clear_sample(row);
        }
        ui.add_space(4.0);

        let (text, color) = match (loading, rows.problem(row), sample) {
            (true, ..) => ("Loading…".to_owned(), THEME.label),
            (_, Some(problem), Some(s)) => (format!("Couldn't load it: {problem}. The row still plays {}", s.name), THEME.clip),
            (_, Some(problem), None) => (format!("Couldn't load it: {problem}"), THEME.clip),
            (_, None, Some(s)) => {
                let channels = if s.stereo { "stereo" } else { "mono" };
                let size = (s.bytes.len() as f64 / 1e6).max(0.1);
                (format!("{} · {:.2} s · {channels} · {size:.1} MB", s.name, s.seconds()), THEME.label)
            }
            _ => ("No sample: the row only sends MIDI".to_owned(), THEME.label),
        };
        ui.add(Label::new(RichText::new(text).size(12.0).color(color)).truncate());
    }

    /// Randomize, clear and shift, for the lane shown of the selected row.
    fn tools(&mut self, ui: &mut Ui, rows: &Rows, pattern: usize, row: usize) {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            // Right to left, so the last one comes first.
            if ui.button("Shift ▶").on_hover_text("Moves every step one later, the last wrapping to the start").clicked() {
                rows.edit_lane(pattern, row, self.lane, |data, lane| tools::shift(data, lane, 1));
            }
            if ui.button("◀ Shift").on_hover_text("Moves every step one earlier, the first wrapping to the end").clicked() {
                rows.edit_lane(pattern, row, self.lane, |data, lane| tools::shift(data, lane, -1));
            }
            if ui.button("Clear").on_hover_text("Puts every step of what's shown back to its default").clicked() {
                rows.edit_lane(pattern, row, self.lane, tools::clear);
            }
            if ui.button("🎲 Randomize").on_hover_text("Fills what's shown with random values that suit it").clicked() {
                let mut rng = tools::Rng::new(super::seed_from_clock());
                // The scale is for the note line.
                rows.edit_lane(pattern, row, self.lane, |data, lane| tools::randomize(data, lane, Scale::Chromatic, &mut rng));
            }
        });
    }
}

/// How [`RowsView::steps`] draws a row.
struct Steps {
    columns: usize,
    /// The step that plays now.
    playhead: Option<usize>,
    /// Whether the row is heard: a muted one is dimmed.
    heard: bool,
}

/// What is the same for the row in every pattern, and its removal.
fn settings_line(ui: &mut Ui, rows: &Rows, row: usize, loading: bool) {
    let before = rows.settings(row);
    let mut settings = before;
    label(ui, "LEVEL");
    let level = DragValue::new(&mut settings.level_db)
        .range(MIN_LEVEL_DB..=MAX_LEVEL_DB)
        .speed(0.1)
        .custom_formatter(|db, _| if db <= MIN_LEVEL_DB as f64 { "silent".to_owned() } else { format!("{db:.1} dB") })
        .custom_parser(|text| match text.trim().trim_end_matches(['d', 'B', 'D', 'b', ' ']) {
            "silent" => Some(MIN_LEVEL_DB as f64),
            number => number.parse().ok(),
        });
    named(ui.add_sized([62.0, 20.0], level), Role::SpinButton, "Level").on_hover_text("The row's level, from silent to +12 dB");
    ui.add_space(4.0);

    label(ui, "CHOKE");
    let group = |choke: u8| if choke == 0 { "None".to_owned() } else { format!("Group {choke}") };
    let combo = egui::ComboBox::from_id_salt("choke").width(82.0).selected_text(group(settings.choke)).show_ui(ui, |ui| {
        for choke in 0..=CHOKE_GROUPS {
            ui.selectable_value(&mut settings.choke, choke, group(choke));
        }
    });
    named(combo.response, Role::ComboBox, "Choke group")
        .on_hover_text("A hit cuts the other rows of its group, as a closed hi-hat cuts an open one");
    ui.add_space(4.0);

    label(ui, "MIDI NOTE");
    let note = DragValue::new(&mut settings.note)
        .range(0..=127)
        .speed(0.1)
        .custom_formatter(|note, _| notes::note_name(note as i32))
        .custom_parser(|text| notes::parse_note(text).map(f64::from));
    named(ui.add_sized([44.0, 20.0], note), Role::SpinButton, "MIDI note").on_hover_text("The note each hit sends, on channel 10");
    ui.add_space(4.0);

    let swatch = |colour: u8| RichText::new("⏺").color(COLOURS[colour as usize % ROWS]);
    let menu = ui.menu_button(swatch(settings.colour), |ui| {
        egui::Grid::new("colours").spacing(Vec2::splat(4.0)).show(ui, |ui| {
            for colour in 0..ROWS as u8 {
                if ui.button(swatch(colour)).on_hover_text(COLOUR_NAMES[colour as usize]).clicked() {
                    settings.colour = colour;
                    ui.close();
                }
                if colour % 4 == 3 {
                    ui.end_row();
                }
            }
        });
    });
    named(menu.response, Role::Button, "Colour").on_hover_text("The row's colour");
    if settings != before {
        rows.set_settings(row, settings);
    }

    // Asked twice, since nothing brings the steps back.
    ui.add_enabled_ui(!loading, |ui| {
        ui.menu_button("Remove…", |ui| {
            if ui.button("Remove the row, its sample and its steps in every pattern").clicked() {
                rows.remove(row);
                ui.close();
            }
        });
    });
}

#[cfg(test)]
mod tests;
