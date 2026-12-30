//! The loop engine (ADR 0001): records whole bars of the input, plays them round and overdubs, and
//! undoes the last overdub (ADR 0002).
//!
//! [`Looper::new`] allocates the longest loop, and nothing after it allocates. Every decision is made
//! per sample, from the song's position at that sample, so the host's block size changes nothing.

mod layers;

use layers::Layers;

/// The longest loop, in seconds.
pub const MAX_SECONDS: f32 = 60.0;
/// How long every fade and join takes, in seconds.
pub const FADE_SECONDS: f32 = 0.005;
/// Releasing Record up to this many beats after a bar line still ends the loop on that line.
const LATE_BEATS: f64 = 0.5;
/// How far the song and the reported position may part between two blocks before it counts as a jump, in beats.
/// A tempo ramp moves it by less.
const JUMP_BEATS: f64 = 0.02;
/// How far a loop may drift from the song before the start of a lap puts it right, in seconds. A loop is a
/// whole number of samples and a bar may not be, so it drifts by up to half a sample a lap.
const DRIFT_SECONDS: f64 = 0.001;

/// One stereo sample.
pub type Frame = [f32; 2];

/// The switches, and the grid a new loop is recorded on. Read at the start of each block.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Controls {
    pub record: bool,
    pub play: bool,
    /// Turning this on throws the loop away.
    pub clear: bool,
    /// Turning this on takes the last overdub out.
    pub undo: bool,
    /// Turning this on puts it back.
    pub redo: bool,
    /// The most bars a new loop records.
    pub bars: u32,
    /// Quarter notes per minute.
    pub tempo_bpm: f64,
    /// The length of a bar, in quarter notes.
    pub beats_per_bar: f64,
}

/// Where the song is at the start of a block, while the host plays. In quarter notes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Song {
    pub beats: f64,
    pub beats_per_sample: f64,
    /// The start of any bar near `beats`.
    pub bar_start: f64,
}

/// The gains, smoothed by the caller, all 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gains {
    /// The input, while the loop plays. It's at 1 otherwise.
    pub dry: f32,
    /// The loop.
    pub wet: f32,
    /// What an overdub keeps of the loop on each pass.
    pub feedback: f32,
}

/// A loop being recorded.
#[derive(Debug, Clone, Copy)]
struct Take {
    /// Samples recorded so far.
    recorded: usize,
    /// Where the loop will end, in samples.
    end: usize,
    max_bars: u32,
    bar_samples: f64,
    beats_per_bar: f64,
    late_samples: f64,
    /// The bar line it started on, in quarter notes. 0 if the host was stopped.
    origin: f64,
    /// Whether Record has been turned off, which settles `end`.
    released: bool,
    /// The loop's level, which fades in just before the end so the first repeat starts at full level.
    play: f32,
}

impl Take {
    fn samples(&self, bars: u32) -> usize {
        (bars as f64 * self.bar_samples).round() as usize
    }

    /// How many bars it will have.
    fn bars(&self) -> u32 {
        (self.end as f64 / self.bar_samples).round() as u32
    }
}

/// A finished loop.
#[derive(Debug, Clone, Copy)]
struct Loop {
    samples: usize,
    bars: u32,
    beats: f64,
    origin: f64,
}

#[derive(Debug, Clone, Copy)]
enum Phase {
    Empty,
    /// Waiting for the next bar line.
    Armed,
    Recording(Take),
    /// There is a loop, playing or stopped.
    Looping(Loop),
}

/// A place in the loop that is played and written, with its fades, all 0 to 1.
#[derive(Debug, Clone, Copy)]
struct Head {
    position: usize,
    play: f32,
    /// The input's level into the loop.
    dub: f32,
    /// How far the feedback applies.
    wear: f32,
}

impl Head {
    fn silent(position: usize) -> Self {
        Self { position, play: 0.0, dub: 0.0, wear: 0.0 }
    }
}

/// The last overdub, which lasts from Record on to Record off.
#[derive(Debug, Clone, Copy, Default)]
struct Overdub {
    /// Whether there has been one since the loop was recorded.
    exists: bool,
    /// It's still going on, or fading out.
    open: bool,
    undone: bool,
    /// How far it's faded out of what is heard, 0 to 1.
    out: f32,
}

