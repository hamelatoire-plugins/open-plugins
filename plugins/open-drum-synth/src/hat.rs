//! The hi-hats: six square waves that aren't in tune with each other, which together sound like
//! metal, and a little noise, above 7 kHz. The closed and the open one differ in how long they ring
//! (ADR 0004).

use crate::voice::{Decay, Hit, Noise};
use pedal_blocks::{Biquad, Coeffs};

/// The notes of the squares: no two are a simple ratio apart.
const SQUARES_HZ: [f32; 6] = [205.3, 304.4, 369.6, 522.7, 540.0, 800.0];
const LOW_HZ: f32 = 7_000.0;
/// The share of noise beside the squares.
const NOISE: f32 = 0.35;
const LEVEL: f32 = 0.155;
pub const CLOSED_SECONDS: f32 = 0.022;
pub const OPEN_SECONDS: f32 = 0.16;

pub struct Hat {
    sample_rate: f32,
    seconds: f32,
    /// Each square's phase, 0 to 1. They run on from hit to hit, so no two hits are the same.
    phases: [f32; 6],
    steps: [f32; 6],
    level: Decay,
    noise: Noise,
    /// Two in a row, for a steep edge.
    low: [Biquad; 2],
}

impl Hat {
    /// A hi-hat that rings for `seconds`, as a time constant.
    pub fn new(seconds: f32, sample_rate: f32) -> Self {
        Self {
            sample_rate,
            seconds,
            phases: [0.0, 0.17, 0.34, 0.51, 0.68, 0.85],
            steps: [0.0; 6],
            level: Decay::default(),
            noise: Noise::new(3, sample_rate),
            low: [Biquad::new(Coeffs::PASS); 2],
        }
    }

    pub fn trigger(&mut self, hit: &Hit) {
        self.steps = SQUARES_HZ.map(|hz| hz * hit.tune / self.sample_rate);
        self.level = Decay::new(LEVEL * hit.velocity, self.seconds * hit.decay, self.sample_rate);
        for filter in &mut self.low {
            filter.set(Coeffs::highpass(self.sample_rate, LOW_HZ * hit.tune, 0.7));
        }
    }

    pub fn next_sample(&mut self) -> Option<f32> {
        let level = self.level.next_level()?;
        let mut metal = 0.0;
        for (phase, step) in self.phases.iter_mut().zip(self.steps) {
            *phase = (*phase + step).fract();
            metal += if *phase < 0.5 { 1.0 } else { -1.0 };
            // Smooths the two edges, so their overtones don't fold back below the filter.
            metal += edge(*phase, step) - edge((*phase + 0.5).fract(), step);
        }
        let mut sample = metal + NOISE * 6.0 * self.noise.next_sample();
        for filter in &mut self.low {
            sample = filter.process(sample);
        }
        Some(level * sample)
    }
}

/// The correction around a step up from -1 to 1 at phase 0 (PolyBLEP).
fn edge(phase: f32, step: f32) -> f32 {
    if phase < step {
        let t = phase / step;
        2.0 * t - t * t - 1.0
    } else if phase > 1.0 - step {
        let t = (phase - 1.0) / step;
        t * t + 2.0 * t + 1.0
    } else {
        0.0
    }
}
