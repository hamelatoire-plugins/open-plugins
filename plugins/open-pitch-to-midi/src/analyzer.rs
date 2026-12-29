//! Measures the pitch, level and plucks of the input, many times a second.

use crate::fine::FineTuning;
use crate::tracker::Reading;
use nice_plug::prelude::Enum;
use nice_plug::util;
use pitch_detect::pitch::{PitchDetector, MAX_FREQ};

/// How often the pitch is measured. Often enough that waiting for the next analysis adds little
/// to the frame's latency.
const ANALYSES_PER_SECOND: f32 = 400.0;
/// Readings below this clarity count as unpitched.
pub const MIN_CLARITY: f32 = 0.8;
/// Frames quieter than this aren't worth analysing.
const FLOOR_DB: f32 = -80.0;

/// The envelope followers that find plucks: a fast one that jumps with the pick, and a slow one
/// that smooths the fast one, so the two agree while a note rings (within about 1.5 dB on a low
/// B). The fast release is long enough that a low B's own cycles ripple it by under 3 dB, so the
/// waveform doesn't read as plucks.
const FAST_ATTACK_SECONDS: f32 = 0.001;
const FAST_RELEASE_SECONDS: f32 = 0.100;
const SLOW_SECONDS: f32 = 0.100;
/// A pluck is the fast envelope rising this far above the slow one. Low enough to catch a note
/// picked again after it has decayed by half.
const ONSET_RISE_DB: f32 = 4.0;
/// After a pluck, the fast envelope must settle back to within this of the slow one before
/// another pluck counts.
const ONSET_REARM_DB: f32 = 2.5;

/// The lowest note the player expects. A higher floor means a shorter frame and less latency.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Range {
    #[id = "bass-b0"]
    #[name = "Bass, from low B"]
    BassFromB0,
    #[id = "bass-d1"]
    #[name = "Bass, from low D"]
    BassFromD1,
    #[id = "guitar-b1"]
    #[name = "Guitar, from low B"]
    GuitarFromB1,
    #[id = "guitar-d2"]
    #[name = "Guitar, from low D"]
    GuitarFromD2,
}

impl Range {
    const ALL: [Range; 4] = [Range::BassFromB0, Range::BassFromD1, Range::GuitarFromB1, Range::GuitarFromD2];

    /// A little below the range's lowest note: B0 (30.9 Hz), D1 (36.7 Hz), B1 (61.7 Hz) and D2
    /// (73.4 Hz).
    pub fn min_freq(self) -> f32 {
        match self {
            Range::BassFromB0 => 29.0,
            Range::BassFromD1 => 35.0,
            Range::GuitarFromB1 => 58.0,
            Range::GuitarFromD2 => 70.0,
        }
    }
}

/// How to read the pitch.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Listening {
    pub range: Range,
    /// Look an octave below a low note, in case its fundamental is weak (ADR 0013).
    pub octave_guard: bool,
    /// Take the string's stiffness off a held note's pitch (ADR 0013).
    pub fine_tuning: bool,
}

/// A one-pole follower with separate attack and release times.
struct Envelope {
    attack: f32,
    release: f32,
    value: f32,
}

impl Envelope {
    fn new(sample_rate: f32, attack_seconds: f32, release_seconds: f32) -> Self {
        let coeff = |seconds: f32| (-1.0 / (seconds * sample_rate)).exp();
        Self { attack: coeff(attack_seconds), release: coeff(release_seconds), value: 0.0 }
    }

    fn push(&mut self, x: f32) -> f32 {
        let x = x.abs();
        let coeff = if x > self.value { self.attack } else { self.release };
        self.value = coeff * self.value + (1.0 - coeff) * x;
        self.value
    }
}

/// Keeps the most recent input and measures it every hop. Allocates only in
/// [`new()`][Self::new()], so [`push()`][Self::push()] is safe on the audio thread.
pub struct Analyzer {
    sample_rate: f32,
    /// One detector per [`Range`], in [`Range::ALL`] order, so switching range never allocates.
    detectors: Vec<PitchDetector>,
    /// The last samples as a circular buffer, as long as the longest frame. `ring_pos` is the
    /// oldest sample.
    ring: Vec<f32>,
    ring_pos: usize,
    /// The newest frame in order, handed to the detector.
    frame: Vec<f32>,
    /// For the octave guard: readings left before the frame holds only what came after the last
    /// pluck or silence, and before it holds nothing of the last note the guard moved.
    unsettled: usize,
    after_moved: usize,
    /// How many readings in a row the guard has moved.
    moved_run: usize,
    fine: FineTuning,
    /// Whether the fine tuning was on for the last sample.
    was_fine: bool,
    hop: usize,
    since_analysis: usize,

    fast: Envelope,
    slow: Envelope,
    onset_armed: bool,
    onset_in_hop: bool,
    hop_peak: f32,
}

