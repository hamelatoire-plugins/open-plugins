//! The note the low end is playing, and the sines that follow it: the sub an octave below, and
//! harmonics 2, 3 and 4 above for small speakers (ADR 0001). Nothing here allocates.

use pedal_blocks::{flush, one_pole, Biquad, Coeffs, NoteTracker};
use std::f32::consts::TAU;

/// The harmonics added for small speakers, and each one's level beside the note's (Open Bass
/// Pedalboard's ADR 0064).
pub const HARMONICS: [(f32, f32); 3] = [(2.0, 0.5), (3.0, 0.33), (4.0, 0.25)];

/// The notes followed, in Hz. Anything outside is a rest.
const LOWEST_HZ: f32 = 20.0;
const HIGHEST_HZ: f32 = 300.0;
/// The corner of the tilt in front of the tracker, in Hz: two low-passes that fall by up to 24 dB
/// an octave, so the lowest note stands out from its harmonics and from the notes over it.
const TILT_HZ: f32 = 60.0;
/// A cycle this much longer or shorter than the last is a new note, taken at once. A semitone is 6%.
const NEW_NOTE: f32 = 0.04;
/// How far one cycle moves the length of a steady note's, and how much of its phase error the sub
/// makes up in one cycle. Both are small, so an uneven cycle hardly wavers the sub.
const FOLLOW: f32 = 0.25;
const PULL: f32 = 0.2;
/// With no cycle for this many of the last one's length, the note has leapt or stopped, and the
/// tracker starts again. With none for `REST`, the sines fade.
const LOST: f32 = 1.5;
const REST: f32 = 2.5;
/// How long the sines take to follow a change of level, in seconds.
const LEVEL_S: f32 = 0.01;

/// The two sounds made from the note, for one sample. Neither has its level knob applied.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Added {
    pub sub: f32,
    pub harmonics: f32,
}

/// Follows a note and plays the sines.
///
/// The phase is never set while there's sound: at each cycle of the note, the sub's speed is
/// trimmed to make up its error over the next one. Setting it clicks, as the prototype of Open
/// Bass Pedalboard's ADR 0064 did.
#[derive(Clone, Debug)]
pub struct NoteVoice {
    sample_rate: f32,
    tilt: [Biquad; 2],
    tracker: NoteTracker,
    smoothing: f32,
    /// Samples since the last cycle began, and the sum of the tilted note's squares over them.
    since: f32,
    energy: f32,
    /// The tracker has started again, so what comes before the next cycle isn't one.
    lost: bool,
    /// The length the next cycle should have in samples, 0 when the tracker has just started again.
    expected: f32,
    /// The length of the note's cycle in samples, 0 in a rest.
    period: f32,
    /// The sub's position in its cycle, from 0 to 1, and how far it moves in a sample.
    phase: f32,
    step: f32,
    /// The note's peak level, and where that's heading.
    level: f32,
    target: f32,
}

impl NoteVoice {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            tilt: [Biquad::new(Coeffs::lowpass(sample_rate, TILT_HZ, 0.5)); 2],
            tracker: NoteTracker::new(sample_rate),
            smoothing: one_pole(sample_rate, LEVEL_S),
            since: 0.0,
            energy: 0.0,
            lost: true,
            expected: 0.0,
            period: 0.0,
            phase: 0.0,
            step: 0.0,
            level: 0.0,
            target: 0.0,
        }
    }

    /// Forgets the note.
    pub fn reset(&mut self) {
        for filter in &mut self.tilt {
            filter.reset();
        }
        self.tracker.reset();
        self.since = 0.0;
        self.energy = 0.0;
        self.lost = true;
        self.expected = 0.0;
        self.period = 0.0;
        self.target = 0.0;
        self.phase = 0.0;
        self.step = 0.0;
        self.level = 0.0;
    }

    /// The length of the note's cycle in samples, or 0 in a rest.
    pub fn period(&self) -> f32 {
        self.period
    }

    /// The peak level of the note's fundamental.
    pub fn level(&self) -> f32 {
        self.level
    }

    /// Takes a finished cycle of the note.
    fn cycle(&mut self) {
        let length = self.since;
        let hz = self.sample_rate / length;
        if !self.lost && (LOWEST_HZ..=HIGHEST_HZ).contains(&hz) {
            // The peak of a sine with the cycle's power, before the tilt and the tracker's own
            // two low-passes at 260 Hz.
            let tilt = (1.0 + (hz / TILT_HZ).powi(2)).powi(2);
            let low_pass = 1.0 + (hz / 260.0).powi(4);
            self.target = (2.0 * self.energy / length).sqrt() * tilt * low_pass;
            let new_note = self.period == 0.0 || (length / self.period - 1.0).abs() > NEW_NOTE;
            self.period = if new_note { length } else { self.period + FOLLOW * (length - self.period) };
            // The sub makes half a cycle in one of the note's, so it should be at 0 or a half now.
            let error = self.phase - (2.0 * self.phase).round() / 2.0;
            self.step = (0.5 - PULL * error) / self.period;
            self.expected = self.period;
        }
        self.lost = false;
        self.since = 0.0;
        self.energy = 0.0;
    }

    /// Listens to one sample and returns what to add to it.
    #[inline]
    pub fn process(&mut self, x: f32) -> Added {
        let [first, second] = &mut self.tilt;
        let (low, cycle) = self.tracker.process(second.process(first.process(x)));
        self.since += 1.0;
        self.energy += low * low;
        if cycle {
            self.cycle();
        } else if self.period > 0.0 {
            if self.expected > 0.0 && self.since > LOST * self.expected {
                self.tracker.restart();
                self.lost = true;
                self.expected = 0.0;
            }
            if self.since > REST * self.period {
                self.period = 0.0;
                self.target = 0.0;
            }
        }
        self.level = flush(self.level + self.smoothing * (self.target - self.level));
        if self.level == 0.0 {
            return Added::default();
        }
        self.phase += self.step;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        let sub = self.level * (TAU * self.phase).sin();
        // The note is at twice the sub's phase.
        let harmonics = self.level * HARMONICS.iter().map(|(n, level)| level * (TAU * 2.0 * n * self.phase).sin()).sum::<f32>();
        Added { sub, harmonics }
    }
}
