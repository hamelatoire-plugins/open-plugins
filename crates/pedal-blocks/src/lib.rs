//! The small building blocks the pedals share: filters, a delay line, anti-aliased clipping, 2x
//! oversampling, a note tracker, a photocell, a phaser's JFET stage, a bucket-brigade delay, a bypass
//! fade and the tail that rings on after it, and a whole plugin's bypass with such a tail. Used by Open Bass Pedalboard, the plugins that began as its pedals (Open
//! Amp Drive, Open Octaver and Open Cabinet Simulator), Open Low-End Tools, Open Tremolo, Open Phaser,
//! Open Vibrato, Open Delay, Open Reverb (the bypass) and `crates/di-preamp`. ADR numbers in this crate are Open Bass Pedalboard's.
//!
//! Nothing here allocates after construction.

mod brigade;
mod bypass;
mod jfet;
mod oversampling;
mod photocell;

pub use brigade::BucketBrigade;
pub use bypass::{Bypass, Pass, BYPASS_FADE_MS, TAIL_FADE_MS};
pub use jfet::Jfet;
pub use oversampling::{Aligned, Oversampler, OVERSAMPLE_LATENCY};
pub use photocell::{Photocell, PHOTOCELL_ATTACK_S, PHOTOCELL_RELEASE_S};

use std::f32::consts::LN_2;
use std::f64::consts::PI;

/// Flushes values too small to matter, so filters never run on denormals.
#[inline]
pub fn flush(x: f32) -> f32 {
    if x.abs() < 1e-20 || !x.is_finite() {
        0.0
    } else {
        x
    }
}

/// A level in dB as a gain.
pub fn db_to_gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

/// Biquad coefficients from the RBJ cookbook, normalised so a0 is 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coeffs {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
}

impl Coeffs {
    /// Passes the sound through unchanged.
    pub const PASS: Coeffs = Coeffs { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0 };

    fn normalise(b0: f64, b1: f64, b2: f64, a0: f64, a1: f64, a2: f64) -> Self {
        Self { b0: (b0 / a0) as f32, b1: (b1 / a0) as f32, b2: (b2 / a0) as f32, a1: (a1 / a0) as f32, a2: (a2 / a0) as f32 }
    }

    fn parts(sample_rate: f32, freq: f32, q: f32) -> (f64, f64, f64) {
        let freq = (freq as f64).clamp(10.0, sample_rate as f64 * 0.45);
        let w = 2.0 * PI * freq / sample_rate as f64;
        (w.cos(), w.sin(), w.sin() / (2.0 * q as f64))
    }

    /// The filter's gain at `freq`, in dB, for drawing its response.
    pub fn magnitude_db(&self, sample_rate: f32, freq: f32) -> f32 {
        let w = 2.0 * PI * freq as f64 / sample_rate as f64;
        let (c1, s1, c2, s2) = (w.cos(), w.sin(), (2.0 * w).cos(), (2.0 * w).sin());
        let (b0, b1, b2, a1, a2) = (self.b0 as f64, self.b1 as f64, self.b2 as f64, self.a1 as f64, self.a2 as f64);
        let num = (b0 + b1 * c1 + b2 * c2).powi(2) + (b1 * s1 + b2 * s2).powi(2);
        let den = (1.0 + a1 * c1 + a2 * c2).powi(2) + (a1 * s1 + a2 * s2).powi(2);
        (10.0 * (num / den).log10()) as f32
    }

    /// A second-order low-pass at `freq` Hz.
    pub fn lowpass(sample_rate: f32, freq: f32, q: f32) -> Self {
        let (c, _, alpha) = Self::parts(sample_rate, freq, q);
        let s = (1.0 - c) / 2.0;
        Self::normalise(s, 2.0 * s, s, 1.0 + alpha, -2.0 * c, 1.0 - alpha)
    }

    /// A second-order high-pass at `freq` Hz.
    pub fn highpass(sample_rate: f32, freq: f32, q: f32) -> Self {
        let (c, _, alpha) = Self::parts(sample_rate, freq, q);
        let s = (1.0 + c) / 2.0;
        Self::normalise(s, -2.0 * s, s, 1.0 + alpha, -2.0 * c, 1.0 - alpha)
    }

