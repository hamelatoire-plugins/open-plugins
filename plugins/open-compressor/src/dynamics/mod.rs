//! The building blocks of the compressor, each in its own module so they can be tested, and
//! reused by other dynamics processors, on their own:
//!
//! - [`detector`]: how loud the sidechain is, in decibels (peak or RMS), and stereo linking.
//! - [`gain_computer`]: the static curve, from a level to the gain reduction it calls for.
//! - [`envelope`]: the attack and release that smooth the gain reduction over time.
//! - [`filter`]: the sidechain high-pass filter.
//! - [`delay`]: the lookahead delay of the audio.
//!
//! The signal flow is feed-forward and in the log domain (ADR 0003): sidechain → filter →
//! detector (dB) → link → gain computer → envelope → gain applied to the delayed audio.

pub mod delay;
pub mod envelope;
pub mod filter;

// The detector, the gain computer and the decibel conversions are the family's, in `crates/dynamics`.
pub use ::dynamics::{db_to_gain, detector, gain_computer, gain_to_db, FLOOR_DB};
