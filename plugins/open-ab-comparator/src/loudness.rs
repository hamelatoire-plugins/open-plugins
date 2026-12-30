//! How loud A and B are, and the gain that brings B to A's loudness (ADR 0001). Nothing here allocates.

use nice_plug::prelude::AtomicF32;
use pedal_blocks::{db_to_gain, flush, Biquad, Coeffs};
use std::sync::atomic::Ordering;

/// The most B is turned, either way, in dB.
pub const MATCH_LIMIT_DB: f32 = 24.0;
/// The loudness is measured in steps this long, in seconds.
pub const STEP_SECONDS: f32 = 0.1;
/// How many steps the average covers: about 3 seconds.
const AVERAGED: u32 = 30;
/// A step counts only when both A and B are above this mean square, -70 dB.
const GATE: f64 = 1e-7;
/// What the weighting adds to a 1 kHz tone, in dB, taken off again so the tone reads its own level, as in a loudness
/// meter. The standard's own filters add 0.691 dB there.
const LUFS_OFFSET: f32 = -0.439;

/// The two filters of a loudness meter's K-weighting (ITU-R BS.1770): a high shelf for the head, and
/// a high-pass for how little the lowest notes count.
pub fn k_weighting(sample_rate: f32) -> [Coeffs; 2] {
    [Coeffs::high_shelf(sample_rate, 1_682.0, 4.0), Coeffs::highpass(sample_rate, 38.1, 0.5)]
}

/// One stereo signal's loudness.
#[derive(Clone, Copy)]
struct Meter {
    filters: [[Biquad; 2]; 2],
    /// The sum of squares in this step.
    sum: f64,
    /// The mean square of the last whole step, whether it counted or not.
    last: f64,
    /// The mean square, averaged over the steps that counted.
    average: f64,
}

impl Meter {
    fn new(sample_rate: f32) -> Self {
        Self { filters: [k_weighting(sample_rate).map(Biquad::new); 2], sum: 0.0, last: 0.0, average: 0.0 }
    }

    #[inline]
    fn add(&mut self, frame: [f32; 2]) {
        for (x, [shelf, high_pass]) in frame.into_iter().zip(&mut self.filters) {
            self.sum += f64::from(high_pass.process(shelf.process(x))).powi(2);
        }
    }
}

/// What the match goes by. The loudnesses are in LUFS, A's and then B's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Readings {
    /// Over the last 3 seconds or so in which both played, or `None` until both have.
    pub average: Option<[f32; 2]>,
    /// In the last tenth of a second: minus infinity for one that's too quiet to count.
    pub now: [f32; 2],
    /// What B is turned by, now.
    pub gain: f32,
}

/// The [`Readings`] on their way from the audio thread to the window, which never wait for each other.
pub struct Shared {
    /// NaN until there is one.
    average: [AtomicF32; 2],
    now: [AtomicF32; 2],
    gain: AtomicF32,
}

impl Default for Shared {
    fn default() -> Self {
        let all = |x: f32| [AtomicF32::new(x), AtomicF32::new(x)];
        Self { average: all(f32::NAN), now: all(f32::NEG_INFINITY), gain: AtomicF32::new(1.0) }
    }
}

impl Shared {
    pub fn store(&self, readings: Readings) {
        let average = readings.average.unwrap_or([f32::NAN; 2]);
        for (to, from) in self.average.iter().chain(&self.now).zip(average.into_iter().chain(readings.now)) {
            to.store(from, Ordering::Relaxed);
        }
        self.gain.store(readings.gain, Ordering::Relaxed);
    }

    pub fn load(&self) -> Readings {
        let both = |of: &[AtomicF32; 2]| of.each_ref().map(|x| x.load(Ordering::Relaxed));
        let average = both(&self.average);
        Readings {
            average: average.iter().all(|x| !x.is_nan()).then_some(average),
            now: both(&self.now),
            gain: self.gain.load(Ordering::Relaxed),
        }
    }
}

/// Measures A and B all the time, and gives B's gain.
pub struct Matcher {
    a: Meter,
    b: Meter,
    /// The samples in a step, and those so far.
    step: usize,
    taken: usize,
    /// The steps averaged so far, up to [`AVERAGED`].
    counted: u32,
    /// B's gain, and what it moves by each sample until the next step.
    gain: f32,
    slope: f32,
}

impl Matcher {
    /// A matcher that has heard nothing yet, so B's gain is 1.
    pub fn new(sample_rate: f32) -> Self {
        let step = ((STEP_SECONDS * sample_rate) as usize).max(1);
        Self { a: Meter::new(sample_rate), b: Meter::new(sample_rate), step, taken: 0, counted: 0, gain: 1.0, slope: 0.0 }
    }

    /// Clears the filters, and keeps the match.
    pub fn clear_filters(&mut self) {
        for filter in self.a.filters.iter_mut().chain(&mut self.b.filters).flatten() {
            filter.reset();
        }
    }

    /// What the window shows.
    pub fn readings(&self) -> Readings {
        let lufs = |square: f64| if square > 0.0 { 10.0 * (square as f32).log10() + LUFS_OFFSET } else { f32::NEG_INFINITY };
        let both = |of: fn(&Meter) -> f64| [&self.a, &self.b].map(|meter| lufs(of(meter)));
        Readings {
            average: (self.counted > 0).then(|| both(|meter| meter.average)),
            now: both(|meter| if meter.last > GATE { meter.last } else { 0.0 }),
            gain: self.gain,
        }
    }

    /// The gain that brings B to A's loudness, or 1 until both have been heard.
    pub fn target(&self) -> f32 {
        if self.counted == 0 {
            return 1.0;
        }
        let db = 10.0 * (self.a.average / self.b.average).log10();
        db_to_gain((db as f32).clamp(-MATCH_LIMIT_DB, MATCH_LIMIT_DB))
    }