    /// A true notch: zero gain at `freq`, and the bass beside it untouched (ADR 0039).
    pub fn notch(sample_rate: f32, freq: f32, q: f32) -> Self {
        let (c, _, alpha) = Self::parts(sample_rate, freq, q);
        Self::normalise(1.0, -2.0 * c, 1.0, 1.0 + alpha, -2.0 * c, 1.0 - alpha)
    }

    /// A bell of `gain_db` at `freq` Hz.
    pub fn peaking(sample_rate: f32, freq: f32, q: f32, gain_db: f32) -> Self {
        let (c, _, alpha) = Self::parts(sample_rate, freq, q);
        let a = 10f64.powf(gain_db as f64 / 40.0);
        Self::normalise(1.0 + alpha * a, -2.0 * c, 1.0 - alpha * a, 1.0 + alpha / a, -2.0 * c, 1.0 - alpha / a)
    }

    /// A shelf of `gain_db` below `freq` Hz.
    pub fn low_shelf(sample_rate: f32, freq: f32, gain_db: f32) -> Self {
        let (c, s, _) = Self::parts(sample_rate, freq, 0.707);
        let a = 10f64.powf(gain_db as f64 / 40.0);
        let beta = 2.0 * a.sqrt() * (s / (2.0 * 0.707));
        Self::normalise(
            a * ((a + 1.0) - (a - 1.0) * c + beta),
            2.0 * a * ((a - 1.0) - (a + 1.0) * c),
            a * ((a + 1.0) - (a - 1.0) * c - beta),
            (a + 1.0) + (a - 1.0) * c + beta,
            -2.0 * ((a - 1.0) + (a + 1.0) * c),
            (a + 1.0) + (a - 1.0) * c - beta,
        )
    }

    /// A shelf of `gain_db` above `freq` Hz.
    pub fn high_shelf(sample_rate: f32, freq: f32, gain_db: f32) -> Self {
        let (c, s, _) = Self::parts(sample_rate, freq, 0.707);
        let a = 10f64.powf(gain_db as f64 / 40.0);
        let beta = 2.0 * a.sqrt() * (s / (2.0 * 0.707));
        Self::normalise(
            a * ((a + 1.0) + (a - 1.0) * c + beta),
            -2.0 * a * ((a - 1.0) + (a + 1.0) * c),
            a * ((a + 1.0) + (a - 1.0) * c - beta),
            (a + 1.0) - (a - 1.0) * c + beta,
            2.0 * ((a - 1.0) - (a + 1.0) * c),
            (a + 1.0) - (a - 1.0) * c - beta,
        )
    }
}

/// A biquad in transposed direct form II.
#[derive(Clone, Copy, Debug)]
pub struct Biquad {
    c: Coeffs,
    z1: f32,
    z2: f32,
}

impl Biquad {
    /// A biquad with nothing in its memory.
    pub fn new(c: Coeffs) -> Self {
        Self { c, z1: 0.0, z2: 0.0 }
    }

    /// Changes the response and keeps the state, so a moving knob doesn't click.
    pub fn set(&mut self, c: Coeffs) {
        self.c = c;
    }

    /// Clears the memory, as if the input had always been silent.
    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    /// Filters one sample.
    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let c = &self.c;
        let y = c.b0 * x + self.z1;
        self.z1 = flush(c.b1 * x - c.a1 * y + self.z2);
        self.z2 = flush(c.b2 * x - c.a2 * y);
        y
    }
}

/// A one-pole smoother with a time constant in seconds.
pub fn one_pole(sample_rate: f32, seconds: f32) -> f32 {
    1.0 - (-1.0 / (seconds.max(1e-5) * sample_rate)).exp()
}

/// A state-variable filter (Cytomic's trapezoidal form), stable while the cutoff moves.
#[derive(Clone, Copy, Debug, Default)]
pub struct Svf {
    ic1: f32,
    ic2: f32,
}

