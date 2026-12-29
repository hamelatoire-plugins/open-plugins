//! The vocoder (ADR 0001): the input's level in each of 16 bands sets the level of the same band of
//! a built-in carrier, and the input's own lows go in underneath. Nothing here allocates.

mod bank;
mod carrier;

use bank::{Bank, Shape};
use carrier::Carrier;
use crossover::TwoWay;

pub use bank::BANDS;
pub use carrier::Wave;

pub const MAX_CHANNELS: usize = 2;

/// How long the fade between the untouched input and the crossover's sum of it takes, as Mix
/// reaches or leaves 0.
const FADE_S: f32 = 0.02;
/// The loudest input the filters see, +120 dB: enough headroom for anything real, and nothing in
/// here can overflow.
const LOUDEST: f32 = 1e6;
/// An envelope below this, -180 dB, is silence.
const SILENT: f32 = 1e-9;

/// The controls, in plain units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// 0 to 1: the vocoder against the input, above the clean lows. At 0 the input comes through
    /// bit for bit.
    pub mix: f32,
    /// A gain, after everything else.
    pub output_gain: f32,
    pub wave: Wave,
    /// The saw's pitch, in Hz.
    pub pitch_hz: f32,
    /// How fast each band opens, in ms.
    pub attack_ms: f32,
    /// How fast each band closes, in ms.
    pub release_ms: f32,
    /// The crossover, in Hz: the input's own sound is kept below it.
    pub clean_lows_hz: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self { mix: 1.0, output_gain: 1.0, wave: Wave::Saw, pitch_hz: 110.0, attack_ms: 5.0, release_ms: 40.0, clean_lows_hz: 150.0 }
    }
}

/// What one channel remembers: the bank that listens to its input, and each band's envelope.
#[derive(Clone, Copy, Debug, Default)]
struct Listener {
    bank: Bank,
    envelopes: [f32; BANDS],
}

impl Listener {
    /// Follows the level of `x` in each band.
    #[inline]
    fn follow(&mut self, shape: &Shape, x: f32, attack: f32, release: f32) -> &[f32; BANDS] {
        let bands = self.bank.split(shape, x);
        for (envelope, band) in self.envelopes.iter_mut().zip(bands) {
            let level = band.abs();
            let speed = if level > *envelope { attack } else { release };
            let next = *envelope + speed * (level - *envelope);
            *envelope = if next < SILENT { 0.0 } else { next };
        }
        &self.envelopes
    }
}

/// A one-pole's step per sample for a time in ms, worked out again only when the time changes.
#[derive(Clone, Copy, Debug)]
struct Speed {
    ms: f32,
    step: f32,
}

impl Speed {
    /// No time yet, so the first [`Speed::at`] works one out.
    const UNSET: Self = Self { ms: -1.0, step: 0.0 };

    #[inline]
    fn at(&mut self, ms: f32, sample_rate: f32) -> f32 {
        if ms != self.ms {
            *self = Self { ms, step: 1.0 - (-1_000.0 / (ms.max(0.01) * sample_rate)).exp() };
        }
        self.step
    }
}

/// The vocoder for one or two channels. They share the carrier, and each has its own envelopes.
#[derive(Clone, Debug)]
pub struct Vocoder {
    sample_rate: f32,
    shape: Shape,
    listeners: [Listener; MAX_CHANNELS],
    carrier: Carrier,
    /// Splits the input at the clean lows.
    input_split: TwoWay<MAX_CHANNELS>,
    /// Takes the same lows out of the vocoded sound.
    wet_split: TwoWay<MAX_CHANNELS>,
    attack: Speed,
    release: Speed,
    /// 1 while Mix is 0 and the input comes through untouched, 0 otherwise, and between the two
    /// for [`FADE_S`]. `None` until the first sample, which starts at its end of the fade.
    untouched: Option<f32>,
}

impl Vocoder {
    /// A silent vocoder for a sample rate in Hz.
    pub fn new(sample_rate: f32) -> Self {
        let shape = Shape::new(sample_rate);
        let lows = Settings::default().clean_lows_hz;
        Self {
            sample_rate,
            shape,
            listeners: Default::default(),
            carrier: Carrier::new(sample_rate, &shape),
            input_split: TwoWay::new(sample_rate, lows),
            wet_split: TwoWay::new(sample_rate, lows),
            attack: Speed::UNSET,
            release: Speed::UNSET,
            untouched: None,
        }
    }

    /// Clears the sound and starts the carrier again.
    pub fn reset(&mut self) {
        self.listeners = Default::default();
        self.carrier.reset();
        self.input_split.reset();
        self.wet_split.reset();
        self.untouched = None;
    }

    /// Processes one sample of each channel, in place. Channels past [`MAX_CHANNELS`] are left alone.
    #[inline]
    pub fn process(&mut self, s: &Settings, frame: &mut [f32]) {
        let attack = self.attack.at(s.attack_ms, self.sample_rate);
        let release = self.release.at(s.release_ms, self.sample_rate);
        self.input_split.set_freq(s.clean_lows_hz);
        self.wet_split.set_freq(s.clean_lows_hz);

        let target = if s.mix <= 0.0 { 1.0 } else { 0.0 };
        let step = 1.0 / (FADE_S * self.sample_rate);
        let untouched = self.untouched.map_or(target, |now| now + (target - now).clamp(-step, step));
        self.untouched = Some(untouched);

        let voices = self.carrier.next(&self.shape, s.wave, s.pitch_hz);
        for (c, sample) in frame.iter_mut().enumerate().take(MAX_CHANNELS) {
            let x = if sample.is_finite() { sample.clamp(-LOUDEST, LOUDEST) } else { 0.0 };
            let envelopes = self.listeners[c].follow(&self.shape, x, attack, release);
            let vocoded: f32 = voices.iter().zip(envelopes).map(|(voice, envelope)| voice * envelope).sum();
            let [low, high] = self.input_split.split(c, x);
            let [_, vocoded] = self.wet_split.split(c, vocoded);
            // The lows are in at every mix. The split's two halves add up to a phase shift, so
            // mixing the input itself with them would thin the lows between 0 and 100%.
            let mixed = low + high + s.mix * (vocoded - high);
            let y = if untouched >= 1.0 { x } else { mixed + untouched * (x - mixed) };
            *sample = y * s.output_gain;
        }
        self.input_split.flush();
        self.wet_split.flush();
    }
}

#[cfg(test)]
mod tests;
