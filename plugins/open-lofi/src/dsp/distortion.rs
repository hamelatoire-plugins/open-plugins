//! Saturate's other kinds of distortion: a broken speaker and a cassette four-track (ADR 0021).
//!
//! Both run inside Saturate's oversampler, a sample at a time at its rate. At a low level both are
//! straight wires, so they stay in phase with the clean signal they're blended with, and neither adds
//! any delay. Nothing here allocates.

use super::delay::flush;
use super::filters::{Pass, Svf, SvfCoefficients};
use super::saturate::{shape, tape};
use std::f32::consts::TAU;

/// How much hotter than the tape curve each one is driven, so they break up at everyday levels.
const SPEAKER_GAIN: f32 = 1.8;
const FOUR_TRACK_GAIN: f32 = 1.6;
/// The level at which every kind is as loud as the tape, whatever the drive.
const REFERENCE: f32 = 0.25;
/// What takes out the offset an uneven curve leaves.
const DC_HZ: f32 = 5.0;

/// How far the cone moves out before the tear gives, and in before it hits its stop.
const CONE_OUT: f32 = 0.6;
const CONE_IN: f32 = 0.75;
/// The share of its travel the torn side loses when it's pushed far past the tear.
const TEAR: f32 = 0.55;
/// Below this the cone really moves, and shakes what's loose.
const CONE_HZ: f32 = 250.0;
/// How far out the cone knocks the loose part, at the tightest and the loosest moment.
const CONTACT: (f32, f32) = (0.18, 0.4);
/// What the loose part rings at, how damped it is (1/Q), and how loud each ring is.
const RATTLE_HZ: [f32; 2] = [1_350.0, 2_900.0];
const RATTLE_K: f32 = 0.35;
const RATTLE_LEVEL: [f32; 2] = [0.6, 0.45];

/// Where the mixer's input clips, up and down.
const INPUT_UP: f32 = 1.0;
const INPUT_DOWN: f32 = 0.8;
/// How much sooner the tape after it is full.
const TAPE_GAIN: f32 = 1.4;
/// The record equaliser lifts the highs by 12 dB between these two, and playback takes it off again.
const EMPHASIS_HZ: (f32, f32) = (2_000.0, 8_000.0);

/// A clip with a firmer knee than the tape's, at 1. Unity slope at 0.
#[inline]
fn firm(x: f32) -> f32 {
    let square = x * x;
    x / (1.0 + square * square).sqrt().sqrt()
}

/// The torn cone: outwards it gives way and sags back, inwards it hits a stop.
#[inline]
fn cone(x: f32) -> f32 {
    if x > 0.0 {
        let v = x / CONE_OUT;
        let square = v * v;
        CONE_OUT * tape(v) * (1.0 - TEAR * square / (square + 4.0))
    } else {
        CONE_IN * firm(x / CONE_IN)
    }
}

/// The mixer's input: it clips sooner on one side.
#[inline]
fn input_stage(x: f32) -> f32 {
    let limit = if x > 0.0 { INPUT_UP } else { INPUT_DOWN };
    limit * firm(x / limit)
}

#[inline]
fn four_track_tape(x: f32) -> f32 {
    tape(TAPE_GAIN * x) / TAPE_GAIN
}

/// How hard a curve is driven, and what brings its level back to the tape's.
#[derive(Debug, Clone, Copy)]
pub struct Push {
    gain: f32,
    makeup: f32,
}

impl Push {
    fn new(drive: f32, gain: f32, curve: impl Fn(f32) -> f32) -> Self {
        let gain = drive * gain;
        // The two sides differ, so their mean is what counts.
        let level = 0.5 * (curve(gain * REFERENCE) - curve(-gain * REFERENCE));
        Self { gain, makeup: shape(REFERENCE, drive) / level }
    }

    /// For the speaker at `drive`, a gain of 1 or more.
    pub fn speaker(drive: f32) -> Self {
        Self::new(drive, SPEAKER_GAIN, cone)
    }

    /// For the four-track at `drive`, a gain of 1 or more.
    pub fn four_track(drive: f32) -> Self {
        Self::new(drive, FOUR_TRACK_GAIN, |x| four_track_tape(input_stage(x)))
    }
}

/// The speaker's curve, without the rattle, which needs the past.
#[inline]
pub fn speaker_curve(x: f32, push: &Push) -> f32 {
    cone(push.gain * x) * push.makeup
}

/// The four-track's curve, as the lows meet it: the highs are full sooner.
pub fn four_track_curve(x: f32, push: &Push) -> f32 {
    four_track_tape(input_stage(push.gain * x)) * push.makeup
}