impl Svf {
    /// Clears the memory, as if the input had always been silent.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// The band-pass output for a centre `freq` and resonance `q`, scaled to a peak gain of 1.
    #[inline]
    pub fn bandpass(&mut self, x: f32, sample_rate: f32, freq: f32, q: f32) -> f32 {
        let g = (std::f32::consts::PI * freq.clamp(10.0, sample_rate * 0.45) / sample_rate).tan();
        let k = 1.0 / q.max(0.1);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let v3 = x - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + a2 * self.ic1 + a3 * v3;
        self.ic1 = flush(2.0 * v1 - self.ic1);
        self.ic2 = flush(2.0 * v2 - self.ic2);
        v1 * k
    }

    /// The low-pass output, for a cutoff `freq` and resonance `q`.
    #[inline]
    pub fn lowpass(&mut self, x: f32, sample_rate: f32, freq: f32, q: f32) -> f32 {
        let g = (std::f32::consts::PI * freq.clamp(10.0, sample_rate * 0.45) / sample_rate).tan();
        let k = 1.0 / q.max(0.1);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let v3 = x - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + a2 * self.ic1 + a3 * v3;
        self.ic1 = flush(2.0 * v1 - self.ic1);
        self.ic2 = flush(2.0 * v2 - self.ic2);
        v2
    }
}

/// A state-variable filter that returns its low-pass and band-pass outputs together, from one
/// pass (ADR 0037). The band-pass has a peak gain of 1, as `Svf::bandpass`; the low-pass has a
/// DC gain of 1 and peaks at the resonance Q.
#[derive(Clone, Copy, Debug, Default)]
pub struct Svf2 {
    ic1: f32,
    ic2: f32,
}

impl Svf2 {
    /// Clears the memory, as if the input had always been silent.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Returns `(low_pass, band_pass)` for a centre `freq` and resonance `q`.
    #[inline]
    pub fn tick(&mut self, x: f32, sample_rate: f32, freq: f32, q: f32) -> (f32, f32) {
        let g = (std::f32::consts::PI * freq.clamp(10.0, sample_rate * 0.45) / sample_rate).tan();
        let k = 1.0 / q.max(0.1);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let v3 = x - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + a2 * self.ic1 + a3 * v3;
        self.ic1 = flush(2.0 * v1 - self.ic1);
        self.ic2 = flush(2.0 * v2 - self.ic2);
        (v2, v1 * k)
    }
}

/// A circular delay line with linear interpolation, sized once.
pub struct DelayLine {
    buffer: Vec<f32>,
    write: usize,
}

impl DelayLine {
    /// A line that reads back up to about `max_samples`. Allocates, so call it off the audio thread.
    pub fn new(max_samples: usize) -> Self {
        Self { buffer: vec![0.0; max_samples.max(4)], write: 0 }
    }

    /// Clears the memory, as if the input had always been silent.
    pub fn reset(&mut self) {
        self.buffer.fill(0.0);
        self.write = 0;
    }

    /// The longest delay it reads, in samples.
    pub fn max_delay(&self) -> f32 {
        (self.buffer.len() - 2) as f32
    }

    /// Writes one sample.
    #[inline]
    pub fn push(&mut self, x: f32) {
        self.buffer[self.write] = x;
        self.write += 1;
        if self.write == self.buffer.len() {
            self.write = 0;
        }
    }

    /// The input from `delay` samples ago, counting the last pushed sample as one sample ago.
    #[inline]
    pub fn read(&self, delay: f32) -> f32 {
        let len = self.buffer.len();
        let delay = delay.clamp(1.0, self.max_delay());
        let whole = delay as usize;
        let frac = delay - whole as f32;
        let at = |n: usize| self.buffer[(self.write + len - n) % len];
        at(whole) * (1.0 - frac) + at(whole + 1) * frac
    }

