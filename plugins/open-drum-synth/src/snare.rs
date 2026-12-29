//! The snare: two sines for the head, whose pitch drops as they start, and bright noise for the
//! wires, each with its own decay (ADR 0004).

use crate::voice::{Decay, Hit, Noise};
use pedal_blocks::{Biquad, Coeffs};
use std::f32::consts::TAU;

/// The head's two notes, and how loud each is.
const HEAD: [(f32, f32); 2] = [(185.0, 0.4), (331.0, 0.2)];
/// How much sharper the head starts, and how fast it settles.
const DROP: f32 = 0.5;
const DROP_SECONDS: f32 = 0.012;
const HEAD_SECONDS: f32 = 0.055;
const WIRES_SECONDS: f32 = 0.085;
const WIRES_LEVEL: f32 = 0.19;
/// The wires are the noise above the first, with a lift at the second.
const WIRES_LOW_HZ: f32 = 1_400.0;
const WIRES_PEAK_HZ: f32 = 4_800.0;
const WIRES_PEAK_DB: f32 = 6.0;

pub struct Snare {
    sample_rate: f32,
    tune: f32,
    phases: [f32; 2],
    drop: Decay,
    head: Decay,
    wires: Decay,
    noise: Noise,
    low: Biquad,
    peak: Biquad,
}

impl Snare {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            tune: 1.0,
            phases: [0.0; 2],
            drop: Decay::default(),
            head: Decay::default(),
            wires: Decay::default(),
            noise: Noise::new(1, sample_rate),
            low: Biquad::new(Coeffs::PASS),
            peak: Biquad::new(Coeffs::PASS),
        }
    }

    pub fn trigger(&mut self, hit: &Hit) {
        self.tune = hit.tune;
        self.phases = [0.0; 2];
        self.drop = Decay::new(DROP, DROP_SECONDS, self.sample_rate);
        self.head = Decay::new(hit.velocity, HEAD_SECONDS * hit.decay, self.sample_rate);
        self.wires = Decay::new(WIRES_LEVEL * hit.velocity, WIRES_SECONDS * hit.decay, self.sample_rate);
        self.low.set(Coeffs::highpass(self.sample_rate, WIRES_LOW_HZ * hit.tune, 0.7));
        self.peak.set(Coeffs::peaking(self.sample_rate, WIRES_PEAK_HZ * hit.tune, 0.8, WIRES_PEAK_DB));
    }

    pub fn next_sample(&mut self) -> Option<f32> {
        let (head, wires) = (self.head.next_level(), self.wires.next_level());
        if head.is_none() && wires.is_none() {
            return None;
        }
        let bend = (1.0 + self.drop.next_level().unwrap_or(0.0)) * self.tune / self.sample_rate;
        let mut tone = 0.0;
        for (phase, (hz, level)) in self.phases.iter_mut().zip(HEAD) {
            *phase = (*phase + hz * bend).fract();
            tone += level * (TAU * *phase).sin();
        }
        let noise = self.peak.process(self.low.process(self.noise.next_sample()));
        Some(tone * head.unwrap_or(0.0) + noise * wires.unwrap_or(0.0))
    }
}
