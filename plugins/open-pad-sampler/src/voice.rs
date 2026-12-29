//! One playing pad: a voice from `crates/sample-voice`, with what the engine needs to know to find
//! it again: its pad, its choke group and the note that started it.

use crate::pad::{FilterMode, PadValues, PlayMode};
use sample_voice::{Filter, Settings};
use samples::Sample;
use std::sync::Arc;

/// What started a voice, so the matching note-off finds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    Note(u8),
    /// A click on the pad in the editor.
    Audition,
}

#[derive(Default)]
pub struct Voice {
    /// The sound. The rest describes it, and means nothing once it's silent.
    pub sound: sample_voice::Voice,
    /// The pad that was played, which lights up.
    pub pad: usize,
    /// The pad whose sound plays: the same pad, or the source pad with 16 levels.
    pub source: usize,
    pub trigger: Option<Trigger>,
    /// Higher is newer.
    pub age: u64,
    pub mode: PlayMode,
    pub choke: u8,
    pub output: u8,
    velocity: f32,
    extra_semitones: f32,
}

/// A pad's settings as the shared voice takes them, for a note of `velocity` (0 to 1) with
/// `extra_semitones` on top of the pad's tuning.
fn settings(values: &PadValues, velocity: f32, extra_semitones: f32) -> Settings {
    Settings {
        semitones: values.tune + extra_semitones + values.cents / 100.0,
        pitch_env_semitones: values.pitch_env,
        pitch_env_ms: values.pitch_env_ms,
        gain: values.gain(velocity),
        pan: values.pan,
        filter: match values.filter {
            FilterMode::Off => Filter::Off,
            FilterMode::LowPass => Filter::LowPass,
            FilterMode::HighPass => Filter::HighPass,
        },
        cutoff_hz: values.cutoff_for(velocity),
        filter_env_octaves: values.filter_env,
        filter_env_ms: values.filter_env_ms,
        resonance: values.resonance,
        attack_ms: values.attack_ms,
        decay_ms: values.decay_ms,
        sustain: values.sustain,
        release_ms: values.release_ms,
        start: values.start,
        end: values.end,
        reverse: values.reverse,
    }
}

impl Voice {
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        &mut self,
        pad: usize,
        source: usize,
        trigger: Trigger,
        sample: Arc<Sample>,
        values: &PadValues,
        velocity: f32,
        extra_semitones: f32,
        age: u64,
        sample_rate: f32,
    ) -> bool {
        // Dropping the voice's old sample never frees it here: the engine's table or the kit's
        // retired list still holds it (ADR 0005).
        if !self.sound.start(sample, &settings(values, velocity, extra_semitones), sample_rate) {
            return false;
        }
        self.pad = pad;
        self.source = source;
        self.trigger = Some(trigger);
        self.age = age;
        self.mode = values.mode;
        self.choke = values.choke;
        self.output = values.output;
        self.velocity = velocity;
        self.extra_semitones = extra_semitones;
        true
    }

    /// Adds the voice's next `left.len()` samples to `left` and `right`.
    pub fn render(&mut self, values: &PadValues, left: &mut [f32], right: &mut [f32]) {
        self.sound.render(&settings(values, self.velocity, self.extra_semitones), left, right);
    }
}