    /// Like `read`, with 4-point Hermite interpolation: the top end stays steady as the delay moves (ADR 0038).
    #[inline]
    pub fn read_hermite(&self, delay: f32) -> f32 {
        let len = self.buffer.len();
        let delay = delay.clamp(2.0, self.max_delay() - 1.0);
        let whole = delay as usize;
        let t = delay - whole as f32;
        let at = |n: usize| self.buffer[(self.write + len - n) % len];
        let (xm1, x0, x1, x2) = (at(whole - 1), at(whole), at(whole + 1), at(whole + 2));
        let c1 = 0.5 * (x1 - xm1);
        let c2 = xm1 - 2.5 * x0 + 2.0 * x1 - 0.5 * x2;
        let c3 = 0.5 * (x2 - xm1) + 1.5 * (x0 - x1);
        ((c3 * t + c2) * t + c1) * t + x0
    }
}

/// A 0 to 1 fade that follows a pedal's footswitch, so switching never clicks.
#[derive(Clone, Copy, Debug)]
pub struct Fade {
    value: f32,
    target: f32,
    step: f32,
}

impl Fade {
    /// A fade already at rest, on or off. It takes 10 ms from one to the other.
    pub fn new(on: bool, sample_rate: f32) -> Self {
        let v = if on { 1.0 } else { 0.0 };
        Self { value: v, target: v, step: 1.0 / (0.01 * sample_rate) }
    }

    /// Heads for on or off.
    pub fn set(&mut self, on: bool) {
        self.target = if on { 1.0 } else { 0.0 };
    }

    /// True while the pedal is fully off, so its processing can be skipped.
    pub fn off(&self) -> bool {
        self.value == 0.0 && self.target == 0.0
    }

    /// True when the footswitch is on (the fade is heading for full level).
    pub fn wants_on(&self) -> bool {
        self.target == 1.0
    }

    /// Moves one sample and returns the level, from 0 to 1.
    #[inline]
    #[allow(clippy::should_implement_trait)] // It never ends, so it isn't an iterator.
    pub fn next(&mut self) -> f32 {
        if self.value < self.target {
            self.value = (self.value + self.step).min(self.target);
        } else if self.value > self.target {
            self.value = (self.value - self.step).max(self.target);
        }
        self.value
    }
}

/// The gain into a drive pedal's clipper for a Drive setting from 0 to 1: 1 to 60 times.
pub fn drive_gain(drive: f32) -> f32 {
    60f32.powf(drive)
}

/// Below this change in input between two samples, the antiderivative's slope is undefined, so
/// the clipper is evaluated at the midpoint instead.
const ADAA_EPS: f32 = 1e-3;

/// `ln(cosh(v))`, computed without overflow: `|v| + ln(1 + e^(-2|v|)) - ln 2`.
#[inline]
pub fn ln_cosh(v: f32) -> f32 {
    let a = v.abs();
    a + (-2.0 * a).exp().ln_1p() - LN_2
}

/// First-order antiderivative anti-aliasing for a memoryless clipper `y = curve(x)`, where
/// `anti` is an antiderivative of `curve` with `anti(0) = 0` (ADR 0025). The output is the clipper's
/// average over the step from the previous input to this one, which removes most of the harmonics
/// that would otherwise fold back below the Nyquist frequency as harsh, inharmonic grit. There's no
/// oversampling, so there's no delay.
#[derive(Clone, Copy, Debug, Default)]
pub struct Adaa {
    x1: f32,
    f1: f32,
}

impl Adaa {
    /// Clips one sample.
    #[inline]
    pub fn process(&mut self, x: f32, curve: impl Fn(f32) -> f32, anti: impl Fn(f32) -> f32) -> f32 {
        let dx = x - self.x1;
        let f0 = anti(x);
        let y = if dx.abs() < ADAA_EPS { curve(0.5 * (x + self.x1)) } else { (f0 - self.f1) / dx };
        self.x1 = x;
        self.f1 = f0;
        y
    }

    /// Moves on to another clipper, whose antiderivative is `anti`. Without this, the next sample
    /// divides the gap between the two antiderivatives by one step of the input, which can be a
    /// spike.
    pub fn change_curve(&mut self, anti: impl Fn(f32) -> f32) {
        self.f1 = anti(self.x1);
    }

