//! The freeze engine, ported from the Open Bass Pedalboard's `effects::Freeze` (ADR 0045).
//!
//! Switching on finds the note's period by autocorrelation and copies a whole number of periods,
//! about a quarter-second, as the loop. Whole periods mean the loop closes on the same point of the
//! wave every time, so a held bass note doesn't ripple. An octave layer reads the same loop at 0.5x
//! or 2x with a second head.

use std::f32::consts::FRAC_PI_2;

/// The engine's settings, set from the host's parameters once per block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub on: bool,
    /// The level of the held sound.
    pub level: f32,
    /// The level of the bass played over it.
    pub dry: f32,
    /// How long the held sound takes to swell in, in ms.
    pub swell_ms: f32,
    /// The level of the octave layer, 0 to 1.
    pub octave: f32,
    /// The octave layer reads up (2x) rather than down (0.5x).
    pub octave_up: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { on: false, level: 0.8, dry: 1.0, swell_ms: 300.0, octave: 0.0, octave_up: false }
    }
}

/// The length of the loop the freeze holds, in seconds.
pub const FREEZE_SECONDS: f32 = 0.25;
/// How much recent sound is listened to: the note's period is found in it, and the loop fits in it.
const LISTEN_SECONDS: f32 = 0.5;
/// The seam: the loop's first 10 ms are crossfaded into the samples that follow them.
const SEAM_SECONDS: f32 = 0.01;
/// The period search covers 25 to 400 Hz, in samples of the decimated signal (about 12 kHz).
const LAG_MIN: usize = 30;
const LAG_MAX: usize = 480;
/// The decimated signal's rate, so the search costs the same at any sample rate.
const SEARCH_RATE: f32 = 12_000.0;
/// Channels the engine holds; the plugin passes at most this many.
pub const MAX_CHANNELS: usize = 2;

/// A linear fade of the footswitch over 10 ms.
#[derive(Clone, Copy, Debug)]
pub struct Fade {
    value: f32,
    target: f32,
    step: f32,
}

impl Fade {
    pub fn new(on: bool, sample_rate: f32) -> Self {
        let v = if on { 1.0 } else { 0.0 };
        Self { value: v, target: v, step: 1.0 / (0.01 * sample_rate) }
    }

    pub fn set(&mut self, on: bool) {
        self.target = if on { 1.0 } else { 0.0 };
    }

    /// True while fully off, so processing can be skipped.
    pub fn off(&self) -> bool {
        self.value == 0.0 && self.target == 0.0
    }

    /// Moves one sample along the fade, and returns where it is.
    #[inline]
    pub fn advance(&mut self) -> f32 {
        if self.value < self.target {
            self.value = (self.value + self.step).min(self.target);
        } else if self.value > self.target {
            self.value = (self.value - self.step).max(self.target);
        }
        self.value
    }
}

/// Finds a bass note's period, in samples, by autocorrelation (ADR 0045). Its buffers are made
/// once, when the engine is, so a search allocates nothing.
pub struct PeriodFinder {
    /// The most recent `LISTEN_SECONDS` of the first channel, oldest first.
    pub window: Vec<f32>,
    /// The window averaged down to the search rate.
    dec: Vec<f32>,
    /// The normalised autocorrelation of `dec` at each lag.
    nsdf: Vec<f32>,
    factor: usize,
}

/// The normalised autocorrelation of `buf` at `lag`, from its mean.
fn nsdf(buf: &[f32], mean: f32, lag: usize) -> f32 {
    let n = buf.len() - lag;
    // Four lanes, so the sums can run in parallel and vectorise.
    let (mut num, mut e1, mut e2) = ([0.0f32; 4], [0.0f32; 4], [0.0f32; 4]);
    let (head, tail) = (&buf[..n], &buf[lag..]);
    let ((ha, head_rest), (ta, tail_rest)) = (head.as_chunks::<4>(), tail.as_chunks::<4>());
    for (a4, b4) in ha.iter().zip(ta) {
        for k in 0..4 {
            let a = a4[k] - mean;
            let b = b4[k] - mean;
            num[k] += a * b;
            e1[k] += a * a;
            e2[k] += b * b;
        }
    }
    let (mut num, mut e1, mut e2) = (num.iter().sum::<f32>(), e1.iter().sum::<f32>(), e2.iter().sum::<f32>());
    for (&a, &b) in head_rest.iter().zip(tail_rest) {
        let (a, b) = (a - mean, b - mean);
        num += a * b;
        e1 += a * a;
        e2 += b * b;
    }
    2.0 * num / (e1 + e2 + 1e-12)
}

