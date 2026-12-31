//! The building blocks of the compressor, each in its own module so they can be tested, and
//! reused by other dynamics processors, on their own:
//!
//! - [`detector`]: how loud the sidechain is, in decibels (peak or RMS), and stereo linking.
//! - [`gain_computer`]: the static curve, from a level to the gain reduction it calls for.
//! - [`envelope`]: the attack and release that smooth the gain reduction over time.
//! - [`feedback`]: the curve of a compressor that measures its output, for some characters.
//! - [`programme`]: the characters' attack and release, which depend on what came before.
//! - [`filter`]: the sidechain high-pass filter.
//! - [`delay`]: the lookahead delay of the audio.
//!
//! The clean compressor's signal flow is feed-forward and in the log domain (ADR 0003): sidechain → filter →
//! detector (dB) → link → gain computer → envelope → gain applied to the delayed audio.

pub mod delay;
pub mod envelope;
pub mod feedback;
pub mod filter;
pub mod programme;

// The detector, the gain computer, the saturation curve and the decibel conversions are the family's, in `crates/dynamics`.
pub use ::dynamics::{coefficient, db_to_gain, detector, gain_computer, gain_to_db, shaper, FLOOR_DB};
