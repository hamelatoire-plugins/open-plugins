//! The grain engine (ADR 0002): a buffer of the input and the feedback, and the short overlapping
//! grains that play it back. Nothing here allocates after construction.

use reverb_blocks::{flush, hermite, mix_gains, Cut, DelayLine};
use std::f32::consts::{FRAC_1_SQRT_2, PI};

#[cfg(test)]
mod tests;

pub const MAX_CHANNELS: usize = 2;
/// The shortest grain: two periods of 25 Hz.
pub const MIN_GRAIN_S: f32 = 0.08;
pub const MAX_GRAIN_S: f32 = 0.4;
pub const MIN_DENSITY_HZ: f32 = 1.0;
pub const MAX_DENSITY_HZ: f32 = 40.0;
pub const MAX_PITCH_ST: f32 = 12.0;
pub const MAX_DELAY_S: f32 = 2.0;
pub const MAX_FEEDBACK: f32 = 0.9;
/// How much further back than the delay a grain may start, at a spread of 100%.
pub const SPREAD_S: f32 = 0.5;

/// Room for more grains than can sound at once: 40 a second of 400 ms each is 16.
pub const MAX_GRAINS: usize = 24;
/// The shortest fade in or out of a grain, where the grains are too sparse to cross-fade.
const MIN_FADE_S: f32 = 0.02;
/// The high-pass on the wet signal.
const DC_CUT_HZ: f32 = 25.0;
/// Panning only moves what is above this, so the low end stays in the centre.
const PAN_CUT_HZ: f32 = 150.0;
/// How far a grain may move to line up with the one before: half a period of 25 Hz either way.
const REACH_S: f32 = 0.02;
/// How far a grain that continues the one before moves towards where the delay says it should be.
const SLIP_S: f32 = 0.000_25;
/// The lining up looks at a copy of the buffer low-passed to this, at about this sample rate.
const GUIDE_CUT_HZ: f32 = 800.0;
const GUIDE_RATE_HZ: f32 = 3_000.0;
/// What it compares: 40 ms of the copy, a period of 25 Hz.
const COMPARED: usize = 120;
/// Room for every place tried: `2 * REACH_S` at the copy's rate.
const MAX_PLACES: usize = 160;
/// Grains less alike than this aren't lined up.
const ALIKE: f32 = 0.2;
/// How quickly the make-up gain follows: slower, and a note that starts in a dense texture jumps out.
const MAKE_UP_S: f32 = 0.05;
/// The make-up gain bends towards this and never reaches it (15 dB).
const MAX_MAKE_UP: f32 = 5.75;

/// What the controls ask for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// 0 to 1.
    pub mix: f32,
    /// The length of a grain.
    pub grain_ms: f32,
    /// How many grains start each second.
    pub density_hz: f32,
    /// In semitones.
    pub pitch_st: f32,
    /// 0 to 1: how far back from the delay the grains scatter, and how far apart they are panned.
    pub spread: f32,
    /// 0 to [`MAX_FEEDBACK`].
    pub feedback: f32,
    /// The high-pass in the feedback.
    pub low_cut_hz: f32,
    pub delay_s: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self { mix: 0.0, grain_ms: 150.0, density_hz: 8.0, pitch_st: 0.0, spread: 0.2, feedback: 0.0, low_cut_hz: 80.0, delay_s: 0.25 }
    }
}

/// One playing grain. Times are in samples.
#[derive(Clone, Copy, Debug, Default)]
struct Grain {
    /// Counts the grains, so the window can tell them apart.
    number: u32,
    age: f64,
    length: f64,
    fade: f64,
    /// How far behind the input it reads now.
    delay: f64,
    /// How fast it reads: 1 is the pitch it was played at.
    rate: f64,
    /// -1 (right) to 1 (left).
    pan: f32,
}

