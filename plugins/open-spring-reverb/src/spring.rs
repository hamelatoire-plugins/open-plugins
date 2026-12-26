//! The spring engine (ADR 0001). This is the skeleton: the wet path is only the low cut and the
//! high cut, with no springs yet. The dispersive chain and the drip stage land in the next pull
//! request, behind this same `process` signature.

use std::f32::consts::TAU;

pub const MAX_CHANNELS: usize = 2;

/// Clears a filter state under 1e-20 (-400 dB), so it decays to exact silence and never into
/// subnormals.
fn flush(x: f32) -> f32 {
    if x.abs() < 1e-20 {
        0.0
    } else {
        x
    }
}

pub struct Spring {
    sample_rate: f32,
    /// One-pole low-pass state for the high-pass (low cut) and the low-pass (high cut), per channel.
    low_state: [f32; MAX_CHANNELS],
    high_state: [f32; MAX_CHANNELS],
}

impl Spring {
    pub fn new(sample_rate: f32) -> Self {
        Self { sample_rate, low_state: [0.0; MAX_CHANNELS], high_state: [0.0; MAX_CHANNELS] }
    }

    pub fn reset(&mut self) {
        self.low_state = [0.0; MAX_CHANNELS];
        self.high_state = [0.0; MAX_CHANNELS];
    }

    fn coeff(&self, hz: f32) -> f32 {
        1.0 - (-TAU * hz.clamp(1.0, 0.45 * self.sample_rate) / self.sample_rate).exp()
    }

    /// Runs one frame of the wet signal. Never allocates; non-finite input is treated as silence.
    pub fn process(&mut self, low_cut_hz: f32, high_cut_hz: f32, input: &[f32]) -> [f32; MAX_CHANNELS] {
        let a_low = self.coeff(low_cut_hz);
        let a_high = self.coeff(high_cut_hz);
        let mut out = [0.0; MAX_CHANNELS];
        for (c, &x) in input.iter().enumerate().take(MAX_CHANNELS) {
            let x = if x.is_finite() { x } else { 0.0 };
            self.low_state[c] = flush(self.low_state[c] + a_low * (x - self.low_state[c]));
            let highpassed = x - self.low_state[c];
            self.high_state[c] = flush(self.high_state[c] + a_high * (highpassed - self.high_state[c]));
            out[c] = if self.high_state[c].is_finite() { self.high_state[c] } else { 0.0 };
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_is_finite_for_extreme_input() {
        let mut s = Spring::new(48_000.0);
        for _ in 0..10_000 {
            let out = s.process(20.0, 20_000.0, &[f32::NAN, 1.0e30]);
            assert!(out.iter().all(|v| v.is_finite()));
        }
    }
}