/// What the looper is doing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Doing {
    #[default]
    Nothing = 0,
    /// Waiting for the next bar line to record from.
    Waiting,
    Recording,
    /// Recording until the bar line at the loop's end, with Record already off.
    Finishing,
    Playing,
    Overdubbing,
    /// There is a loop, and it isn't playing.
    Stopped,
}

/// What the window shows of the looper.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Status {
    pub doing: Doing,
    /// Record is on, and ignored until it has been off.
    pub record_held: bool,
    /// The loop's length, in samples and in bars, or the length a recording will have. 0 without one.
    pub samples: usize,
    pub bars: u32,
    /// Its length in quarter notes.
    pub beats: f64,
    /// Where it's being recorded or played, in samples. The start of a stopped loop.
    pub position: usize,
    /// The loop runs on its own, because the song's tempo isn't the one it was recorded at.
    pub own_tempo: bool,
    /// What Undo would take out, and what Redo would put back. Never both.
    pub can_undo: bool,
    pub can_redo: bool,
    /// How many recordings, and how many overdubs, have started. One more means other audio.
    pub takes: u32,
    pub overdubs: u32,
}

pub struct Looper {
    /// The loop's audio.
    memory: Layers,
    /// The input just before the recording, which the end of the loop fades into. As long as a fade.
    before: Vec<Frame>,
    before_next: usize,
    sample_rate: f64,
    fade_step: f32,
    phase: Phase,
    head: Option<Head>,
    /// The place just left, while it fades out.
    leaving: Option<Head>,
    overdub: Overdub,
    controls: Controls,
    /// Record is ignored until it has been off, so a session saved with it on doesn't start recording.
    record_held: bool,
    clearing: bool,
    song: Option<Song>,
    /// Samples since the start of the block.
    offset: usize,
    /// The song started or jumped, and the loop hasn't followed yet.
    jumped: bool,
    /// How many recordings and overdubs have started, for [`Status`].
    takes: u32,
    overdubs: u32,
}

/// Moves `value` one step of a fade towards on or off.
fn glide(value: &mut f32, on: bool, step: f32) {
    *value = if on { (*value + step).min(1.0) } else { (*value - step).max(0.0) };
}

/// Zero for what can't be heard or isn't a number, so neither stays in the loop.
fn clean(x: f32) -> f32 {
    if x.is_finite() && x.abs() > 1e-20 {
        x
    } else {
        0.0
    }
}

impl Looper {
    /// Allocates the longest loop at this sample rate. `controls` are the switches as they stand:
    /// Record, Clear, Undo and Redo only act once they are turned on from here.
    pub fn new(sample_rate: f32, controls: Controls) -> Self {
        let fade = ((sample_rate * FADE_SECONDS) as usize).max(1);
        Self {
            memory: Layers::new(((sample_rate * MAX_SECONDS) as usize).max(2 * fade)),
            before: vec![[0.0; 2]; fade],
            before_next: 0,
            sample_rate: sample_rate as f64,
            fade_step: 1.0 / fade as f32,
            phase: Phase::Empty,
            head: None,
            leaving: None,
            overdub: Overdub::default(),
            controls,
            record_held: controls.record,
            clearing: false,
            song: None,
            offset: 0,
            jumped: false,
            takes: 0,
            overdubs: 0,
        }
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate as f32
    }

    /// What it's doing after the last sample, for the window.
    pub fn status(&self) -> Status {
        let status = Status {
            record_held: self.record_held && self.controls.record,
            takes: self.takes,
            overdubs: self.overdubs,
            ..Status::default()
        };
        match self.phase {
            _ if self.clearing => status,
            Phase::Empty => status,
            Phase::Armed => Status { doing: Doing::Waiting, ..status },
            Phase::Recording(take) => {
                let (doing, bars) = (if take.released { Doing::Finishing } else { Doing::Recording }, take.bars());
                Status { doing, samples: take.end, bars, beats: bars as f64 * take.beats_per_bar, position: take.recorded, ..status }
            }
            Phase::Looping(this) => {
                let adding = self.overdub.open && !self.overdub.undone && self.recording_wanted();
                Status {
                    doing: match (self.playing_wanted(), adding) {
                        (false, _) => Doing::Stopped,
                        (true, true) => Doing::Overdubbing,
                        (true, false) => Doing::Playing,
                    },
                    samples: this.samples,
                    bars: this.bars,
                    beats: this.beats,
                    position: self.head.map_or(0, |head| head.position),
                    own_tempo: self.song.is_some() && self.place_in_song(&this).is_none(),
                    can_undo: self.overdub.exists && !self.overdub.undone,
                    can_redo: self.overdub.exists && self.overdub.undone,
                    ..status
                }
            }
        }
    }

