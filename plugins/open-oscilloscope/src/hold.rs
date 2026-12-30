//! What holds a picture of milliseconds still: a level the sound crosses, or its pitch (ADR 0001).

use crate::history::History;
use pitch_detect::{PitchDetector, PitchTracker};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// How far past the level the sound must go the other way before it can cross again, as a share of
/// its recent peak.
const HYSTERESIS: f32 = 0.1;
/// The least hysteresis, -80 dB, so a silent track's rounding noise never crosses.
const LEAST_HYSTERESIS: f32 = 1e-4;
/// How long the recent peak takes to fall to a third, in seconds.
const PEAK_SECONDS: f32 = 1.0;

/// Which crossing holds the picture, and how many samples after it the picture is complete.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crossing {
    /// From -1 to 1.
    pub level: f32,
    pub rising: bool,
    pub after: f64,
}

/// Finds where the sound crosses a level, one picture at a time.
pub struct LevelTrigger {
    /// How much of the recent peak each sample keeps.
    keep: f32,
    peak: f32,
    /// Whether the sound has been far enough on the other side.
    armed: bool,
    last: f32,
    /// A crossing whose picture isn't complete.
    pending: Option<f64>,
    held: Option<f64>,
}

impl LevelTrigger {
    pub fn new(sample_rate: f32) -> Self {
        Self { keep: (-1.0 / (PEAK_SECONDS * sample_rate)).exp(), peak: 0.0, armed: false, last: 0.0, pending: None, held: None }
    }

    /// Forgets every crossing, for when samples went missing.
    pub fn reset(&mut self) {
        *self = Self { keep: self.keep, ..Self::new(1.0) };
    }

    /// Hears sample number `n`.
    pub fn push(&mut self, n: u64, x: f32, crossing: &Crossing) {
        // A falling crossing is a rising one upside down.
        let up = if crossing.rising { 1.0 } else { -1.0 };
        let (x, last, level) = (x * up, self.last * up, crossing.level * up);
        self.last = x * up;
        self.peak = x.abs().max(self.peak * self.keep);

        if let Some(at) = self.pending.filter(|at| n as f64 >= at + crossing.after) {
            self.held = Some(at);
            self.pending = None;
        }
        if x < level - (HYSTERESIS * self.peak).max(LEAST_HYSTERESIS) {
            self.armed = true;
        } else if self.armed && x >= level {
            self.armed = false;
            if self.pending.is_none() {
                let part = if x > last { ((level - last) / (x - last)).clamp(0.0, 1.0) } else { 1.0 };
                self.pending = Some(n as f64 - 1.0 + part as f64);
            }
        }
    }

    /// The last crossing with a complete picture, between two sample numbers.
    pub fn held(&self) -> Option<f64> {
        self.held
    }
}

/// Quieter than this, -55 dB RMS, there's no note, as in the tuner.
const QUIETEST: f32 = 1.8e-3;
/// How many periods the fundamental's phase is measured over, on each side of the picture's start.
const PERIODS: f64 = 2.0;
/// The least share of the sound's power its fundamental needs to hold it, -40 dB.
const LEAST_FUNDAMENTAL: f64 = 1e-4;

/// Finds where a note's fundamental crosses zero.
pub struct PitchHold {
    detector: PitchDetector,
    tracker: PitchTracker,
    frame: Vec<f32>,
}

impl PitchHold {
    pub fn new(sample_rate: f32) -> Self {
        let size = PitchDetector::frame_size_for(sample_rate);
        Self { detector: PitchDetector::new(size, sample_rate), tracker: PitchTracker::new(), frame: vec![0.0; size] }
    }

    pub fn reset(&mut self) {
        self.tracker.reset();
    }

    /// Where the newest complete picture of `span` samples starts, and its pitch in Hz. `None` when
    /// there's no clear note, or no fundamental to follow.
    pub fn find(&mut self, history: &History, signal: usize, span: f64, sample_rate: f32) -> Option<(f64, f32)> {
        let newest = history.end() as i64 - 1;
        let size = self.frame.len() as i64;
        // Around the picture's start, or as near to it as there are samples.
        let first = newest + 1 - size - (span as i64 - size / 2).max(0);
        for (x, n) in self.frame.iter_mut().zip(first..) {
            *x = history.sample(n, signal).unwrap_or(0.0);
        }
        let power = self.frame.iter().map(|x| x * x).sum::<f32>() / size as f32;
        let reading = if power.sqrt() > QUIETEST { self.detector.detect(&self.frame) } else { None };
        let hz = self.tracker.update(reading)?;

        let period = sample_rate as f64 / hz as f64;
        let centre = newest as f64 - (span + period / 2.0).max(PERIODS * period);
        let phase = fundamental_phase(history, signal, centre, period)?;
        // The fundamental is a cosine of `phase` at the centre, and crosses zero upwards at -90°.
        let ahead = (-FRAC_PI_2 - phase + PI).rem_euclid(TAU) - PI;
        Some((centre + ahead / TAU * period, hz))
    }
}

