//! The compressor's building blocks, the family's design (from Open Compressor), each
//! tested on its own:
//!
//! - [`detector`]: how loud the signal is, in decibels, and stereo linking.
//! - [`gain_computer`]: the static curve, from a level to the gain reduction it calls for.
//! - [`envelope`]: the attack and release that smooth the gain reduction over time.
//!
//! The flow is feed-forward and in the log domain: detector (dB) → link → gain computer →
//! envelope → gain applied to the audio.

pub mod envelope;

// The detector, the gain computer, the colour stage's shaper and the decibel conversions are the family's, in `crates/dynamics`.
pub use ::dynamics::{db_to_gain, detector, gain_computer, gain_to_db, shaper, FLOOR_DB};
