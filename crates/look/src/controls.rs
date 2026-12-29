//! Titles, panels, switches and level bars.

use crate::Theme;
use egui::{
    Align, Align2, Button, Color32, FontId, Layout, Painter, Pos2, Rect, Response, RichText, Stroke, StrokeKind, TextWrapMode, Ui, Vec2,
};
use nice_plug::prelude::*;
use std::ops::RangeInclusive;

/// The height of a switch, in points.
const SWITCH_HEIGHT: f32 = 22.0;

/// Sets a parameter in one gesture, as a click does.
pub fn set<P: Param>(setter: &ParamSetter, param: &P, value: P::Plain) {
    setter.begin_set_parameter(param);
    setter.set_parameter(param, value);
    setter.end_set_parameter(param);
}

/// The plugin's name, at the left of the header: `"OPEN VIBRATO"`.
pub fn title(ui: &mut Ui, theme: &Theme, name: &str) -> Response {
    ui.label(RichText::new(name).size(17.0).strong().color(theme.text))
}

/// A rounded box behind a group of controls (`theme.panel`) or a graph (`theme.graph`).
pub fn panel(painter: &Painter, rect: Rect, fill: Color32) {
    painter.rect_filled(rect, 6.0, fill);
}

/// A panel's title, in its top left corner.
pub fn panel_title(painter: &Painter, theme: &Theme, rect: Rect, text: &str) {
    painter.text(rect.left_top() + Vec2::new(12.0, 8.0), Align2::LEFT_TOP, text, FontId::proportional(12.0), theme.label);
}

/// A heading over a row of switches.
pub fn section(ui: &mut Ui, theme: &Theme, text: &str) -> Response {
    ui.label(RichText::new(text).size(12.0).color(theme.label))
}

/// One of a row of choices, `width` points wide, or as wide as its text for 0. Its fill is lit
/// while `selected`.
pub fn choice(ui: &mut Ui, selected: bool, text: &str, hover: &str, width: f32) -> Response {
    let button = Button::selectable(selected, text).min_size(Vec2::new(0.0, SWITCH_HEIGHT)).wrap_mode(TextWrapMode::Extend);
    // `add_sized` centres the text, which `min_size` leaves at the left in a column.
    let response = if width > 0.0 { ui.add_sized([width, SWITCH_HEIGHT], button) } else { ui.add(button) };
    if hover.is_empty() {
        response
    } else {
        response.on_hover_text(hover)
    }
}

/// A [`choice`] lit in `color` while `selected`, for one that should stand out, such as listening
/// to one channel.
pub fn lit_choice(ui: &mut Ui, theme: &Theme, color: Color32, selected: bool, text: &str, hover: &str) -> Response {
    ui.scope(|ui| {
        ui.visuals_mut().selection.bg_fill = theme.lit(color);
        choice(ui, selected, text, hover, 0.0)
    })
    .inner
}

/// A header's row, which goes on to another when the window is too narrow for it. Controls that
/// belong together go in [`together`], and the right-hand end in [`at_right`].
pub fn header<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        add(ui)
    })
    .inner
}

/// Part of a [`header`] that goes to the next row whole. `name` tells it from the header's others.
pub fn together<R>(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    on_a_row_with_room(ui, name, |ui| {
        let row = ui.horizontal(add);
        (row.inner, row.response.rect.width())
    })
}

/// The right-hand end of a [`header`], laid out from right to left.
pub fn at_right<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    on_a_row_with_room(ui, "at_right", |ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let right = ui.max_rect().right();
            let inner = add(ui);
            (inner, right - ui.min_rect().left())
        })
        .inner
    })
}

/// Runs `add`, which also returns its width, on a new row if this one is too narrow. The width is
/// known only once it's drawn, so this goes by the last frame's.
fn on_a_row_with_room<R>(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui) -> (R, f32)) -> R {
    let id = ui.scope_id().with(name);
    let needed: f32 = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    if ui.available_size_before_wrap().x < needed {
        ui.end_row();
    }
    let (inner, width) = add(ui);
    ui.data_mut(|d| d.insert_temp(id, width));
    inner
}