impl Grain {
    /// Raised-cosine fades: where one grain fades out as the next fades in, they sum to 1.
    fn window(&self) -> f32 {
        let x = (self.age.min(self.length - self.age) / self.fade) as f32;
        if x >= 1.0 {
            1.0
        } else {
            0.5 - 0.5 * (PI * x.max(0.0)).cos()
        }
    }
}

/// A playing grain as the window draws it. Times are in seconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Playing {
    pub number: u32,
    pub age_s: f32,
    pub length_s: f32,
    /// How long it takes to fade in, and out.
    pub fade_s: f32,
    /// How far behind the input it reads now.
    pub delay_s: f32,
    /// How fast it reads: 1 is the pitch it was played at.
    pub rate: f32,
    /// -1 (right) to 1 (left).
    pub pan: f32,
}

impl Playing {
    /// Its level at an age, 0 to 1.
    pub fn level(&self, age_s: f32) -> f32 {
        let [age, length, fade] = [age_s, self.length_s, self.fade_s].map(f64::from);
        Grain { age, length, fade, ..Grain::default() }.window()
    }
}

/// The signal `delay` samples before the one about to be written.
#[inline]
fn read(line: &DelayLine, delay: f64) -> f32 {
    // The line counts from its newest sample. The position is an f64 because 2 seconds of samples
    // leave an f32 too few bits for the fraction.
    let back = (delay - 1.0).max(1.0);
    let i = back as usize;
    let t = (back - i as f64) as f32;
    if t == 0.0 {
        line.tap(i)
    } else {
        hermite(line.tap(i - 1), line.tap(i), line.tap(i + 1), line.tap(i + 2), t)
    }
}

/// Unchanged up to full scale, then bent so that it never passes twice full scale (+6 dB).
fn limit(x: f32) -> f32 {
    if x.abs() <= 1.0 {
        x
    } else {
        x.signum() * (1.0 + (x.abs() - 1.0).tanh())
    }
}

/// What the sum of the grains is divided by, for the sum of their windows. It's never less than the
/// windows' sum, so the grains are averaged and not added up, and it's 1 where the windows sum to 1.
/// Below that it's nearly 1, so a lone grain still fades, and the two meet without a corner.
fn share(windows: f32) -> f32 {
    if windows >= 1.0 {
        windows
    } else {
        1.0 - windows + windows * windows
    }
}

/// What brings the sum of the grains back to the power they have one by one. It's 1 where they
/// agree, and has no corner on its way to [`MAX_MAKE_UP`], where they cancel.
fn make_up_gain(apart: f32, together: f32) -> f32 {
    let floor = 1.0 / (MAX_MAKE_UP * MAX_MAKE_UP - 1.0);
    let apart = apart + 1e-12;
    ((1.0 + floor) * apart / (together + 1e-12 + floor * apart)).sqrt()
}

/// Lines the grains up with each other, on a low-passed copy of the buffer.
#[derive(Clone, Debug)]
struct Guide {
    line: DelayLine,
    cut: Cut,
    /// Samples of the buffer to one of the copy.
    step: usize,
    /// Samples since the copy's newest.
    since: usize,
}

impl Guide {
    fn new(sample_rate: f32, seconds: f32) -> Self {
        let step = ((sample_rate / GUIDE_RATE_HZ).round() as usize).max(1);
        let mut cut = Cut::default();
        cut.set(GUIDE_CUT_HZ, FRAC_1_SQRT_2, sample_rate);
        Self { line: DelayLine::new((seconds * sample_rate) as usize / step + 2 * COMPARED), cut, step, since: 0 }
    }

    fn reset(&mut self) {
        self.line.reset();
        self.cut.reset();
        self.since = 0;
    }

    fn push(&mut self, x: f32) {
        let x = self.cut.low_pass(x);
        self.since += 1;
        if self.since >= self.step {
            self.since = 0;
            self.line.push(x);
        }
    }

