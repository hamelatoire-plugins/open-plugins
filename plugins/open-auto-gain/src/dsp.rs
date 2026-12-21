//! The helpers auto gain needs from the pedalboard's `dsp.rs` (copied unchanged).

/// Flushes denormal and non-finite values to zero.
#[inline]
pub fn flush(x: f32) -> f32 {
    if x.abs() < 1e-20 || !x.is_finite() {
        0.0
    } else {
        x
    }
}

/// Converts decibels to a linear gain.
#[inline]
pub fn db_to_gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

/// The coefficient of a one-pole smoother with the given time constant in seconds.
pub fn one_pole(sample_rate: f32, seconds: f32) -> f32 {
    1.0 - (-1.0 / (seconds.max(1e-5) * sample_rate)).exp()
}