/// An on/off switch, lit in `color` while on: `theme.accent`, or `theme.warn` or `theme.clip` for
/// a switch that should stand out.
pub fn toggle(ui: &mut Ui, setter: &ParamSetter, theme: &Theme, param: &BoolParam, text: &str, hover: &str, color: Color32) -> Response {
    let on = param.value();
    let response = lit_choice(ui, theme, color, on, text, hover);
    if response.clicked() {
        set(setter, param, !on);
    }
    response
}

/// Outlines a control the plugin draws itself while it has the keyboard focus, so Tab shows where
/// it is. `rounding` is the corners' radius: half of `rect`'s width for a round control.
pub fn focus_outline(ui: &Ui, response: &Response, rect: Rect, rounding: f32) {
    if response.has_focus() {
        ui.painter().rect_stroke(rect, rounding, Stroke::new(1.5, Color32::WHITE), StrokeKind::Inside);
    }
}

/// A meter's bar, filled from the bottom up to `db` on a scale of `range` dB. The plugin decides
/// how fast its level falls.
pub fn level_bar(painter: &Painter, theme: &Theme, bar: Rect, range: RangeInclusive<f32>, db: f32) {
    painter.rect_filled(bar, 2.0, theme.graph);
    let filled = ((db - range.start()) / (range.end() - range.start())).clamp(0.0, 1.0);
    if filled > 0.0 {
        let top = bar.bottom() - filled * bar.height();
        painter.rect_filled(Rect::from_min_max(Pos2::new(bar.left(), top), bar.max), 2.0, theme.level_color(db));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::headless::Headless;
    use egui::{Key, Modifiers, Sense};

    #[test]
    fn the_outline_shows_only_while_the_control_has_the_focus() {
        let mut window = Headless::new(60.0, 40.0);
        let mut draw = |ui: &mut Ui| {
            let (rect, response) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
            focus_outline(ui, &response, rect, 4.0);
        };
        window.frame(vec![], &mut draw);
        let without = window.png();
        window.press(Key::Tab, Modifiers::NONE, &mut draw);
        assert!(window.png() != without, "Tab showed nothing");
        window.press(Key::Escape, Modifiers::NONE, &mut draw);
        assert!(window.png() == without, "the outline stayed");
    }

    #[test]
    fn controls_kept_together_go_to_the_next_row_whole() {
        let mut window = Headless::new(160.0, 80.0);
        let mut tops = [0.0; 3];
        for _ in 0..2 {
            window.frame(vec![], |ui| {
                header(ui, |ui| {
                    tops[0] = ui.label("OPEN SOMETHING").rect.top();
                    together(ui, "pair", |ui| {
                        tops[1] = ui.label("one").rect.top();
                        tops[2] = ui.label("two").rect.top();
                    });
                });
            });
        }
        assert!(tops[1] > tops[0] + 10.0 && tops[1] == tops[2], "{tops:?}");
    }

    #[test]
    fn the_right_hand_end_takes_a_row_of_its_own_when_there_is_no_room() {
        for (width, rows) in [(400.0, 1), (160.0, 2)] {
            let mut window = Headless::new(width, 80.0);
            let mut tops = (0.0, 0.0);
            // The first frame measures it.
            for _ in 0..2 {
                window.frame(vec![], |ui| {
                    header(ui, |ui| {
                        tops.0 = ui.label("OPEN SOMETHING").rect.top();
                        tops.1 = at_right(ui, |ui| ui.label("no host tempo").rect.top());
                    });
                });
            }
            assert_eq!(tops.1 > tops.0 + 10.0, rows == 2, "at {width} points: {tops:?}");
            assert_eq!(window.crowded(), Vec::<String>::new());
        }
    }
}