/// The phase of a note's fundamental at `centre`, in radians, or `None` if it's too weak or some of
/// the samples are missing.
fn fundamental_phase(history: &History, signal: usize, centre: f64, period: f64) -> Option<f64> {
    let reach = PERIODS * period;
    let (mut re, mut im, mut weights, mut power) = (0.0, 0.0, 0.0, 0.0);
    for n in (centre - reach).ceil() as i64..=(centre + reach).floor() as i64 {
        let x = history.sample(n, signal)? as f64;
        let t = n as f64 - centre;
        // A Hann window over whole periods: the harmonics and any DC cancel.
        let weight = 0.5 + 0.5 * (PI * t / reach).cos();
        let (sin, cos) = (TAU * t / period).sin_cos();
        re += weight * x * cos;
        im -= weight * x * sin;
        weights += weight;
        power += weight * x * x;
    }
    let fundamental = 2.0 * (re * re + im * im) / (weights * weights);
    (fundamental > LEAST_FUNDAMENTAL * power / weights).then(|| im.atan2(re))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RISING: Crossing = Crossing { level: 0.0, rising: true, after: 100.0 };

    /// Every crossing held while `sound` plays, by sample number.
    fn held(samples: u64, crossing: Crossing, sound: impl Fn(u64) -> f32) -> Vec<f64> {
        let mut trigger = LevelTrigger::new(48_000.0);
        let mut held = Vec::new();
        for n in 0..samples {
            trigger.push(n, sound(n), &crossing);
            if trigger.held() != held.last().copied() {
                held.extend(trigger.held());
            }
        }
        held
    }

    fn sine(period: f64, n: u64) -> f32 {
        (TAU * n as f64 / period).sin() as f32
    }

    #[test]
    fn a_crossing_is_found_between_two_samples() {
        for (level, rising, phase) in [(0.0, true, 0.0), (0.5, true, 1.0 / 12.0), (0.5, false, 5.0 / 12.0), (-0.5, false, 7.0 / 12.0)] {
            let found = held(5_000, Crossing { level, rising, after: 100.0 }, |n| 0.999 * sine(480.7, n));
            assert!(found.len() > 5, "{found:?}");
            for at in found {
                let off = (at / 480.7 - phase + 0.5).rem_euclid(1.0) - 0.5;
                assert!((off * 480.7).abs() < 0.3, "level {level}: {} samples off", off * 480.7);
            }
        }
    }

    #[test]
    fn noise_around_the_level_is_no_crossing() {
        // A slow wave with noise at 5% of it, half the hysteresis, has one rising crossing a cycle.
        let noisy = |n: u64| sine(4_800.0, n) + 0.05 * sine(2.3, n);
        let found = held(48_000, RISING, noisy);
        assert_eq!(found.len(), 10, "{found:?}");
        for at in found {
            let off = (at + 2_400.0).rem_euclid(4_800.0) - 2_400.0;
            assert!(off.abs() < 60.0, "{off} samples off");
        }
    }

    #[test]
    fn a_hit_is_held_from_its_attack_until_its_picture_is_complete() {
        // Two decaying hits, whose ringing crosses the level many times.
        let hit = |n: u64| sine(200.0, n) * (n as f32 / -3_000.0).exp();
        let hits = |n: u64| if n < 1_000 { 0.0 } else { hit((n - 1_000) % 10_000) };
        let found = held(20_000, Crossing { level: 0.3, rising: true, after: 5_000.0 }, hits);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!((found[0] - 1_009.7).abs() < 1.0 && (found[1] - 11_009.7).abs() < 1.0, "{found:?}");
    }

    #[test]
    fn silence_and_a_level_out_of_reach_have_no_crossing() {
        assert!(held(9_600, RISING, |n| 1e-5 * sine(100.0, n)).is_empty());
        assert!(held(9_600, Crossing { level: 0.8, ..RISING }, |n| 0.5 * sine(100.0, n)).is_empty());
    }

    fn note(hz: f64, sample_rate: f64, seconds: f64, harmonics: &[f64]) -> History {
        let mut history = History::new((seconds * sample_rate) as usize);
        for n in 0..(seconds * sample_rate) as u64 {
            let phase = TAU * hz * n as f64 / sample_rate;
            let x: f64 = harmonics.iter().enumerate().map(|(i, level)| level * ((i + 1) as f64 * phase + i as f64).sin()).sum();
            history.push([0.0, x as f32]);
        }
        history
    }

    #[test]
    fn a_note_starts_where_its_fundamental_rises_through_zero() {
        for sample_rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
            for hz in [30.87, 82.41, 440.0, 1_318.5] {
                for span in [0.001, 0.02, 0.3] {
                    // The second harmonic is the louder, as on a low string.
                    let history = note(hz, sample_rate, 0.6, &[0.1, 0.4, 0.2, 0.1]);
                    let mut hold = PitchHold::new(sample_rate as f32);
                    let (start, found) = hold.find(&history, 1, span * sample_rate, sample_rate as f32).expect("a note");
                    assert!((1_200.0 * (found as f64 / hz).log2()).abs() < 5.0, "{hz} Hz read as {found}");
                    let cycles = start * hz / sample_rate;
                    let off = cycles - cycles.round();
                    assert!(off.abs() < 0.01, "{hz} Hz at {sample_rate}: {off} of a period off");
                    assert!(start + span * sample_rate <= (history.end() - 1) as f64, "the picture isn't complete");
                }
            }
        }
    }

    #[test]
    fn silence_noise_and_a_missing_fundamental_hold_nothing() {
        let mut hold = PitchHold::new(48_000.0);
        assert_eq!(hold.find(&History::new(1_024), 0, 960.0, 48_000.0), None);
        // The second and third harmonics alone repeat with the fundamental, which isn't there.
        let without = note(100.0, 48_000.0, 0.5, &[0.0, 0.4, 0.4]);
        assert_eq!(hold.find(&without, 1, 960.0, 48_000.0), None);
        let mut noise = History::new(48_000);
        (0..48_000).for_each(|n| noise.push([conformance::sound::noise(n as f64 / 48_000.0); 2]));
        assert_eq!(PitchHold::new(48_000.0).find(&noise, 0, 960.0, 48_000.0), None);
    }
}
