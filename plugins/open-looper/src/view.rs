//! What the audio thread tells the window: what the looper is doing, and the loop's waveform (ADR 0003).
//! Only atomics are shared, so neither thread waits for the other. A loop can be a minute long, so its
//! waveform is read a little with each block, and the window may see part of a new one for a moment.

use crate::looper::{Controls, Doing, Looper, Status};
use look::InOutPeaks;
use nice_plug::prelude::AtomicF32;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering::Relaxed};

/// The steps the loop's waveform is drawn in.
pub const STEPS: usize = 512;
/// How many of the loop's samples are read for each one played, at most. A minute's loop takes 4 seconds.
const READ_AHEAD: usize = 16;

/// Each state, at the number it's shared as.
const STATES: [Doing; 7] =
    [Doing::Nothing, Doing::Waiting, Doing::Recording, Doing::Finishing, Doing::Playing, Doing::Overdubbing, Doing::Stopped];

/// The switches that act when they're turned on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Presses {
    pub clear: bool,
    pub undo: bool,
    pub redo: bool,
}

/// The looper as the window sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    pub doing: Doing,
    pub record_held: bool,
    pub own_tempo: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    pub bars: u32,
    /// The loop's length in quarter notes, and in seconds.
    pub beats: f32,
    pub seconds: f32,
    /// Where in the loop it is, 0 to 1.
    pub position: f32,
}

pub struct Shared {
    pub levels: InOutPeaks,
    doing: AtomicU8,
    record_held: AtomicBool,
    own_tempo: AtomicBool,
    can_undo: AtomicBool,
    can_redo: AtomicBool,
    bars: AtomicU32,
    beats: AtomicF32,
    seconds: AtomicF32,
    position: AtomicF32,
    /// The loop's peaks, step by step, with the last overdub and without it.
    wave: [[AtomicF32; 2]; STEPS],
    /// The tempo a new loop is recorded at, and whether it's the host's.
    tempo_bpm: AtomicF32,
    host_tempo: AtomicBool,
    /// The switches as the engine last had them.
    clear: AtomicBool,
    undo: AtomicBool,
    redo: AtomicBool,
}

impl Default for Shared {
    fn default() -> Self {
        Self {
            levels: InOutPeaks::default(),
            doing: AtomicU8::default(),
            record_held: AtomicBool::default(),
            own_tempo: AtomicBool::default(),
            can_undo: AtomicBool::default(),
            can_redo: AtomicBool::default(),
            bars: AtomicU32::default(),
            beats: AtomicF32::default(),
            seconds: AtomicF32::default(),
            position: AtomicF32::default(),
            wave: std::array::from_fn(|_| Default::default()),
            tempo_bpm: AtomicF32::default(),
            host_tempo: AtomicBool::default(),
            clear: AtomicBool::default(),
            undo: AtomicBool::default(),
            redo: AtomicBool::default(),
        }
    }
}

impl Shared {
    /// Hands over the switches the engine has just been given, and the tempo.
    pub fn tell_controls(&self, controls: &Controls, host_tempo: bool) {
        self.clear.store(controls.clear, Relaxed);
        self.undo.store(controls.undo, Relaxed);
        self.redo.store(controls.redo, Relaxed);
        self.tempo_bpm.store(controls.tempo_bpm as f32, Relaxed);
        self.host_tempo.store(host_tempo, Relaxed);
    }

    fn tell_status(&self, status: &Status, sample_rate: f32) {
        self.doing.store(status.doing as u8, Relaxed);
        self.record_held.store(status.record_held, Relaxed);
        self.own_tempo.store(status.own_tempo, Relaxed);
        self.can_undo.store(status.can_undo, Relaxed);
        self.can_redo.store(status.can_redo, Relaxed);
        self.bars.store(status.bars, Relaxed);
        self.beats.store(status.beats as f32, Relaxed);
        self.seconds.store(status.samples as f32 / sample_rate, Relaxed);
        self.position.store(status.position as f32 / status.samples.max(1) as f32, Relaxed);
    }

    pub fn seen(&self) -> Seen {
        Seen {
            doing: STATES.get(self.doing.load(Relaxed) as usize).copied().unwrap_or_default(),
            record_held: self.record_held.load(Relaxed),
            own_tempo: self.own_tempo.load(Relaxed),
            can_undo: self.can_undo.load(Relaxed),
            can_redo: self.can_redo.load(Relaxed),
            bars: self.bars.load(Relaxed),
            beats: self.beats.load(Relaxed),
            seconds: self.seconds.load(Relaxed),
            position: self.position.load(Relaxed),
        }
    }

    pub fn presses(&self) -> Presses {
        Presses { clear: self.clear.load(Relaxed), undo: self.undo.load(Relaxed), redo: self.redo.load(Relaxed) }
    }

    /// The host's tempo, if it gives one.
    pub fn host_tempo(&self) -> Option<f32> {
        self.host_tempo.load(Relaxed).then(|| self.tempo_bpm.load(Relaxed))
    }

