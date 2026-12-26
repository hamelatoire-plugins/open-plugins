//! Titles, panels, switches and level bars.

use crate::Theme;
use egui::{Align2, Button, Color32, FontId, Painter, Pos2, Rect, Response, RichText, TextWrapMode, Ui, Vec2};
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
