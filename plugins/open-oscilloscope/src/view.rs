//! What the window shows: takes the samples from the audio thread's ring and makes the picture.

use crate::feed::Ring;
use crate::history::{History, Outline};
use crate::hold::{Crossing, LevelTrigger, PitchHold};
use crate::sweep::Sweep;
use crate::{Hold, Shared, MAX_MS};
use std::sync::atomic::Ordering;

/// How far into a picture held by a level its crossing is, as a share of the width.
pub const BEFORE: f64 = 0.1;
/// How long the last picture stays without another crossing, in seconds, when a level holds it, and
/// when it only stands in for the pitch.
const WAIT_SECONDS: f64 = 2.0;
const PITCH_WAIT_SECONDS: f64 = 0.25;
/// Before the picture, for finding the pitch at its start: four periods of 25 Hz.
const PITCH_SECONDS: f64 = 0.16;

/// The controls that choose what's in the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub hold: Hold,
    /// The signal that is watched: 0 for the track, 1 for the sidechain.
    pub from: usize,
    pub time_ms: f32,
    pub beats: f64,
    /// From -1 to 1.
    pub level: f32,
    pub rising: bool,
}

/// What a picture is held still by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Held {
    /// A note, in Hz.
    Pitch(f32),
    Crossing,
    /// Nothing: it ends with the newest sample.
    Nothing,
    Song,
    /// Beats that run by themselves, because the song doesn't.
    OwnBeats,
}

/// One frame of the window.
pub struct Picture {
    /// The track and the sidechain.
    pub lines: [Outline; 2],
    pub held: Held,
    /// Where a sweep draws now, from 0 to 1.
    pub playhead: Option<f32>,
}

impl Picture {
    /// Whether a signal is anything but digital silence.
    pub fn sounds(&self, signal: usize) -> bool {
        self.lines[signal].iter().flatten().any(|(_, y)| *y != 0.0)
    }
}

/// Everything that depends on the sample rate.
struct Heard {
    sample_rate: f32,
    history: History,
    trigger: LevelTrigger,
    pitch: PitchHold,
    found: Option<Found>,
}

/// The last answer from `PitchHold`, and the end of the history and the settings it was for.
struct Found {
    end: u64,
    settings: Settings,
    start: Option<(f64, f32)>,
}

#[derive(Default)]
pub struct View {
    /// How many of the ring's frames were taken.
    taken: u64,
    heard: Option<Heard>,
    sweep: Sweep,
}

impl View {
    /// Starts again from the next sample, as when the window opens.
    pub fn restart(&mut self, ring: &Ring) {
        self.taken = ring.written();
        self.heard = None;
        self.sweep.clear();
    }

    /// Takes the samples that arrived since the last call.
    pub fn listen(&mut self, shared: &Shared, settings: &Settings) {
        let sample_rate = shared.sample_rate.load(Ordering::Relaxed);
        if self.heard.as_ref().is_some_and(|heard| heard.sample_rate != sample_rate) {
            self.restart(&shared.ring);
        }
        let heard = self.heard.get_or_insert_with(|| {
            let seconds = 2.0 * MAX_MS as f64 / 1_000.0 + WAIT_SECONDS + PITCH_SECONDS;
            Heard {
                sample_rate,
                history: History::new((seconds * sample_rate as f64) as usize + shared.ring.readable() as usize),
                trigger: LevelTrigger::new(sample_rate),
                pitch: PitchHold::new(sample_rate),
                found: None,
            }
        });
        let (span, before, _) = timing(settings, sample_rate);
        // For the pitch, any upward crossing of zero stands in.
        let crossing = match settings.hold {
            Hold::Level => Crossing { level: settings.level, rising: settings.rising, after: span - before },
            _ => Crossing { level: 0.0, rising: true, after: span },
        };

        let written = shared.ring.written();
        let missed = written - self.taken > shared.ring.readable();
        if missed {
            self.taken = written - shared.ring.readable();
            heard.forget();
        }
        let whole = shared.ring.read(self.taken, written, |frame| {
            heard.trigger.push(heard.history.end(), frame.signals[settings.from], &crossing);
            heard.history.push(frame.signals);
            self.sweep.push(frame.beat, frame.signals, settings.beats);
        });
        self.taken = written;
        if !whole {
            heard.forget();
            self.sweep.clear();
        }
    }

    /// The picture for these settings, at most `columns` columns wide.
    pub fn picture(&mut self, shared: &Shared, settings: &Settings, columns: usize) -> Picture {
        if settings.hold == Hold::Tempo {
            return Picture {
                lines: [0, 1].map(|signal| self.sweep.outline(signal)),
                held: if shared.in_song.load(Ordering::Relaxed) { Held::Song } else { Held::OwnBeats },
                playhead: self.sweep.playhead(),
            };
        }
        let Some(heard) = &mut self.heard else {
            return Picture { lines: Default::default(), held: Held::Nothing, playhead: None };
        };
        let (span, _, _) = timing(settings, heard.sample_rate);
        let (start, held) = heard.start(settings);
        Picture { lines: [0, 1].map(|signal| heard.history.outline(start, span, signal, columns)), held, playhead: None }
    }
}

/// The picture's length, how much of it comes before a crossing, and how long it waits for another,
/// in samples.
fn timing(settings: &Settings, sample_rate: f32) -> (f64, f64, f64) {
    let span = settings.time_ms as f64 / 1_000.0 * sample_rate as f64;
    match settings.hold {
        Hold::Level => (span, BEFORE * span, WAIT_SECONDS * sample_rate as f64),
        _ => (span, 0.0, PITCH_WAIT_SECONDS * sample_rate as f64),
    }
}

impl Heard {
    fn forget(&mut self) {
        self.history.clear();
        self.trigger.reset();
        self.pitch.reset();
    }

    /// The sample number the picture starts at, and why.
    fn start(&mut self, settings: &Settings) -> (f64, Held) {
        let (span, before, wait) = timing(settings, self.sample_rate);
        let newest = self.history.end() as f64 - 1.0;
        if settings.hold == Hold::Pitch {
            // The tracker counts its readings, so it hears each moment once.
            let end = self.history.end();
            let found = match &self.found {
                Some(found) if (found.end, found.settings) == (end, *settings) => found.start,
                _ => self.pitch.find(&self.history, settings.from, span, self.sample_rate),
            };
            self.found = Some(Found { end, settings: *settings, start: found });
            if let Some((start, hz)) = found {
                return (start, Held::Pitch(hz));
            }
        }
        match self.trigger.held() {
            Some(at) if newest - (at - before + span) <= wait => (at - before, Held::Crossing),
            _ => (newest - span, Held::Nothing),
        }
    }
}