    /// The loop's audio at `i` samples, with the last overdub and without it. `i` is under the recorded
    /// length.
    pub fn audio(&self, i: usize) -> [Frame; 2] {
        self.memory.both(i)
    }

    /// The host stopped and started its audio, perhaps with a new session's settings. The loop stays;
    /// Record waits until it's turned on again.
    pub fn resume(&mut self, controls: Controls) {
        self.controls = controls;
        self.record_held = controls.record;
        self.song = None;
    }

    /// A state was loaded with Record on: it waits until it's turned on again. Call it before
    /// [`Looper::begin_block`]. A recording or overdub that is going on ends as if Record was turned off.
    pub fn hold_record(&mut self) {
        self.record_held = true;
    }

    /// Takes the switches and the song's position for the samples that follow. `song` is `None`
    /// while the host is stopped.
    pub fn begin_block(&mut self, controls: Controls, song: Option<Song>) {
        if controls.clear && !self.controls.clear {
            self.clearing = true;
            self.record_held = true;
        }
        let pressed = (controls.undo && !self.controls.undo, controls.redo && !self.controls.redo);
        self.undo_or_redo(pressed);
        self.record_held &= controls.record;
        self.controls = controls;

        self.jumped |= match (self.song, song) {
            (Some(last), Some(now)) => {
                let expected = last.beats + self.offset as f64 * last.beats_per_sample;
                (now.beats - expected).abs() > JUMP_BEATS
            }
            (None, Some(_)) => true,
            (_, None) => false,
        };
        self.song = song;
        self.offset = 0;
    }

    /// Plays one sample. The input must be finite.
    pub fn process_frame(&mut self, input: Frame, gains: &Gains) -> Frame {
        self.change_phase();
        let recording = matches!(self.phase, Phase::Recording(_));
        let (looped, level) = match self.phase {
            Phase::Empty | Phase::Armed => ([0.0; 2], 0.0),
            Phase::Recording(take) => self.record_frame(take, input),
            Phase::Looping(this) => self.loop_frame(this, input, gains.feedback),
        };
        if !recording {
            self.before[self.before_next] = input;
            self.before_next = (self.before_next + 1) % self.before.len();
        }
        self.offset += 1;
        if level == 0.0 {
            return input;
        }
        let dry = 1.0 + (gains.dry - 1.0) * level.min(1.0);
        [0, 1].map(|c| clean(input[c] * dry + looped[c] * gains.wet))
    }

    /// Neither does anything without an overdub to take out or put back, and neither waits for one.
    fn undo_or_redo(&mut self, (undo, redo): (bool, bool)) {
        if self.clearing || !matches!(self.phase, Phase::Looping(_)) || !self.overdub.exists {
            return;
        }
        if undo && !self.overdub.undone {
            self.overdub.undone = true;
            // An overdub undone while it's being played ends there, or the rest of it would be a new one.
            self.record_held |= self.overdub.open && self.recording_wanted();
        } else if redo {
            self.overdub.undone = false;
        }
    }

    fn recording_wanted(&self) -> bool {
        self.controls.record && !self.record_held
    }

    fn playing_wanted(&self) -> bool {
        self.controls.play && !self.clearing
    }

    /// The song's position at this sample, in quarter notes.
    fn beats_now(&self, song: &Song) -> f64 {
        song.beats + self.offset as f64 * song.beats_per_sample
    }

    /// The bar line on this sample, if there is one, in quarter notes.
    fn bar_line(&self, song: &Song) -> Option<f64> {
        let (now, bar) = (self.beats_now(song), self.controls.beats_per_bar);
        let line = song.bar_start + ((now - song.bar_start) / bar).round() * bar;
        // A little over half a sample, so rounding can't put a line between two samples.
        ((now - line).abs() <= 0.501 * song.beats_per_sample).then_some(line)
    }

