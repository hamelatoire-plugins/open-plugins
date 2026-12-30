//! The small building blocks the reverbs share: a delay line, the diffusers' allpass, the low and
//! high cuts, and the gains that make a feedback loop decay in a given time. Used by Open Shimmer
//! Reverb and Open Spring Reverb. They began as Open Reverb's own `src/line.rs`.
//!
//! Nothing here allocates after construction.

pub mod measure;

use std::f32::consts::{FRAC_1_SQRT_2, PI, TAU};

/// Clears a value under 1e-20 (-400 dB), or one that isn't finite, so feedback tails and filter
/// states decay to exact silence and never into subnormals.
#[inline]
pub fn flush(x: f32) -> f32 {
    if x.abs() < 1e-20 || !x.is_finite() {
        0.0
    } else {
        x
    }
}

/// The dry and wet gains for a mix of 0 to 1: the dry stays at full level up to 50%, then fades
/// out, while the wet fades in up to 50%, then stays at full level. The family's mix law.
pub fn mix_gains(mix: f32) -> (f32, f32) {
    let mix = if mix.is_finite() { mix.clamp(0.0, 1.0) } else { 0.0 };
    ((2.0 * (1.0 - mix)).min(1.0), (2.0 * mix).min(1.0))
}

/// The gain that makes a loop of `samples` lose 60 dB in `decay_s` seconds, `10^(-3 d / T)`.
/// Below 1 for any positive time, so the loop always decays.
pub fn loop_gain(samples: f32, decay_s: f32, sample_rate: f32) -> f32 {
    10f32.powf(-3.0 * samples / (decay_s.max(1e-3) * sample_rate))
}

/// The pole `p` of the one-pole low-pass `y = (1 - p) x + p y[n-1]` whose gain is 1 at 0 Hz and
/// `ratio` (0 to 1) at `hz`. It falls all the way up, so in a loop it never adds gain.
pub fn damping_pole(ratio: f32, hz: f32, sample_rate: f32) -> f32 {
    let r = ratio.clamp(0.0, 1.0);
    if r >= 0.999_999 {
        return 0.0;
    }
    let w = (TAU * hz / sample_rate).min(PI * 0.9);
    // |H(w)|^2 = (1 - p)^2 / (1 - 2 p cos w + p^2) = r^2 is p^2 - 2 b p + 1 = 0.
    let r2 = r * r;
    let b = (1.0 - r2 * w.cos()) / (1.0 - r2);
    (b - (b * b - 1.0).max(0.0).sqrt()).clamp(0.0, 0.999)
}

/// A circular buffer whose length is a power of two, written one sample at a time.
#[derive(Clone, Debug)]
pub struct DelayLine {
    buffer: Vec<f32>,
    mask: usize,
    /// Where the newest sample is.
    write: usize,
}

impl DelayLine {
    /// A line that can be read up to `max_delay` samples back. Allocates.
    pub fn new(max_delay: usize) -> Self {
        // Hermite reads two samples further back than the delay's whole part, and one nearer.
        let len = (max_delay + 4).next_power_of_two();
        Self { buffer: vec![0.0; len], mask: len - 1, write: 0 }
    }

    /// The longest delay `read` accepts, in samples.
    pub fn max_delay(&self) -> f32 {
        (self.buffer.len() - 4) as f32
    }

    /// Clears the memory, as if the input had always been silent.
    pub fn reset(&mut self) {
        self.buffer.fill(0.0);
        self.write = 0;
    }

    /// Writes one sample, flushed.
    #[inline]
    pub fn push(&mut self, x: f32) {
        self.write = (self.write + 1) & self.mask;
        self.buffer[self.write] = flush(x);
    }

    /// The sample `back` whole samples before the newest one, read exactly.
    #[inline]
    pub fn tap(&self, back: usize) -> f32 {
        self.buffer[self.write.wrapping_sub(back) & self.mask]
    }

    /// The signal `delay` samples ago, where the newest sample is 0 samples ago, with 4-point
    /// Hermite interpolation. The delay is held to 1 sample or more, so it never needs a sample
    /// from the future. At a whole number of samples it returns that sample exactly.
    #[inline]
    pub fn read(&self, delay: f32) -> f32 {
        // Written so a NaN delay lands on 1 sample too.
        let delay = if delay >= 1.0 { delay.min(self.max_delay()) } else { 1.0 };
        let i = delay as usize;
        let t = delay - i as f32;
        hermite(self.tap(i - 1), self.tap(i), self.tap(i + 1), self.tap(i + 2), t)
    }
}

