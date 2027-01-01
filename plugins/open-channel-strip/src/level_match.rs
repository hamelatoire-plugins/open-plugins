//! How loud the strip's sound is before and after it, for the MATCH button (ADR 0024). It only
//! listens: the audio passes by untouched. Nothing here allocates.

use crate::strip::MAX_CHANNELS;
use k_weighting::{energy_to_lufs, KWeighting};

/// How long each reading is, in seconds: a BS.1770 gating block.
const BLOCK_SECONDS: f32 = 0.4;
/// How many readings the match looks back over: 4 seconds of sound.
const BLOCKS: usize = 10;
/// How many it needs before it gives an answer.
const ENOUGH: usize = 3;
/// A reading whose input is quieter than this isn't counted, so a pause keeps the last answer.
const QUIET_LUFS: f64 = -60.0;

pub struct LevelMatch {
    input: [KWeighting; MAX_CHANNELS],
    output: [KWeighting; MAX_CHANNELS],
    block_samples: usize,
    samples: usize,
    /// The input's and the output's energy so far in this reading.
    sums: [f64; 2],
    /// The last readings, as a ring.
    readings: [[f64; 2]; BLOCKS],
    next: usize,
    count: usize,
}

impl LevelMatch {
    pub fn new(sample_rate: f32) -> Self {
        let filters = [KWeighting::new(f64::from(sample_rate)); MAX_CHANNELS];
        Self {
            input: filters,
            output: filters,
            block_samples: ((BLOCK_SECONDS * sample_rate) as usize).max(1),
            samples: 0,
            sums: [0.0; 2],
            readings: [[0.0; 2]; BLOCKS],
            next: 0,
            count: 0,
        }
    }

    /// Forgets everything heard.
    pub fn reset(&mut self) {
        self.input.iter_mut().chain(&mut self.output).for_each(KWeighting::reset);
        self.samples = 0;
        self.sums = [0.0; 2];
        self.next = 0;
        self.count = 0;
    }

    /// Hears one frame going in and the same frame coming out. `output_gain` is the Output knob's
    /// gain on that frame, which is taken back out, so moving the knob doesn't change the answer.
    /// Returns true when a new reading is in.
    pub fn listen(&mut self, input: &[f32], output: &[f32], output_gain: f32) -> bool {
        for (filter, &x) in self.input.iter_mut().zip(input) {
            self.sums[0] += filter.process(f64::from(x)).powi(2);
        }
        let undo = 1.0 / f64::from(output_gain.max(1e-6));
        for (filter, &x) in self.output.iter_mut().zip(output) {
            self.sums[1] += filter.process(f64::from(x) * undo).powi(2);
        }
        self.samples += 1;
        if self.samples < self.block_samples {
            return false;
        }
        let reading = self.sums.map(|sum| sum / self.samples as f64);
        self.samples = 0;
        self.sums = [0.0; 2];
        if energy_to_lufs(reading[0]) < QUIET_LUFS {
            return false;
        }
        if let Some(slot) = self.readings.get_mut(self.next) {
            *slot = reading;
        }
        self.next = (self.next + 1) % BLOCKS;
        self.count = (self.count + 1).min(BLOCKS);
        true
    }

    /// The Output setting, in dB, that makes the strip as loud as what goes into it. `None` until
    /// it has heard enough, or while the strip lets nothing through.
    pub fn output_db(&self) -> Option<f32> {
        if self.count < ENOUGH {
            return None;
        }
        let sum = |side: usize| self.readings.iter().take(self.count).map(|reading| reading[side]).sum::<f64>();
        let db = energy_to_lufs(sum(0)) - energy_to_lufs(sum(1));
        db.is_finite().then_some(db as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dynamics::db_to_gain;
    use std::f32::consts::TAU;

    const RATE: f32 = 48_000.0;

    fn tone(i: usize) -> f32 {
        0.25 * (TAU * 1_000.0 * i as f32 / RATE).sin()
    }

    /// Plays a stereo tone through a strip that changes the level by `strip_db`.
    fn play(matcher: &mut LevelMatch, seconds: f32, strip_db: f32, output_db: f32) {
        for i in 0..(seconds * RATE) as usize {
            let (x, out) = (tone(i), db_to_gain(output_db));
            let y = x * db_to_gain(strip_db) * out;
            matcher.listen(&[x, x], &[y, y], out);
        }
    }

    #[test]
    fn it_gives_back_what_the_strip_took_whatever_the_output_knob_is_at() {
        for output_db in [-24.0, 0.0, 12.0] {
            let mut matcher = LevelMatch::new(RATE);
            play(&mut matcher, 2.0, -1.5, output_db);
            let db = matcher.output_db().unwrap();
            assert!((db - 1.5).abs() < 0.01, "{db} with Output at {output_db}");
        }
    }

    #[test]
    fn it_follows_a_changed_setting_within_four_seconds() {
        let mut matcher = LevelMatch::new(RATE);
        play(&mut matcher, 8.0, -6.0, 0.0);
        play(&mut matcher, 4.4, 3.0, 0.0);
        let db = matcher.output_db().unwrap();
        assert!((db + 3.0).abs() < 0.01, "{db}");
    }

    #[test]
    fn it_waits_for_enough_sound_and_keeps_its_answer_through_a_pause() {
        let mut matcher = LevelMatch::new(RATE);
        play(&mut matcher, 1.0, -3.0, 0.0);
        assert_eq!(matcher.output_db(), None);
        play(&mut matcher, 1.0, -3.0, 0.0);
        let before = matcher.output_db().unwrap();
        for _ in 0..(10.0 * RATE) as usize {
            matcher.listen(&[0.0; 2], &[0.0; 2], 1.0);
        }
        let after = matcher.output_db().unwrap();
        // The reading the pause cuts short still counts.
        assert!((before - after).abs() < 0.05, "{before} then {after}");
        matcher.reset();
        assert_eq!(matcher.output_db(), None);
    }

    #[test]
    fn a_strip_that_lets_nothing_through_has_no_match() {
        let mut matcher = LevelMatch::new(RATE);
        for i in 0..(2.0 * RATE) as usize {
            matcher.listen(&[tone(i)], &[0.0], 1.0);
        }
        assert_eq!(matcher.output_db(), None);
    }
}
