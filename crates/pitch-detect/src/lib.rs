//! The tuner's ears, for Open Guitar Tuner, Open Bass Pedalboard and Open NAM Player.
//!
//! [`PitchDetector`] finds the pitch of one frame of samples, [`PitchTracker`] steadies its
//! readings, and [`Analyzer`] runs both on a stream. They only read the samples. Everything is
//! allocated when it's built, so all three can run on the audio thread.

pub mod analyzer;
pub mod pitch;

pub use analyzer::Analyzer;
pub use pitch::{Pitch, PitchDetector, PitchTracker};

/// Makes `assert_no_alloc` see allocations. In a plugin, nice-plug installs it.
#[cfg(test)]
#[global_allocator]
static ALLOCATOR: nice_assert_no_alloc::AllocDisabler = nice_assert_no_alloc::AllocDisabler;
