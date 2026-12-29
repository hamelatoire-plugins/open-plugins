//! What every drum is built from: a hit, a decay and noise, and [`Voice`], which plays one drum,
//! restarts it without a click and chokes it. Nothing here allocates.

use crate::hand_clap::Clap;
use crate::hat::{Hat, CLOSED_SECONDS, OPEN_SECONDS};
use crate::snare::Snare;
use crate::swept::{Swept, KICK, TOM};

/// A decay below this level, -80 dB, has ended.
const SILENCE: f32 = 1.0e-4;
/// How fast a choked drum falls silent, and how fast the step a new hit makes is smoothed out, as
/// time constants.
const CHOKE_SECONDS: f32 = 0.004;
const STEP_SECONDS: f32 = 0.001;

/// One strike of a drum. Its settings hold until the next one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// The level, 0 to 1.
    pub velocity: f32,
    /// How many times higher than its own pitch the drum sounds.
    pub tune: f32,
    /// How many times longer than its own decay it rings.
    pub decay: f32,
}

impl Default for Hit {
    fn default() -> Self {
        Self { velocity: 1.0, tune: 1.0, decay: 1.0 }
    }
}

/// A level that falls exponentially, until it's silent.
#[derive(Clone, Copy, Debug, Default)]
pub struct Decay {
    level: f32,
    step: f32,
}

impl Decay {
    /// Falls from `level` to about a third of it in `seconds`.
    pub fn new(level: f32, seconds: f32, sample_rate: f32) -> Self {
        Self { level, step: (-1.0 / (seconds * sample_rate)).exp() }
    }

    /// The level now, or `None` once it's silent.
    pub fn next_level(&mut self) -> Option<f32> {
        if self.level.abs() < SILENCE {
            self.level = 0.0;
            return None;
        }
        let level = self.level;
        self.level *= self.step;
        Some(level)
    }
}

/// White noise that is as loud in any band at every sample rate.
#[derive(Clone, Debug)]
pub struct Noise {
    state: u32,
    level: f32,
}

impl Noise {
    pub fn new(seed: u32, sample_rate: f32) -> Self {
        // The same power spread over a wider band leaves less in each part of it.
        Self { state: seed.wrapping_mul(0x9e37_79b9) | 1, level: (sample_rate / 48_000.0).sqrt() }
    }

    /// The next sample, within -1 to 1 at 48 kHz.
    pub fn next_sample(&mut self) -> f32 {
        // Xorshift: cheap, and the same every time the project plays.
        self.state ^= self.state << 13;
        self.state ^= self.state >> 17;
        self.state ^= self.state << 5;
        (self.state as f32 / u32::MAX as f32 * 2.0 - 1.0) * self.level
    }
}

/// The drums, in the order of their controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drum {
    Kick,
    Snare,
    Clap,
    ClosedHat,
    OpenHat,
    Tom,
}

impl Drum {
    pub const ALL: [Drum; 6] = [Drum::Kick, Drum::Snare, Drum::Clap, Drum::ClosedHat, Drum::OpenHat, Drum::Tom];

    /// The MIDI note that plays it, as in General MIDI.
    pub const fn note(self) -> u8 {
        match self {
            Drum::Kick => 36,
            Drum::Snare => 38,
            Drum::Clap => 39,
            Drum::ClosedHat => 42,
            Drum::OpenHat => 46,
            Drum::Tom => 45,
        }
    }

    pub fn from_note(note: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|drum| drum.note() == note)
    }

    /// The drum that a hit on this one cuts: the two hats are one pair of cymbals.
    pub fn chokes(self) -> Option<Self> {
        match self {
            Drum::ClosedHat => Some(Drum::OpenHat),
            Drum::OpenHat => Some(Drum::ClosedHat),
            _ => None,
        }
    }
}

enum Sound {
    Swept(Swept),
    Snare(Snare),
    Clap(Clap),
    Hat(Hat),
}

impl Sound {
    fn new(drum: Drum, sample_rate: f32) -> Self {
        match drum {
            Drum::Kick => Sound::Swept(Swept::new(KICK, sample_rate)),
            Drum::Tom => Sound::Swept(Swept::new(TOM, sample_rate)),
            Drum::Snare => Sound::Snare(Snare::new(sample_rate)),
            Drum::Clap => Sound::Clap(Clap::new(sample_rate)),
            Drum::ClosedHat => Sound::Hat(Hat::new(CLOSED_SECONDS, sample_rate)),
            Drum::OpenHat => Sound::Hat(Hat::new(OPEN_SECONDS, sample_rate)),
        }
    }

    fn trigger(&mut self, hit: &Hit) {
        match self {
            Sound::Swept(sound) => sound.trigger(hit),
            Sound::Snare(sound) => sound.trigger(hit),
            Sound::Clap(sound) => sound.trigger(hit),
            Sound::Hat(sound) => sound.trigger(hit),
        }
    }

    /// The next sample, or `None` once the hit has rung out.
    fn next_sample(&mut self) -> Option<f32> {
        match self {
            Sound::Swept(sound) => sound.next_sample(),
            Sound::Snare(sound) => sound.next_sample(),
            Sound::Clap(sound) => sound.next_sample(),
            Sound::Hat(sound) => sound.next_sample(),
        }
    }
}

/// One drum, which plays one hit at a time.
pub struct Voice {
    drum: Drum,
    sample_rate: f32,
    sound: Sound,
    sounding: bool,
    /// The fade of a choke, once there is one.
    choke: Option<Decay>,
    last: f32,
    /// What is left of the step from the last hit's sound to this one's.
    step: Decay,
}

impl Voice {
    pub fn new(drum: Drum, sample_rate: f32) -> Self {
        let sound = Sound::new(drum, sample_rate);
        Self { drum, sample_rate, sound, sounding: false, choke: None, last: 0.0, step: Decay::default() }
    }

    /// Silences the drum and starts its noise again, so every playback is the same.
    pub fn reset(&mut self) {
        *self = Self::new(self.drum, self.sample_rate);
    }

    /// Plays a hit, in place of the one that is sounding.
    pub fn trigger(&mut self, hit: &Hit) {
        self.step = Decay::new(self.last, STEP_SECONDS, self.sample_rate);
        self.choke = None;
        self.sounding = true;
        self.sound.trigger(hit);
    }

    /// Cuts the drum short.
    pub fn choke(&mut self) {
        if self.sounding && self.choke.is_none() {
            self.choke = Some(Decay::new(1.0, CHOKE_SECONDS, self.sample_rate));
        }
    }

    pub fn is_sounding(&self) -> bool {
        self.sounding
    }

    pub fn next_sample(&mut self) -> f32 {
        if !self.sounding {
            return 0.0;
        }
        let fade = self.choke.as_mut().map_or(Some(1.0), Decay::next_level);
        self.last = match (self.sound.next_sample(), fade) {
            (Some(sample), Some(fade)) => sample * fade + self.step.next_level().unwrap_or(0.0),
            _ => {
                self.sounding = false;
                0.0
            }
        };
        self.last
    }
}

#[cfg(test)]
mod tests;
