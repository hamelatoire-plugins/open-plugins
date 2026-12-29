//! Makes the rows' samples heard (ADR 0016): which voice plays each hit, what fades out when, and
//! the mix. The hits come from `row_player.rs`, and the voice itself from `crates/sample-voice`.
//!
//! Real-time safe: nothing here allocates or locks. A voice's sample is always in the rows' table
//! or on its retired list, so letting go of it never frees memory.

use crate::row_player::RowHit;
use crate::rows::{Rows, MIN_LEVEL_DB, ROWS};
use nice_plug::prelude::{util, Smoother, SmoothingStyle};
use sample_voice::{Settings, Voice};
use samples::Slots;
use std::ops::Range;

/// One voice sounding for each row, and as many again on their way out.
const VOICES: usize = 2 * ROWS;
/// The most samples rendered at once.
const CHUNK: usize = 128;
/// How long a change of a row's level takes, in ms.
const LEVEL_MS: f32 = 20.0;
/// How hard the window plays a sample: a new step's velocity.
const AUDITION_VELOCITY: u8 = 100;

#[derive(Default)]
struct RowVoice {
    sound: Voice,
    row: usize,
    settings: Settings,
    /// Played from the window, not by a step, so it sounds while the song is stopped or the row muted.
    audition: bool,
}

/// A row's level as a linear gain.
struct Level {
    target: f32,
    smoother: Smoother<f32>,
}

impl Default for Level {
    fn default() -> Self {
        let smoother = Smoother::new(SmoothingStyle::Linear(LEVEL_MS));
        smoother.reset(1.0);
        Self { target: 1.0, smoother }
    }
}

pub struct RowSampler {
    voices: [RowVoice; VOICES],
    /// The audio thread's copy of the rows' samples.
    samples: Slots<ROWS>,
    seen: u32,
    levels: [Level; ROWS],
    chokes: [u8; ROWS],
    sample_rate: f32,
    /// The left and right of one row.
    scratch: [[f32; CHUNK]; 2],
}

impl Default for RowSampler {
    fn default() -> Self {
        Self {
            voices: std::array::from_fn(|_| RowVoice::default()),
            samples: std::array::from_fn(|_| None),
            seen: 0,
            levels: std::array::from_fn(|_| Level::default()),
            chokes: [0; ROWS],
            sample_rate: 48_000.0,
            scratch: [[0.0; CHUNK]; 2],
        }
    }
}

