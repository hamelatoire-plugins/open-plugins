//! The rumble filter: a Butterworth high-pass, 12 or 24 dB per octave (ADR 0001).
//!
//! It works in `f64`, unlike the shared `f32` filters: with the cutoff at 15 Hz and the sample
//! rate at 192 kHz, a biquad's coefficients differ from those of no filter by less than an `f32`
//! can hold. Nothing here allocates.

use std::f64::consts::{FRAC_1_SQRT_2, PI};

/// The Q of the one section of the 12 dB slope, and of the two of the 24 dB slope, which make a
/// Butterworth response.
const GENTLE_Q: f64 = FRAC_1_SQRT_2;
const STEEP_Q: [f64; 2] = [0.541_196_1, 1.306_563];

/// The cutoff as the filters take it, prewarped for the bilinear transform.
fn warped(hz: f32, sample_rate: f32) -> f64 {
    (PI * (hz as f64 / sample_rate as f64).clamp(1e-6, 0.45)).tan()
}

/// One second-order high-pass: a state-variable filter in trapezoidal form, which stays well
/// behaved while its cutoff moves.
#[derive(Clone, Copy, Debug, Default)]
struct Section {
    ic1: f64,
    ic2: f64,
}

impl Section {
    #[inline]
    fn process(&mut self, g: f64, q: f64, x: f64) -> f64 {
        let k = 1.0 / q;
        let a1 = 1.0 / (1.0 + g * (g + k));
        let v3 = x - self.ic2;
        let v1 = a1 * (self.ic1 + g * v3);
        let v2 = self.ic2 + g * v1;
        self.ic1 = flush(2.0 * v1 - self.ic1);
        self.ic2 = flush(2.0 * v2 - self.ic2);
        x - k * v1 - v2
    }
}

/// Zeroes a state too small to matter, long before it's a subnormal.
fn flush(x: f64) -> f64 {
    if x.abs() < 1e-30 {
        0.0
    } else {
        x
    }
}

/// The filter for up to two channels. Both slopes run, so the caller can fade between them.
#[derive(Clone, Debug)]
pub struct RumbleFilter {
    sample_rate: f32,
    hz: f32,
    g: f64,
    gentle: [Section; 2],
    steep: [[Section; 2]; 2],
}

impl RumbleFilter {
    pub fn new(sample_rate: f32, hz: f32) -> Self {
        Self { sample_rate, hz, g: warped(hz, sample_rate), gentle: Default::default(), steep: Default::default() }
    }

    /// Moves the cutoff, in Hz. Cheap when it doesn't change.
    pub fn set_hz(&mut self, hz: f32) {
        if hz != self.hz {
            self.hz = hz;
            self.g = warped(hz, self.sample_rate);
        }
    }

    /// Clears the memory, as if the input had always been silent.
    pub fn reset(&mut self) {
        self.gentle = Default::default();
        self.steep = Default::default();
    }

    /// Filters one sample of channel `c`. `steep` goes from 0 (12 dB per octave) to 1 (24 dB).
    #[inline]
    pub fn process(&mut self, c: usize, x: f32, steep: f32) -> f32 {
        let x = x as f64;
        let gentle = self.gentle[c].process(self.g, GENTLE_Q, x);
        let [first, second] = &mut self.steep[c];
        let steeper = second.process(self.g, STEEP_Q[1], first.process(self.g, STEEP_Q[0], x));
        (gentle + steep as f64 * (steeper - gentle)) as f32
    }
}

/// The filter's gain at `freq` in dB, for the window's curve. A Butterworth high-pass of order n
/// has the power response `W^2n / (1 + W^2n)`.
pub fn response_db(hz: f32, steep: bool, freq: f32, sample_rate: f32) -> f32 {
    let ratio = warped(freq, sample_rate) / warped(hz, sample_rate);
    let power = ratio.powi(if steep { 8 } else { 4 });
    (10.0 * (power / (1.0 + power)).max(1e-20).log10()) as f32
}
