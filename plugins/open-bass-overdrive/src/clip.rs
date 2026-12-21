//! The amp drive's clipper, copied from the bass pedalboard's `pedals.rs` (ADR 0016 there).
//! The bass overdrive (ADR 0072 there) uses the same curve and its antiderivative, so a fix goes
//! in both places.

use crate::analogue::ln_cosh;

/// The bias in the overdrive's clipper: it makes the curve lopsided, so it adds even harmonics.
pub const DRIVE_BIAS: f32 = 0.15;

/// How hard the drive pushes the clipper, from 1x at 0 to 60x at 1.
pub fn drive_gain(drive: f32) -> f32 {
    60f32.powf(drive)
}

/// The biased clipper.
pub fn drive_curve(x: f32) -> f32 {
    (x + DRIVE_BIAS).tanh() - DRIVE_BIAS.tanh()
}

/// An antiderivative of `drive_curve` that is 0 at 0, for anti-aliasing (ADR 0025 there).
pub fn drive_antiderivative(x: f32) -> f32 {
    ln_cosh(x + DRIVE_BIAS) - ln_cosh(DRIVE_BIAS) - x * DRIVE_BIAS.tanh()
}
