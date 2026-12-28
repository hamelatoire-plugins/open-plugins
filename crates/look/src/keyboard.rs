//! Turning a focused control from the keyboard.

use crate::set;
use egui::{EventFilter, FocusDirection, Id, Key, Response, Ui};
use nice_plug::prelude::*;

/// How far a focused control should move this frame, as a change of its normalized value: 1% for
/// an arrow key, 10% for Page Up or Down, and a tenth as far with Shift, as with the mouse.
pub fn key_step(ui: &Ui) -> f32 {
    ui.input(|i| {
        let presses = |key| i.num_presses(key) as f32;
        let arrows = presses(Key::ArrowUp) + presses(Key::ArrowRight) - presses(Key::ArrowDown) - presses(Key::ArrowLeft);
        let pages = presses(Key::PageUp) - presses(Key::PageDown);
        (arrows + 10.0 * pages) * if i.modifiers.shift { 0.001 } else { 0.01 }
    })
}

/// Keeps the arrow keys on the focused control `id`. egui also moves the focus with them, so one
/// press would otherwise turn the control and leave it. Tab and Escape still leave it.
pub fn keep_arrows(ui: &Ui, id: Id) {
    let filter = EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
    ui.memory_mut(|m| m.set_focus_lock_filter(id, filter));
    // The filter starts on the next frame, so also cancel a move egui planned for this one.
    let arrows = [Key::ArrowUp, Key::ArrowDown, Key::ArrowLeft, Key::ArrowRight];
    if ui.input(|i| arrows.iter().any(|&k| i.key_pressed(k))) {
        ui.memory_mut(|m| m.move_focus(FocusDirection::None));
    }
}

/// Turns a parameter from the keyboard while its control has the focus: the arrow keys and Page Up
/// and Down turn it, and Delete resets it.
pub fn turn_with_keys<P: Param>(ui: &Ui, setter: &ParamSetter, param: &P, response: &Response) {
    turn_with_rounded_keys(ui, setter, param, response, None);
}

/// [`turn_with_keys`], with `round` given the new normalized value and the step that led to it.
pub(crate) fn turn_with_rounded_keys<P: Param>(
    ui: &Ui,
    setter: &ParamSetter,
    param: &P,
    response: &Response,
    round: Option<fn(&P, f32, f32) -> f32>,
) {
    if !response.has_focus() {
        return;
    }
    keep_arrows(ui, response.id);
    if ui.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace)) {
        set(setter, param, param.default_plain_value());
        return;
    }
    let step = key_step(ui);
    if step == 0.0 {
        return;
    }
    let from = param.unmodulated_normalized_value();
    let mut to = (from + step).clamp(0.0, 1.0);
    if let Some(round) = round {
        to = round(param, to, step);
    } else if param.preview_plain(to) == param.unmodulated_plain_value() {
        // The parameter's own steps are wider, so take one of those.
        to = if step > 0.0 { param.next_normalized_step(from, false) } else { param.previous_normalized_step(from, false) };
    }
    setter.begin_set_parameter(param);
    setter.set_parameter_normalized(param, to);
    setter.end_set_parameter(param);
}
