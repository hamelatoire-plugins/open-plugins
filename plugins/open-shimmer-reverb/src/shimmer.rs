//! The shimmer engine (ADR 0001, ADR 0002): a 16-line feedback delay network whose output is
//! pitched up and sent round again. The input goes through the low cut and two chains of diffusers
//! into the network, and the network's output through the high cut to the mix. The shimmer send
//! takes that output, without its lows, through the shifter and back to the diffusers.
//!
//! Every buffer is allocated in `new`.

use crate::grain::{Shifter, MAX_RATIO};
use reverb_blocks::{damping_pole, flush, loop_gain, mix_gains, steep_cut_db, Allpass, DelayLine, SteepCut};
use std::f32::consts::{FRAC_1_SQRT_2, TAU};

pub const MAX_CHANNELS: usize = 2;
/// The network's lines.
const LINES: usize = 16;
/// The shortest and longest line, in ms. The others are spread between them.
const LINE_MS: (f32, f32) = (23.0, 97.0);
/// Where each line sits between the shortest (0) and the longest (15), shuffled so neighbours in
/// the Hadamard mix aren't neighbours in length, and a small stretch so no two share a simple
/// ratio. Open Reverb's.
const LINE_SPREAD: [(f32, f32); LINES] = [
    (0.0, 1.000),
    (9.0, 1.013),
    (4.0, 0.991),
    (13.0, 1.007),
    (2.0, 1.021),
    (11.0, 0.986),
    (6.0, 1.017),
    (15.0, 0.995),
    (1.0, 0.982),
    (8.0, 1.011),
    (5.0, 1.024),
    (12.0, 0.989),
    (3.0, 1.004),
    (10.0, 0.978),
    (7.0, 1.009),
    (14.0, 1.000),
];
/// The diffusers' lengths in ms, left and right.
const DIFFUSER_MS: [[f32; 4]; 2] = [[4.77, 3.59, 12.73, 9.30], [4.31, 3.83, 11.83, 8.71]];
const DIFFUSER_GAIN: f32 = 0.6;
/// How far a line wanders, in ms, which keeps the tail from ringing on fixed notes. The pitch
/// moves by under 2 cents.
const WANDER_MS: f32 = 0.25;
/// Sound at this frequency dies in `HIGH_DECAY` of the decay time, as air takes the highs first.
const DAMPING_HZ: f32 = 8_000.0;
const HIGH_DECAY: f32 = 0.6;
/// The lowest the send's high-pass goes, whatever the low cut (ADR 0001).
pub const MIN_SEND_HZ: f32 = 150.0;
/// Where the send's low-pass sits for an octave up, in Hz. Higher intervals lower it in proportion,
/// so nothing is pitched past half the sample rate, where it would fold back down.
const SEND_TOP_HZ: f32 = 9_000.0;
/// Nothing in the loop goes past this (about +24 dBFS), whatever comes in.
const LIMIT: f32 = 16.0;
/// How often the filters and gains follow the settings, in samples.
const CONTROL_SAMPLES: u32 = 16;

/// Signs for the input going into each line, and the two outputs: rows of a Hadamard matrix, so the
/// left and right sound different.
const IN_SIGNS: [f32; LINES] = [1., 1., -1., 1., 1., -1., -1., -1., 1., -1., 1., 1., -1., 1., -1., -1.];
const OUT_LEFT: [f32; LINES] = [1., -1., 1., -1., 1., -1., 1., -1., 1., -1., 1., -1., 1., -1., 1., -1.];
const OUT_RIGHT: [f32; LINES] = [1., 1., -1., -1., 1., 1., -1., -1., 1., 1., -1., -1., 1., 1., -1., -1.];

/// The controls, as the engine takes them for each sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// 0 is dry, 1 is wet.
    pub mix: f32,
    /// How much of the tail goes round again, pitched up: 0 to 0.9.
    pub shimmer: f32,
    /// How far up each round goes, as a frequency ratio: 2 to 4.
    pub ratio: f32,
    /// RT60 in seconds: 0.2 to 20.
    pub decay_s: f32,
    pub low_cut_hz: f32,
    pub high_cut_hz: f32,
    /// Linear.
    pub output_gain: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self { mix: 0.3, shimmer: 0.4, ratio: 2.0, decay_s: 3.0, low_cut_hz: 200.0, high_cut_hz: 9_000.0, output_gain: 1.0 }
    }
}

