//! Where the clicks fall: the beats and subdivisions of a block, on the host's song position or on
//! a clock of the plugin's own (ADR 0002). Nothing here allocates.
//!
//! Positions are in quarter notes, as hosts give them. A click falls on the sample nearest to it.

/// The own clock's tempo range, in beats per minute.
pub const MIN_TEMPO: f64 = 20.0;
pub const MAX_TEMPO: f64 = 400.0;
/// The longest bar with a level for each beat. A host's longer bar plays the rest as normal beats.
pub const MAX_BEATS: usize = 16;

/// A host's tempo above this is taken for a mistake.
const MAX_HOST_TEMPO: f64 = 2_000.0;
/// The largest numerator and denominator a host's time signature can have.
const MAX_SIGNATURE: i32 = 64;
/// Added before rounding down, so a click goes to the nearest sample. A little under a half,
/// because half samples are common (a sixteenth at 120 BPM and 44.1 kHz is 5,512.5 samples) and
/// the rounding errors in a host's position mustn't decide which way they go.
const NEAREST: f64 = 0.499;
/// How far a host's position may be from where the last block ended and still follow on from it, in
/// quarter notes. Tempo automation inside a block moves it by less than the block's own length.
const MOST_DRIFT: f64 = 0.125;
/// Two clicks this close, in samples, on either side of a jump are one beat heard twice.
const SAME_CLICK: usize = 2;

/// What the host's transport says at the start of a block.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HostTime {
    pub playing: bool,
    /// In quarter notes per minute.
    pub tempo: Option<f64>,
    /// The song position in quarter notes.
    pub pos_beats: Option<f64>,
    /// Where the current bar started, in quarter notes.
    pub bar_start: Option<f64>,
    /// Beats in a bar, and the note that is one beat.
    pub signature: Option<(i32, i32)>,
    /// The loop's start and end in quarter notes, while looping is on.
    pub loop_range: Option<(f64, f64)>,
}

/// Which clock the clicks follow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The host while it plays, and nothing while it's stopped.
    Host,
    /// The host while it plays, and the own clock while it's stopped.
    HostThenOwn,
    /// The own clock, whatever the host does.
    Own,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClockSettings {
    pub on: bool,
    pub source: Source,
    /// The own clock's tempo, in beats per minute.
    pub own_tempo: f64,
    /// The own clock's beats in a bar.
    pub own_beats: u32,
    /// Clicks in each beat: 1 for the beats alone.
    pub per_beat: u32,
}

impl Default for ClockSettings {
    fn default() -> Self {
        Self { on: true, source: Source::Host, own_tempo: 120.0, own_beats: 4, per_beat: 1 }
    }
}

/// One click.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tick {
    /// Its sample in the block.
    pub offset: usize,
    /// The beat of the bar it's in, from 0.
    pub beat: u32,
    /// Its place in the beat: 0 on the beat, and 1 or more on the subdivisions.
    pub part: u32,
}

/// The tempo and time signature in use, for the display.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Meter {
    /// Quarter notes per minute.
    pub tempo: f64,
    pub beats: u32,
    /// The note that is one beat: 4 for a quarter note.
    pub unit: u32,
}

impl Meter {
    /// What the host gives, with the own settings for what it doesn't.
    pub fn of_host(host: &HostTime, settings: &ClockSettings) -> Self {
        let tempo = host.tempo.filter(|t| t.is_finite() && *t > 0.0 && *t <= MAX_HOST_TEMPO).unwrap_or(settings.own_tempo);
        let usable = 1..=MAX_SIGNATURE;
        match host.signature.filter(|(beats, unit)| usable.contains(beats) && usable.contains(unit)) {
            Some((beats, unit)) => Self { tempo, beats: beats as u32, unit: unit as u32 },
            None => Self { tempo, ..Self::own(settings) },
        }
    }

    pub fn own(settings: &ClockSettings) -> Self {
        Self { tempo: settings.own_tempo.clamp(MIN_TEMPO, MAX_TEMPO), beats: settings.own_beats.max(1), unit: 4 }
    }

    /// A beat's length in quarter notes.
    fn beat_length(&self) -> f64 {
        4.0 / self.unit as f64
    }

    fn bar_length(&self) -> f64 {
        self.beat_length() * self.beats as f64
    }
}

/// What the last block followed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    Silent,
    Host,
    Own,
}

#[derive(Clone, Debug)]
pub struct Clock {
    sample_rate: f64,
    line: Line,
    /// Where the next block starts if nothing jumps.
    pos: f64,
    /// Clicks before this have been played, or were jumped over.
    next_from: f64,
    /// How far a host's position may be from `pos` without having jumped.
    drift: f64,
    /// The own clock's current bar.
    own_bar: f64,
    /// Samples from the last click to the start of the next block.
    since_tick: usize,
}

impl Clock {
    pub fn new(sample_rate: f64) -> Self {
        Self { sample_rate, line: Line::Silent, pos: 0.0, next_from: 0.0, drift: 0.0, own_bar: 0.0, since_tick: usize::MAX }
    }

    /// Forgets where it was, so the next block starts afresh.
    pub fn reset(&mut self) {
        *self = Self::new(self.sample_rate);
    }

