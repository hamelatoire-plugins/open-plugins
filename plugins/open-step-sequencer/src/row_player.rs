//! Plays the rows (ADR 0016): finds each row's hits on the steps the note line plays, and sends
//! each one's MIDI note. It hands every hit to `row_sampler.rs`, which plays the sample.
//!
//! The hits come from the song position, like the note line's (ADR 0003), and every note sent is
//! tracked until its note-off (ADR 0005). Nothing here allocates or locks after construction.

use crate::pattern::{raw_to_pitch, MAX_RATCHET};
use crate::rows::{RowLane, Rows, ROWS};
use crate::sequencer::{hash, lane_step, Event, Settings, Stretch};

/// Channel 10, the usual drum channel, counted from 0.
pub const DRUM_CHANNEL: u8 = 9;
/// The most events one block can produce: 16 rows repeating 8 times on each of 16 steps.
const MAX_EVENTS: usize = 2 * MAX_HITS * 16;
/// The most hits one step can have.
const MAX_HITS: usize = ROWS * MAX_RATCHET as usize;
/// How much of the time to the row's next repeat or step a note lasts: the note line's default gate.
const GATE: f64 = 0.5;
/// What a row's chance is hashed for, plus the row. The note line uses 1 and 2.
const CHANCE_PURPOSE: u64 = 16;
/// How many MIDI keys there are.
const KEYS: usize = 128;

/// A hit of a row, for its sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowHit {
    /// Its sample in the block.
    pub timing: u32,
    pub row: usize,
    pub velocity: u8,
    /// From the recorded pitch.
    pub semitones: i32,
}

/// One hit of a row inside a stretch.
#[derive(Debug, Clone, Copy, Default)]
struct Hit {
    /// Counted from the start of the stretch.
    sample: i64,
    row: usize,
    note: u8,
    velocity: u8,
    semitones: i32,
    /// When its MIDI note ends.
    end_beat: f64,
}

/// A note that is sounding, and when it ends.
#[derive(Debug, Clone, Copy, Default)]
struct Pending {
    note: u8,
    end_beat: f64,
}

pub struct RowPlayer {
    /// At most one for each key, since a repeated note ends the one before it.
    pending: [Pending; KEYS],
    pending_len: usize,
    /// Always has room left for the note-off of every pending note.
    events: Vec<Event>,
    /// Each row's latest hit already handled, so one on a block boundary plays once.
    last_hit_beat: [f64; ROWS],
}

impl Default for RowPlayer {
    fn default() -> Self {
        Self {
            pending: [Pending::default(); KEYS],
            pending_len: 0,
            events: Vec::with_capacity(MAX_EVENTS),
            last_hit_beat: [f64::NEG_INFINITY; ROWS],
        }
    }
}

impl RowPlayer {
    /// Starts a block: forgets the previous block's events.
    pub fn begin_block(&mut self) {
        self.events.clear();
    }

