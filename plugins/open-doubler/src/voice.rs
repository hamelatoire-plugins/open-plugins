//! One copy of the take: a place in the delay line that moves at the voice's own speed, which is
//! its pitch, and jumps back when it has slipped too far from its delay (ADR 0001).
//!
//! A voice 10 cents up reads 5.8 ms too fast each second. It's left to slip up to [`HARD_MS`] from
//! its delay. From [`SOFT_MS`] on it looks for a jump back to a place where the sound is the same,
//! and takes the first good one: a whole number of periods of a note, or a gap. The longer it
//! waits, the less it asks for. Between two jumps the copy is the take itself, played a little
//! faster or slower.

use crate::drift;
use crate::line::Line;

/// How far a voice slips from its delay before it looks for a good place to jump back.
pub const SOFT_MS: f64 = 4.0;
/// How far it may slip before it jumps back wherever it can.
pub const HARD_MS: f64 = 8.0;
/// How far on the other side of its delay it may land. With the slip, that's more than one period
/// of a guitar's low E, 12.1 ms.
const LAND_MS: f64 = 7.0;
/// A shorter jump than this gains too little.
const MIN_JUMP_MS: f64 = 3.0;
/// The crossfade of a jump, and how much of the sound is compared to choose it.
pub const FADE_MS: f64 = 15.0;
/// How often a voice that has slipped looks for a jump.
const LOOK_EVERY_MS: f64 = 4.0;
/// How alike two places are, from 0 to 1, for the first jump a voice would take.
const ALIKE: f64 = 0.97;
/// What the longest jump is worth over the shortest, in likeness, so a voice doesn't jump more often
/// than it has to.
const FURTHER: f64 = 0.1;
/// How many samples of two places are compared in the search, and how many places it tries at first.
const POINTS: usize = 64;
const PLACES: f64 = 240.0;
/// Below this mean square, -100 dB, a place is silent.
const SILENT: f64 = 1e-10;
/// The speed and the drift are worked out this often, counted from the start of the song.
pub const CONTROL_SAMPLES: i64 = 16;

/// What a voice plays, apart from its level and its place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pace {
    pub delay_ms: f64,
    pub detune_cents: f64,
    /// How far the timing and the pitch drift, either way.
    pub timing_drift_ms: f64,
    pub pitch_drift_cents: f64,
}

/// A jump that's fading: where the voice was, from where it is now, and how alike the two are.
#[derive(Debug, Clone, Copy)]
struct Jump {
    back: f64,
    alike: f64,
    played: usize,
}

pub struct Voice {
    index: usize,
    /// Samples a millisecond.
    ms: f64,
    fade: usize,
    look_every: i64,
    /// Where it reads, in samples behind the input.
    delay: f64,
    /// Where it should read, drift included.
    centre: f64,
    /// How far that moves with each sample, as the timing drifts.
    centre_speed: f64,
    /// Its pitch now, and how much further behind it falls with each sample.
    cents: f64,
    slip: f64,
    jump: Option<Jump>,
    /// A jump that was still fading when `jump` started, because the song moved.
    unfinished: Option<Jump>,
}

impl Jump {
    /// `old` fading into `new` over `fade` samples, a sample further each time.
    fn next(&mut self, fade: usize, old: f32, new: f32) -> f32 {
        let to = 0.5 - 0.5 * (std::f64::consts::PI * self.played.min(fade) as f64 / fade as f64).cos();
        let from = 1.0 - to;
        self.played += 1;
        // Two sounds that are alike add up, and two that aren't make less, so this keeps the level
        // whatever they are.
        let level = (from * from + to * to + 2.0 * from * to * self.alike).sqrt();
        ((from * old as f64 + to * new as f64) / level) as f32
    }
}

impl Voice {
    pub fn new(index: usize, sample_rate: f32) -> Self {
        let ms = sample_rate as f64 / 1000.0;
        Self {
            index,
            ms,
            fade: (FADE_MS * ms).round() as usize,
            look_every: (LOOK_EVERY_MS * ms).round() as i64,
            delay: 0.0,
            centre: 0.0,
            centre_speed: 0.0,
            cents: 0.0,
            slip: 0.0,
            jump: None,
            unfinished: None,
        }
    }

    /// Works out the voice's pitch and its delay at sample `clock` of the song.
    pub fn steer(&mut self, pace: &Pace, clock: i64) {
        let seconds = clock as f64 / (self.ms * 1000.0);
        self.cents = pace.detune_cents + pace.pitch_drift_cents * drift::pitch(self.index, seconds);
        self.slip = 1.0 - (self.cents / 1200.0).exp2();
        // The furthest slip towards the input still has to have arrived.
        let delay = |seconds: f64| {
            let drifted = pace.delay_ms + pace.timing_drift_ms * drift::timing(self.index, seconds);
            drifted.max(crate::engine::MIN_DELAY_MS as f64) * self.ms
        };
        let here = delay(seconds);
        // A whole number of samples, so a voice with no detune is the take itself.
        self.centre = here.round();
        let next = CONTROL_SAMPLES as f64;
        self.centre_speed = (delay(seconds + next / (self.ms * 1000.0)) - here) / next;
    }

    /// Goes to its delay at once, for a voice that's silent.
    pub fn settle(&mut self) {
        self.delay = self.centre;
        self.jump = None;
        self.unfinished = None;
    }

