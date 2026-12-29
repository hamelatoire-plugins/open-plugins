//! A bucket-brigade delay line, as in analogue choruses and vibratos (Open Bass Pedalboard's ADR 0041).
//!
//! The chip is a chain of capacitors that pass a sampled voltage along, one bucket per clock tick.
//! It has a fixed number of buckets, so its clock sets the delay, and a moving delay is a moving
//! clock. The input is low-passed first so the sampling doesn't alias, and the steps at the output
//! are smoothed by a second low-pass. The two filters give the brigade its darker top end.

use crate::{Biquad, Coeffs};

/// The anti-alias filter before the brigade, and the reconstruction filter after it, in Hz.
const ANTI_ALIAS_HZ: f32 = 9_000.0;
const RECONSTRUCTION_HZ: f32 = 7_000.0;

/// One channel's bucket brigade. Its buckets are allocated once, in `new`.
#[derive(Clone, Debug)]
pub struct BucketBrigade {
    sample_rate: f32,
    buckets: Vec<f32>,
    /// The next bucket to fill, which is also the oldest one.
    write: usize,
    /// The clock's phase, in ticks.
    phase: f32,
    /// The previous anti-aliased input, for the ticks between two samples.
    previous: f32,
    anti_alias: Biquad,
    reconstruction: Biquad,
}

impl BucketBrigade {
    /// A silent brigade. A chip has two stages to a bucket, so 512 buckets are a 1024-stage chip.
    pub fn new(sample_rate: f32, buckets: usize) -> Self {
        Self {
            sample_rate,
            buckets: vec![0.0; buckets.max(1)],
            write: 0,
            phase: 0.0,
            previous: 0.0,
            anti_alias: Biquad::new(Coeffs::lowpass(sample_rate, ANTI_ALIAS_HZ, 0.707)),
            reconstruction: Biquad::new(Coeffs::lowpass(sample_rate, RECONSTRUCTION_HZ, 0.707)),
        }
    }

    /// The clock's ticks in one sample, for a delay in ms.
    #[inline]
    fn ticks(&self, delay_ms: f32) -> f32 {
        self.buckets.len() as f32 / (delay_ms.max(0.1) * 0.001) / self.sample_rate
    }

    #[inline]
    fn fill(&mut self, x: f32) {
        self.buckets[self.write] = x;
        self.write += 1;
        if self.write == self.buckets.len() {
            self.write = 0;
        }
    }

    /// One sample in, the delayed sample out. Every tick within a sample takes that sample, so the
    /// delay moves in steps of about a sample. That suits a wet signal under a dry one, as in the
    /// pedalboard's chorus.
    #[inline]
    pub fn process(&mut self, x: f32, delay_ms: f32) -> f32 {
        let sampled = self.anti_alias.process(x);
        self.phase += self.ticks(delay_ms);
        while self.phase >= 1.0 {
            self.phase -= 1.0;
            self.fill(sampled);
        }
        self.reconstruction.process(self.buckets[self.write])
    }

    /// As `process`, with every tick at its own moment between two samples: it takes the input
    /// interpolated to that moment, and the output is the average of the steps within the sample.
    /// The delay moves smoothly, for a sound that is all wet.
    #[inline]
    pub fn process_smooth(&mut self, x: f32, delay_ms: f32) -> f32 {
        let sampled = self.anti_alias.process(x);
        let ticks = self.ticks(delay_ms);
        self.phase += ticks;
        let (mut sum, mut from) = (0.0, 0.0);
        while self.phase >= 1.0 {
            self.phase -= 1.0;
            // Where in the sample this tick falls, 0 to 1.
            let at = (1.0 - self.phase / ticks).max(from);
            sum += self.buckets[self.write] * (at - from);
            from = at;
            self.fill(self.previous + (sampled - self.previous) * at);
        }
        self.previous = sampled;
        self.reconstruction.process(sum + self.buckets[self.write] * (1.0 - from))
    }

    /// Fills the buckets with the recent past, so a brigade that starts in the middle of a sound
    /// plays at once. `past` gives the input from so many ms ago.
    pub fn prime(&mut self, delay_ms: f32, past: impl Fn(f32) -> f32) {
        self.reset();
        let buckets = self.buckets.len();
        for (i, bucket) in self.buckets.iter_mut().enumerate() {
            // The first is the oldest.
            *bucket = past(delay_ms * (buckets - 1 - i) as f32 / buckets as f32);
        }
        self.previous = past(0.0);
    }