/// The 4-point, 3rd-order Hermite (Catmull-Rom) interpolation between `x0` (t = 0) and `x1` (t = 1).
#[inline]
pub fn hermite(xm1: f32, x0: f32, x1: f32, x2: f32, t: f32) -> f32 {
    let c1 = 0.5 * (x1 - xm1);
    let c2 = xm1 - 2.5 * x0 + 2.0 * x1 - 0.5 * x2;
    let c3 = 0.5 * (x2 - xm1) + 1.5 * (x0 - x1);
    ((c3 * t + c2) * t + c1) * t + x0
}

/// A Schroeder allpass: it smears a sound in time without colouring its spectrum.
#[derive(Clone, Debug)]
pub struct Allpass {
    line: DelayLine,
    /// The delay in whole samples, at least 1.
    delay: usize,
}

impl Allpass {
    /// An allpass of `delay` whole samples. Allocates.
    pub fn new(delay: usize) -> Self {
        Self { line: DelayLine::new(delay), delay: delay.max(1) }
    }

    /// Clears the memory, as if the input had always been silent.
    pub fn reset(&mut self) {
        self.line.reset();
    }

    /// `w[n] = x[n] + g w[n-D]`, `y[n] = w[n-D] - g w[n]`: flat magnitude for any |g| < 1.
    #[inline]
    pub fn process(&mut self, x: f32, g: f32) -> f32 {
        // Before the push the newest sample is w[n-1], so w[n-D] is D - 1 further back.
        let delayed = self.line.tap(self.delay - 1);
        let w = x + g * delayed;
        self.line.push(w);
        delayed - g * w
    }
}

/// A 12 dB per octave filter (a TPT state-variable filter), stable while its cutoff moves. It
/// passes nothing until `set` is called.
#[derive(Clone, Copy, Debug)]
pub struct Cut {
    k: f32,
    a1: f32,
    a2: f32,
    a3: f32,
    ic1: f32,
    ic2: f32,
    set_to: (f32, f32),
}

impl Default for Cut {
    fn default() -> Self {
        Self { k: 1.0, a1: 0.0, a2: 0.0, a3: 0.0, ic1: 0.0, ic2: 0.0, set_to: (0.0, 0.0) }
    }
}

impl Cut {
    /// Sets the cutoff in Hz, and the resonance: 0.707 is a Butterworth, flat up to the cutoff.
    /// Costs nothing when neither has changed.
    pub fn set(&mut self, cutoff_hz: f32, q: f32, sample_rate: f32) {
        if self.set_to == (cutoff_hz, q) {
            return;
        }
        self.set_to = (cutoff_hz, q);
        let g = (PI * cutoff_hz.clamp(1.0, sample_rate * 0.45) / sample_rate).tan();
        self.k = 1.0 / q.max(0.1);
        self.a1 = 1.0 / (1.0 + g * (g + self.k));
        self.a2 = g * self.a1;
        self.a3 = g * self.a2;
    }

    #[inline]
    fn tick(&mut self, x: f32) -> (f32, f32) {
        let v3 = x - self.ic2;
        let v1 = self.a1 * self.ic1 + self.a2 * v3;
        let v2 = self.ic2 + self.a2 * self.ic1 + self.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        // Cleared together: with one held at 0, the other would stop decaying. Written so a state
        // that isn't finite is cleared too.
        let size = self.ic1.abs() + self.ic2.abs();
        if !(1e-18..f32::INFINITY).contains(&size) {
            self.reset();
        }
        (v1, v2)
    }

    /// One sample with the highs above the cutoff taken out.
    #[inline]
    pub fn low_pass(&mut self, x: f32) -> f32 {
        self.tick(x).1
    }

    /// One sample with the lows below the cutoff taken out.
    #[inline]
    pub fn high_pass(&mut self, x: f32) -> f32 {
        let (v1, v2) = self.tick(x);
        x - self.k * v1 - v2
    }

    /// Clears the memory, as if the input had always been silent.
    pub fn reset(&mut self) {
        self.ic1 = 0.0;
        self.ic2 = 0.0;
    }
}

