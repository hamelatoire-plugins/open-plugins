//! The arpeggio's timing: turns the host's transport and the held keys into note-ons and note-offs.
//!
//! Steps are on the song's grid (ADR 0001): step `n` starts at `n` step lengths, on the first sample
//! at or after it. One note sounds at a time, and it is remembered until its note-off is sent.
//! Events come out in time order, so nothing is stored or sorted, and nothing here allocates.

use crate::order::{pick, Direction, Held, Note};
use nice_plug::prelude::Enum;

/// How far, in beats, the song position may be from where the last stretch ended before it counts
/// as a jump. A tempo that ramps inside a long block lands a little off, and must not restart the
/// pattern; a loop or a click on the timeline moves much further.
pub const JUMP_BEATS: f64 = 1.0 / 32.0;
/// Allows for rounding when deciding which sample an event lands on.
const SAMPLE_EPSILON: f64 = 1e-6;

/// The length of a step. The same choices and ids as Open Step Sequencer's.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rate {
    #[id = "1/4"]
    #[name = "1/4"]
    Quarter,
    #[id = "1/4t"]
    #[name = "1/4 T"]
    QuarterTriplet,
    #[id = "1/4d"]
    #[name = "1/4 D"]
    QuarterDotted,
    #[id = "1/8"]
    #[name = "1/8"]
    Eighth,
    #[id = "1/8t"]
    #[name = "1/8 T"]
    EighthTriplet,
    #[id = "1/8d"]
    #[name = "1/8 D"]
    EighthDotted,
    #[id = "1/16"]
    #[name = "1/16"]
    Sixteenth,
    #[id = "1/16t"]
    #[name = "1/16 T"]
    SixteenthTriplet,
    #[id = "1/16d"]
    #[name = "1/16 D"]
    SixteenthDotted,
    #[id = "1/32"]
    #[name = "1/32"]
    ThirtySecond,
    #[id = "1/32t"]
    #[name = "1/32 T"]
    ThirtySecondTriplet,
    #[id = "1/32d"]
    #[name = "1/32 D"]
    ThirtySecondDotted,
}

impl Rate {
    /// The length of a step in quarter notes.
    pub fn beats(self) -> f64 {
        const TRIPLET: f64 = 2.0 / 3.0;
        const DOTTED: f64 = 1.5;
        match self {
            Rate::Quarter => 1.0,
            Rate::QuarterTriplet => TRIPLET,
            Rate::QuarterDotted => DOTTED,
            Rate::Eighth => 0.5,
            Rate::EighthTriplet => 0.5 * TRIPLET,
            Rate::EighthDotted => 0.5 * DOTTED,
            Rate::Sixteenth => 0.25,
            Rate::SixteenthTriplet => 0.25 * TRIPLET,
            Rate::SixteenthDotted => 0.25 * DOTTED,
            Rate::ThirtySecond => 0.125,
            Rate::ThirtySecondTriplet => 0.125 * TRIPLET,
            Rate::ThirtySecondDotted => 0.125 * DOTTED,
        }
    }
}

/// What the host's transport says at the first sample of a stretch.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timeline {
    pub playing: bool,
    /// Beats per minute.
    pub tempo: f64,
    /// The song position in quarter notes. Without one, it's counted from where playback started.
    pub pos_beats: Option<f64>,
    pub sample_rate: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub rate: Rate,
    pub direction: Direction,
    pub octaves: usize,
    /// The note length as a share of the step, 0 to 1.
    pub gate: f64,
    pub seed: u32,
}

/// `timing` is in samples from the block's start.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    On { timing: u32, note: Note },
    Off { timing: u32, note: Note },
}

#[derive(Debug, Clone, Default)]
pub struct Arp {
    /// The note that is sounding, and the beat it ends on.
    sounding: Option<(Note, f64)>,
    /// How many steps the pattern has played since it started.
    position: u64,
    /// Where the last stretch ended, in beats. `None` while stopped.
    expected_beat: Option<f64>,
    /// The next step to play, and the rate it was counted at. A step is taken from here once, so
    /// rounding at a block's edge can neither repeat it nor lose it.
    next_step: Option<(Rate, i64)>,
}

impl Arp {
    /// Whether a note is sounding.
    pub fn is_sounding(&self) -> bool {
        self.sounding.is_some()
    }

    /// Starts the pattern from its first note: call it when a key is pressed with none held.
    pub fn restart_pattern(&mut self) {
        self.position = 0;
    }

    /// Ends the note that is sounding, if there is one.
    pub fn release(&mut self, timing: u32, mut send: impl FnMut(Event)) {
        if let Some((note, _)) = self.sounding.take() {
            send(Event::Off { timing, note });
        }
    }

    /// Ends the note and forgets where the song was: for a stop, a bypass or a reset.
    pub fn stop(&mut self, timing: u32, send: impl FnMut(Event)) {
        self.release(timing, send);
        self.expected_beat = None;
        self.next_step = None;
        self.position = 0;
    }

    /// Plays `len` samples from `offset` in the block, with the keys held during them.
    pub fn run(&mut self, timeline: &Timeline, offset: u32, len: u32, settings: &Settings, held: &Held, mut send: impl FnMut(Event)) {
        if !timeline.playing {
            self.stop(offset, send);
            return;
        }
        let samples_per_beat = timeline.sample_rate as f64 * 60.0 / timeline.tempo;
        let from = timeline.pos_beats.or(self.expected_beat).unwrap_or(0.0);
        if !self.expected_beat.is_some_and(|expected| (from - expected).abs() <= JUMP_BEATS) {
            // Started or jumped: the note belongs to where the song was.
            self.stop(offset, &mut send);
        }
        self.expected_beat = Some(from + len as f64 / samples_per_beat);

        // The first sample at or after a beat, no earlier than `earliest`.
        let sample_of = |beat: f64, earliest: i64| (((beat - from) * samples_per_beat - SAMPLE_EPSILON).ceil() as i64).max(earliest);
        let len = len as i64;
        let step_beats = settings.rate.beats();
        let mut step = match self.next_step {
            Some((rate, step)) if rate == settings.rate => step,
            _ => ((from - SAMPLE_EPSILON / samples_per_beat) / step_beats).ceil() as i64,
        };
        let mut now = 0;
        loop {
            let beat = step as f64 * step_beats;
            let at = sample_of(beat, now);
            // The note ends before the step, on the same sample at the latest, so one key never
            // starts twice in a row.
            if let Some((note, end_beat)) = self.sounding {
                let end = if at < len { sample_of(end_beat, now).min(at) } else { sample_of(end_beat, now) };
                if end < len {
                    send(Event::Off { timing: offset + end as u32, note });
                    self.sounding = None;
                }
            }
            if at >= len {
                break;
            }
            if let Some(note) = pick(held, settings.direction, settings.octaves, self.position, step, settings.seed) {
                send(Event::On { timing: offset + at as u32, note });
                self.sounding = Some((note, beat + step_beats * settings.gate));
                self.position += 1;
            }
            step += 1;
            now = at;
        }
        self.next_step = Some((settings.rate, step));
    }
}