    fn change_phase(&mut self) {
        if self.clearing {
            let fading = match self.phase {
                Phase::Empty | Phase::Armed => false,
                Phase::Recording(take) => take.play > 0.0,
                Phase::Looping(_) => self.head.is_some() || self.leaving.is_some(),
            };
            if !fading {
                self.phase = Phase::Empty;
                self.clearing = false;
            }
        }
        if matches!(self.phase, Phase::Empty) && self.recording_wanted() {
            match self.song {
                Some(_) => self.phase = Phase::Armed,
                None => self.start_take(0.0),
            }
        }
        if matches!(self.phase, Phase::Armed) {
            if !self.recording_wanted() {
                self.phase = Phase::Empty;
            } else if let Some(line) = self.song.and_then(|song| self.bar_line(&song)) {
                self.start_take(line);
            }
        }
        if let Phase::Recording(take) = self.phase {
            if !take.released && !self.recording_wanted() {
                self.release(take);
            }
        }
    }

    fn start_take(&mut self, origin: f64) {
        let beat_samples = 60.0 / self.controls.tempo_bpm * self.sample_rate;
        let longest = self.memory.frames() as f64;
        // Room for the fade at each end, and never more than the memory.
        let bar_samples = (self.controls.beats_per_bar * beat_samples).clamp(2.0 * self.before.len() as f64, longest);
        let max_bars = self.controls.bars.clamp(1, (longest / bar_samples) as u32);
        let mut take = Take {
            recorded: 0,
            end: 0,
            max_bars,
            bar_samples,
            beats_per_bar: self.controls.beats_per_bar,
            late_samples: (LATE_BEATS * beat_samples).min(bar_samples / 2.0),
            origin,
            released: false,
            play: 0.0,
        };
        take.end = take.samples(max_bars);
        self.overdub = Overdub::default();
        self.takes = self.takes.wrapping_add(1);
        self.phase = Phase::Recording(take);
    }

    /// Record was turned off: the loop ends on the bar line just passed, or else on the next one.
    fn release(&mut self, mut take: Take) {
        take.released = true;
        let whole = ((take.recorded as f64 + 0.5) / take.bar_samples) as u32;
        let late = take.recorded.saturating_sub(take.samples(whole));
        if whole >= 1 && late as f64 <= take.late_samples {
            take.end = take.samples(whole);
            self.finish(take, Head::silent(late));
        } else {
            take.end = take.samples((whole + 1).min(take.max_bars));
            self.phase = Phase::Recording(take);
        }
    }

    fn record_frame(&mut self, mut take: Take, input: Frame) -> (Frame, f32) {
        *self.memory.newest(take.recorded) = input;
        let left = take.end - take.recorded;
        let mut looped = [0.0; 2];
        if left <= self.before.len() {
            glide(&mut take.play, self.playing_wanted(), self.fade_step);
            looped = self.before(self.before.len() - left).map(|x| x * take.play);
        }
        take.recorded += 1;
        if left > 1 {
            self.phase = Phase::Recording(take);
        } else {
            let dub = if self.recording_wanted() && self.playing_wanted() { 1.0 } else { 0.0 };
            self.finish(take, Head { position: 0, play: take.play, dub, wear: 0.0 });
        }
        (looped, take.play)
    }

    /// The input that came before the recording, oldest first.
    fn before(&self, i: usize) -> Frame {
        self.before[(self.before_next + i) % self.before.len()]
    }

    /// Makes the recording a loop. Its end fades into what came just before its start, so the
    /// loop's first note keeps its attack.
    fn finish(&mut self, take: Take, head: Head) {
        let fade = self.before.len();
        let carries_on = head.dub > 0.0;
        if carries_on {
            self.start_overdub();
        }
        for i in 0..fade {
            let t = (i + 1) as f32 * self.fade_step;
            let (at, before) = (take.end - fade + i, self.before(i));
            let end = *self.memory.newest(at);
            let joined = |kept: f32| [0, 1].map(|c| clean(end[c] * kept + before[c] * t));
            if carries_on {
                // The overdub goes on with the input at full level, so the end isn't faded in it. Without
                // the overdub it has to be, or undoing it would leave a click at the join.
                *self.memory.overdub(at) = joined(1.0);
                *self.memory.without_overdub(at) = joined(1.0 - t);
            } else {
                *self.memory.newest(at) = joined(1.0 - t);
            }
        }
        let bars = take.bars();
        self.phase = Phase::Looping(Loop { samples: take.end, bars, beats: bars as f64 * take.beats_per_bar, origin: take.origin });
        self.head = Some(head);
    }

