//! Keeps the loudness while the Compression knob compresses more (ADR 0023).
//!
//! Beside the gain reduction that is heard, the compressor works out the one there would be with the
//! knob at zero. This weighs both by the sound they're applied to, K-weighted, and gives back the
//! difference: closely at first and when a setting moves, then slowly enough not to be heard as
//! another compressor.

use crate::compressor::MAX_CHANNELS;
use crate::dynamics::{coefficient, db_to_gain};
use k_weighting::KWeighting;

/// Below this mean square, -60 dB, nothing is measured, and the match stays where it is.
const SILENT: f64 = 1e-6;
/// How fast silence is noticed.
const PRESENCE_MS: f32 = 50.0;
/// How long the measurement looks back: as long as there has been sound to measure, from the first of these, or the second after a setting moved, up to the last.
const AT_FIRST_SECONDS: f64 = 0.01;
const AFTER_A_MOVE_SECONDS: f64 = 0.03;
const LONGEST_SECONDS: f64 = 3.0;
/// How fast that grows, per sample of sound. All the sound so far, 1, would keep the start of a note,
/// from before the attack, in the measurement for too long.
const GROWTH: f64 = 0.3;
/// The match follows the measurement this many times faster than it looks back, which only smooths its steps.
const FOLLOWS_FASTER: f64 = 8.0;
/// Samples between two steps of the match.
const CONTROL_BLOCK: usize = 16;

pub struct LoudnessMatch {
    sample_rate: f32,
    presence: f64,
    filters: [KWeighting; MAX_CHANNELS],
    /// This sample's K-weighted energy over the channels, at the knob's zero and as compressed, and
    /// the dry sound's.
    plain_now: f64,
    compressed_now: f64,
    dry_now: f64,
    /// The dry sound's mean square, to tell silence.
    dry: f64,
    /// Both energies, over the last `window` samples of sound.
    plain: f64,
    compressed: f64,
    window: f64,
    match_db: f32,
    gain: f32,
    since_update: usize,
}

impl LoudnessMatch {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            presence: f64::from(coefficient(PRESENCE_MS, sample_rate)),
            filters: [KWeighting::new(f64::from(sample_rate)); MAX_CHANNELS],
            plain_now: 0.0,
            compressed_now: 0.0,
            dry_now: 0.0,
            dry: 0.0,
            plain: 0.0,
            compressed: 0.0,
            window: AT_FIRST_SECONDS * f64::from(sample_rate),
            match_db: 0.0,
            gain: 1.0,
            since_update: 0,
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new(self.sample_rate);
    }

    /// Tells it a setting moved, so it looks back over less.
    pub fn moved(&mut self) {
        self.window = self.window.min(AFTER_A_MOVE_SECONDS * f64::from(self.sample_rate));
    }

    /// Takes in one channel's dry sample, and the two gains it could get.
    pub fn listen(&mut self, channel: usize, dry: f32, plain: f32, compressed: f32) {
        let weighted = self.filters[channel].process(f64::from(dry)).powi(2);
        self.plain_now += weighted * f64::from(plain * plain);
        self.compressed_now += weighted * f64::from(compressed * compressed);
        self.dry_now += f64::from(dry * dry);
    }

    /// The gain for the next sample, after every channel was taken in. The match is never more than
    /// `lowered_db`, how far the knob lowers the threshold, since no curve turns down by more than that.
    pub fn next(&mut self, lowered_db: f32) -> f32 {
        self.dry += (1.0 - self.presence) * (self.dry_now - self.dry);
        if self.dry > SILENT {
            self.plain += (self.plain_now - self.plain) / self.window;
            self.compressed += (self.compressed_now - self.compressed) / self.window;
            self.window = (self.window + GROWTH).min(LONGEST_SECONDS * f64::from(self.sample_rate));
            self.since_update += 1;
            if self.since_update >= CONTROL_BLOCK && self.plain > 0.0 && self.compressed > 0.0 {
                self.since_update = 0;
                let measured = 10.0 * (self.plain / self.compressed).log10() as f32;
                self.match_db += (measured - self.match_db) * (FOLLOWS_FASTER * CONTROL_BLOCK as f64 / self.window).min(1.0) as f32;
                self.gain = db_to_gain(self.match_db);
            }
        }
        (self.plain_now, self.compressed_now, self.dry_now) = (0.0, 0.0, 0.0);
        if !(0.0..=lowered_db).contains(&self.match_db) {
            self.match_db = self.match_db.clamp(0.0, lowered_db);
            self.gain = db_to_gain(self.match_db);
        }
        self.gain
    }
}
