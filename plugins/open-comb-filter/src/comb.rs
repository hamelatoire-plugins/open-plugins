//! A feedback comb filter used as a resonator: a delay line whose length is one period of the
//! tuned note, fed back through a one-pole damping low-pass and a DC-blocking high-pass, so the
//! note's harmonics ring. See docs/design.md.

use std::f32::consts::PI;

/// The lowest frequency the resonator tunes to, in Hz. Every effect here tracks bass down to
/// 25 Hz, so the delay line must hold a full period of it.
pub const MIN_TUNE_HZ: f32 = 25.0;
/// The highest tuning, in Hz.
pub const MAX_TUNE_HZ: f32 = 2_000.0;
/// The most a feedback loop may hold, so it can't run away.
pub const MAX_FEEDBACK: f32 = 0.98;

/// The delay, in samples, of one period of `freq_hz` at `sample_rate`.
pub fn period_samples(freq_hz: f32, sample_rate: f32) -> f32 {
    sample_rate / freq_hz.clamp(MIN_TUNE_HZ, MAX_TUNE_HZ)
}

/// The frequency in Hz of a MIDI note, with `cents` added.
pub fn note_to_hz(note: f32, cents: f32) -> f32 {
    440.0 * 2f32.powf((note + cents / 100.0 - 69.0) / 12.0)
}

/// One channel of the resonator.
#[derive(Clone, Debug)]
pub struct Comb {
    buffer: Vec<f32>,
    write: usize,
    /// The delay in samples, fractional.
    delay: f32,
    damp_coeff: f32,
    damp_state: f32,
    dc_x1: f32,
    dc_y1: f32,
    dc_coeff: f32,
}

impl Comb {
    /// A resonator that can tune down to `MIN_TUNE_HZ` at `sample_rate`.
    pub fn new(sample_rate: f32) -> Self {
        // One extra sample for the interpolation's look-ahead.
        let len = period_samples(MIN_TUNE_HZ, sample_rate).ceil() as usize + 2;
        let dc_coeff = (-2.0 * PI * 20.0 / sample_rate).exp();
        let mut comb = Self {
            buffer: vec![0.0; len],
            write: 0,
            delay: period_samples(110.0, sample_rate),
            damp_coeff: 0.0,
            damp_state: 0.0,
            dc_x1: 0.0,
            dc_y1: 0.0,
            dc_coeff,
        };
        comb.set_damping(sample_rate, 8_000.0);
        comb
    }

    /// Set the loop's low-pass corner, in Hz.
    pub fn set_damping(&mut self, sample_rate: f32, cutoff_hz: f32) {
        self.damp_coeff = (-2.0 * PI * cutoff_hz.clamp(20.0, sample_rate * 0.45) / sample_rate).exp();
    }

    /// Tune the resonator so `freq_hz` rings. Frequencies outside the tuning range are clamped.
    pub fn set_frequency(&mut self, sample_rate: f32, freq_hz: f32) {
        let max = (self.buffer.len() - 2) as f32;
        self.delay = period_samples(freq_hz, sample_rate).clamp(1.0, max);
    }

    pub fn reset(&mut self) {
        self.buffer.iter_mut().for_each(|s| *s = 0.0);
        self.damp_state = 0.0;
        self.dc_x1 = 0.0;
        self.dc_y1 = 0.0;
    }

    /// Process one sample. `feedback` is the loop gain, from -MAX_FEEDBACK to MAX_FEEDBACK.
    /// Returns the resonator's output, normalised so its peak gain is near unity.
    #[inline]
    pub fn process(&mut self, input: f32, feedback: f32) -> f32 {
        let len = self.buffer.len();
        // Linear interpolation between the two samples around the fractional delay.
        let back = self.delay;
        let whole = back.floor() as usize;
        let frac = back - whole as f32;
        let a = self.buffer[(self.write + len - whole) % len];
        let b = self.buffer[(self.write + len - whole - 1) % len];
        let delayed = a + (b - a) * frac;

        // Damping low-pass in the loop: the high harmonics die away faster than the fundamental.
        self.damp_state = delayed + self.damp_coeff * (self.damp_state - delayed);
        // DC block in the loop so the feedback can't drift a bias into the sub-bass.
        let dc_in = self.damp_state;
        let dc_out = dc_in - self.dc_x1 + self.dc_coeff * self.dc_y1;
        self.dc_x1 = dc_in;
        self.dc_y1 = dc_out;

        let fb = feedback.clamp(-MAX_FEEDBACK, MAX_FEEDBACK);
        let written = input + fb * dc_out;
        self.buffer[self.write] = if written.is_finite() { written } else { 0.0 };
        self.write = (self.write + 1) % len;

        // The peak gain of a feedback comb is 1 / (1 - |fb|); normalise it out.
        let wet = self.buffer[(self.write + len - 1) % len];
        wet * (1.0 - fb.abs())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    #[test]
    fn e1_is_about_1165_samples() {
        let e1 = note_to_hz(28.0, 0.0);
        assert!((e1 - 41.2034).abs() < 0.01);
        assert!((period_samples(e1, SR) - 1165.0).abs() < 1.0);
    }

    #[test]
    fn the_buffer_holds_a_full_period_of_25_hz() {
        let comb = Comb::new(SR);
        assert!(comb.buffer.len() as f32 >= period_samples(MIN_TUNE_HZ, SR));
    }

    #[test]
    fn an_impulse_rings_at_the_tuned_period() {
        let mut comb = Comb::new(SR);
        comb.set_damping(SR, 20_000.0);
        comb.set_frequency(SR, 100.0);
        let period = 480usize;
        let mut out = Vec::new();
        for n in 0..(period * 4) {
            let x = if n == 0 { 1.0 } else { 0.0 };
            out.push(comb.process(x, 0.7));
        }
        // The first echo arrives one period after the impulse, and the next one a period after that.
        let at = |i: usize| out[i].abs();
        assert!(at(period) > 0.1, "first echo {}", at(period));
        assert!(at(2 * period) > at(period) * 0.5);
        assert!(at(period + period / 2) < at(period) * 0.2);
    }

    #[test]
    fn zero_feedback_passes_the_input_straight_through() {
        let mut comb = Comb::new(SR);
        comb.set_frequency(SR, 100.0);
        for x in [1.0, -0.5, 0.25] {
            assert_eq!(comb.process(x, 0.0), x);
        }
    }

    #[test]
    fn feedback_stays_finite_at_the_limit() {
        let mut comb = Comb::new(SR);
        comb.set_frequency(SR, 41.2);
        comb.set_damping(SR, 20_000.0);
        for n in 0..(SR as usize) {
            let x = if n < 100 { 1.0 } else { 0.0 };
            let y = comb.process(x, 5.0);
            assert!(y.is_finite());
            assert!(y.abs() < 10.0);
        }
    }

    #[test]
    fn out_of_range_frequencies_are_clamped() {
        let mut comb = Comb::new(SR);
        comb.set_frequency(SR, 1.0);
        assert!(comb.delay <= comb.buffer.len() as f32 - 2.0);
        comb.set_frequency(SR, 10_000.0);
        assert!(comb.delay >= 1.0);
    }
}