/// `N` cuts in a row, 12 dB per octave each, flat up to the cutoff (a Butterworth).
#[derive(Clone, Copy, Debug)]
pub struct SteepCut<const N: usize>([Cut; N]);

impl<const N: usize> Default for SteepCut<N> {
    fn default() -> Self {
        Self([Cut::default(); N])
    }
}

impl<const N: usize> SteepCut<N> {
    /// Sets the cutoff in Hz. Costs nothing when it hasn't changed.
    pub fn set(&mut self, cutoff_hz: f32, sample_rate: f32) {
        if self.0.first().is_some_and(|cut| cut.set_to.0 == cutoff_hz) {
            return;
        }
        for (i, cut) in self.0.iter_mut().enumerate() {
            // The Q of each pole pair of a Butterworth of order 2N.
            let q = if N == 1 { FRAC_1_SQRT_2 } else { 0.5 / (PI * (2 * i + 1) as f32 / (4 * N) as f32).cos() };
            cut.set(cutoff_hz, q, sample_rate);
        }
    }

    /// One sample with the highs above the cutoff taken out.
    #[inline]
    pub fn low_pass(&mut self, x: f32) -> f32 {
        self.0.iter_mut().fold(x, |x, cut| cut.low_pass(x))
    }

    /// One sample with the lows below the cutoff taken out.
    #[inline]
    pub fn high_pass(&mut self, x: f32) -> f32 {
        self.0.iter_mut().fold(x, |x, cut| cut.high_pass(x))
    }

    /// Clears the memory, as if the input had always been silent.
    pub fn reset(&mut self) {
        self.0.iter_mut().for_each(Cut::reset);
    }
}