    /// Empties the buckets and clears the filters.
    pub fn reset(&mut self) {
        self.buckets.fill(0.0);
        self.write = 0;
        self.phase = 0.0;
        self.previous = 0.0;
        self.anti_alias.reset();
        self.reconstruction.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    const SR: f32 = 48_000.0;

    fn sine(hz: f64, len: usize) -> Vec<f32> {
        (0..len).map(|i| (TAU * hz * i as f64 / SR as f64).sin() as f32).collect()
    }

    /// The level of `hz` in `x`, and of everything else.
    fn tone_and_rest(x: &[f32], hz: f64) -> (f64, f64) {
        let (mut re, mut im) = (0.0, 0.0);
        for (i, &v) in x.iter().enumerate() {
            let (s, c) = (TAU * hz * i as f64 / SR as f64).sin_cos();
            re += v as f64 * c;
            im += v as f64 * s;
        }
        let n = x.len() as f64;
        let tone = 2.0 * (re * re + im * im).sqrt() / n;
        let power = x.iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / n;
        (tone, (2.0 * power - tone * tone).max(0.0).sqrt())
    }

    #[test]
    fn the_clock_sets_the_delay() {
        for buckets in [512, 1024] {
            for delay_ms in [0.5f32, 5.0, 12.0, 40.0] {
                for smooth in [false, true] {
                    let mut b = BucketBrigade::new(SR, buckets);
                    let (mut energy, mut centre) = (0.0, 0.0);
                    for i in 0..6_000 {
                        let x = if i == 0 { 1.0 } else { 0.0 };
                        let y = if smooth { b.process_smooth(x, delay_ms) } else { b.process(x, delay_ms) };
                        energy += y * y;
                        centre += i as f32 * y * y;
                    }
                    // The filters add about two samples.
                    let late = centre / energy - delay_ms * 0.001 * SR;
                    assert!((0.0..4.0).contains(&late), "{buckets} buckets, {delay_ms} ms, smooth {smooth}: {late} samples late");
                }
            }
        }
    }

    #[test]
    fn the_mids_pass_and_the_top_rolls_off() {
        let level = |hz| {
            let mut b = BucketBrigade::new(SR, 1024);
            let y: Vec<f32> = sine(hz, 48_000).iter().map(|&x| b.process_smooth(x, 2.0)).collect();
            20.0 * tone_and_rest(&y[24_000..], hz).0.log10()
        };
        assert!(level(500.0).abs() < 0.1, "{}", level(500.0));
        assert!((-20.0..-8.0).contains(&level(10_000.0)), "{}", level(10_000.0));
    }

    #[test]
    fn a_moving_delay_is_smooth_in_the_smooth_brigade_and_steps_in_the_plain_one() {
        // A slow sweep only spreads a 500 Hz tone by a few Hz, so all that's far above it is error.
        let input = sine(500.0, 48_000);
        let error_db = |smooth: bool, delay_ms: f32| {
            let mut b = BucketBrigade::new(SR, 1024);
            let mut high = [Biquad::new(Coeffs::highpass(SR, 3_000.0, 0.707)); 3];
            let mut power = 0.0;
            for (i, &x) in input.iter().enumerate() {
                let moving = delay_ms * (1.0 + 0.3 * (TAU * 3.0 * i as f64 / SR as f64).sin() as f32);
                let y = if smooth { b.process_smooth(x, moving) } else { b.process(x, moving) };
                let e = high.iter_mut().fold(y, |y, f| f.process(y));
                if i >= 24_000 {
                    power += (e * e) as f64;
                }
            }
            10.0 * (power / 24_000.0 * 2.0).log10()
        };
        for delay_ms in [0.7, 2.0, 5.0, 25.0] {
            let (plain, smooth) = (error_db(false, delay_ms), error_db(true, delay_ms));
            assert!(smooth < plain - 6.0 && smooth < -55.0, "{delay_ms} ms: plain {plain} dB, smooth {smooth} dB");
        }
    }

    #[test]
    fn a_primed_brigade_plays_at_once() {
        let input = sine(300.0, 4_800);
        let mut whole = BucketBrigade::new(SR, 1024);
        let mut late = BucketBrigade::new(SR, 1024);
        for (i, &x) in input.iter().enumerate() {
            if i == 2_400 {
                late.prime(10.0, |ms| (TAU * 300.0 * (2_399.0 / SR as f64 - ms as f64 / 1000.0)).sin() as f32);
            }
            let a = whole.process_smooth(x, 10.0);
            if i >= 2_400 {
                let b = late.process_smooth(x, 10.0);
                // The filters need a moment to fill, and the past hasn't their sample or two of delay.
                assert!(i < 2_430 || (a - b).abs() < 0.08, "{i}: {a} and {b}");
            }
        }
    }

    #[test]
    fn silence_ends_in_exact_zeros() {
        let mut b = BucketBrigade::new(SR, 1024);
        b.process_smooth(1.0, 5.0);
        for _ in 0..20_000 {
            b.process_smooth(0.0, 5.0);
        }
        assert_eq!(b.process_smooth(0.0, 5.0), 0.0);
    }

    #[test]
    fn nothing_allocates() {
        let mut b = BucketBrigade::new(SR, 1024);
        nice_assert_no_alloc::assert_no_alloc(|| {
            b.prime(3.0, |ms| ms);
            for i in 0..2_000 {
                b.process(0.1, i as f32 * 0.02);
                b.process_smooth(0.1, i as f32 * 0.02);
            }
        });
    }
}