    /// The delay from `lowest` to `highest`, near `wanted`, where the buffer looks most like what a
    /// grain at the delay `from` is about to play. All in samples of the buffer.
    fn line_up(&self, from: f64, wanted: f64, lowest: f64, highest: f64, slip: f64) -> f64 {
        let step = self.step as f64;
        let here = ((from - 1.0 - self.since as f64) / step).round().max(0.0) as i64;
        let first = (((lowest - from) / step).ceil() as i64).max(-here);
        let last = ((highest - from) / step).floor() as i64;
        let places = usize::try_from(last - first + 1).unwrap_or(0).min(MAX_PLACES);

        // What comes next matters most, but the newest places have little of it yet. The rest of
        // the stretch compared is what came before.
        let ahead = COMPARED.min(here.min(here + first).max(0) as usize);
        let tap = |centre: i64, j: usize| self.line.tap(centre as usize + COMPARED - ahead - j);
        let mut playing = [0.0f32; COMPARED];
        for (j, x) in playing.iter_mut().enumerate() {
            *x = tap(here, j);
        }
        let energy: f32 = playing.iter().map(|x| x * x).sum();

        let mut alike = [0.0f32; MAX_PLACES];
        let mut best = (ALIKE, None);
        for (n, score) in alike.iter_mut().take(places).enumerate() {
            let place = first + n as i64;
            let (mut product, mut other) = (0.0f32, 0.0f32);
            for (j, x) in playing.iter().enumerate() {
                let y = tap(here + place, j);
                product += x * y;
                other += y * y;
            }
            *score = product / (energy * other).sqrt().max(1e-12);
            // Of two places as alike, the nearer to the delay asked for.
            let away = ((from + place as f64 * step - wanted).abs() / (highest - lowest).max(1.0)) as f32;
            let weighed = *score * (1.0 - 0.6 * away);
            if weighed > best.0 {
                best = (weighed, Some(n));
            }
        }
        let delay = match best.1 {
            None => wanted,
            // The grain before, carried on, is always the most alike. Without a slip a delay that
            // was moved a little would never get there.
            Some(n) if first + n as i64 == 0 => from + (wanted - from).clamp(-slip, slip),
            Some(n) => {
                let between = if n > 0 && n + 1 < places {
                    let (a, b, c) = (alike[n - 1], alike[n], alike[n + 1]);
                    let bend = a - 2.0 * b + c;
                    if bend < -1e-9 {
                        (0.5 * (a - c) / bend).clamp(-0.5, 0.5)
                    } else {
                        0.0
                    }
                } else {
                    0.0
                };
                from + ((first + n as i64) as f64 + between as f64) * step
            }
        };
        delay.clamp(lowest, highest)
    }
}

/// The granular delay, for one or two channels.
#[derive(Clone, Debug)]
pub struct GranularDelay {
    sample_rate: f32,
    lines: [DelayLine; MAX_CHANNELS],
    guide: Guide,
    grains: [Grain; MAX_GRAINS],
    /// How many of `grains` are playing. They come first, the newest last.
    playing: usize,
    /// How much of the wait for the next grain is over: it starts at 1.
    waited: f64,
    random: u32,
    dc_cuts: [Cut; MAX_CHANNELS],
    low_cuts: [Cut; MAX_CHANNELS],
    pan_cut: Cut,
    /// The power of the grains one by one, and of their sum.
    powers: (f32, f32),
    follow: f32,
    /// How many grains have started.
    started: u32,
    /// The louder channel's input and feedback as last written to the buffer, linear.
    written: [f32; 2],
}

