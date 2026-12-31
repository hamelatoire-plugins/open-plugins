//! Where each sample is in the song: its place in the bar, and whether the song jumped to get there.
//!
//! The position is worked out for every sample from the host's position at the block's start, so the
//! host's block size changes nothing. A loop that goes round inside a block is followed on its own sample.

use nice_plug::context::process::Transport;

/// Used when the host gives no tempo.
const DEFAULT_TEMPO: f64 = 120.0;
/// Beats in a bar when the host gives no time signature.
const DEFAULT_BAR_BEATS: f64 = 4.0;
/// How far, in beats, a sample can be from where the last one led before it counts as a jump. A tempo
/// that ramps inside a long block lands a little off, and is not a jump.
const JUMP_BEATS: f64 = 1.0 / 32.0;
/// Allows for rounding, in samples, so a step that starts on a sample does so at any block size.
const SAMPLE_EPSILON: f64 = 1e-3;

/// What the host says at a block's start.
#[derive(Clone, Copy, Debug)]
pub struct Block {
    playing: bool,
    /// In quarter notes. Without one, it's counted from where playback started.
    position: Option<f64>,
    beats_per_sample: f64,
    bar_start: f64,
    bar_beats: f64,
    /// The loop's start and end, in beats.
    looping: Option<(f64, f64)>,
}

impl Block {
    pub fn new(transport: &Transport) -> Self {
        let tempo = transport.tempo.filter(|tempo| tempo.is_finite() && *tempo > 0.0).unwrap_or(DEFAULT_TEMPO);
        let bar_beats = match (transport.time_sig_numerator, transport.time_sig_denominator) {
            (Some(numerator), Some(denominator)) if numerator > 0 && denominator > 0 => numerator as f64 * 4.0 / denominator as f64,
            _ => DEFAULT_BAR_BEATS,
        };
        Self {
            playing: transport.playing,
            position: transport.pos_beats().filter(|beat| beat.is_finite()),
            beats_per_sample: tempo / (60.0 * transport.sample_rate as f64),
            bar_start: transport.bar_start_pos_beats().filter(|beat| beat.is_finite()).unwrap_or(0.0),
            bar_beats,
            looping: transport.loop_range_beats().filter(|(start, end)| start.is_finite() && end.is_finite() && end > start),
        }
    }

    /// The tempo it goes by, the host's or not, for a sample rate in Hz.
    pub fn tempo_bpm(&self, sample_rate: f32) -> f64 {
        self.beats_per_sample * 60.0 * sample_rate as f64
    }

    /// A bar's length, in quarter notes.
    pub fn bar_beats(&self) -> f64 {
        self.bar_beats
    }

    pub fn beats_per_sample(&self) -> f64 {
        self.beats_per_sample
    }

    /// The song position of the block's sample `i`, if the host gives one.
    fn beat(&self, i: usize) -> Option<f64> {
        let position = self.position?;
        let beat = position + i as f64 * self.beats_per_sample;
        match self.looping {
            Some((start, end)) if position < end && beat + SAMPLE_EPSILON * self.beats_per_sample >= end => {
                Some(start + (beat - end).max(0.0) % (end - start))
            }
            _ => Some(beat),
        }
    }
}

/// One sample's place in the song.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// Beats since the bar started.
    pub bar_beat: f64,
    /// Whether the song started, looped or jumped here, so what was heard before isn't what comes
    /// before this in the song.
    pub jumped: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Song {
    /// The last sample's position, in beats. `None` while stopped.
    last: Option<f64>,
}

impl Song {
    pub fn reset(&mut self) {
        self.last = None;
    }

    /// The place of the block's sample `i`, or `None` while the host is stopped. Call it once for
    /// every sample, in order.
    #[inline]
    pub fn next(&mut self, block: &Block, i: usize) -> Option<Place> {
        if !block.playing {
            self.last = None;
            return None;
        }
        let expected = self.last.map(|last| last + block.beats_per_sample);
        let beat = block.beat(i).or(expected).unwrap_or(0.0);
        self.last = Some(beat);
        let bar_beat = (beat - block.bar_start + SAMPLE_EPSILON * block.beats_per_sample).rem_euclid(block.bar_beats);
        Some(Place { bar_beat, jumped: !expected.is_some_and(|expected| (beat - expected).abs() <= JUMP_BEATS) })
    }
}
