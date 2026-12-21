//! The engine: the input is split at a crossover, the lows pass dry, and the highs are
//! frequency shifted by a fixed number of Hz (ADR 0001).
//!
//! The split is a fourth-order Linkwitz-Riley pair (two cascaded second-order Butterworth
//! sections each for the low-pass and high-pass). Only the highs go through the Hilbert shifter
//! (`crate::hilbert`, ADR 0003), which is accurate from about 40 Hz up. The lows are summed back
//! unshifted. The two bands of a Linkwitz-Riley pair sum to an all-pass, not to the input, so
//! mix 0 is the input itself, not the sum of the bands.

use crate::hilbert::Hilbert;
use std::f64::consts::{FRAC_1_SQRT_2, TAU};

/// The crossover's range, in Hz. Its floor keeps the shifted band above the frequencies the
/// Hilbert network handles well, and below 60 Hz the lows always stay dry.
pub const MIN_CROSSOVER_HZ: f32 = 60.0;
pub const MAX_CROSSOVER_HZ: f32 = 400.0;
/// The coarse shift's range either way, in Hz, and the fine shift's.
pub const MAX_SHIFT_HZ: f32 = 500.0;
pub const MAX_FINE_HZ: f32 = 10.0;

/// Below this, a state is flushed to zero so silence never decays into denormals.
const TINY: f64 = 1e-20;

/// Per-sample settings, read from the parameters.
#[derive(Clone, Copy, Debug)]
pub struct SampleSettings {
    /// The coarse and fine shift added together, in Hz. Positive shifts the highs up.
    pub shift_hz: f32,
    /// The mix between the dry input (0) and the shifted highs (1).
    pub mix: f32,
    /// Linear output gain.
    pub output_gain: f32,
}

impl Default for SampleSettings {
    fn default() -> Self {
        Self { shift_hz: 0.0, mix: 1.0, output_gain: 1.0 }
    }
}

/// One second-order low-pass section (RBJ cookbook, Butterworth Q), in direct form I.
#[derive(Clone, Copy, Debug, Default)]
struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    x1: f64,
    x2: f64,
    y1: f64,
    y2: f64,
}

impl Biquad {
    fn low_pass(&mut self, hz: f64, sample_rate: f64) {
        let w0 = TAU * hz / sample_rate;
        let (sin, cos) = w0.sin_cos();
        let alpha = sin / (2.0 * FRAC_1_SQRT_2);
        let a0 = 1.0 + alpha;
        self.b0 = (1.0 - cos) / 2.0 / a0;
        self.b1 = (1.0 - cos) / a0;
        self.b2 = self.b0;
        self.a1 = -2.0 * cos / a0;
        self.a2 = (1.0 - alpha) / a0;
    }

    fn high_pass(&mut self, hz: f64, sample_rate: f64) {
        let w0 = TAU * hz / sample_rate;
        let (sin, cos) = w0.sin_cos();
        let alpha = sin / (2.0 * FRAC_1_SQRT_2);
        let a0 = 1.0 + alpha;
        self.b0 = (1.0 + cos) / 2.0 / a0;
        self.b1 = -(1.0 + cos) / a0;
        self.b2 = self.b0;
        self.a1 = -2.0 * cos / a0;
        self.a2 = (1.0 - alpha) / a0;
    }

