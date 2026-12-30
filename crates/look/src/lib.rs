//! The family's shared look (ADR 0018): one set of colours, and the controls most editors draw.
//!
//! A plugin makes a [`Theme`] with its own accent, applies it once in `build`, and draws with it.
//! What a plugin shows and where it goes stay in its `editor.rs`. Everything here runs on the GUI
//! thread, and nothing here is saved: parameters, IDs and window sizes belong to the plugins.

mod controls;
mod drag;
mod file_row;
mod graph;
#[cfg(feature = "headless")]
pub mod headless;
mod keyboard;
mod knob;
mod meters;
mod rows;
mod theme;

pub use controls::{
    at_right, choice, focus_outline, header, level_bar, lit_choice, panel, panel_title, section, set, title, together, toggle,
};
pub use drag::{drag_field, turn_with_drag};
pub use file_row::{FileAction, FileRow};
pub use graph::{fill_to, legend, trace, waveform, Axis, HzLabels, Plot};
pub use keyboard::{keep_arrows, key_step, turn_with_keys};
pub use knob::{Knob, KNOB_SIZE};
pub use meters::{duck_meter, in_out_meters, level_meter, mix_bar, Falling, InOutMeters, InOutPeaks, Peak, FLOOR_DB};
pub use rows::{choices, knob_row, on_off, stepper};
pub use theme::{contrast, mix, Theme, AMBER, BLUE};