/// The wet sound's gain for a decay time. A tail's energy grows with its length, and this takes
/// back half of that, in dB: a long tail is still the louder one, but doesn't bury the playing.
fn wet_gain(decay_s: f32) -> f32 {
    1.25 * (3.0 / decay_s).powf(0.25)
}

/// What the shimmer takes from the wet sound, from and to, in Hz.
pub fn send_band(s: &Settings, sample_rate: f32) -> (f32, f32) {
    let low = s.low_cut_hz.clamp(25.0, 1_000.0).max(MIN_SEND_HZ);
    let top = SEND_TOP_HZ.min(0.4 * sample_rate / 2.0) * 2.0 / s.ratio.clamp(1.0, MAX_RATIO);
    (low, top)
}

/// What the cuts leave of the wet sound at `hz`, in dB. For the window, as is all down to
/// [`round_db`].
pub fn wet_db(s: &Settings, hz: f32, sample_rate: f32) -> f32 {
    steep_cut_db::<1>(s.low_cut_hz, hz, sample_rate).1 + steep_cut_db::<1>(s.high_cut_hz, hz, sample_rate).0
}

/// How much of the reverb at `hz` goes round again, in dB: minus infinity at a shimmer of 0.
pub fn send_db(s: &Settings, hz: f32, sample_rate: f32) -> f32 {
    let (low, top) = send_band(s, sample_rate);
    let filters = steep_cut_db::<2>(low, hz, sample_rate).1 + steep_cut_db::<4>(top, hz, sample_rate).0;
    wet_db(s, hz, sample_rate) + filters + 20.0 * s.shimmer.log10()
}

/// How many times the lowest sound that climbs can go up before the send's low-pass stops it.
pub fn rounds(s: &Settings, sample_rate: f32) -> usize {
    let (low, top) = send_band(s, sample_rate);
    1 + ((top / low).ln() / s.ratio.ln()).max(0.0) as usize
}

/// The level of a round of the shimmer `seconds` after a hit, in dB from the reverb's start. Round 0
/// is the reverb itself. Each round is the last one through the reverb again, with the square of
/// Shimmer of its energy (ADR 0002).
pub fn round_db(s: &Settings, round: usize, seconds: f32) -> f32 {
    // The energy falls as e^-x, so round k has x^k / k! of it.
    let x = 6.0 * std::f32::consts::LN_10 * seconds / s.decay_s;
    let each: f32 = (1..=round).map(|k| (s.shimmer * s.shimmer * x / k as f32).log10()).sum();
    10.0 * each - 60.0 * seconds / s.decay_s
}

/// A fast Walsh-Hadamard transform scaled by 1/4: an orthogonal matrix, so it moves energy
/// between the lines without adding or losing any.
#[inline]
fn hadamard(x: &mut [f32; LINES]) {
    let mut half = 1;
    while half < LINES {
        for block in x.chunks_exact_mut(2 * half) {
            let (low, high) = block.split_at_mut(half);
            for (a, b) in low.iter_mut().zip(high) {
                (*a, *b) = (*a + *b, *a - *b);
            }
        }
        half *= 2;
    }
    x.iter_mut().for_each(|v| *v *= 0.25);
}

/// One line of the network.
struct Line {
    delay: DelayLine,
    /// In samples.
    length: f32,
    gain: f32,
    pole: f32,
    damped: f32,
    /// The wander: a sine and a cosine turned a little each sample.
    wander: (f32, f32),
    turn: (f32, f32),
}

/// The filters of one side.
#[derive(Clone, Copy, Default)]
struct Side {
    low_cut: SteepCut<1>,
    high_cut: SteepCut<1>,
    /// The send's filters: no lows in, nothing that would fold, no lows out.
    send_low: SteepCut<2>,
    send_top: SteepCut<4>,
    return_low: SteepCut<2>,
}

