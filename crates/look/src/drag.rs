//! Turning a control by dragging it, and the number field that works that way.

use crate::keyboard::turn_with_keys;
use crate::{set, Theme};
use egui::{Align2, Color32, FontId, Id, Pos2, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo};
use nice_plug::prelude::*;

/// Turns a parameter with the mouse: a drag moves it, and a double click resets it. `moved` is how
/// far this frame's drag goes, as a part of the whole range. With Shift it goes a fifth as far.
pub fn turn_with_drag<P: Param>(ui: &Ui, setter: &ParamSetter, param: &P, response: &Response, moved: f32) {
    turn_with_rounded_drag(ui, setter, param, response, moved, None);
}

/// [`turn_with_drag`], with `round` given the new normalized value and a step of 0.
pub(crate) fn turn_with_rounded_drag<P: Param>(
    ui: &Ui,
    setter: &ParamSetter,
    param: &P,
    response: &Response,
    moved: f32,
    round: Option<fn(&P, f32, f32) -> f32>,
) {
    if response.double_clicked() {
        set(setter, param, param.default_plain_value());
    } else if response.drag_started() {
        setter.begin_set_parameter(param);
        ui.data_mut(|d| d.insert_temp(response.id, param.unmodulated_normalized_value()));
    } else if response.dragged() {
        // Add the drag up separately, since the parameter rounds to its step size.
        let moved = if ui.input(|i| i.modifiers.shift) { moved / 5.0 } else { moved };
        let normalized = ui.data_mut(|d| {
            let value = d.get_temp_mut_or(response.id, param.unmodulated_normalized_value());
            *value = (*value + moved).clamp(0.0, 1.0);
            *value
        });
        setter.set_parameter_normalized(param, round.map_or(normalized, |round| round(param, normalized, 0.0)));
    }
    if response.drag_stopped() {
        setter.end_set_parameter(param);
    }
}

/// A parameter's name and value in a box, for where a knob doesn't fit. Drag it up or right to raise
/// it, 300 points for the whole range, with Shift for fine steps, and double-click to reset it. Tab
/// reaches it, and then the keys turn it as they do a knob.
///
/// `spoken` is its name for a screen reader, and `color` is the line along the bottom that shows the
/// value.
#[allow(clippy::too_many_arguments)]
pub fn drag_field<P: Param>(
    ui: &mut Ui,
    setter: &ParamSetter,
    theme: &Theme,
    param: &P,
    label: &str,
    spoken: &str,
    rect: Rect,
    color: Color32,
) {
    let response = ui.interact(rect, Id::unique(("field", param.name())), Sense::click_and_drag());
    let drag = response.drag_delta();
    turn_with_drag(ui, setter, param, &response, (drag.x - drag.y) / 300.0);
    turn_with_keys(ui, setter, param, &response);
    response.widget_info(|| WidgetInfo::labeled(Role::Slider, true, format!("{spoken}: {param}")));

    let painter = ui.painter();
    let hovered = response.hovered() || response.dragged();
    painter.rect_filled(rect, 4.0, Color32::from_gray(if hovered { 48 } else { 36 }));
    if response.has_focus() {
        painter.rect_stroke(rect, 4.0, Stroke::new(1.5, Color32::WHITE), StrokeKind::Inside);
    }
    let value_x = rect.left() + rect.width() * param.unmodulated_normalized_value();
    let line = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - 2.0), Pos2::new(value_x, rect.bottom()));
    painter.rect_filled(line, 1.0, color.gamma_multiply(0.8));
    let (left, right) = (Pos2::new(rect.left() + 6.0, rect.center().y), Pos2::new(rect.right() - 6.0, rect.center().y));
    painter.text(left, Align2::LEFT_CENTER, label, FontId::proportional(12.0), theme.label);
    painter.text(right, Align2::RIGHT_CENTER, param.to_string(), FontId::proportional(13.0), theme.text);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::headless::Headless;
    use crate::BLUE;
    use egui::{Event, Key, Modifiers, PointerButton, Vec2};

    #[test]
    fn a_field_turns_by_a_drag_or_the_keys_and_gives_its_name() {
        let param = FloatParam::new("Drive", 0.2, FloatRange::Linear { min: 0.0, max: 1.0 });
        let mut window = Headless::new(400.0, 40.0);
        let gui = window.gui();
        let theme = Theme::new(BLUE);
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(100.0, 24.0));
        let mut draw = |ui: &mut Ui| drag_field(ui, &gui.param_setter(), &theme, &param, "Drive", "Drive 1", rect, theme.accent);

        let button =
            |x, pressed, modifiers| Event::PointerButton { pos: Pos2::new(x, 12.0), button: PointerButton::Primary, pressed, modifiers };
        let at = |x| Event::PointerMoved(Pos2::new(x, 12.0));
        window.frame(vec![at(10.0)], &mut draw);
        for event in [button(10.0, true, Modifiers::NONE), at(30.0), at(180.0), button(180.0, false, Modifiers::NONE)] {
            window.frame(vec![event], &mut draw);
        }
        // The first 20 points start the drag, and egui may count them or not.
        assert!((0.69..=0.77).contains(&param.value()), "170 points gave {}", param.value());

        let before = param.value();
        window.press(Key::Tab, Modifiers::NONE, &mut draw);
        assert_eq!(window.focused(), Some(format!("Drive 1: {param}").as_str()));
        window.press(Key::ArrowUp, Modifiers::NONE, &mut draw);
        assert!((param.value() - before - 0.01).abs() < 1e-4, "an arrow gave {}", param.value() - before);
    }
}