    /// Clears the memory, as if the input had always been silent.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// The octaver's note tracker (ADR 0030): where each cycle of a bass note begins. It listens below
/// 260 Hz for upward crossings, and ignores one that comes within 0.6 of the tracked period of the
/// last, so a pick click or a second harmonic isn't a cycle, and a chord is its lowest note.
#[derive(Clone, Copy, Debug)]
pub struct NoteTracker {
    /// The 260 Hz low-pass, twice.
    pre: [Biquad; 2],
    positive: bool,
    floor: f32,
    /// Samples so far, and the sample of the last crossing seen and of the last one accepted.
    n: u64,
    seen: u64,
    last: u64,
    /// The tracked period in samples, 0 until two crossings have been accepted.
    period: f32,
}

impl NoteTracker {
    /// The dead time after an upward crossing, as a fraction of the tracked period.
    const LOCK: f32 = 0.6;

    /// A tracker that has heard nothing yet.
    pub fn new(sample_rate: f32) -> Self {
        let pre = Biquad::new(Coeffs::lowpass(sample_rate, 260.0, 0.707));
        Self { pre: [pre, pre], positive: false, floor: 0.0, n: 0, seen: 0, last: 0, period: 0.0 }
    }

    /// Clears the memory, as if the input had always been silent.
    pub fn reset(&mut self) {
        for b in &mut self.pre {
            b.reset();
        }
        *self = Self { pre: self.pre, positive: false, floor: 0.0, n: 0, seen: 0, last: 0, period: 0.0 };
    }

    /// Forgets the period and keeps listening, so the next crossing is accepted whenever it comes.
    /// Without it, a leap up of more than about nine semitones is taken for harmonics of the old
    /// note. The octavers don't call it, so they keep the sound they had.
    pub fn restart(&mut self) {
        self.last = 0;
        self.period = 0.0;
    }

    /// Whether an upward crossing at the current sample is accepted, and if so updates the
    /// period. A note that has stopped for more than two periods starts the tracker again.
    fn accept_crossing(&mut self) -> bool {
        let since_seen = (self.n - self.seen) as f32;
        self.seen = self.n;
        if self.period > 0.0 && (self.n - self.last) as f32 > 2.0 * self.period {
            self.period = 0.0;
        }
        let blocked = self.period > 0.0 && since_seen < Self::LOCK * self.period;
        if blocked {
            return false;
        }
        if self.last > 0 {
            let p = (self.n - self.last) as f32;
            self.period = if self.period == 0.0 { p } else { 0.8 * self.period + 0.2 * p };
        }
        self.last = self.n;
        true
    }

    /// Takes one sample. Returns the note below 260 Hz, and whether one of its cycles begins here.
    #[inline]
    pub fn process(&mut self, x: f32) -> (f32, bool) {
        let first = self.pre[0].process(x);
        let low = self.pre[1].process(first);
        self.floor = flush(self.floor * 0.9995).max(low.abs() * 0.05);
        let h = self.floor + 1e-5;
        self.n += 1;
        if !self.positive && low > h {
            self.positive = true;
            return (low, self.accept_crossing());
        }
        if self.positive && low < -h {
            self.positive = false;
        }
        (low, false)
    }
}

/// Below this level (-80 dB) a tail counts as silent.
pub const TRAIL_PARK_LEVEL: f32 = 1e-4;
/// How long a tail must stay below `TRAIL_PARK_LEVEL` before the pedal parks, in seconds.
pub const TRAIL_QUIET_S: f32 = 0.1;
/// The most a tail rings on after its footswitch goes off, in seconds (ADR 0062).
pub const TRAIL_CAP_S: f32 = 6.0;

/// A pedal's tail after its footswitch goes off (ADR 0062): the pedal keeps running, with its
/// input faded out, until the tail parks. Parked, the pedal is bypassed and its memory is
/// cleared the next time it's switched on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Trail {
    /// True while the pedal keeps running for its tail.
    pub active: bool,
    quiet: u32,
    age: u32,
}

impl Trail {
    /// Starts the tail.
    pub fn start(&mut self) {
        *self = Self { active: true, quiet: 0, age: 0 };
    }