/// Takes the offset out, as a coupling capacitor does.
#[derive(Debug, Clone, Copy, Default)]
struct DcBlock {
    /// In 64 bits, since each step is a tiny share of the difference.
    offset: f64,
}

impl DcBlock {
    #[inline]
    fn process(&mut self, x: f32, rate: f32) -> f32 {
        self.offset += (x as f64 - self.offset) * (TAU * DC_HZ / rate) as f64;
        if self.offset.abs() < 1e-20 {
            self.offset = 0.0;
        }
        flush(x - self.offset as f32)
    }
}

/// One channel's broken speaker.
#[derive(Debug, Clone, Default)]
pub struct Speaker {
    cone: f32,
    rattle: [Svf; 2],
    dc: DcBlock,
}

/// What both channels' speakers share, worked out once for a rate.
#[derive(Debug, Clone, Copy)]
pub struct SpeakerCoefficients {
    rate: f32,
    cone: f32,
    rattle: [SvfCoefficients; 2],
}

impl SpeakerCoefficients {
    /// For a signal at `rate`, the oversampled one.
    pub fn new(rate: f32) -> Self {
        Self { rate, cone: 1.0 - (-TAU * CONE_HZ / rate).exp(), rattle: RATTLE_HZ.map(|hz| SvfCoefficients::new(hz, RATTLE_K, rate)) }
    }
}

impl Speaker {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// `loose` (-1 to 1) is how loosely the part sits now. It moves at random, so the knocks aren't
    /// all alike.
    #[inline]
    pub fn process(&mut self, x: f32, push: &Push, loose: f32, c: &SpeakerCoefficients) -> f32 {
        let curve = speaker_curve(x, push);
        // How far out the cone is. It can't go further than its stop, whatever drives it.
        self.cone = flush(self.cone + c.cone * (tape(push.gain * x) - self.cone));
        let contact = CONTACT.0 + (CONTACT.1 - CONTACT.0) * (0.5 + 0.5 * loose);
        let past = (self.cone - contact).max(0.0);
        // The part is either touched or not, with a short way between: each touch and each release
        // makes it ring.
        let touch = past / (past + 0.03);
        let mut rattle = 0.0;
        for i in 0..2 {
            rattle += RATTLE_LEVEL[i] * self.rattle[i].process(touch, &c.rattle[i], Pass::Band);
        }
        self.dc.process(curve + rattle, c.rate)
    }
}

/// One channel's four-track.
#[derive(Debug, Clone, Default)]
pub struct FourTrack {
    record: Shelf,
    playback: Shelf,
    dc: DcBlock,
}

/// What both channels' four-tracks share.
#[derive(Debug, Clone, Copy)]
pub struct FourTrackCoefficients {
    rate: f32,
    record: ShelfCoefficients,
    playback: ShelfCoefficients,
}

impl FourTrackCoefficients {
    /// For a signal at `rate`, the oversampled one.
    pub fn new(rate: f32) -> Self {
        let (low, high) = EMPHASIS_HZ;
        Self { rate, record: ShelfCoefficients::new(low, high, rate), playback: ShelfCoefficients::new(high, low, rate) }
    }
}

impl FourTrack {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    #[inline]
    pub fn process(&mut self, x: f32, push: &Push, c: &FourTrackCoefficients) -> f32 {
        let recorded = four_track_tape(self.record.process(input_stage(push.gain * x), &c.record));
        self.dc.process(self.playback.process(recorded, &c.playback) * push.makeup, c.rate)
    }
}

/// A first-order shelf, `(1 + s/zero) / (1 + s/pole)`: unity at DC, and `pole / zero` far above both.
/// Swapping the two gives its exact inverse.
#[derive(Debug, Clone, Copy)]
struct ShelfCoefficients {
    b0: f32,
    b1: f32,
    a1: f32,
}

impl ShelfCoefficients {
    fn new(zero_hz: f32, pole_hz: f32, rate: f32) -> Self {
        let k = |hz: f32| 1.0 / (std::f32::consts::PI * hz / rate).tan();
        let (zero, pole) = (k(zero_hz), k(pole_hz));
        let norm = 1.0 / (1.0 + pole);
        Self { b0: (1.0 + zero) * norm, b1: (1.0 - zero) * norm, a1: (1.0 - pole) * norm }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Shelf {
    x1: f32,
    y1: f32,
}

impl Shelf {
    #[inline]
    fn process(&mut self, x: f32, c: &ShelfCoefficients) -> f32 {
        let y = flush(c.b0 * x + c.b1 * self.x1 - c.a1 * self.y1);
        self.x1 = x;
        self.y1 = y;
        y
    }
}