    /// Takes one frame of each and returns B's gain, which heads for the match while `on` and for 1
    /// otherwise.
    #[inline]
    pub fn process(&mut self, a: [f32; 2], b: [f32; 2], on: bool) -> f32 {
        self.a.add(a);
        self.b.add(b);
        self.taken += 1;
        if self.taken == self.step {
            self.end_step(on);
        }
        self.gain += self.slope;
        self.gain
    }

    fn end_step(&mut self, on: bool) {
        let gate = GATE * self.step as f64;
        if self.a.sum > gate && self.b.sum > gate {
            // A plain average at first, so the match is right from the first step on.
            self.counted = (self.counted + 1).min(AVERAGED);
            for meter in [&mut self.a, &mut self.b] {
                meter.average += (meter.sum / self.step as f64 - meter.average) / f64::from(self.counted);
            }
        }
        for meter in [&mut self.a, &mut self.b] {
            meter.last = meter.sum / self.step as f64;
            meter.sum = 0.0;
        }
        self.taken = 0;
        let target = if on { self.target() } else { 1.0 };
        if (target - self.gain).abs() < 1e-6 {
            // Rounding in the last glide: land on the target itself.
            self.gain = target;
            self.slope = 0.0;
        } else {
            self.slope = flush((target - self.gain) / self.step as f32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn tone(hz: f32, level: f32, i: usize) -> [f32; 2] {
        [level * (std::f32::consts::TAU * hz * i as f32 / SR).sin(); 2]
    }

    /// The gain in dB after `seconds` of these two tones.
    fn play(matcher: &mut Matcher, a: (f32, f32), b: (f32, f32), seconds: f32) -> f32 {
        let mut gain = 1.0;
        for i in 0..(seconds * SR) as usize {
            gain = matcher.process(tone(a.0, a.1, i), tone(b.0, b.1, i), true);
        }
        20.0 * gain.log10()
    }

    /// Against the gains BS.1770's own coefficients give at 48 kHz, less the gain at 1 kHz.
    #[test]
    fn the_weighting_is_a_loudness_meters() {
        let gain = |hz: f32| k_weighting(SR).iter().map(|c| c.magnitude_db(SR, hz)).sum::<f32>();
        assert!(gain(40.0) < gain(1_000.0) - 5.0);
        assert!((gain(200.0) - gain(1_000.0) + 1.0).abs() < 0.5, "200 Hz: {}", gain(200.0) - gain(1_000.0));
        assert!((gain(10_000.0) - gain(1_000.0) - 3.3).abs() < 0.5, "10 kHz: {}", gain(10_000.0) - gain(1_000.0));
    }

    #[test]
    fn the_window_sees_the_loudness_a_meter_would_show_and_the_gain_in_use() {
        let (mut matcher, shared) = (Matcher::new(SR), Shared::default());
        assert_eq!(shared.load(), Readings { average: None, now: [f32::NEG_INFINITY; 2], gain: 1.0 });
        // The same 1 kHz tone in both channels reads its peak level, by the meters' definition.
        let gain = play(&mut matcher, (1_000.0, 0.1), (1_000.0, 0.05), 4.0);
        shared.store(matcher.readings());
        let shown = shared.load();
        for loudness in [shown.average.unwrap(), shown.now] {
            assert!((loudness[0] + 20.0).abs() < 0.05 && (loudness[1] + 26.02).abs() < 0.05, "{loudness:?} LUFS");
        }
        assert!((20.0 * shown.gain.log10() - gain).abs() < 1e-3);
        // Once B stops, it's silent now, and the average it's matched by stays.
        play(&mut matcher, (1_000.0, 0.1), (1_000.0, 0.0), 1.0);
        shared.store(matcher.readings());
        assert_eq!(shared.load().now[1], f32::NEG_INFINITY);
        assert!((shared.load().average.unwrap()[1] + 26.0).abs() < 0.4);
    }

    #[test]
    fn b_is_turned_up_or_down_by_the_difference() {
        for (b, expected) in [(0.05, 20.0), (0.5, 0.0), (0.9, -5.1)] {
            let db = play(&mut Matcher::new(SR), (1_000.0, 0.5), (1_000.0, b), 1.0);
            assert!((db - expected).abs() < 0.1, "{db} dB for a B at {b}");
        }
    }

    #[test]
    fn a_low_note_counts_less_than_its_level() {
        let db = play(&mut Matcher::new(SR), (1_000.0, 0.3), (40.0, 0.3), 1.0);
        assert!(db > 5.0, "{db} dB");
    }

    #[test]
    fn the_match_is_limited() {
        let db = play(&mut Matcher::new(SR), (1_000.0, 0.9), (1_000.0, 0.002), 1.0);
        assert!((db - MATCH_LIMIT_DB).abs() < 0.01, "{db} dB");
    }

    #[test]
    fn a_pause_in_either_keeps_the_match() {
        let mut matcher = Matcher::new(SR);
        let before = play(&mut matcher, (1_000.0, 0.5), (1_000.0, 0.1), 4.0);
        for (a, b) in [(0.0, 0.1), (0.5, 0.0), (0.0, 0.0)] {
            let after = play(&mut matcher, (1_000.0, a), (1_000.0, b), 2.0);
            // The step a sound stops in still counts, for one part in 30 of the average: 0.15 dB.
            assert!((after - before).abs() < 0.35, "{after} dB after {before} dB");
        }
    }

    #[test]
    fn nothing_heard_yet_leaves_b_alone() {
        assert_eq!(play(&mut Matcher::new(SR), (1_000.0, 0.5), (1_000.0, 0.0), 1.0), 0.0);
    }
}