    /// The peak of each step, with the last overdub and without it.
    pub fn wave(&self) -> [[f32; 2]; STEPS] {
        std::array::from_fn(|step| self.wave[step].each_ref().map(|peak| peak.load(Relaxed)))
    }

    fn set_step(&self, step: usize, peaks: [f32; 2]) {
        for (to, peak) in self.wave[step].iter().zip(peaks) {
            to.store(peak, Relaxed);
        }
    }
}

/// The audio thread's side: which steps of the waveform have to be read, and how far it is with one.
pub struct Watch {
    told: Status,
    unread: [bool; STEPS],
    step: usize,
    /// The samples of `step` read so far, and their peaks.
    read: usize,
    peaks: [f32; 2],
}

impl Default for Watch {
    fn default() -> Self {
        Self { told: Status::default(), unread: [false; STEPS], step: 0, read: 0, peaks: [0.0; 2] }
    }
}

fn is_writing(doing: Doing) -> bool {
    matches!(doing, Doing::Recording | Doing::Finishing | Doing::Overdubbing)
}

impl Watch {
    /// Tells the window what the engine is doing, after each block of `frames`.
    pub fn tell(&mut self, shared: &Shared, engine: &Looper, frames: usize) {
        let status = engine.status();
        shared.tell_status(&status, engine.sample_rate());
        let told = std::mem::replace(&mut self.told, status);
        if status.samples == 0 {
            if told.samples > 0 {
                (0..STEPS).for_each(|step| shared.set_step(step, [0.0; 2]));
                self.unread = [false; STEPS];
            }
            return;
        }

        if (told.takes, told.samples) != (status.takes, status.samples) {
            // Another loop, or the same recording with its end moved: every step is somewhere else.
            let recorded = recorded(&status);
            for (step, unread) in self.unread.iter_mut().enumerate() {
                shared.set_step(step, [0.0; 2]);
                *unread = first_sample(step + 1, status.samples) <= recorded;
            }
            self.read = 0;
        } else {
            if told.overdubs != status.overdubs {
                self.unread = [true; STEPS];
            }
            // Either, since the writing can start or stop within the block.
            if is_writing(told.doing) || is_writing(status.doing) {
                self.leave_behind(told.position, &status, frames);
            }
        }
        self.read_some(shared, engine, &status, frames * READ_AHEAD);
    }

    /// Marks the steps written to since the last block, and the one it's in once the writing has stopped.
    fn leave_behind(&mut self, from: usize, status: &Status, frames: usize) {
        let step_of = |sample: usize| (sample * STEPS / status.samples).min(STEPS - 1);
        let moved = (status.position + status.samples - from.min(status.samples)) % status.samples;
        let (mut step, last) = (step_of(from), step_of(status.position));
        if moved > frames {
            // The song jumped, so the steps between weren't written to.
            self.unread[step] = true;
            step = last;
        }
        while step != last {
            self.unread[step] = true;
            step = (step + 1) % STEPS;
        }
        if !is_writing(status.doing) {
            self.unread[last] = true;
        }
    }

    /// Reads up to `budget` samples of the steps that need it, and hands over each step it finishes.
    fn read_some(&mut self, shared: &Shared, engine: &Looper, status: &Status, mut budget: usize) {
        for _ in 0..STEPS {
            if !self.unread[self.step] {
                self.step = (self.step + 1) % STEPS;
                (self.read, self.peaks) = (0, [0.0; 2]);
                continue;
            }
            let start = first_sample(self.step, status.samples);
            let end = first_sample(self.step + 1, status.samples).min(recorded(status));
            let from = (start + self.read).min(end);
            let to = end.min(from + budget);
            for i in from..to {
                for (peak, frame) in self.peaks.iter_mut().zip(engine.audio(i)) {
                    *peak = peak.max(frame[0].abs()).max(frame[1].abs());
                }
            }
            self.read += to - from;
            budget -= to - from;
            if to < end {
                return;
            }
            shared.set_step(self.step, self.peaks);
            self.unread[self.step] = false;
        }
    }
}

/// How much of the loop there is to read.
fn recorded(status: &Status) -> usize {
    if matches!(status.doing, Doing::Recording | Doing::Finishing) {
        status.position
    } else {
        status.samples
    }
}

