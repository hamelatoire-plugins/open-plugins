//! The building blocks of each band's compressor, taken from Open Compressor, each in its own
//! module so they can be tested on their own:
//!
//! - [`detector`]: how loud a band is, in decibels (peak or RMS), and stereo linking.
//! - [`gain_computer`]: the static curve, from a level to the gain reduction it calls for.
//! - [`envelope`]: the attack and release that smooth the gain reduction over time.
//!
//! The signal flow is feed-forward and in the log domain: band → detector (dB) → link → gain
//! computer → envelope → gain applied to the band.

pub mod envelope;

// The detector, the gain computer and the decibel conversions are the family's, in `crates/dynamics`.
pub use ::dynamics::{db_to_gain, detector, gain_computer, gain_to_db, FLOOR_DB};