    /// Plays a block of `samples`, calling `tick` for each click in it, in order. Returns the tempo
    /// and time signature it followed, or `None` while it's silent.
    pub fn run(&mut self, host: &HostTime, settings: &ClockSettings, samples: usize, mut tick: impl FnMut(Tick)) -> Option<Meter> {
        let follow_host = host.playing && settings.source != Source::Own;
        if !settings.on || (!follow_host && settings.source == Source::Host) {
            self.line = Line::Silent;
            self.since_tick = self.since_tick.saturating_add(samples);
            return None;
        }
        let meter = if follow_host { Meter::of_host(host, settings) } else { Meter::own(settings) };
        let samples_per_quarter = self.sample_rate * 60.0 / meter.tempo;
        let grid = |bar: f64| Grid { bar, meter, per_beat: settings.per_beat.max(1), samples_per_quarter };

        match host.pos_beats.filter(|p| follow_host && p.is_finite()) {
            Some(pos) => {
                let jumped = self.line != Line::Host || (pos - self.pos).abs() > self.drift;
                if jumped {
                    self.jump(pos, samples_per_quarter);
                }
                self.line = Line::Host;
                self.pos = pos;
                self.drift = (samples as f64 / samples_per_quarter).min(MOST_DRIFT) + 2.0 / samples_per_quarter;
                let bar = host.bar_start.filter(|b| b.is_finite()).unwrap_or(0.0);
                self.run_host(&grid(bar), host.loop_range, samples, jumped, &mut tick);
            }
            // A host that plays without saying where it is gets the own clock, at its tempo.
            None => {
                let started = self.line != Line::Own;
                if started {
                    self.own_bar = 0.0;
                    self.pos = 0.0;
                    self.jump(0.0, samples_per_quarter);
                }
                self.line = Line::Own;
                self.segment(&grid(self.own_bar), 0, samples, started, &mut tick);
                // Moves on by whole bars, so a new number of beats counts from the bar it's in. The
                // margin is for a block that ends on the bar line, whichever way that rounds.
                while self.pos - self.own_bar >= meter.bar_length() - 1e-6 {
                    self.own_bar += meter.bar_length();
                }
            }
        }
        Some(meter)
    }

    /// The host's block, wrapped at the loop's end: many hosts give one block for both sides of it.
    fn run_host(&mut self, grid: &Grid, loop_range: Option<(f64, f64)>, samples: usize, jumped: bool, tick: &mut impl FnMut(Tick)) {
        let mut done = 0;
        let mut jumped = jumped;
        // Shorter than two samples isn't a loop, and would never end here.
        let looping = loop_range.filter(|(from, to)| from.is_finite() && (to - from) * grid.samples_per_quarter >= 2.0);
        if let Some((from, to)) = looping {
            while self.pos < to {
                let wrap = grid.sample(to, self.pos);
                if wrap >= (samples - done) as f64 {
                    break;
                }
                let wrap = wrap.max(0.0) as usize;
                self.segment(grid, done, wrap, jumped, tick);
                done += wrap;
                self.pos = from;
                self.jump(from, grid.samples_per_quarter);
                jumped = true;
            }
        }
        self.segment(grid, done, samples - done, jumped, tick);
    }

    /// Starts from a new position. A click up to a sample behind it still plays: a host that loops
    /// on whole samples lands that far past the loop's start.
    fn jump(&mut self, pos: f64, samples_per_quarter: f64) {
        self.next_from = pos - (1.0 - 1e-3) / samples_per_quarter;
    }

    /// Plays `samples` from `self.pos` with no jump in them, `done` samples into the block.
    fn segment(&mut self, grid: &Grid, done: usize, samples: usize, jumped: bool, tick: &mut impl FnMut(Tick)) {
        let step = grid.step();
        let mut index = ((self.next_from - grid.bar) / step).ceil();
        let mut last = None;
        loop {
            // A click the host's tempo took it past since the last block plays at once.
            let at = grid.sample(grid.bar + index * step, self.pos).max(0.0);
            if at >= samples as f64 {
                break;
            }
            let at = at as usize;
            let twice = jumped && last.is_none() && self.since_tick.saturating_add(at) <= SAME_CLICK;
            if !twice {
                let (beat, part) = grid.beat(index);
                tick(Tick { offset: done + at, beat, part });
            }
            last = Some(at);
            index += 1.0;
        }
        self.since_tick = last.map_or(self.since_tick.saturating_add(samples), |at| samples - at);
        self.next_from = self.pos + (samples as f64 - NEAREST) / grid.samples_per_quarter;
        self.pos += samples as f64 / grid.samples_per_quarter;
    }
}

/// The clicks' places: every subdivision, counted from the start of a bar.
struct Grid {
    bar: f64,
    meter: Meter,
    per_beat: u32,
    samples_per_quarter: f64,
}

impl Grid {
    fn step(&self) -> f64 {
        self.meter.beat_length() / self.per_beat as f64
    }

    /// The sample nearest to position `at`, counted from the one at `pos`.
    fn sample(&self, at: f64, pos: f64) -> f64 {
        ((at - pos) * self.samples_per_quarter + NEAREST).floor()
    }

    /// The beat of the bar and the part of the beat of a click, counted from the bar's start. It can
    /// be before it, in a count-in, or bars after it, in a host that never moves its bar.
    fn beat(&self, index: f64) -> (u32, u32) {
        let per_beat = self.per_beat as f64;
        let part = index.rem_euclid(per_beat);
        let beat = ((index - part) / per_beat).rem_euclid(self.meter.beats as f64);
        (beat as u32, part as u32)
    }
}

#[cfg(test)]
mod tests;