    /// Jumps to exactly its delay, for a song that starts or moves.
    pub fn come_home(&mut self, line: &Line) {
        if self.delay != self.centre {
            let alike = self.alike(line, self.centre, self.ahead(self.centre), self.fade);
            if alike < 1.0 {
                self.start_jump(self.centre, alike);
            } else {
                // It's silent here and there, or the same, so nobody hears it move.
                self.settle();
            }
        }
    }

    /// Where it reads now, in ms behind the input, and its pitch in cents.
    pub fn now(&self) -> (f64, f64) {
        (self.delay / self.ms, self.cents)
    }

    /// The next sample. `clock` is the song's position in samples.
    pub fn process(&mut self, line: &Line, clock: i64) -> f32 {
        if self.jump.is_none() {
            self.consider(line, clock);
        }
        let out = match &mut self.jump {
            None => line.read(self.delay),
            Some(jump) => {
                let left = self.delay + jump.back;
                let old = match &mut self.unfinished {
                    None => line.read(left),
                    Some(unfinished) => unfinished.next(self.fade, line.read(left + unfinished.back), line.read(left)),
                };
                let x = jump.next(self.fade, old, line.read(self.delay));
                if jump.played >= self.fade {
                    self.jump = None;
                    self.unfinished = None;
                }
                x
            }
        };
        self.delay += self.slip;
        out
    }

    /// Starts a jump if it's needed, or if there's a good one.
    fn consider(&mut self, line: &Line, clock: i64) {
        let slipped = self.delay - self.centre;
        let far = slipped.abs() / self.ms;
        if far > HARD_MS {
            let (to, alike) = self.best(line, slipped);
            self.start_jump(to, alike);
        } else if clock.rem_euclid(self.look_every) != 0 || far == 0.0 {
            // Nothing to do, or not yet.
        } else if far >= SOFT_MS && (self.slip - self.centre_speed) * slipped > 0.0 {
            // It's on its way further out. On its way back, it's where a jump landed.
            let (to, alike) = self.best(line, slipped);
            if alike >= ALIKE * (HARD_MS - far) / (HARD_MS - SOFT_MS) {
                self.start_jump(to, alike);
            }
        } else if self.slip == 0.0 && self.centre_speed == 0.0 {
            // Nothing will move it again, so it goes to its delay exactly.
            self.come_home(line);
        }
    }

    fn start_jump(&mut self, to: f64, alike: f64) {
        self.unfinished = self.jump.take();
        self.jump = Some(Jump { back: self.delay - to, alike: alike.clamp(0.0, 1.0), played: 0 });
        self.delay = to;
    }

    /// How much of a jump to `to` has arrived already, up to a fade.
    fn ahead(&self, to: f64) -> f64 {
        self.delay.min(to).min(self.fade as f64)
    }

    /// The best place to jump to, and how alike it is.
    fn best(&self, line: &Line, slipped: f64) -> (f64, f64) {
        let land = LAND_MS * self.ms;
        // Land on the other side, or anywhere if the delay has moved far away.
        let (from, to) = if slipped > 0.0 {
            (-land, land.min(slipped - MIN_JUMP_MS * self.ms))
        } else {
            ((-land).max(slipped + MIN_JUMP_MS * self.ms), land)
        };
        let ahead = self.ahead(self.centre - land);
        let score = |place: f64| {
            let further = (place - self.delay).abs().min(2.0 * land) / (2.0 * land);
            (place, self.alike(line, place, ahead, POINTS) + FURTHER * further)
        };
        // Whole samples from where it is, so a jump doesn't change how it falls between them.
        let step = ((to - from) / PLACES).ceil().max(1.0);
        let start = self.delay + (self.centre + from - self.delay).ceil();
        let count = ((self.centre + to - start) / step) as usize;
        let better = |a: (f64, f64), b: (f64, f64)| if b.1 > a.1 { b } else { a };
        let coarse = (0..=count).map(|i| score(start + i as f64 * step)).reduce(better).unwrap_or((self.centre, 0.0));
        let fine = step as i64 - 1;
        let (place, _) = (-fine..=fine).filter(|&i| i != 0).map(|i| score(coarse.0 + i as f64)).fold(coarse, better);
        // Every sample this time, so the attack of a note between two points isn't missed.
        (place, self.alike(line, place, ahead, self.fade))
    }

    /// How alike the sound at `to` is to where the voice reads now, from -1 to 1, over the fade that
    /// would join them, compared at `points` places. What hasn't arrived yet is left out, for the same
    /// length before it.
    fn alike(&self, line: &Line, to: f64, ahead: f64, points: usize) -> f64 {
        let step = self.fade as f64 / points as f64;
        let (mut both, mut here, mut there) = (0.0f64, 0.0f64, 0.0f64);
        for i in 0..points {
            let back = i as f64 * step - ahead;
            let (a, b) = (line.nearest(self.delay + back) as f64, line.nearest(to + back) as f64);
            both += a * b;
            here += a * a;
            there += b * b;
        }
        let silent = SILENT * points as f64;
        match (here < silent, there < silent) {
            (true, true) => 1.0,
            (false, false) => both / (here * there).sqrt(),
            _ => 0.0,
        }
    }
}
