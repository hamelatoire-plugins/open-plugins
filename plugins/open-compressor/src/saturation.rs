//! The saturation of each character (ADR 0023): the harmonics of the parts it stands for, after the
//! gain reduction and before the makeup gain.
//!
//! Only what the curve adds goes through the antialiasing and the DC filter, and the sound itself
//! passes beside them. So a little saturation changes nothing but its harmonics: no treble is lost,
//! and nothing is late against the dry sound that Mix blends in.

use crate::characters::Character;
use crate::compressor::MAX_CHANNELS;
use crate::dynamics::coefficient;
use crate::dynamics::shaper::Shaper;

/// The peak level that keeps its loudness whatever the amount: -12 dBFS.
const STEADY_PEAK: f32 = 0.25;
/// The even harmonics' offset is filtered out below this.
const DC_HZ: f64 = 8.0;
/// How fast a change of character moves the curve.
const GLIDE_MS: f32 = 10.0;
/// Closer than this to where it's going, the curve is there.
const ARRIVED: f32 = 1e-4;
/// Under this drive the harmonics fade out in proportion, where the curve's own sums lose precision.
const LEAST_DRIVE: f32 = 0.01;

pub struct Saturation {
    glide: f32,
    dc_pole: f64,
    drive: f32,
    even: f32,
    wanted_drive: f32,
    wanted_even: f32,
    shaper: Shaper,
    /// The gain that keeps [`STEADY_PEAK`] steady, and the harmonics' own near no drive.
    gain: f64,
    amount: f64,
    previous: [f64; MAX_CHANNELS],
    dc_in: [f64; MAX_CHANNELS],
    dc_out: [f64; MAX_CHANNELS],
}

impl Saturation {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            glide: coefficient(GLIDE_MS, sample_rate),
            dc_pole: (-std::f64::consts::TAU * DC_HZ / f64::from(sample_rate)).exp(),
            drive: 0.0,
            even: 0.0,
            wanted_drive: 0.0,
            wanted_even: 0.0,
            shaper: Shaper::new(LEAST_DRIVE, 0.0),
            gain: 1.0,
            amount: 0.0,
            previous: [0.0; MAX_CHANNELS],
            dc_in: [0.0; MAX_CHANNELS],
            dc_out: [0.0; MAX_CHANNELS],
        }
    }

    /// The character, and how much of its saturation, 0 to 1.
    pub fn set(&mut self, character: Character, amount: f32) {
        let profile = character.profile();
        self.wanted_drive = profile.max_drive * amount.clamp(0.0, 1.0);
        self.wanted_even = profile.even;
        if self.drive == 0.0 {
            self.even = self.wanted_even;
        }
    }

    pub fn reset(&mut self) {
        self.drive = self.wanted_drive;
        self.even = self.wanted_even;
        self.shape();
        self.forget();
    }

    fn forget(&mut self) {
        self.previous = [0.0; MAX_CHANNELS];
        self.dc_in = [0.0; MAX_CHANNELS];
        self.dc_out = [0.0; MAX_CHANNELS];
    }

    fn shape(&mut self) {
        self.shaper = Shaper::new(self.drive.max(LEAST_DRIVE), self.even);
        self.amount = f64::from((self.drive / LEAST_DRIVE).min(1.0));
        let u = self.drive * STEADY_PEAK;
        self.gain = if u > 1e-3 { f64::from(u / u.tanh()) } else { 1.0 };
    }

    /// Moves the curve on by a sample, and says whether it does anything. While it doesn't, the
    /// sound isn't to be sent through [`Self::process`] at all.
    pub fn advance(&mut self) -> bool {
        if self.drive != self.wanted_drive || self.even != self.wanted_even {
            let glide = |from: f32, to: f32| if (to - from).abs() < ARRIVED { to } else { to + self.glide * (from - to) };
            (self.drive, self.even) = (glide(self.drive, self.wanted_drive), glide(self.even, self.wanted_even));
            self.shape();
            if self.drive == 0.0 {
                self.forget();
            }
        }
        self.drive > 0.0
    }

    pub fn process(&mut self, channel: usize, x: f32) -> f32 {
        let x = f64::from(x);
        let last = std::mem::replace(&mut self.previous[channel], x);
        // Over the step, the mean of the curve less the mean of the sound.
        let added = (self.shaper.antialiased(last, x) - 0.5 * (last + x)) * self.amount;
        let steady = added - self.dc_in[channel] + self.dc_pole * self.dc_out[channel];
        // Under -400 dB it's silence, so the filter never decays into subnormals.
        let steady = if steady.abs() < 1e-20 { 0.0 } else { steady };
        self.dc_in[channel] = added;
        self.dc_out[channel] = steady;
        (self.gain * (x + steady)) as f32
    }
}