impl PeriodFinder {
    pub fn new(sr: f32) -> Self {
        let window = (LISTEN_SECONDS * sr).round() as usize;
        let factor = ((sr / SEARCH_RATE).round() as usize).max(1);
        Self { window: vec![0.0; window], dec: vec![0.0; window / factor], nsdf: vec![0.0; LAG_MAX + 1], factor }
    }

    /// The period of the window's note, in samples: the first peak of the decimated
    /// autocorrelation that is at least 90 % of the highest (so a period is not taken for twice
    /// its length), refined at full rate by a parabola through its neighbours.
    pub fn estimate(&mut self) -> f32 {
        let f = self.factor;
        for (d, c) in self.dec.iter_mut().zip(self.window.chunks_exact(f)) {
            *d = c.iter().sum::<f32>() / f as f32;
        }
        let mean = self.dec.iter().sum::<f32>() / self.dec.len() as f32;
        for lag in LAG_MIN..=LAG_MAX {
            self.nsdf[lag] = nsdf(&self.dec, mean, lag);
        }
        let top = self.nsdf[LAG_MIN..=LAG_MAX].iter().cloned().fold(0.0f32, f32::max);
        let mut best = LAG_MIN;
        for lag in LAG_MIN + 1..LAG_MAX {
            let v = self.nsdf[lag];
            if v >= 0.9 * top && v >= self.nsdf[lag - 1] && v >= self.nsdf[lag + 1] {
                best = lag;
                break;
            }
        }
        let full_mean = self.window.iter().sum::<f32>() / self.window.len() as f32;
        let centre = f * best;
        let full = |lag: usize| nsdf(&self.window, full_mean, lag);
        let (mut peak, mut peak_v) = (centre - f, full(centre - f));
        for lag in centre - f + 1..=centre + f {
            let v = full(lag);
            if v > peak_v {
                (peak, peak_v) = (lag, v);
            }
        }
        let (a, c) = (full(peak - 1), full(peak + 1));
        let denominator = a - 2.0 * peak_v + c;
        let delta = if denominator.abs() > 1e-12 { (0.5 * (a - c) / denominator).clamp(-0.5, 0.5) } else { 0.0 };
        (peak as f32 + delta).clamp((LAG_MIN * f) as f32, (LAG_MAX * f) as f32)
    }
}

/// Reads a loop at a fractional position, wrapping at its end.
fn read_loop(buf: &[f32], pos: f32) -> f32 {
    let n = buf.len();
    let p = pos.rem_euclid(n as f32);
    let i = p.floor() as usize % n;
    let frac = p - p.floor();
    buf[i] * (1.0 - frac) + buf[(i + 1) % n] * frac
}

/// The freeze. Holds about a quarter-second of the note when switched on and loops it.
pub struct Freeze {
    pub fade: Fade,
    sr: f32,
    /// The last `LISTEN_SECONDS` of each channel, as a ring.
    history: [Vec<f32>; MAX_CHANNELS],
    write: usize,
    /// Each channel's loop, copied at the switch: the last `need` samples, oldest first.
    cycle: [Vec<f32>; MAX_CHANNELS],
    need: usize,
    /// The loop's length in samples: a whole number of periods, about a quarter-second.
    m: f32,
    /// The note's period, in samples.
    period: f32,
    /// How many loops it has taken, so the window knows a new one from the last.
    taken: u32,
    seam: usize,
    /// Where the loop's first sample sits in `cycle`, so the loop ends on the most recent sample.
    base: f32,
    /// The read heads: the held loop at 1x, and the octave layer at 0.5x or 2x.
    pos: f32,
    octave_pos: f32,
    finder: PeriodFinder,
    was_on: bool,
    swell: f32,
    swell_step: f32,
    s: Settings,
}

impl Freeze {
    pub fn new(sr: f32) -> Self {
        let listen = (LISTEN_SECONDS * sr).round() as usize;
        Self {
            fade: Fade::new(false, sr),
            sr,
            history: std::array::from_fn(|_| vec![0.0; listen]),
            write: 0,
            cycle: std::array::from_fn(|_| vec![0.0; listen]),
            need: 0,
            m: 0.0,
            period: 0.0,
            taken: 0,
            seam: (SEAM_SECONDS * sr).round() as usize,
            base: 0.0,
            pos: 0.0,
            octave_pos: 0.0,
            finder: PeriodFinder::new(sr),
            was_on: false,
            swell: 0.0,
            swell_step: 1.0,
            s: Settings::default(),
        }
    }

