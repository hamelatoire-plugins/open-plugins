//! The JFET stage of an analogue phaser: a first-order all-pass whose input saturates (ADR 0033).

use crate::flush;

/// How hard a stage's input is pushed into its curve, and the bias that makes the curve lopsided,
/// so it adds even harmonics as well as odd ones.
const DRIVE: f32 = 2.0;
const BIAS: f32 = 0.1;
/// The drive of the feedback path.
const FEEDBACK_DRIVE: f32 = 2.0;

/// The curve of a phaser's JFET stages, with its constants worked out once.
#[derive(Clone, Copy, Debug)]
pub struct Jfet {
    /// `tanh(DRIVE * BIAS)`: what the bias alone gives, taken off so silence stays silent.
    rest: f32,
    /// The curve's slope at zero, divided out so quiet signals pass as through an ideal stage.
    slope: f32,
}

impl Default for Jfet {
    fn default() -> Self {
        let rest = (DRIVE * BIAS).tanh();
        Self { rest, slope: DRIVE * (1.0 - rest * rest) }
    }
}

impl Jfet {
    #[inline]
    fn saturate(&self, u: f32) -> f32 {
        ((DRIVE * (u + BIAS)).tanh() - self.rest) / self.slope
    }

    /// One sample through one stage, a trapezoidal integrator whose state is `state`. `big_g` is
    /// `g / (1 + g)` for `g = tan(pi * corner / sample_rate)`.
    ///
    /// The lopsided curve leaves a small constant offset on a loud signal, which adds up over
    /// stages, so a caller with many of them takes it off.
    #[inline]
    pub fn all_pass(&self, x: f32, state: &mut f32, big_g: f32) -> f32 {
        let v = big_g * self.saturate(x - *state);
        let lp = v + *state;
        *state = flush(lp + v);
        flush(2.0 * lp - x)
    }

    /// The feedback signal, rounded off so that a loud note in the loop can't build up. It never
    /// passes 0.5 either way, and quiet signals pass at unity.
    #[inline]
    pub fn feedback(x: f32) -> f32 {
        (FEEDBACK_DRIVE * x).tanh() / FEEDBACK_DRIVE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quiet_signal_goes_through_an_ideal_all_pass() {
        let jfet = Jfet::default();
        let (mut state, mut ideal) = (0.0, 0.0f32);
        for i in 0..5_000 {
            let x = 1e-3 * (i as f32 * 0.05).sin();
            let v = 0.1 * (x - ideal);
            let lp = v + ideal;
            ideal = lp + v;
            let y = jfet.all_pass(x, &mut state, 0.1);
            assert!((y - (2.0 * lp - x)).abs() < 1e-5, "sample {i}: {y}");
        }
    }

    #[test]
    fn the_feedback_is_transparent_when_quiet_and_never_passes_a_half() {
        assert!((Jfet::feedback(0.01) / 0.01 - 1.0).abs() < 1e-3);
        for i in -100..=100 {
            assert!(Jfet::feedback(i as f32).abs() <= 0.5);
        }
    }

    #[test]
    fn silence_stays_silent() {
        let mut state = 0.0;
        assert_eq!(Jfet::default().all_pass(0.0, &mut state, 0.5), 0.0);
        assert_eq!(state, 0.0);
    }
}