impl Analyzer {
    pub fn new(sample_rate: f32) -> Self {
        let detectors: Vec<_> = Range::ALL.iter().map(|r| PitchDetector::down_to(r.min_freq(), sample_rate)).collect();
        let longest = detectors.iter().map(|d| d.size()).max().unwrap_or(1);
        let hop = (sample_rate / ANALYSES_PER_SECOND).round().max(1.0) as usize;
        Self {
            sample_rate,
            detectors,
            ring: vec![0.0; longest],
            ring_pos: 0,
            frame: vec![0.0; longest],
            unsettled: 0,
            after_moved: 0,
            moved_run: 0,
            fine: FineTuning::new(sample_rate, hop as f32 / sample_rate),
            was_fine: false,
            hop,
            since_analysis: 0,
            fast: Envelope::new(sample_rate, FAST_ATTACK_SECONDS, FAST_RELEASE_SECONDS),
            slow: Envelope::new(sample_rate, SLOW_SECONDS, SLOW_SECONDS),
            onset_armed: true,
            onset_in_hop: false,
            hop_peak: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.ring.fill(0.0);
        self.ring_pos = 0;
        self.unsettled = 0;
        self.after_moved = 0;
        self.moved_run = 0;
        self.fine.reset();
        self.since_analysis = 0;
        self.fast.value = 0.0;
        self.slow.value = 0.0;
        self.onset_armed = true;
        self.onset_in_hop = false;
        self.hop_peak = 0.0;
    }

    /// The time between readings in seconds.
    pub fn hop_seconds(&self) -> f32 {
        self.hop as f32 / self.sample_rate
    }

    /// How many readings fit in half of `range`'s frame.
    pub fn half_frame_hops(&self, range: Range) -> u32 {
        (self.detector(range).size() / 2 / self.hop) as u32
    }

    /// The frame length for `range` in seconds: roughly the latency before a note sounds.
    pub fn frame_seconds(&self, range: Range) -> f32 {
        self.detector(range).size() as f32 / self.sample_rate
    }

    fn detector(&self, range: Range) -> &PitchDetector {
        &self.detectors[range.to_index()]
    }

    /// Adds one mono sample. Returns a reading at the end of every hop.
    pub fn push(&mut self, sample: f32, listening: &Listening) -> Option<Reading> {
        self.ring[self.ring_pos] = sample;
        self.ring_pos = (self.ring_pos + 1) % self.ring.len();

        if listening.fine_tuning {
            if !self.was_fine {
                self.fine.reset();
            }
            self.fine.push(sample);
        }
        self.was_fine = listening.fine_tuning;

        let fast = self.fast.push(sample);
        let slow = self.slow.push(fast);
        let rise_db = util::gain_to_db(fast) - util::gain_to_db(slow);
        if self.onset_armed && rise_db >= ONSET_RISE_DB {
            self.onset_armed = false;
            self.onset_in_hop = true;
        } else if !self.onset_armed && rise_db <= ONSET_REARM_DB {
            self.onset_armed = true;
        }
        self.hop_peak = self.hop_peak.max(fast);

        self.since_analysis += 1;
        if self.since_analysis < self.hop {
            return None;
        }
        self.since_analysis = 0;

        let level_db = util::gain_to_db(self.hop_peak);
        let onset = self.onset_in_hop;
        self.hop_peak = 0.0;
        self.onset_in_hop = false;

        self.unsettled = self.unsettled.saturating_sub(1);
        self.after_moved = self.after_moved.saturating_sub(1);
        if onset || level_db <= FLOOR_DB {
            self.unsettled = self.frame_hops(listening.range);
        }
        let mut midi = if level_db > FLOOR_DB { self.detect(listening) } else { None };
        if listening.fine_tuning {
            midi = self.fine.correct(midi);
        }
        Some(Reading { midi, level_db, onset })
    }

    /// How many readings it takes to fill `range`'s frame with new input.
    fn frame_hops(&self, range: Range) -> usize {
        self.detector(range).size().div_ceil(self.hop)
    }

    fn detect(&mut self, listening: &Listening) -> Option<f32> {
        let index = listening.range.to_index();
        let size = self.detectors[index].size();
        let len = self.ring.len();
        // The newest `size` samples, oldest first.
        let start = (self.ring_pos + len - size) % len;
        let frame = &mut self.frame[..size];
        if start + size <= len {
            frame.copy_from_slice(&self.ring[start..start + size]);
        } else {
            let first = len - start;
            frame[..first].copy_from_slice(&self.ring[start..]);
            frame[first..].copy_from_slice(&self.ring[..size - first]);
        }

        let detector = &mut self.detectors[index];
        let pitch = if listening.octave_guard {
            let (pitch, moved) = detector.detect_guarded(frame)?;
            // After a pluck, or as a note is cut off, the frame is part silence and hides the octave
            // below. A reading that could be an octave high waits until it isn't.
            let doubtful = !moved && (self.unsettled > 0 || self.after_moved > 0) && detector.guards(pitch.freq);
            self.moved_run = if moved && pitch.clarity >= MIN_CLARITY { self.moved_run + 1 } else { 0 };
            // The tail of a note an octave below can move a few readings of the next one, so only a
            // note that has been moved for a while counts.
            let frame_hops = self.frame_hops(listening.range);
            if self.moved_run > frame_hops / 2 {
                self.after_moved = frame_hops;
            }
            if doubtful {
                return None;
            }
            pitch
        } else {
            detector.detect(frame)?
        };
        if pitch.clarity < MIN_CLARITY || pitch.freq > MAX_FREQ {
            return None;
        }
        Some(69.0 + 12.0 * (pitch.freq / 440.0).log2())
    }
}