    pub fn set(&mut self, s: &Settings) {
        self.fade.set(s.on);
        if s.on && !self.was_on {
            // Switching on finds the note's period and takes its loop from the last sound heard.
            self.lock();
            self.pos = 0.0;
            self.octave_pos = 0.0;
            self.swell = 0.0;
        }
        self.was_on = s.on;
        self.swell_step = 1.0 / (s.swell_ms.max(1.0) * 0.001 * self.sr);
        self.s = *s;
    }

    /// Finds the period of the recent sound (from its first channel) and copies a whole number of
    /// periods, about a quarter-second, as the loop.
    fn lock(&mut self) {
        let len = self.history[0].len();
        for (i, w) in self.finder.window.iter_mut().enumerate() {
            *w = self.history[0][(self.write + i) % len];
        }
        let period = self.finder.estimate();
        let k = (FREEZE_SECONDS * self.sr / period).ceil().max(1.0);
        self.m = k * period;
        self.period = period;
        self.taken = self.taken.wrapping_add(1);
        let need = ((self.m.ceil() as usize) + self.seam + 2).min(len);
        self.need = need;
        // The seam reads the loop's head `m` samples on, so the copy runs a seam past the loop.
        self.base = (need - 1) as f32 - (self.m + self.seam as f32);
        for (cycle, history) in self.cycle.iter_mut().zip(&self.history) {
            for (i, c) in cycle[..need].iter_mut().enumerate() {
                *c = history[(self.write + len - need + i) % len];
            }
        }
    }

    pub fn holding(&self) -> bool {
        self.was_on
    }

    /// The number of the loop it holds: a new one each time it's switched on.
    pub fn taken(&self) -> u32 {
        self.taken
    }

    /// The loop's length and its note's period, in samples. Both are 0 before the first.
    pub fn loop_samples(&self) -> (f32, f32) {
        (self.m, self.period)
    }

    /// The first channel of the held loop, `position` (0 to 1) of the way through it.
    pub fn held(&self, position: f32) -> f32 {
        if self.need == 0 {
            return 0.0;
        }
        self.sample_at(0, position.clamp(0.0, 1.0) * self.m)
    }

    /// How far through the loop the held sound and the octave layer are, from 0 to 1.
    pub fn positions(&self) -> (f32, f32) {
        let length = self.m.max(1.0);
        (self.pos / length, self.octave_pos / length)
    }

    /// How far the held sound has swelled in, from 0 to 1.
    pub fn swelled(&self) -> f32 {
        self.swell
    }

    /// The held loop at a read position, with the seam crossfaded in its first samples.
    fn sample_at(&self, channel: usize, pos: f32) -> f32 {
        let cycle = &self.cycle[channel][..self.need];
        let head = read_loop(cycle, self.base + pos);
        let seam = self.seam as f32;
        if pos >= seam {
            return head;
        }
        let tail = read_loop(cycle, self.base + pos + self.m);
        // Sum-to-one weights: the loop is periodic, so its tail and head are the same sound, and
        // equal-power weights would swell the seam by up to 3 dB.
        let th = FRAC_PI_2 * pos / seam;
        th.cos().powi(2) * tail + th.sin().powi(2) * head
    }

    /// Processes one frame in place. `frame` holds `n` channels (1 or 2).
    pub fn process(&mut self, frame: &mut [f32; MAX_CHANNELS], n: usize) {
        // It always listens, so there's something to hold the moment it's switched on.
        let len = self.history[0].len();
        for (c, history) in self.history.iter_mut().enumerate() {
            history[self.write] = if c < n { frame[c] } else { 0.0 };
        }
        self.write = (self.write + 1) % len;
        let fade = self.fade.advance();
        if fade == 0.0 || self.need == 0 {
            return;
        }
        self.swell = (self.swell + self.swell_step).min(1.0);
        let octave = self.s.octave;
        let octave_rate = if self.s.octave_up { 2.0 } else { 0.5 };
        for (c, sample) in frame.iter_mut().enumerate().take(n) {
            let x = *sample;
            let held = self.sample_at(c, self.pos);
            let below = if octave > 0.0 { self.sample_at(c, self.octave_pos) } else { 0.0 };
            let out = x * self.s.dry + (held * self.s.level + below * octave) * self.swell;
            *sample = x + (out - x) * fade;
        }
        self.pos += 1.0;
        if self.pos >= self.m {
            self.pos -= self.m;
        }
        self.octave_pos += octave_rate;
        if self.octave_pos >= self.m {
            self.octave_pos -= self.m;
        }
    }

    pub fn reset(&mut self) {
        for b in self.history.iter_mut().chain(&mut self.cycle) {
            b.fill(0.0);
        }
        self.swell = 0.0;
    }
}