pub struct Shimmer {
    sample_rate: f32,
    diffusers: [[Allpass; 4]; 2],
    diffuser_gain: f32,
    lines: [Line; LINES],
    wander_samples: f32,
    sides: [Side; 2],
    shifters: [Shifter; 2],
    /// What the shimmer sends round again, one sample later.
    feedback: [f32; 2],
    /// The send's gain at a shimmer of 1.
    send_makeup: f32,
    wet_gain: f32,
    /// Samples until the filters and gains follow the settings again, counted across blocks.
    until_control: u32,
    /// The peaks of the wet sound and of the shimmer in it, for the window.
    peaks: (f32, f32),
}

impl Shimmer {
    /// Allocates every buffer.
    pub fn new(sample_rate: f32) -> Self {
        let samples = |ms: f32| ms * 0.001 * sample_rate;
        let wander_samples = samples(WANDER_MS);
        let lines = std::array::from_fn(|i| {
            let (rank, stretch) = LINE_SPREAD[i];
            let length = samples(LINE_MS.0 * (LINE_MS.1 / LINE_MS.0).powf(rank / 15.0) * stretch).round();
            // From 0.3 to 0.9 Hz, each line at its own rate and place, so they never line up.
            let turn = TAU * (0.3 + 0.6 * ((i * 7) % LINES) as f32 / 15.0) / sample_rate;
            Line {
                delay: DelayLine::new((length + wander_samples) as usize + 2),
                length,
                gain: 0.0,
                pole: 0.0,
                damped: 0.0,
                wander: (0.0, 1.0),
                turn: turn.sin_cos(),
            }
        });
        let mut engine = Self {
            sample_rate,
            diffusers: DIFFUSER_MS.map(|side| side.map(|ms| Allpass::new(samples(ms).round() as usize))),
            diffuser_gain: 0.0,
            lines,
            wander_samples,
            sides: [Side::default(); 2],
            shifters: [Shifter::new(sample_rate, 0.0), Shifter::new(sample_rate, 0.5)],
            feedback: [0.0; 2],
            send_makeup: 0.0,
            wet_gain: 0.0,
            until_control: 0,
            peaks: (0.0, 0.0),
        };
        engine.reset();
        engine
    }

    /// The peaks of the wet sound and of what each round adds to it, since this was last called.
    pub fn take_peaks(&mut self) -> (f32, f32) {
        std::mem::take(&mut self.peaks)
    }

    /// Clears every tail, as if the input had always been silent.
    pub fn reset(&mut self) {
        self.diffusers.iter_mut().flatten().for_each(Allpass::reset);
        for (i, line) in self.lines.iter_mut().enumerate() {
            line.delay.reset();
            line.damped = 0.0;
            line.wander = (TAU * i as f32 / LINES as f32).sin_cos();
        }
        for side in &mut self.sides {
            side.low_cut.reset();
            side.high_cut.reset();
            side.send_low.reset();
            side.send_top.reset();
            side.return_low.reset();
        }
        self.shifters.iter_mut().for_each(Shifter::reset);
        self.feedback = [0.0; 2];
        self.until_control = 0;
    }

    /// Sets the filters and gains.
    fn control(&mut self, s: &Settings) {
        let sr = self.sample_rate;
        let decay = s.decay_s.clamp(0.2, 20.0);
        let mut kept = 0.0;
        for line in &mut self.lines {
            line.gain = loop_gain(line.length, decay, sr);
            line.pole = damping_pole(loop_gain(line.length, HIGH_DECAY * decay, sr) / line.gain, DAMPING_HZ, sr);
            kept += line.gain * line.gain / LINES as f32;
            // Keeps the wander's circle from growing or shrinking with rounding.
            let (sin, cos) = line.wander;
            let scale = 1.0 / sin.hypot(cos).max(0.5);
            line.wander = (sin * scale, cos * scale);
        }
        // The diffusers ring on their own: held so they never outlast half the decay.
        self.diffuser_gain = DIFFUSER_GAIN.min(loop_gain(DIFFUSER_MS[0][2] * 0.001 * sr, 0.5 * decay, sr));
        self.wet_gain = wet_gain(decay);
        // The network keeps `kept` of its energy each time round, so white noise comes out of it
        // with this much of the power it went in with (ADR 0002). Divided by it, the send returns
        // the same share of the energy whatever the decay.
        let power = 0.25 * kept / (1.0 - kept) * self.wet_gain * self.wet_gain;
        self.send_makeup = 1.0 / power.sqrt();
        let low_cut = s.low_cut_hz.clamp(25.0, 1_000.0);
        let (send_low, send_top) = send_band(s, sr);
        for side in &mut self.sides {
            side.low_cut.set(low_cut, sr);
            side.high_cut.set(s.high_cut_hz.clamp(1_000.0, 20_000.0), sr);
            side.send_low.set(send_low, sr);
            side.send_top.set(send_top, sr);
            side.return_low.set(send_low, sr);
        }
    }