    /// Where the song says the loop should be. `None` if the host is stopped, or its tempo isn't
    /// the loop's.
    fn place_in_song(&self, this: &Loop) -> Option<usize> {
        let song = self.song?;
        let samples = this.beats / song.beats_per_sample;
        if (samples - this.samples as f64).abs() > 1.0 {
            return None;
        }
        let place = (self.beats_now(&song) - this.origin) / song.beats_per_sample;
        Some(place.rem_euclid(samples).round() as usize % this.samples)
    }

    /// Starts the head when Play is on, and moves it where the song has gone.
    fn follow(&mut self, this: &Loop) {
        if !self.playing_wanted() || self.leaving.is_some() {
            return;
        }
        let Some(head) = self.head else {
            self.head = Some(Head::silent(self.place_in_song(this).unwrap_or(0)));
            self.jumped = false;
            return;
        };
        if !self.jumped && head.position != 0 {
            return;
        }
        let allowed = if self.jumped { 1 } else { (DRIFT_SECONDS * self.sample_rate) as usize };
        self.jumped = false;
        if let Some(place) = self.place_in_song(this) {
            let apart = place.abs_diff(head.position);
            if apart.min(this.samples - apart) > allowed {
                self.leaving = Some(head);
                self.head = Some(Head::silent(place));
            }
        }
    }

    fn start_overdub(&mut self) {
        self.memory.start_overdub(self.overdub.undone);
        self.overdubs = self.overdubs.wrapping_add(1);
        self.overdub = Overdub { exists: true, open: true, undone: false, out: 0.0 };
    }

    /// Whether the input goes into the loop at this sample. Starts and ends the overdub.
    fn overdubbing(&mut self) -> bool {
        let wanted = self.recording_wanted();
        let fading = [self.leaving, self.head].into_iter().flatten().any(|h| h.dub > 0.0 || h.wear > 0.0);
        // It ends once it has faded, so its fade is never cut in two between it and the next one.
        if !fading && (!wanted || self.overdub.undone) {
            self.overdub.open = false;
        }
        if !wanted || !self.playing_wanted() {
            return false;
        }
        if self.overdub.open {
            return !self.overdub.undone;
        }
        // The next one starts from the loop as it's heard, so an undo or redo finishes its fade first.
        if self.overdub.out != if self.overdub.undone { 1.0 } else { 0.0 } {
            return false;
        }
        self.start_overdub();
        true
    }

    fn loop_frame(&mut self, this: Loop, input: Frame, feedback: f32) -> (Frame, f32) {
        self.follow(&this);
        let play = self.playing_wanted();
        let dub = self.overdubbing();
        glide(&mut self.overdub.out, self.overdub.undone, self.fade_step);
        let (mut looped, mut level) = ([0.0; 2], 0.0);
        for (head, play, dub) in [(&mut self.leaving, false, false), (&mut self.head, play, dub)] {
            let Some(h) = head else { continue };
            glide(&mut h.play, play, self.fade_step);
            glide(&mut h.dub, dub, self.fade_step);
            glide(&mut h.wear, dub, self.fade_step);
            if !play && h.play.max(h.dub).max(h.wear) == 0.0 {
                *head = None;
                continue;
            }
            // The loop is heard as it was before this pass: the input is already in the dry sound.
            for (out, x) in looped.iter_mut().zip(self.memory.heard(h.position, self.overdub.out)) {
                *out += x * h.play;
            }
            level += h.play;
            if h.dub > 0.0 || h.wear > 0.0 {
                let kept = 1.0 + (feedback - 1.0) * h.wear;
                for (x, new) in self.memory.overdub(h.position).iter_mut().zip(input) {
                    *x = clean(*x * kept + new * h.dub);
                }
            }
            h.position = (h.position + 1) % this.samples;
        }
        (looped, level)
    }
}

#[cfg(test)]
mod tests;