    /// Parks it.
    pub fn stop(&mut self) {
        *self = Self::default();
    }

    /// Counts one frame whose tail peaks at `level`, and parks the trail once it's been quiet
    /// for `TRAIL_QUIET_S` or has run for `TRAIL_CAP_S`. Allocation free.
    #[inline]
    pub fn step(&mut self, level: f32, sr: f32) {
        self.age = self.age.saturating_add(1);
        self.quiet = if level < TRAIL_PARK_LEVEL { self.quiet.saturating_add(1) } else { 0 };
        if self.quiet as f32 >= TRAIL_QUIET_S * sr || self.age as f32 >= TRAIL_CAP_S * sr {
            self.stop();
        }
    }
}

/// Makes `assert_no_alloc` see allocations. In a plugin, nice-plug installs it.
#[cfg(test)]
#[global_allocator]
static ALLOCATOR: nice_assert_no_alloc::AllocDisabler = nice_assert_no_alloc::AllocDisabler;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ln_cosh_matches_the_direct_formula_and_stays_finite() {
        for v in [-3.0f32, -0.4, 0.0, 0.7, 2.5] {
            assert!((ln_cosh(v) - v.cosh().ln()).abs() < 1e-5, "{v}");
        }
        assert!(ln_cosh(500.0).is_finite());
        assert!((ln_cosh(500.0) - (500.0 - LN_2)).abs() < 1e-3);
    }

    #[test]
    fn adaa_of_a_straight_line_is_the_curve_itself() {
        // For a clipper that is linear over the step, ADAA returns the clipper's value.
        let curve = |x: f32| 0.5 * x;
        let anti = |x: f32| 0.25 * x * x;
        let mut a = Adaa::default();
        for i in 0..50 {
            let x = 0.1 * i as f32;
            let y = a.process(x, curve, anti);
            if i > 0 {
                assert!((y - curve(x - 0.05)).abs() < 1e-4, "{i} {y}");
            }
        }
    }

    #[test]
    fn processing_never_allocates() {
        let mut biquad = Biquad::new(Coeffs::PASS);
        let (mut svf, mut svf2) = (Svf::default(), Svf2::default());
        let mut line = DelayLine::new(1_000);
        let mut fade = Fade::new(false, 48_000.0);
        let mut trail = Trail::default();
        let mut tracker = NoteTracker::new(48_000.0);
        let mut cell = Photocell::new(48_000.0);
        let (jfet, mut stage) = (Jfet::default(), 0.0);
        nice_assert_no_alloc::assert_no_alloc(|| {
            trail.start();
            for i in 0..10_000 {
                let x = (i as f32 * 0.05).sin();
                let freq = 200.0 + (i % 500) as f32;
                biquad.set(Coeffs::peaking(48_000.0, freq, 1.0, 6.0));
                let (low, band) = svf2.tick(biquad.process(x), 48_000.0, freq, 2.0);
                line.push(svf.lowpass(low, 48_000.0, freq, 1.0) + svf.bandpass(band, 48_000.0, freq, 1.0));
                fade.set(i % 2_000 < 1_000);
                let y = fade.next() * (line.read(100.5) + line.read_hermite(300.25));
                trail.step(y.abs(), 48_000.0);
                std::hint::black_box((y, tracker.process(y), cell.dip(y.abs(), i % 500 == 0), jfet.all_pass(y, &mut stage, 0.2)));
            }
            biquad.reset();
            svf.reset();
            svf2.reset();
            line.reset();
            tracker.reset();
        });
    }

    fn gain_at(c: Coeffs, sr: f32, freq: f32) -> f32 {
        let mut f = Biquad::new(c);
        let mut peak = 0.0f32;
        for i in 0..(sr as usize) {
            let y = f.process((2.0 * std::f32::consts::PI * freq * i as f32 / sr).sin());
            if i > sr as usize / 2 {
                peak = peak.max(y.abs());
            }
        }
        peak
    }

    #[test]
    fn lowpass_and_highpass_split_around_the_cutoff() {
        let lp = Coeffs::lowpass(48_000.0, 500.0, 0.707);
        assert!(gain_at(lp, 48_000.0, 50.0) > 0.95);
        assert!(gain_at(lp, 48_000.0, 5_000.0) < 0.05);
        let hp = Coeffs::highpass(48_000.0, 500.0, 0.707);
        assert!(gain_at(hp, 48_000.0, 50.0) < 0.05);
        assert!(gain_at(hp, 48_000.0, 5_000.0) > 0.95);
    }

    #[test]
    fn shelves_and_peak_hit_their_gain() {
        let ls = Coeffs::low_shelf(48_000.0, 200.0, 12.0);
        assert!((gain_at(ls, 48_000.0, 30.0) - db_to_gain(12.0)).abs() < 0.2);
        let hs = Coeffs::high_shelf(48_000.0, 3_000.0, -12.0);
        assert!((gain_at(hs, 48_000.0, 15_000.0) - db_to_gain(-12.0)).abs() < 0.05);
        let pk = Coeffs::peaking(48_000.0, 500.0, 1.0, 6.0);
        assert!((gain_at(pk, 48_000.0, 500.0) - db_to_gain(6.0)).abs() < 0.1);
    }

    #[test]
    fn magnitude_matches_the_measured_gain() {
        for c in
            [Coeffs::low_shelf(48_000.0, 100.0, 9.0), Coeffs::peaking(48_000.0, 500.0, 0.8, -6.0), Coeffs::lowpass(48_000.0, 800.0, 2.0)]
        {
            for f in [40.0, 500.0, 2_000.0] {
                let measured = 20.0 * gain_at(c, 48_000.0, f).log10();
                assert!((c.magnitude_db(48_000.0, f) - measured).abs() < 0.3, "{c:?} at {f}: {measured}");
            }
        }
        assert!(Coeffs::PASS.magnitude_db(48_000.0, 1_000.0).abs() < 1e-6);
    }

    #[test]
    fn the_tracker_finds_each_cycle_of_a_note_with_a_second_harmonic() {
        let mut tracker = NoteTracker::new(48_000.0);
        let tau = std::f32::consts::TAU;
        let starts: Vec<usize> = (0..48_000)
            .filter(|&i| {
                let t = i as f32 / 48_000.0;
                tracker.process(0.3 * (tau * 40.0 * t).sin() + 0.15 * (tau * 80.0 * t).sin()).1
            })
            .collect();
        // 40 cycles, 1,200 samples each, once it has settled.
        assert!((39..=41).contains(&starts.len()), "{}", starts.len());
        assert!(starts[2..].windows(2).all(|w| (w[1] - w[0]).abs_diff(1_200) <= 2), "{starts:?}");
    }

    #[test]
    fn a_restarted_tracker_takes_a_note_far_above_the_last_one() {
        let mut tracker = NoteTracker::new(48_000.0);
        let phase = |i: usize| if i < 24_000 { 41.0 * i as f32 / 48_000.0 } else { 98.0 * i as f32 / 48_000.0 };
        let mut starts = Vec::new();
        for i in 0..48_000 {
            if i == 25_000 {
                tracker.restart();
            }
            if tracker.process(0.3 * (std::f32::consts::TAU * phase(i)).sin()).1 && i > 25_000 {
                starts.push(i);
            }
        }
        assert!(starts.len() > 40 && starts.windows(2).all(|w| (w[1] - w[0]).abs_diff(490) <= 2), "{starts:?}");
    }

    #[test]
    fn delay_line_reads_back_what_was_pushed() {
        let mut d = DelayLine::new(64);
        for i in 0..40 {
            d.push(i as f32);
        }
        assert_eq!(d.read(1.0), 39.0);
        assert_eq!(d.read(10.0), 30.0);
        assert!((d.read(10.5) - 29.5).abs() < 1e-6);
    }

    #[test]
    fn fade_ramps_in_ten_milliseconds() {
        let mut f = Fade::new(false, 48_000.0);
        assert!(f.off());
        f.set(true);
        let n = (0..1000).take_while(|_| f.next() < 1.0).count();
        assert!((470..=490).contains(&n), "{n}");
    }
}