/// How much a [`SteepCut`] of `N` cuts at `cutoff_hz` leaves of a steady sound at `hz`, in dB: as a
/// low-pass, then as a high-pass. For drawing its curve.
pub fn steep_cut_db<const N: usize>(cutoff_hz: f32, hz: f32, sample_rate: f32) -> (f32, f32) {
    // The filters warp frequencies as `tan` does, and are Butterworths on that scale.
    let warp = |hz: f32| (PI * hz.clamp(1.0, sample_rate * 0.499) / sample_rate).tan();
    let ratio = (warp(hz) / warp(cutoff_hz.min(sample_rate * 0.45))).powi(4 * N as i32);
    (-10.0 * (1.0 + ratio).log10(), -10.0 * (1.0 + 1.0 / ratio).log10())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    /// The level a filter passes a steady sine at, in dB.
    fn level_db(hz: f32, mut filter: impl FnMut(f32) -> f32) -> f32 {
        let mut power = 0.0f64;
        for i in 0..48_000 {
            let y = filter((TAU as f64 * hz as f64 * i as f64 / SR as f64).sin() as f32);
            if i >= 24_000 {
                power += (y * y) as f64;
            }
        }
        10.0 * (power / 12_000.0).log10() as f32
    }

    #[test]
    fn whole_delays_are_exact() {
        let mut line = DelayLine::new(100);
        for i in 0..200 {
            line.push(i as f32);
            for d in 1..50.min(i + 1) {
                assert_eq!(line.read(d as f32), (i - d) as f32);
            }
        }
    }

    #[test]
    fn fractional_delays_interpolate_a_ramp_exactly() {
        // Hermite reproduces straight lines exactly.
        let mut line = DelayLine::new(64);
        for i in 0..100 {
            line.push(i as f32 * 0.5);
        }
        for k in 0..40 {
            let d = 1.0 + k as f32 * 0.37;
            assert!((line.read(d) - (99.0 - d) * 0.5).abs() < 1e-4, "{d}");
        }
    }

    #[test]
    fn a_delay_out_of_range_is_held_to_the_buffer() {
        let mut line = DelayLine::new(16);
        line.push(1.0);
        for delay in [0.0, 1e9, f32::NAN, f32::INFINITY, -5.0] {
            assert!(line.read(delay).is_finite());
        }
    }

    #[test]
    fn the_allpass_delays_and_keeps_the_energy() {
        let (mut allpass, g) = (Allpass::new(10), 0.6);
        let out: Vec<f32> = (0..4_000).map(|i| allpass.process(if i == 0 { 1.0 } else { 0.0 }, g)).collect();
        // The impulse comes through at -g at once, then the echoes start D samples later.
        assert_eq!(out[0], -g);
        assert!(out[1..10].iter().all(|&y| y == 0.0));
        assert!((out[10] - (1.0 - g * g)).abs() < 1e-6);
        let energy: f32 = out.iter().map(|y| y * y).sum();
        assert!((energy - 1.0).abs() < 1e-4, "{energy}");
    }

    #[test]
    fn the_cuts_are_3_db_down_at_the_cutoff_and_as_steep_as_they_say() {
        fn check<const N: usize>() {
            for (hz, low, high) in [(1_000.0, -3.01, -3.01), (100.0, 0.0, -40.0 * N as f32), (8_000.0, -36.0 * N as f32, 0.0)] {
                let mut cut = SteepCut::<N>::default();
                cut.set(1_000.0, SR);
                let l = level_db(hz, |x| cut.low_pass(x));
                cut.reset();
                let h = level_db(hz, |x| cut.high_pass(x));
                // Where it cuts, at least that much, down to what 32 bits can measure.
                let ok = |got: f32, want: f32| if want < -20.0 { got < (want + 2.0).max(-100.0) } else { (got - want).abs() < 0.1 };
                assert!(ok(l, low) && ok(h, high), "{N} at {hz} Hz: {l} and {h} dB");
            }
        }
        check::<1>();
        check::<2>();
        check::<4>();
    }

    #[test]
    fn the_drawn_curve_is_what_the_cuts_do() {
        fn check<const N: usize>() {
            for (cutoff, hz) in [(1_000.0, 500.0), (1_000.0, 1_000.0), (1_000.0, 1_500.0), (9_000.0, 14_000.0), (200.0, 150.0)] {
                let mut cut = SteepCut::<N>::default();
                cut.set(cutoff, SR);
                let low = level_db(hz, |x| cut.low_pass(x));
                cut.reset();
                let high = level_db(hz, |x| cut.high_pass(x));
                let drawn = steep_cut_db::<N>(cutoff, hz, SR);
                assert!((drawn.0 - low).abs() < 0.2 && (drawn.1 - high).abs() < 0.2, "{cutoff} at {hz}: {drawn:?}, not {low}, {high}");
            }
        }
        check::<1>();
        check::<2>();
        check::<4>();
    }

    #[test]
    fn a_loop_gain_loses_60_db_in_the_decay_time() {
        for (samples, decay) in [(480.0, 0.2), (4_000.0, 3.0), (6_000.0, 20.0)] {
            let trips = decay * SR / samples;
            let db = 20.0 * loop_gain(samples, decay, SR).log10() * trips;
            assert!((db + 60.0).abs() < 0.1, "{db}");
        }
        assert!(loop_gain(1.0, 0.0, SR) < 1.0);
    }

    #[test]
    fn the_damping_pole_gives_the_ratio_asked_for() {
        for ratio in [0.1, 0.5, 0.9] {
            let p = damping_pole(ratio, 5_000.0, SR);
            let mut state = 0.0;
            let db = level_db(5_000.0, |x| {
                state = (1.0 - p) * x + p * state;
                state
            });
            assert!((db - 20.0 * ratio.log10()).abs() < 0.05, "{db}");
        }
        assert_eq!(damping_pole(1.0, 5_000.0, SR), 0.0);
    }

    #[test]
    fn every_state_decays_to_exact_silence() {
        let mut cut = SteepCut::<2>::default();
        cut.set(20.0, SR);
        let mut allpass = Allpass::new(7);
        for i in 0..2_000_000 {
            let y = allpass.process(cut.high_pass(if i < 100 { 1.0 } else { 0.0 }), 0.7);
            assert!(!y.is_subnormal(), "{i}");
        }
        assert_eq!(cut.high_pass(0.0), 0.0);
        assert_eq!(allpass.process(0.0, 0.7), 0.0);
    }

    #[test]
    fn processing_never_allocates() {
        let mut line = DelayLine::new(100);
        let mut allpass = Allpass::new(20);
        let mut cut = SteepCut::<4>::default();
        nice_assert_no_alloc::assert_no_alloc(|| {
            for i in 0..1_000 {
                cut.set(500.0 + i as f32, SR);
                line.push(allpass.process(cut.low_pass(1.0), 0.5));
                line.read(50.5);
            }
            line.reset();
            allpass.reset();
            cut.reset();
        });
    }
}
