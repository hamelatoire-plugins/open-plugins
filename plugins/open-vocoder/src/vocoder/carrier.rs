//! The built-in carrier the input shapes: a band-limited saw, noise, or both (ADR 0001).

use super::bank::{Bank, Shape, BANDS};
use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_2};

/// What the carrier is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wave {
    Saw,
    Noise,
    SawAndNoise,
}

impl Wave {
    /// How much of the saw and of the noise is in it. Their powers always add up to the same.
    fn levels(self) -> [f32; 2] {
        match self {
            Wave::Saw => [1.0, 0.0],
            Wave::Noise => [0.0, 1.0],
            Wave::SawAndNoise => [FRAC_1_SQRT_2; 2],
        }
    }
}

/// How long a change of wave takes to fade, so it doesn't click.
const FADE_S: f32 = 0.02;
/// The noise starts here after every reset, so it repeats exactly.
const SEED: u32 = 0x2545_f491;

/// The polyBLEP correction at phase `t` (0 to 1) for a step at phase 0, as in Open Ring Modulator
/// (its ADR 0004). `dt` is the phase step per sample.
#[inline]
fn poly_blep(t: f64, dt: f64) -> f64 {
    if t < dt {
        let t = t / dt;
        t + t - t * t - 1.0
    } else if t > 1.0 - dt {
        let t = (t - 1.0) / dt;
        t * t + t + t + 1.0
    } else {
        0.0
    }
}

/// The carrier, split into bands of equal level. A saw's harmonics and a band of noise don't have
/// the same level in every band, and the input's own balance is meant to come through.
#[derive(Clone, Debug)]
pub struct Carrier {
    sample_rate: f32,
    /// The saw's phase, 0 to 1.
    phase: f64,
    /// The noise's last value, never 0.
    noise: u32,
    /// How much of the saw and of the noise is heard. `None` until the first sample, which starts
    /// with no fade.
    levels: Option<[f32; 2]>,
    saw_bank: Bank,
    noise_bank: Bank,
    /// The pitch `saw_gains` are for, in Hz.
    pitch_hz: f32,
    saw_gains: [f32; BANDS],
    noise_gains: [f32; BANDS],
}

impl Carrier {
    pub fn new(sample_rate: f32, shape: &Shape) -> Self {
        // White noise from -1 to 1 has a power of 1/3, spread evenly up to half the sample rate.
        let noise_gains = shape.widths_hz.map(|width| (0.5 * 3.0 * 0.5 * sample_rate / width).sqrt());
        Self {
            sample_rate,
            phase: 0.0,
            noise: SEED,
            levels: None,
            saw_bank: Bank::default(),
            noise_bank: Bank::default(),
            pitch_hz: 0.0,
            saw_gains: [0.0; BANDS],
            noise_gains,
        }
    }

    /// Starts the carrier again.
    pub fn reset(&mut self) {
        self.phase = 0.0;
        self.noise = SEED;
        self.levels = None;
        self.saw_bank = Bank::default();
        self.noise_bank = Bank::default();
    }

    /// The saw's next sample, -1 to 1.
    #[inline]
    fn saw(&mut self) -> f32 {
        let dt = (self.pitch_hz / self.sample_rate) as f64;
        let value = 2.0 * self.phase - 1.0 - poly_blep(self.phase, dt);
        self.phase = (self.phase + dt).fract();
        value as f32
    }

    /// The noise's next sample, -1 to 1 (xorshift).
    #[inline]
    fn noise(&mut self) -> f32 {
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        (self.noise as f64 / u32::MAX as f64 * 2.0 - 1.0) as f32
    }

    /// The gains that bring every band of the saw to the level of a sine at full scale.
    fn set_pitch(&mut self, shape: &Shape, pitch_hz: f32) {
        self.pitch_hz = pitch_hz;
        for (b, gain) in self.saw_gains.iter_mut().enumerate() {
            // The harmonic at a band's centre has a level of 2 / (pi n), and about width / pitch
            // more of them add their power to it.
            let harmonic = shape.centres_hz[b] / pitch_hz;
            *gain = FRAC_PI_2 * harmonic / (1.0 + shape.widths_hz[b] / pitch_hz).sqrt();
        }
    }

    /// The next sample of each band. `pitch_hz` is the saw's, and must be above 0.
    #[inline]
    pub fn next(&mut self, shape: &Shape, wave: Wave, pitch_hz: f32) -> [f32; BANDS] {
        if pitch_hz != self.pitch_hz {
            self.set_pitch(shape, pitch_hz);
        }
        let step = 1.0 / (FADE_S * self.sample_rate);
        let targets = wave.levels();
        let mut levels = self.levels.unwrap_or(targets);
        for (level, target) in levels.iter_mut().zip(targets) {
            *level += (target - *level).clamp(-step, step);
        }
        self.levels = Some(levels);

        let (saw, noise) = (self.saw(), self.noise());
        let saw = self.saw_bank.split(shape, saw);
        let noise = self.noise_bank.split(shape, noise);
        std::array::from_fn(|b| levels[0] * self.saw_gains[b] * saw[b] + levels[1] * self.noise_gains[b] * noise[b])
    }
}
