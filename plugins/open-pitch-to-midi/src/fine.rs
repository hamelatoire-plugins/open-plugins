//! Corrects the pitch of a held note for the string's stiffness (ADR 0013).
//!
//! A stiff string's upper partials are a little sharp, and pull the detector's reading up with
//! them. `StretchFit` in `crates/pitch-detect` finds the fundamental without that pull, but needs
//! 0.4 s of a steady note. So the fast reading keeps following the player, and the difference
//! between the two, which stays the same while the string rings, is taken off it.
//!
//! The fit listens at about 12 kHz, so its cost doesn't grow with the sample rate. Every buffer is
//! allocated in [`FineTuning::new`], so the rest is safe to call on the audio thread.

use pitch_detect::{stretch_fit::WINDOW_SECONDS, StretchFit};

/// The rate the fit listens at, at least. Its eighth partial fits under half of it up to 750 Hz.
const RATE: f32 = 12_000.0;
/// How far the readings may spread over the fit's window, in semitones. A bend or vibrato moves
/// further, and has no single pitch to fit.
const STEADY: f32 = 0.1;
/// A pitch this far from the last one, in semitones, is another note, with a stiffness of its own.
const NEW_NOTE: f32 = 0.7;
/// Corrections past this many semitones aren't stiffness.
const LARGEST: f32 = 0.3;

pub struct FineTuning {
    fit: StretchFit,
    /// How many samples are averaged into one for the fit, and the sum so far.
    factor: usize,
    sum: f32,
    summed: usize,
    /// How many readings cover the fit's window.
    needed: u32,
    /// The readings since the note was last steady: how many, their sum, lowest and highest.
    count: u32,
    total: f32,
    lowest: f32,
    highest: f32,
    /// The last reading, to notice a new note.
    last: Option<f32>,
    /// What to add to a reading, in semitones.
    correction: f32,
}

impl FineTuning {
    /// `hop_seconds` is the time between readings.
    pub fn new(sample_rate: f32, hop_seconds: f32) -> Self {
        let factor = (sample_rate / RATE).floor().max(1.0) as usize;
        Self {
            fit: StretchFit::new(sample_rate / factor as f32),
            factor,
            sum: 0.0,
            summed: 0,
            needed: (WINDOW_SECONDS / hop_seconds).ceil() as u32 + 1,
            count: 0,
            total: 0.0,
            lowest: 0.0,
            highest: 0.0,
            last: None,
            correction: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.fit.reset();
        (self.sum, self.summed) = (0.0, 0);
        self.count = 0;
        self.last = None;
        self.correction = 0.0;
    }

    /// Adds one mono sample.
    pub fn push(&mut self, sample: f32) {
        self.sum += sample;
        self.summed += 1;
        if self.summed == self.factor {
            self.fit.push(self.sum / self.factor as f32);
            (self.sum, self.summed) = (0.0, 0);
        }
    }

    /// Takes a reading, as a fractional MIDI note, and returns it corrected.
    pub fn correct(&mut self, reading: Option<f32>) -> Option<f32> {
        let Some(midi) = reading else {
            // The note may only be unclear for a moment, so the correction stays.
            self.count = 0;
            return None;
        };
        if self.last.is_none_or(|last| (midi - last).abs() > NEW_NOTE) {
            self.correction = 0.0;
            self.count = 0;
        }
        self.last = Some(midi);

        if self.count == 0 {
            (self.total, self.lowest, self.highest) = (0.0, midi, midi);
        }
        self.count += 1;
        self.total += midi;
        self.lowest = self.lowest.min(midi);
        self.highest = self.highest.max(midi);
        if self.highest - self.lowest > STEADY {
            self.count = 0;
        } else if self.count >= self.needed {
            let mean = self.total / self.count as f32;
            self.count = 0;
            if let Some(hz) = self.fit.estimate(440.0 * 2f32.powf((mean - 69.0) / 12.0)) {
                let correction = 69.0 + 12.0 * (hz / 440.0).log2() - mean;
                if correction.abs() <= LARGEST {
                    self.correction = correction;
                }
            }
        }
        Some(midi + self.correction)
    }
}
