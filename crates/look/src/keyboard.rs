//! Turning a focused control from the keyboard.

use egui::{EventFilter, FocusDirection, Id, Key, Ui};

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
