//! The tuner's ears, for Open Guitar Tuner, Open Bass Pedalboard and Open NAM Player, and for Open
//! Pitch to MIDI and the shifters that follow a note.
//!
//! [`PitchDetector`] finds the pitch of one frame of samples, [`PitchTracker`] steadies its
//! readings, and [`Analyzer`] runs both on a stream. [`StretchFit`]
//! reads a held note finely, without the pull of a stiff string. They only read the samples. Everything is
//! allocated when it's built, so all of them can run on the audio thread.

pub mod analyzer;
pub mod pitch;
pub mod stretch_fit;

pub use analyzer::Analyzer;
pub use pitch::{Pitch, PitchDetector, PitchTracker};
pub use stretch_fit::StretchFit;

/// Makes `assert_no_alloc` see allocations. In a plugin, nice-plug installs it. A release build has none.
#[cfg(all(test, debug_assertions))]
#[global_allocator]
static ALLOCATOR: nice_assert_no_alloc::AllocDisabler = nice_assert_no_alloc::AllocDisabler;
