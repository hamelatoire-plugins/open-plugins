//! The notes waiting to be sent (ADR 0003). Each note-on is late by its own delay, and its note-off by
//! the same delay plus what lengthens the note.
//!
//! Two events of one key never change places, so a note can't end before it starts and a repeated key
//! can't be cut by the note before. Times are in samples since the plugin started, so the host's
//! blocks change nothing. The queue is sized in [`Queue::new`] and nothing here allocates after it: when
//! it's full, the event due first is sent early, never dropped.

use nice_plug::prelude::NoteEvent;
use std::collections::VecDeque;

pub type Midi = NoteEvent<()>;

/// How many events can wait at once.
pub const CAPACITY: usize = 1024;
const CHANNELS: usize = 16;
const KEYS: usize = 128;

/// How far a note's two ends move, in samples.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shift {
    /// How late the note starts and ends.
    pub delay: u64,
    /// How much later than that it ends.
    pub extra: u64,
}

/// One key of one channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot(usize);

impl Slot {
    /// `None` for a channel or a key that MIDI doesn't have.
    pub fn new(channel: u8, key: u8) -> Option<Self> {
        let (channel, key) = (channel as usize, key as usize);
        (channel < CHANNELS && key < KEYS).then_some(Self(channel * KEYS + key))
    }

    fn matches(self, channel: Option<u8>, key: Option<u8>) -> bool {
        channel.is_none_or(|c| c as usize == self.0 / KEYS) && key.is_none_or(|k| k as usize == self.0 % KEYS)
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct KeyState {
    /// The shift of the last note pressed on the key.
    shift: Shift,
    /// The latest an event of the key is due, before lengthening. The next one is due no earlier.
    latest: u64,
}

#[derive(Clone, Copy, Debug)]
struct Waiting {
    due: u64,
    slot: Slot,
    event: Midi,
    /// Whether this is a lengthened note-off, which the key's next note-on cuts short.
    lengthened: bool,
}

/// In every method, `send` gets the sample to send an event on, and says whether the host took it.
pub struct Queue {
    /// By the sample they're due on, then in the order they came.
    waiting: VecDeque<Waiting>,
    keys: Vec<KeyState>,
}

impl Default for Queue {
    fn default() -> Self {
        Self::new()
    }
}

impl Queue {
    pub fn new() -> Self {
        Self { waiting: VecDeque::with_capacity(CAPACITY), keys: vec![KeyState::default(); CHANNELS * KEYS] }
    }

    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    /// Starts a note, played at `at`.
    pub fn press(&mut self, at: u64, slot: Slot, shift: Shift, event: Midi, send: &mut impl FnMut(u64, Midi) -> bool) {
        let state = &mut self.keys[slot.0];
        // No earlier than the end of the key's last note, so that note keeps its length. That end was
        // played before `at` and is no later than the longest delay, so nor is this.
        let due = (at + shift.delay).max(state.latest);
        // The note-off is as late as the note-on turns out to be.
        *state = KeyState { shift: Shift { delay: due - at, ..shift }, latest: due };
        // A lengthened note gives way to the next one on its key.
        for i in 0..self.waiting.len() {
            if self.waiting[i].slot == slot && self.waiting[i].lengthened && self.waiting[i].due > due {
                if let Some(end) = self.waiting.remove(i) {
                    self.insert(Waiting { due, lengthened: false, ..end });
                }
            }
        }
        self.push(at, Waiting { due, slot, event, lengthened: false }, send);
    }

    /// Ends the key's note, released at `at`.
    pub fn release(&mut self, at: u64, slot: Slot, event: Midi, send: &mut impl FnMut(u64, Midi) -> bool) {
        let state = &mut self.keys[slot.0];
        state.latest = (at + state.shift.delay).max(state.latest);
        let (due, extra) = (state.latest + state.shift.extra, state.shift.extra);
        self.push(at, Waiting { due, slot, event, lengthened: extra > 0 }, send);
    }

    /// Delays an event about the key's note as much as the note.
    pub fn follow_note(&mut self, at: u64, slot: Slot, event: Midi, send: &mut impl FnMut(u64, Midi) -> bool) {
        let state = &mut self.keys[slot.0];
        state.latest = (at + state.shift.delay).max(state.latest);
        let due = state.latest;
        self.push(at, Waiting { due, slot, event, lengthened: false }, send);
    }

    /// Sends what is due up to and on the sample `through`.
    pub fn send_due(&mut self, through: u64, send: &mut impl FnMut(u64, Midi) -> bool) {
        while let Some(first) = self.waiting.front() {
            if first.due > through || !send(first.due, first.event) {
                return;
            }
            self.waiting.pop_front();
        }
    }

    /// Sends everything waiting on the matching keys at `at`, in order, and forgets their notes' shifts,
    /// so what comes next for those notes isn't delayed. `None` matches every channel or key.
    pub fn send_matching(&mut self, at: u64, channel: Option<u8>, key: Option<u8>, send: &mut impl FnMut(u64, Midi) -> bool) {
        let mut i = 0;
        while let Some(&waiting) = self.waiting.get(i) {
            if !waiting.slot.matches(channel, key) {
                i += 1;
                continue;
            }
            self.waiting.remove(i);
            if !send(at, waiting.event) {
                // Before what is due later, and after what was kept before it.
                self.insert(Waiting { due: at, lengthened: false, ..waiting });
                i += 1;
            }
        }
        for (i, state) in self.keys.iter_mut().enumerate() {
            if Slot(i).matches(channel, key) {
                *state = KeyState::default();
            }
        }
    }

    /// Forgets the notes that haven't started: for a reset, after which their note-offs may never come.
    pub fn drop_note_ons(&mut self) {
        self.waiting.retain(|waiting| !matches!(waiting.event, NoteEvent::NoteOn { .. }));
    }

    fn push(&mut self, at: u64, waiting: Waiting, send: &mut impl FnMut(u64, Midi) -> bool) {
        if self.waiting.len() >= CAPACITY {
            if let Some(first) = self.waiting.pop_front() {
                send(at, first.event);
            }
        }
        self.insert(waiting);
    }

    /// Puts an event after those due on the same sample. There must be room.
    fn insert(&mut self, waiting: Waiting) {
        let place = self.waiting.partition_point(|other| other.due <= waiting.due);
        self.waiting.insert(place, waiting);
    }
}

/// The event at another sample of the block.
pub fn with_timing(mut event: Midi, to: u32) -> Midi {
    match &mut event {
        NoteEvent::NoteOn { timing, .. }
        | NoteEvent::NoteOff { timing, .. }
        | NoteEvent::Choke { timing, .. }
        | NoteEvent::PolyPressure { timing, .. }
        | NoteEvent::PolyVolume { timing, .. }
        | NoteEvent::PolyPan { timing, .. }
        | NoteEvent::PolyTuning { timing, .. }
        | NoteEvent::PolyVibrato { timing, .. }
        | NoteEvent::PolyExpression { timing, .. }
        | NoteEvent::PolyBrightness { timing, .. } => *timing = to,
        // Nothing else waits: `kind` in lib.rs passes it on.
        _ => {}
    }
    event
}
