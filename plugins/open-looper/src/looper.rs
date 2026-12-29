//! The loop engine (ADR 0001): records whole bars of the input, plays them round and overdubs.
//!
//! [`Looper::new`] allocates the longest loop, and nothing after it allocates. Every decision is made
//! per sample, from the song's position at that sample, so the host's block size changes nothing.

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
}

/// A finished loop.
#[derive(Debug, Clone, Copy)]
struct Loop {
    samples: usize,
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

pub struct Looper {
    /// The loop's audio.
    memory: Vec<Frame>,
    /// The input just before the recording, which the end of the loop fades into. As long as a fade.
    before: Vec<Frame>,
    before_next: usize,
    sample_rate: f64,
    fade_step: f32,
    phase: Phase,
    head: Option<Head>,
    /// The place just left, while it fades out.
    leaving: Option<Head>,
    controls: Controls,
    /// Record is ignored until it has been off, so a session saved with it on doesn't start recording.
    record_held: bool,
    clearing: bool,
    song: Option<Song>,
    /// Samples since the start of the block.
    offset: usize,
    /// The song started or jumped, and the loop hasn't followed yet.
    jumped: bool,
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
    /// Record and Clear only act once they are turned on from here.
    pub fn new(sample_rate: f32, controls: Controls) -> Self {
        let fade = ((sample_rate * FADE_SECONDS) as usize).max(1);
        // Not zero: the system only hands over zeroed memory page by page, when it's first
        // touched, and that would be in `process`. Nothing is read before it's recorded.
        let memory = vec![[f32::MIN_POSITIVE; 2]; ((sample_rate * MAX_SECONDS) as usize).max(2 * fade)];
        Self {
            memory,
            before: vec![[0.0; 2]; fade],
            before_next: 0,
            sample_rate: sample_rate as f64,
            fade_step: 1.0 / fade as f32,
            phase: Phase::Empty,
            head: None,
            leaving: None,
            controls,
            record_held: controls.record,
            clearing: false,
            song: None,
            offset: 0,
            jumped: false,
        }
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate as f32
    }

    /// The host stopped and started its audio, perhaps with a new session's settings. The loop stays;
    /// Record waits until it's turned on again.
    pub fn resume(&mut self, controls: Controls) {
        self.controls = controls;
        self.record_held = controls.record;
        self.song = None;
    }

    /// Takes the switches and the song's position for the samples that follow. `song` is `None`
    /// while the host is stopped.
    pub fn begin_block(&mut self, controls: Controls, song: Option<Song>) {
        if controls.clear && !self.controls.clear {
            self.clearing = true;
            self.record_held = true;
        }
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
        let longest = self.memory.len() as f64;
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
        self.memory[take.recorded] = input;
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
        for i in 0..fade {
            let t = (i + 1) as f32 * self.fade_step;
            // An overdub that carries on from the recording goes on with the input at full level, so it isn't faded here.
            let kept = if head.dub > 0.0 { 1.0 } else { 1.0 - t };
            let before = self.before(i);
            let end = &mut self.memory[take.end - fade + i];
            *end = [0, 1].map(|c| clean(end[c] * kept + before[c] * t));
        }
        let beats = (take.end as f64 / take.bar_samples).round() * take.beats_per_bar;
        self.phase = Phase::Looping(Loop { samples: take.end, beats, origin: take.origin });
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

    fn loop_frame(&mut self, this: Loop, input: Frame, feedback: f32) -> (Frame, f32) {
        self.follow(&this);
        let play = self.playing_wanted();
        let dub = play && self.recording_wanted();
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
            let frame = &mut self.memory[h.position];
            for (out, x) in looped.iter_mut().zip(frame.iter()) {
                *out += x * h.play;
            }
            level += h.play;
            if h.dub > 0.0 || h.wear > 0.0 {
                let kept = 1.0 + (feedback - 1.0) * h.wear;
                for (x, new) in frame.iter_mut().zip(input) {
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