impl GranularDelay {
    /// Allocates the buffers.
    pub fn new(sample_rate: f32) -> Self {
        // The furthest a grain reads: the delay, the spread, the lining up, and half a grain more
        // for one that plays an octave down and falls behind.
        let seconds = MAX_DELAY_S + SPREAD_S + REACH_S + 0.5 * MAX_GRAIN_S;
        let line = DelayLine::new((seconds * sample_rate) as usize + 8);
        let mut dc_cut = Cut::default();
        dc_cut.set(DC_CUT_HZ, FRAC_1_SQRT_2, sample_rate);
        let mut pan_cut = Cut::default();
        pan_cut.set(PAN_CUT_HZ, FRAC_1_SQRT_2, sample_rate);
        let mut new = Self {
            sample_rate,
            lines: [line.clone(), line],
            guide: Guide::new(sample_rate, seconds),
            grains: [Grain::default(); MAX_GRAINS],
            playing: 0,
            waited: 0.0,
            random: 0,
            dc_cuts: [dc_cut; MAX_CHANNELS],
            low_cuts: [Cut::default(); MAX_CHANNELS],
            pan_cut,
            powers: (0.0, 0.0),
            follow: 1.0 - (-1.0 / (MAKE_UP_S * sample_rate)).exp(),
            started: 0,
            written: [0.0; 2],
        };
        new.reset();
        new
    }

    /// Clears everything it holds, as if the input had always been silent.
    pub fn reset(&mut self) {
        self.lines.iter_mut().for_each(DelayLine::reset);
        self.guide.reset();
        self.playing = 0;
        self.waited = 1.0;
        // The same grains every time, so a bounce can be repeated.
        self.random = 0x9e37_79b9;
        self.dc_cuts.iter_mut().chain(&mut self.low_cuts).for_each(Cut::reset);
        self.pan_cut.reset();
        self.powers = (0.0, 0.0);
        self.written = [0.0; 2];
    }