/// The first sample of a step in a loop of `samples`.
fn first_sample(step: usize, samples: usize) -> usize {
    step * samples / STEPS
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::looper::Gains;

    const SR: f32 = 48_000.0;
    /// One bar at 120 BPM.
    const BAR: usize = 96_000;
    const OFF: Controls =
        Controls { record: false, play: true, clear: false, undo: false, redo: false, bars: 1, tempo_bpm: 120.0, beats_per_bar: 4.0 };

    struct Rig {
        engine: Looper,
        watch: Watch,
        shared: Shared,
        feedback: f32,
    }

    impl Rig {
        fn new() -> Self {
            Self { engine: Looper::new(SR, OFF), watch: Watch::default(), shared: Shared::default(), feedback: 1.0 }
        }

        /// Plays a steady level, telling the window after each block.
        fn play(&mut self, controls: Controls, samples: usize, level: f32) {
            for start in (0..samples).step_by(500) {
                let frames = 500.min(samples - start);
                nice_assert_no_alloc::assert_no_alloc(|| {
                    self.engine.begin_block(controls, None);
                    for _ in 0..frames {
                        self.engine.process_frame([level, -level], &Gains { dry: 1.0, wet: 1.0, feedback: self.feedback });
                    }
                    self.shared.tell_controls(&controls, false);
                    self.watch.tell(&self.shared, &self.engine, frames);
                });
            }
        }

        fn levels(&self, step: usize) -> [f32; 2] {
            self.shared.wave()[step]
        }
    }

    #[test]
    fn every_state_is_shared_as_its_own_number() {
        for (i, state) in STATES.into_iter().enumerate() {
            assert_eq!(state as usize, i, "{state:?}");
        }
    }

    #[test]
    fn a_recording_shows_up_as_its_made_and_a_shorter_one_fills_the_width() {
        let mut rig = Rig::new();
        let record = Controls { record: true, bars: 2, ..OFF };
        rig.play(record, BAR + BAR / 2, 0.5);
        let seen = rig.shared.seen();
        assert_eq!((seen.doing, seen.bars, seen.beats, seen.seconds, seen.position), (Doing::Recording, 2, 8.0, 4.0, 0.75));
        assert_eq!([0, 380, 390].map(|step| rig.levels(step)[0]), [0.5, 0.5, 0.0]);
        rig.play(OFF, 500, 0.5);
        assert_eq!(rig.shared.seen().doing, Doing::Finishing);
        // Off a little late after a bar line keeps the bar just played.
        let mut rig = Rig::new();
        rig.play(record, BAR + 5_000, 0.5);
        rig.play(OFF, 10_000, 0.0);
        let seen = rig.shared.seen();
        assert_eq!((seen.doing, seen.bars, seen.seconds), (Doing::Playing, 1, 2.0));
        // All but the end, which fades into the silence before the recording.
        assert_eq!(rig.shared.wave()[..STEPS - 2], [[0.5; 2]; STEPS - 2]);
    }

    #[test]
    fn an_overdub_shows_apart_from_the_loop_and_undo_only_changes_which_is_heard() {
        let mut rig = Rig::new();
        rig.play(Controls { record: true, ..OFF }, BAR, 0.25);
        // The first quarter of the next lap.
        rig.play(Controls { record: true, ..OFF }, BAR / 4, 0.5);
        assert_eq!(rig.shared.seen().doing, Doing::Overdubbing);
        rig.play(OFF, BAR / 4, 0.0);
        assert_eq!([rig.levels(60), rig.levels(300)], [[0.75, 0.25], [0.25, 0.25]]);
        assert!(rig.shared.seen().can_undo && !rig.shared.seen().can_redo);
        let before = rig.shared.wave();
        rig.play(Controls { undo: true, ..OFF }, 1_000, 0.0);
        assert!(!rig.shared.seen().can_undo && rig.shared.seen().can_redo);
        assert!(rig.shared.presses().undo);
        assert_eq!(rig.shared.wave(), before);
        // A new overdub replaces it for good.
        rig.play(Controls { record: true, ..OFF }, BAR, 0.0);
        assert_eq!(rig.levels(60), [0.25, 0.25]);
    }

    #[test]
    fn the_whole_waveform_is_right_whatever_was_done_to_the_loop() {
        let mut rig = Rig::new();
        rig.feedback = 0.5;
        let record = Controls { record: true, ..OFF };
        for (controls, samples, level) in [
            (record, BAR + BAR / 3, 0.5),
            (OFF, 7_000, 0.1),
            (record, 40_000, 0.2),
            (OFF, 100, 0.0),
            (record, 90_001, 0.3),
            (OFF, 50_000, 0.0),
        ] {
            rig.play(controls, samples, level);
        }
        for (step, shown) in rig.shared.wave().into_iter().enumerate() {
            let mut peaks = [0.0f32; 2];
            for i in first_sample(step, BAR)..first_sample(step + 1, BAR) {
                let audio = rig.engine.audio(i);
                peaks = std::array::from_fn(|c| peaks[c].max(audio[c][0].abs()));
            }
            // A step's last few samples can still have been fading when it was read.
            assert!((0..2).all(|c| (shown[c] - peaks[c]).abs() < 0.05), "step {step}: {shown:?}, not {peaks:?}");
        }
    }

    #[test]
    fn clearing_empties_the_waveform() {
        let mut rig = Rig::new();
        rig.play(Controls { record: true, ..OFF }, 2 * BAR, 0.5);
        rig.play(Controls { clear: true, ..OFF }, 1_000, 0.0);
        assert_eq!((rig.shared.seen().doing, rig.shared.seen().bars), (Doing::Nothing, 0));
        assert_eq!(rig.shared.wave(), [[0.0; 2]; STEPS]);
    }
}