impl RowSampler {
    /// Sets the output's sample rate, in Hz, and stops every voice dead. Call while nothing plays.
    pub fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        for voice in &mut self.voices {
            voice.sound.stop();
        }
    }

    /// Picks up what changed in the rows since the last block. A row that is no longer heard,
    /// because of a mute, a solo or its removal, fades out.
    pub fn begin_block(&mut self, rows: &Rows) {
        rows.sync_samples(&mut self.samples, &mut self.seen);
        let heard = rows.heard();
        for (row, level) in self.levels.iter_mut().enumerate().filter(|(row, _)| rows.exists(*row)) {
            let settings = rows.settings(row);
            self.chokes[row] = settings.choke;
            // The lowest level is silence, as in Open Pad Sampler.
            let gain = if settings.level_db <= MIN_LEVEL_DB { 0.0 } else { util::db_to_gain(settings.level_db) };
            if gain != level.target {
                level.target = gain;
                level.smoother.set_target(self.sample_rate, gain);
            }
        }
        self.fade_out(|voice| !heard[voice.row] && !(voice.audition && rows.exists(voice.row)));
    }

    /// Whether anything is still sounding.
    pub fn ringing(&self) -> bool {
        self.voices.iter().any(|voice| voice.sound.active())
    }

    /// Fades out every sample: on bypass and when the plugin is reset.
    pub fn fade_out_all(&mut self) {
        self.fade_out(|_| true);
    }

    /// Fades out what the steps started, on every block while the song is stopped.
    pub fn fade_out_steps(&mut self) {
        self.fade_out(|voice| !voice.audition);
    }

    fn fade_out(&mut self, which: impl Fn(&RowVoice) -> bool) {
        for voice in self.voices.iter_mut().filter(|voice| which(voice)) {
            voice.sound.kill();
        }
    }

    /// Starts a hit at the point rendered so far, over the fade of the row's last one and of its
    /// choke group. A row without a sample still chokes.
    pub fn hit(&mut self, hit: &RowHit) {
        self.start(hit, false);
    }

    /// Plays a row's sample once, from the window.
    pub fn audition(&mut self, row: usize) {
        self.start(&RowHit { timing: 0, row, velocity: AUDITION_VELOCITY, semitones: 0 }, true);
    }

    fn start(&mut self, hit: &RowHit, audition: bool) {
        let chokes = self.chokes;
        let choke = chokes[hit.row];
        self.fade_out(|voice| voice.row == hit.row || (choke != 0 && chokes[voice.row] == choke));

        let Some(sample) = self.samples[hit.row].clone() else { return };
        if !self.voices.iter().any(|voice| voice.row == hit.row && voice.sound.active()) {
            // Nothing of the row sounds, so its level has nothing to glide from.
            let level = &self.levels[hit.row];
            level.smoother.reset(level.target);
        }
        // At most one voice per row isn't fading, so when none is free, one of the fading ones is
        // taken: the closest to silence.
        let free = self.voices.iter().position(|voice| !voice.sound.active()).or_else(|| {
            let fading = (0..VOICES).filter(|&i| !self.voices[i].sound.sounding());
            fading.min_by(|&a, &b| self.voices[a].sound.fade().total_cmp(&self.voices[b].sound.fade()))
        });
        let Some(voice) = free.map(|i| &mut self.voices[i]) else { return };
        // Open Pad Sampler's velocity curve: half the velocity is about -12 dB.
        let velocity = hit.velocity as f32 / 127.0;
        voice.row = hit.row;
        voice.audition = audition;
        voice.settings = Settings { semitones: hit.semitones as f32, gain: velocity * velocity, ..Settings::default() };
        voice.sound.start(sample, &voice.settings, self.sample_rate);
    }

    /// Adds the next `range.len()` samples to `range` of a stereo output. Does nothing without one.
    pub fn render(&mut self, output: &mut [&mut [f32]], range: Range<usize>) {
        let [left, right, ..] = output else { return };
        let (Some(left), Some(right)) = (left.get_mut(range.clone()), right.get_mut(range)) else { return };
        for (left, right) in left.chunks_mut(CHUNK).zip(right.chunks_mut(CHUNK)) {
            for row in 0..ROWS {
                self.render_row(row, left, right);
            }
        }
    }

    /// Adds at most [`CHUNK`] samples of one row.
    fn render_row(&mut self, row: usize, left: &mut [f32], right: &mut [f32]) {
        let mut voices = self.voices.iter_mut().filter(|voice| voice.row == row && voice.sound.active()).peekable();
        if voices.peek().is_none() {
            return;
        }
        let [row_left, row_right] = &mut self.scratch;
        let (row_left, row_right) = (&mut row_left[..left.len()], &mut row_right[..right.len()]);
        row_left.fill(0.0);
        row_right.fill(0.0);
        for voice in voices {
            voice.sound.render(&voice.settings, row_left, row_right);
        }
        // A float file can hold NaNs, infinities and subnormals. They are silence here.
        let clean = |x: f32| if x.is_normal() { x } else { 0.0 };
        let smoother = &self.levels[row].smoother;
        for ((l, r), (row_l, row_r)) in left.iter_mut().zip(right).zip(row_left.iter().zip(row_right.iter())) {
            let level = smoother.next();
            *l += clean(row_l * level);
            *r += clean(row_r * level);
        }
    }
}

#[cfg(test)]
mod tests;