    /// The grains that are playing, the newest last.
    pub fn playing(&self) -> impl Iterator<Item = Playing> + '_ {
        let seconds = |samples: f64| (samples / self.sample_rate as f64) as f32;
        self.grains[..self.playing].iter().map(move |grain| Playing {
            number: grain.number,
            age_s: seconds(grain.age),
            length_s: seconds(grain.length),
            fade_s: seconds(grain.fade),
            delay_s: seconds(grain.delay),
            rate: grain.rate as f32,
            pan: grain.pan,
        })
    }

    /// What the last sample put in the buffer: the input's and the feedback's level, linear.
    pub fn written(&self) -> [f32; 2] {
        self.written
    }

    /// From 0 to 1.
    fn next_random(&mut self) -> f32 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 17;
        self.random ^= self.random << 5;
        (self.random >> 8) as f32 / (1 << 24) as f32
    }

    /// Starts a grain that should have started `late` samples ago, less than one.
    fn start_grain(&mut self, settings: &Settings, late: f64) {
        let (scatter, pan) = (self.next_random(), self.next_random());
        if self.playing >= MAX_GRAINS {
            return;
        }
        let sr = self.sample_rate;
        let spread = settings.spread.clamp(0.0, 1.0);
        let length = (settings.grain_ms * 0.001).clamp(MIN_GRAIN_S, MAX_GRAIN_S) * sr;
        let interval = sr / settings.density_hz.clamp(MIN_DENSITY_HZ, MAX_DENSITY_HZ);
        // As long as the overlap with the next grain, so that the two sum to 1.
        let fade = (length - interval).clamp(MIN_FADE_S * sr, 0.5 * length);
        let rate = (settings.pitch_st.clamp(-MAX_PITCH_ST, MAX_PITCH_ST) as f64 / 12.0).exp2();

        // Never nearer than a grain, which is what one played an octave up catches up by.
        let delay = (settings.delay_s.clamp(0.0, MAX_DELAY_S) * sr).max(length);
        let wanted = (delay + scatter * spread * SPREAD_S * sr).round() as f64;
        let newest = (rate - 1.0).max(0.0) * length as f64 + 4.0;
        let reach = (REACH_S * sr) as f64;
        let (lowest, highest) = ((wanted - reach).max(newest), wanted + reach);
        let before = self.grains[..self.playing].last();
        let delay = before.map_or(wanted, |g| self.guide.line_up(g.delay, wanted, lowest, highest, (SLIP_S * sr) as f64));

        // A whole number of samples, so an unpitched grain needs no interpolation, which dulls it.
        let delay = delay.round().max(newest.ceil());
        self.grains[self.playing] = Grain {
            number: self.started,
            age: late,
            length: length as f64,
            fade: fade as f64,
            delay,
            rate,
            pan: (2.0 * pan - 1.0) * spread,
        };
        self.playing += 1;
        self.started = self.started.wrapping_add(1);
    }

    /// Plays one sample of every channel, in place.
    pub fn process(&mut self, settings: &Settings, frame: &mut [f32]) {
        let channels = frame.len().min(MAX_CHANNELS);
        let frame = &mut frame[..channels];
        for x in frame.iter_mut().filter(|x| !x.is_finite()) {
            *x = 0.0;
        }

        let step = (settings.density_hz.clamp(MIN_DENSITY_HZ, MAX_DENSITY_HZ) / self.sample_rate) as f64;
        if self.waited >= 1.0 {
            self.waited -= 1.0;
            self.start_grain(settings, self.waited / step);
        }
        self.waited += step;

        // The grains one on the other. `side` is what panning adds on the left and takes from the
        // right, so the sum of the two channels never changes with it.
        let (mut wet, mut side, mut windows, mut apart) = ([0.0f32; MAX_CHANNELS], 0.0, 0.0, 0.0);
        for grain in &mut self.grains[..self.playing] {
            let window = grain.window();
            let mut middle = 0.0;
            for (sum, line) in wet.iter_mut().zip(&self.lines).take(channels) {
                let x = read(line, grain.delay);
                *sum += window * x;
                middle += x / channels as f32;
                apart += window * x * x;
            }
            side += window * grain.pan * middle;
            windows += window;
            grain.age += 1.0;
            grain.delay += 1.0 - grain.rate;
        }
        // Grains end out of order when Grain moves, so the rest close up, still in order.
        let mut kept = 0;
        for i in 0..self.playing {
            let grain = self.grains[i];
            if grain.age < grain.length {
                self.grains[kept] = grain;
                kept += 1;
            }
        }
        self.playing = kept;

        // An average of the grains, never louder than what they read, which keeps the feedback stable.
        let scale = 1.0 / share(windows);
        wet.iter_mut().for_each(|x| *x *= scale);
        side *= scale;
        apart *= scale * scale * windows;

        // Grains that differ average to less than each of them. Make up for it, outside the loop.
        let together: f32 = wet.iter().map(|x| x * x).sum();
        self.powers.0 = flush(self.powers.0 + self.follow * (apart - self.powers.0));
        self.powers.1 = flush(self.powers.1 + self.follow * (together - self.powers.1));
        let make_up = make_up_gain(self.powers.0, self.powers.1);

        let side = self.pan_cut.high_pass(side);
        let (dry_gain, wet_gain) = mix_gains(settings.mix);
        let feedback = settings.feedback.clamp(0.0, MAX_FEEDBACK);
        let mut written = 0.0;
        self.written = [0.0; 2];
        for (channel, x) in frame.iter_mut().enumerate() {
            let y = self.dc_cuts[channel].high_pass(wet[channel]);
            self.low_cuts[channel].set(settings.low_cut_hz, FRAC_1_SQRT_2, self.sample_rate);
            let back = limit(feedback * self.low_cuts[channel].high_pass(y));
            self.lines[channel].push(*x + back);
            self.written = [self.written[0].max(x.abs()), self.written[1].max(back.abs())];
            written += (*x + back) / channels as f32;
            // Untouched at a mix of 0: even adding a zero would change the sign of another.
            if wet_gain > 0.0 {
                let panned = match (channels, channel) {
                    (2, 0) => y + side,
                    (2, _) => y - side,
                    _ => y,
                };
                *x = dry_gain * *x + flush(wet_gain * make_up * panned);
            }
        }
        self.guide.push(flush(written));
    }
}
