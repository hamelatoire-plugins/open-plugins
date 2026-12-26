//! The signal sources: a sine, a logarithmic sweep, white noise and pink noise.
//!
//! Everything here is allocation-free and lock-free, so it runs in `process`.

use nice_plug::prelude::Enum;
use std::f32::consts::TAU;

pub const MIN_HZ: f32 = 20.0;
pub const MAX_HZ: f32 = 20_000.0;

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    #[name = "Sine"]
    Sine,
    #[name = "Sweep"]
    Sweep,
    #[name = "White"]
    White,
    #[name = "Pink"]
    Pink,
}

/// The state of every source. One per plugin; the two channels share it, so both get the same
/// tone and the same noise is not used twice.
pub struct Generator {
    sample_rate: f32,
    phase: f32,
    /// Position in the sweep, from 0 to 1.
    sweep_pos: f32,
    rng: u32,
    /// Paul Kellet's economy pink-noise filter state (Kellet, 2000).
    pink: [f32; 3],
}

impl Generator {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            phase: 0.0,
            sweep_pos: 0.0,
            rng: 0x2545_F491,
            pink: [0.0; 3],
        }
    }

    pub fn reset(&mut self) {
        self.phase = 0.0;
        self.sweep_pos = 0.0;
        self.pink = [0.0; 3];
    }

    /// Xorshift32, returning a value uniform in -1..1.
    fn white(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    /// The next sample at unit level. `freq_hz` sets the sine's pitch. `sweep_seconds` is how
    /// long one logarithmic sweep from `MIN_HZ` to `MAX_HZ` takes, and it restarts when done.
    pub fn next(&mut self, source: Source, freq_hz: f32, sweep_seconds: f32) -> f32 {
        match source {
            Source::Sine => {
                let freq = freq_hz.clamp(MIN_HZ, MAX_HZ);
                self.phase += freq / self.sample_rate;
                self.phase -= self.phase.floor();
                (self.phase * TAU).sin()
            }
            Source::Sweep => {
                let seconds = sweep_seconds.max(0.01);
                self.sweep_pos += 1.0 / (seconds * self.sample_rate);
                if self.sweep_pos >= 1.0 {
                    self.sweep_pos -= self.sweep_pos.floor();
                }
                // Exponential in position, so each octave takes the same time.
                let freq = MIN_HZ * (MAX_HZ / MIN_HZ).powf(self.sweep_pos);
                self.phase += freq / self.sample_rate;
                self.phase -= self.phase.floor();
                (self.phase * TAU).sin()
            }
            Source::White => self.white(),
            Source::Pink => {
                // Kellet's economy filter: three one-pole filters over white noise. Its
                // output is roughly -3 dB per octave, and scaled here to about unit peak.
                let w = self.white();
                self.pink[0] = 0.99765 * self.pink[0] + w * 0.099_046;
                self.pink[1] = 0.963 * self.pink[1] + w * 0.296_516_4;
                self.pink[2] = 0.57 * self.pink[2] + w * 1.052_69;
                let sum = self.pink[0] + self.pink[1] + self.pink[2] + w * 0.184_158_6;
                sum * 0.25
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn rms(samples: &[f32]) -> f32 {
        (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
    }

    /// Counts the zero crossings going up, which gives the frequency of a periodic signal.
    fn rising_crossings(samples: &[f32]) -> usize {
        samples
            .windows(2)
            .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
            .count()
    }

    #[test]
    fn sine_is_at_the_requested_pitch_and_unit_peak() {
        let mut g = Generator::new(SR);
        let samples: Vec<f32> = (0..SR as usize)
            .map(|_| g.next(Source::Sine, 100.0, 1.0))
            .collect();
        let peak = samples.iter().fold(0.0_f32, |m, s| m.max(s.abs()));
        assert!((peak - 1.0).abs() < 1e-3, "peak was {peak}");
        let crossings = rising_crossings(&samples);
        assert!((99..=101).contains(&crossings), "100 Hz gave {crossings}");
    }

    #[test]
    fn sine_is_clamped_to_the_audible_range() {
        let mut g = Generator::new(SR);
        // Far above 20 kHz it would alias; the clamp keeps it at MAX_HZ, which is below Nyquist.
        let samples: Vec<f32> = (0..SR as usize)
            .map(|_| g.next(Source::Sine, 90_000.0, 1.0))
            .collect();
        assert!(samples.iter().all(|s| s.is_finite() && s.abs() <= 1.0 + 1e-4));
    }

    #[test]
    fn sweep_rises_across_its_length_and_restarts() {
        let mut g = Generator::new(SR);
        let seconds = 2.0;
        let total = (seconds * SR) as usize;
        let samples: Vec<f32> = (0..total + SR as usize)
            .map(|_| g.next(Source::Sweep, 0.0, seconds))
            .collect();
        // The first quarter second is near 20 Hz, so it has few crossings, and the last quarter
        // second near the top has many. Then it restarts, so the second sweep starts slow again.
        let quarter = SR as usize / 4;
        let early = rising_crossings(&samples[..quarter]);
        let late = rising_crossings(&samples[total - quarter..total]);
        assert!(late > early * 10, "early {early}, late {late}");
        let restart = rising_crossings(&samples[total..total + quarter]);
        assert!(restart < late / 10, "restart {restart}, late {late}");
    }

    #[test]
    fn white_noise_is_uniform_and_centred() {
        let mut g = Generator::new(SR);
        let samples: Vec<f32> = (0..SR as usize)
            .map(|_| g.next(Source::White, 0.0, 1.0))
            .collect();
        let mean = samples.iter().sum::<f32>() / samples.len() as f32;
        assert!(mean.abs() < 0.01, "mean {mean}");
        assert!(samples.iter().all(|s| (-1.0..=1.0).contains(s)));
        // A uniform -1..1 has an RMS of 1/sqrt(3).
        assert!((rms(&samples) - 0.577).abs() < 0.01);
    }

    #[test]
    fn pink_noise_has_less_high_frequency_energy_than_white() {
        // A crude check: the first difference of white noise has about twice its RMS, but
        // pink noise's first difference is much smaller relative to its RMS.
        let mut g = Generator::new(SR);
        let pink: Vec<f32> = (0..SR as usize)
            .map(|_| g.next(Source::Pink, 0.0, 1.0))
            .collect();
        let mut w = Generator::new(SR);
        let white: Vec<f32> = (0..SR as usize)
            .map(|_| w.next(Source::White, 0.0, 1.0))
            .collect();
        let ratio = |s: &[f32]| {
            let diff: Vec<f32> = s.windows(2).map(|p| p[1] - p[0]).collect();
            rms(&diff) / rms(s)
        };
        assert!(ratio(&pink) < ratio(&white) * 0.5, "pink {} white {}", ratio(&pink), ratio(&white));
        assert!(pink.iter().all(|s| s.is_finite() && s.abs() < 4.0));
    }

    #[test]
    fn reset_restarts_the_sine_phase() {
        let mut a = Generator::new(SR);
        let first = a.next(Source::Sine, 440.0, 1.0);
        for _ in 0..1000 {
            a.next(Source::Sine, 440.0, 1.0);
        }
        a.reset();
        assert_eq!(a.next(Source::Sine, 440.0, 1.0), first);
    }
}