    /// The block's events, in time order. Call after the last [`RowPlayer::run`] of a block.
    pub fn events(&mut self) -> impl Iterator<Item = Event> + '_ {
        // On the same sample, note-offs go first, so a repeated note restarts cleanly. An
        // insertion sort: stable, allocation-free and fast on the nearly sorted list.
        let order = |event: &Event| (event.timing(), matches!(event, Event::NoteOn { .. }));
        for i in 1..self.events.len() {
            let mut j = i;
            while j > 0 && order(&self.events[j - 1]) > order(&self.events[j]) {
                self.events.swap(j - 1, j);
                j -= 1;
            }
        }
        self.events.iter().copied()
    }

    /// Ends every sounding note at `timing`: on stop, on a jump, on a pattern change, on
    /// bypass and when the plugin is reset.
    pub fn all_notes_off(&mut self, timing: u32) {
        while self.pending_len > 0 {
            self.end_note(self.pending_len - 1, timing);
        }
    }

    /// Plays the rows of `pattern` over a stretch the note line has just played. `on_hit` gets every
    /// hit, whether or not the rows send MIDI, in time order, and in the rows' order on one sample.
    pub fn run(&mut self, stretch: &Stretch, settings: &Settings, pattern: usize, rows: &Rows, mut on_hit: impl FnMut(RowHit)) {
        if !stretch.continuous {
            self.all_notes_off(stretch.offset);
            self.last_hit_beat = [f64::NEG_INFINITY; ROWS];
        }
        let midi = rows.midi();
        for (n, start, next) in stretch.steps(settings) {
            let mut hits = [Hit::default(); MAX_HITS];
            let len = self.hits_of_step(n, start, next, stretch, settings, pattern, rows, &mut hits);
            // Rows with different ratchets interleave, and notes have to be tracked in time order.
            let hits = &mut hits[..len];
            hits.sort_unstable_by_key(|hit| (hit.sample, hit.row));
            for hit in hits {
                self.release_until(stretch, hit.sample, true);
                if midi {
                    self.play(hit, stretch);
                }
                let timing = stretch.offset + hit.sample as u32;
                on_hit(RowHit { timing, row: hit.row, velocity: hit.velocity, semitones: hit.semitones });
            }
        }
        self.release_until(stretch, stretch.len as i64, false);
    }

    /// Fills `hits` with those of the song's step `n` that fall in the stretch and are heard, and
    /// says how many there are.
    #[allow(clippy::too_many_arguments)]
    fn hits_of_step(
        &mut self,
        n: i64,
        start: f64,
        next: f64,
        stretch: &Stretch,
        settings: &Settings,
        pattern: usize,
        rows: &Rows,
        hits: &mut [Hit; MAX_HITS],
    ) -> usize {
        let heard = rows.heard();
        let mut len = 0;
        for (row, last_hit_beat) in self.last_hit_beat.iter_mut().enumerate().filter(|(row, _)| rows.exists(*row)) {
            let step = lane_step(settings.direction, n, rows.length(pattern, row), settings.seed);
            let at = |lane| rows.step(pattern, row, lane, step);
            let chance = at(RowLane::Chance) as u64;
            let plays = heard[row] && at(RowLane::On) != 0 && hash(settings.seed, n, CHANCE_PURPOSE + row as u64) % 100 < chance;
            let ratchets = at(RowLane::Ratchet).max(1);
            let hit_len = (next - start) / ratchets as f64;
            for k in 0..ratchets {
                let beat = start + hit_len * k as f64;
                let sample = stretch.sample_of(beat);
                if beat <= *last_hit_beat || sample < 0 || sample >= stretch.len as i64 {
                    continue;
                }
                *last_hit_beat = beat;
                if plays && len < MAX_HITS {
                    let (note, velocity) = (rows.settings(row).note, at(RowLane::Velocity));
                    let semitones = raw_to_pitch(at(RowLane::Pitch));
                    hits[len] = Hit { sample, row, note, velocity, semitones, end_beat: beat + hit_len * GATE };
                    len += 1;
                }
            }
        }
        len
    }

    /// Sends the note-offs of notes ending before the sample `before` of the stretch, and at a hit
    /// (`at_hit`) of those ending on it too.
    fn release_until(&mut self, stretch: &Stretch, before: i64, at_hit: bool) {
        let mut i = 0;
        while i < self.pending_len {
            let end = stretch.sample_of(self.pending[i].end_beat);
            if end < before || (at_hit && end == before) {
                self.end_note(i, stretch.offset + end.max(0) as u32);
            } else {
                i += 1;
            }
        }
    }

    fn end_note(&mut self, i: usize, timing: u32) {
        self.events.push(Event::NoteOff { timing, note: self.pending[i].note, channel: DRUM_CHANNEL });
        self.pending_len -= 1;
        self.pending[i] = self.pending[self.pending_len];
    }

    fn play(&mut self, hit: &Hit, stretch: &Stretch) {
        let timing = stretch.offset + hit.sample as u32;
        // Two rows can share a note. On one sample they send it once, at the louder velocity.
        let started = self.events.iter_mut().rev().take_while(|event| event.timing() == timing).find_map(|event| match event {
            Event::NoteOn { note, velocity, .. } if *note == hit.note => Some(velocity),
            _ => None,
        });
        let sounding = (0..self.pending_len).find(|&i| self.pending[i].note == hit.note);
        if let (Some(velocity), Some(i)) = (started, sounding) {
            *velocity = hit.velocity.max(*velocity);
            self.pending[i].end_beat = self.pending[i].end_beat.max(hit.end_beat);
            return;
        }
        // A note only starts if its note-off is sure to fit, with those of all the others.
        if self.events.len() + self.pending_len + 2 > MAX_EVENTS {
            return;
        }
        if let Some(i) = sounding {
            self.end_note(i, timing);
        }
        self.events.push(Event::NoteOn { timing, note: hit.note, velocity: hit.velocity, channel: DRUM_CHANNEL });
        self.pending[self.pending_len] = Pending { note: hit.note, end_beat: hit.end_beat };
        self.pending_len += 1;
    }
}

#[cfg(test)]
mod tests;
