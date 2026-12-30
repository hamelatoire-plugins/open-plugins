//! The row that loads a file: its buttons, and the file's name and details.

use crate::{panel, Theme};
use egui::{Align, Button, Color32, Label, Layout, Rect, RichText, Ui, UiBuilder, Vec2};

/// The size of the line under the name, egui's own for a label.
const DETAILS_SIZE: f32 = 13.0;

/// What a click on a [`FileRow`] asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FileAction {
    /// Choose a file in a dialog.
    Open,
    /// Load the file this many places further in the folder: 1 or -1.
    Step(isize),
    /// Unload the file.
    Clear,
}

/// A panel with Load, previous, next and Clear buttons, and what's loaded.
#[derive(Clone, Copy, Debug)]
pub struct FileRow<'a> {
    /// The Load button's text, `"Load IR…"`, and its hover text.
    pub load: (&'a str, &'a str),
    /// What ◀ and ▶ step through, for their hover text: `"file in this folder"`.
    pub step: &'a str,
    /// Clear's hover text.
    pub clear: &'a str,
    /// What the row says with nothing loaded, on its two lines.
    pub empty: (&'a str, &'a str),
    /// The chosen file, or empty for none. Shown when the pointer is over the name.
    pub path: &'a str,
    /// The loaded file's name, or empty while there is none.
    pub name: &'a str,
    /// The line under the name.
    pub details: &'a str,
    /// Why the file couldn't be loaded, in place of the details.
    pub error: Option<&'a str>,
    /// Whether a dialog is open, which disables Load.
    pub dialog_open: bool,
}

impl FileRow<'_> {
    /// Draws the row in `rect`, 58 points high. `before` adds to its left end, and `after` to the
    /// left of Clear, from right to left.
    pub fn show(
        self,
        ui: &mut Ui,
        theme: &Theme,
        rect: Rect,
        before: impl FnOnce(&mut Ui),
        after: impl FnOnce(&mut Ui),
    ) -> Option<FileAction> {
        panel(ui.painter(), rect, theme.panel);
        let mut child = ui.new_child(UiBuilder::new().max_rect(rect.shrink2(Vec2::new(12.0, 10.0))));
        let chosen = !self.path.is_empty();
        let mut action = None;
        child.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            before(ui);
            let mut button = |ui: &mut Ui, enabled, text: RichText, width, hover: &str, asks| {
                if ui.add_enabled(enabled, Button::new(text).min_size(Vec2::new(width, 30.0))).on_hover_text(hover).clicked() {
                    action = Some(asks);
                }
            };
            button(ui, !self.dialog_open, RichText::new(self.load.0).size(14.0), 104.0, self.load.1, FileAction::Open);
            button(ui, chosen, "◀".into(), 30.0, &format!("The previous {}", self.step), FileAction::Step(-1));
            button(ui, chosen, "▶".into(), 30.0, &format!("The next {}", self.step), FileAction::Step(1));
            ui.add_space(8.0);
            // The right-hand end first, so the texts get exactly the room it leaves.
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                button(ui, chosen, "Clear".into(), 60.0, self.clear, FileAction::Clear);
                after(ui);
                ui.add_space(8.0);
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    self.texts(ui, theme);
                });
            });
        });
        action
    }

    /// Two lines, each cut short if the row is too narrow, with all of it on hover.
    fn texts(&self, ui: &mut Ui, theme: &Theme) {
        let mut line = |text: &str, size: f32, color: Color32, hover: &str| {
            let text = RichText::new(text).size(size).color(color);
            ui.add(Label::new(text).truncate()).on_hover_text(hover);
        };
        if self.name.is_empty() {
            line(self.empty.0, 15.0, theme.label, self.empty.0);
            line(self.empty.1, DETAILS_SIZE, theme.dim, self.empty.1);
            return;
        }
        line(self.name, 15.0, theme.text, self.path);
        match self.error {
            Some(error) => {
                let error = format!("Couldn't load it: {error}");
                line(&error, DETAILS_SIZE, theme.clip, &error);
            }
            None => line(self.details, DETAILS_SIZE, theme.label, self.details),
        }
    }
}