    #[inline]
    fn process(&mut self, x: f64) -> f64 {
        let mut y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2 - self.a1 * self.y1 - self.a2 * self.y2;
        if y.abs() < TINY {
            y = 0.0;
        }
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Channel {
    /// Two cascaded sections each: the fourth-order Linkwitz-Riley low and high bands.
    low: [Biquad; 2],
    high: [Biquad; 2],
    hilbert: Hilbert,
}

pub struct Shifter {
    sample_rate: f64,
    crossover_hz: f32,
    channels: [Channel; 2],
    /// The shift's oscillator, in turns, kept in [0, 1).
    phase: f64,
}

impl Shifter {
    pub fn new(sample_rate: f32) -> Self {
        let mut s = Self {
            sample_rate: sample_rate as f64,
            crossover_hz: 0.0,
            channels: [Channel::default(); 2],
            phase: 0.0,
        };
        s.set_crossover(150.0);
        s
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate as f32
    }

    /// Sets the crossover, clamped to its range. Recomputes the filters, so call it once a block.
    pub fn set_crossover(&mut self, hz: f32) {
        let hz = hz.clamp(MIN_CROSSOVER_HZ, MAX_CROSSOVER_HZ);
        if hz == self.crossover_hz {
            return;
        }
        self.crossover_hz = hz;
        for channel in &mut self.channels {
            for section in &mut channel.low {
                section.low_pass(hz as f64, self.sample_rate);
            }
            for section in &mut channel.high {
                section.high_pass(hz as f64, self.sample_rate);
            }
        }
    }

    pub fn reset(&mut self) {
        let crossover = self.crossover_hz;
        self.channels = [Channel::default(); 2];
        self.phase = 0.0;
        self.crossover_hz = 0.0;
        self.set_crossover(crossover);
    }

    /// Processes one frame. `input` and `output` hold one sample per channel (one or two).
    /// Doesn't allocate.
    pub fn process(&mut self, s: &SampleSettings, input: &[f32], output: &mut [f32]) {
        // Keep the shift below the Nyquist limit, with margin for the Hilbert network.
        let limit = self.sample_rate as f32 * 0.45;
        let shift_hz = s.shift_hz.clamp(-limit, limit);
        self.phase = (self.phase + shift_hz as f64 / self.sample_rate).rem_euclid(1.0);
        let theta = TAU * self.phase;
        let (sin, cos) = theta.sin_cos();
        let mix = s.mix.clamp(0.0, 1.0) as f64;
        let gain = s.output_gain as f64;

        for (c, (x, out)) in input.iter().zip(output.iter_mut()).enumerate() {
            let channel = &mut self.channels[c.min(1)];
            // Non-finite input is silence, so a bad sample can't poison the filters.
            let x = if x.is_finite() { *x as f64 } else { 0.0 };
            let [lo1, lo2] = &mut channel.low;
            let low = lo2.process(lo1.process(x));
            let [hi1, hi2] = &mut channel.high;
            let high = hi2.process(hi1.process(x));
            // The highs' analytic signal, shifted up by the oscillator: the cosine and sine
            // terms add, so the sideband that goes down cancels (ADR 0003).
            let (i, q) = channel.hilbert.process(high as f32);
            let wet = i as f64 * cos + q as f64 * sin;
            // The lows, plus the highs at the mix between their unshifted and shifted versions.
            // Mix 0 is the input bit for bit: the bands aren't summed at all.
            let y = if mix == 0.0 { x } else { low + mix * wet + (1.0 - mix) * high };
            *out = (y * gain) as f32;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    /// The amplitude of the `hz` component of a mono signal, by a single-bin DFT over the
    /// whole signal (after the first half, which settles the filters).
    fn level_at(signal: &[f32], hz: f32) -> f32 {
        let start = signal.len() / 2;
        let (mut re, mut im, mut n) = (0.0f64, 0.0f64, 0usize);
        for (k, &x) in signal.iter().enumerate().skip(start) {
            let w = TAU * hz as f64 * k as f64 / SR as f64;
            re += x as f64 * w.cos();
            im += x as f64 * w.sin();
            n += 1;
        }
        (2.0 * (re * re + im * im).sqrt() / n as f64) as f32
    }

    fn sine(hz: f32, seconds: f32) -> Vec<f32> {
        (0..(SR * seconds) as usize).map(|k| (TAU * hz as f64 * k as f64 / SR as f64).sin() as f32).collect()
    }

    /// Runs a mono signal through the shifter with fixed settings.
    fn run(shifter: &mut Shifter, s: &SampleSettings, signal: &[f32]) -> Vec<f32> {
        let mut out = Vec::with_capacity(signal.len());
        let mut frame = [0.0f32; 1];
        for &x in signal {
            shifter.process(s, &[x], &mut frame);
            out.push(frame[0]);
        }
        out
    }

    fn engine(crossover_hz: f32) -> Shifter {
        let mut s = Shifter::new(SR);
        s.set_crossover(crossover_hz);
        s
    }

    #[test]
    fn mix_zero_is_bit_transparent() {
        let signal = sine(330.0, 0.2);
        let s = SampleSettings { shift_hz: 120.0, mix: 0.0, ..Default::default() };
        let out = run(&mut engine(150.0), &s, &signal);
        assert_eq!(out, signal);
    }

    #[test]
    fn the_highs_move_up_by_the_same_hz() {
        let signal = sine(1_000.0, 1.0);
        let s = SampleSettings { shift_hz: 100.0, ..Default::default() };
        let out = run(&mut engine(150.0), &s, &signal);
        let wanted = level_at(&out, 1_100.0);
        let image = level_at(&out, 900.0);
        let original = level_at(&out, 1_000.0);
        assert!(wanted > 0.9, "1100 Hz only {wanted}");
        assert!(original < 0.02, "1000 Hz left at {original}");
        assert!(20.0 * (wanted / image.max(1e-9)).log10() > 35.0, "image only {image}");
    }

    #[test]
    fn the_lows_below_the_crossover_stay_dry() {
        // A 50 Hz fundamental under a 150 Hz crossover: no 150 Hz sideband should appear,
        // and the fundamental should come through at its own level.
        let signal = sine(50.0, 1.0);
        let s = SampleSettings { shift_hz: 100.0, ..Default::default() };
        let out = run(&mut engine(150.0), &s, &signal);
        let fundamental = level_at(&out, 50.0);
        assert!(fundamental > 0.97, "50 Hz came out at {fundamental}");
        assert!(level_at(&out, 150.0) < 0.03, "a shifted sideband: {}", level_at(&out, 150.0));
    }

    #[test]
    fn a_note_well_above_the_crossover_is_shifted() {
        // A 220 Hz note, a 60 Hz crossover: the low-pass leaves the original at under 1%, and the
        // shifted note is there.
        let signal = sine(220.0, 1.0);
        let s = SampleSettings { shift_hz: 30.0, ..Default::default() };
        let out = run(&mut engine(60.0), &s, &signal);
        assert!(level_at(&out, 250.0) > 0.9, "250 Hz only {}", level_at(&out, 250.0));
        assert!(level_at(&out, 220.0) < 0.05, "220 Hz left at {}", level_at(&out, 220.0));
    }

    #[test]
    fn silence_stays_silent() {
        let out = run(&mut engine(150.0), &SampleSettings { shift_hz: 200.0, ..Default::default() }, &vec![0.0; 4096]);
        assert!(out.iter().all(|&y| y == 0.0));
    }

    #[test]
    fn non_finite_input_is_silence_and_output_is_finite() {
        let mut signal = sine(80.0, 0.1);
        signal[100] = f32::NAN;
        signal[200] = f32::INFINITY;
        let s = SampleSettings { shift_hz: -500.0, ..Default::default() };
        let out = run(&mut engine(400.0), &s, &signal);
        assert!(out.iter().all(|y| y.is_finite()));
    }

    #[test]
    fn stable_at_the_extremes() {
        for crossover in [MIN_CROSSOVER_HZ, MAX_CROSSOVER_HZ] {
            for shift in [-MAX_SHIFT_HZ - MAX_FINE_HZ, MAX_SHIFT_HZ + MAX_FINE_HZ] {
                let mut signal = sine(41.0, 2.0);
                for (k, x) in signal.iter_mut().enumerate() {
                    *x += ((k * 7919) % 2000) as f32 / 2000.0 - 0.5; // broadband hiss
                }
                let s = SampleSettings { shift_hz: shift, output_gain: 4.0, ..Default::default() };
                let out = run(&mut engine(crossover), &s, &signal);
                assert!(out.iter().all(|y| y.is_finite()), "{crossover} Hz, {shift} Hz");
            }
        }
    }

    #[test]
    fn the_crossover_is_clamped_to_its_range() {
        let mut s = engine(150.0);
        s.set_crossover(5.0);
        assert_eq!(s.crossover_hz, MIN_CROSSOVER_HZ);
        s.set_crossover(5_000.0);
        assert_eq!(s.crossover_hz, MAX_CROSSOVER_HZ);
    }

    #[test]
    fn processing_never_allocates() {
        let mut shifter = engine(150.0);
        let s = SampleSettings { shift_hz: 50.0, ..Default::default() };
        let input = [0.25f32, -0.25];
        let mut output = [0.0f32; 2];
        nice_assert_no_alloc::assert_no_alloc(|| {
            for _ in 0..256 {
                shifter.process(&s, &input, &mut output);
            }
        });
    }
}