    /// The network: the wet sound before its high cut, for two sides in.
    #[inline]
    fn network(&mut self, x: [f32; 2]) -> [f32; 2] {
        let mut taps = [0.0; LINES];
        for (line, tap) in self.lines.iter_mut().zip(&mut taps) {
            let ((sin, cos), (ts, tc)) = (line.wander, line.turn);
            line.wander = (sin * tc + cos * ts, cos * tc - sin * ts);
            // Read before the push, so a length of D samples is D.
            let y = line.delay.read(line.length - 1.0 + self.wander_samples * sin);
            line.damped = flush(line.pole * line.damped + (1.0 - line.pole) * y);
            *tap = line.gain * line.damped;
        }
        let sum = |signs: &[f32; LINES]| taps.iter().zip(signs).map(|(t, s)| t * s).sum::<f32>() * 0.25;
        let wet = [sum(&OUT_LEFT), sum(&OUT_RIGHT)];
        hadamard(&mut taps);
        for (i, (line, back)) in self.lines.iter_mut().zip(&taps).enumerate() {
            line.delay.push((back + 0.5 * IN_SIGNS[i] * x[i % 2]).clamp(-LIMIT, LIMIT));
        }
        wet
    }

    /// Processes one frame of one or two channels in place. Input that isn't finite is silence.
    pub fn process(&mut self, s: &Settings, frame: &mut [f32]) {
        for x in frame.iter_mut() {
            if !x.is_finite() {
                *x = 0.0;
            }
        }
        let mut dry = match *frame {
            [] => return,
            [mono] => [mono; 2],
            [left, right, ..] => [left, right],
        };
        if self.until_control == 0 {
            self.control(s);
            self.until_control = CONTROL_SAMPLES;
        }
        self.until_control -= 1;

        for (c, x) in dry.iter_mut().enumerate() {
            *x = self.sides[c].low_cut.high_pass(*x) + self.feedback[c];
            for diffuser in &mut self.diffusers[c] {
                *x = diffuser.process(*x, self.diffuser_gain);
            }
        }
        let mut wet = self.network(dry);
        for (c, wet) in wet.iter_mut().enumerate() {
            let side = &mut self.sides[c];
            *wet = flush(side.high_cut.low_pass(*wet * self.wet_gain));
            let send = side.send_top.low_pass(side.send_low.high_pass(*wet));
            let up = side.return_low.high_pass(self.shifters[c].process(send, s.ratio));
            let up = up * s.shimmer.clamp(0.0, 0.9);
            self.peaks = (self.peaks.0.max(wet.abs()), self.peaks.1.max(up.abs()));
            // Each round changes sides, so the shimmer spreads as it climbs.
            self.feedback[1 - c] = flush(up * self.send_makeup).clamp(-LIMIT, LIMIT);
        }
        if frame.len() == 1 {
            wet[0] = (wet[0] + wet[1]) * FRAC_1_SQRT_2;
        }
        let (dry_gain, wet_gain) = mix_gains(s.mix);
        for (x, wet) in frame.iter_mut().zip(wet) {
            // At mix 0 the dry sound goes through bit for bit.
            *x = (if wet_gain == 0.0 { *x } else { *x * dry_gain + wet * wet_gain }) * s.output_gain;
        }
    }
}

#[cfg(test)]
mod tests;
