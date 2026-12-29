//! The kick and the tom: a sine whose pitch falls from a punch to a tail, under an exponential
//! decay. They differ only in their numbers (ADR 0004).

use crate::voice::{Decay, Hit};
use std::f32::consts::TAU;

/// The numbers that make one drum.
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    /// Where the pitch starts, and where it settles.
    start_hz: f32,
    end_hz: f32,
    /// How fast the pitch falls, and the level, as time constants.
    pitch_seconds: f32,
    level_seconds: f32,
    level: f32,
}

pub const KICK: Shape = Shape { start_hz: 150.0, end_hz: 45.0, pitch_seconds: 0.03, level_seconds: 0.2, level: 1.0 };
pub const TOM: Shape = Shape { start_hz: 210.0, end_hz: 110.0, pitch_seconds: 0.05, level_seconds: 0.22, level: 0.8 };

pub struct Swept {
    shape: Shape,
    sample_rate: f32,
    phase: f32,
    tune: f32,
    pitch: Decay,
    level: Decay,
}

impl Swept {
    pub fn new(shape: Shape, sample_rate: f32) -> Self {
        Self { shape, sample_rate, phase: 0.0, tune: 1.0, pitch: Decay::default(), level: Decay::default() }
    }

    pub fn trigger(&mut self, hit: &Hit) {
        self.phase = 0.0;
        self.tune = hit.tune;
        self.pitch = Decay::new(1.0, self.shape.pitch_seconds, self.sample_rate);
        self.level = Decay::new(self.shape.level * hit.velocity, self.shape.level_seconds * hit.decay, self.sample_rate);
    }

    pub fn next_sample(&mut self) -> Option<f32> {
        let level = self.level.next_level()?;
        let fall = self.pitch.next_level().unwrap_or(0.0);
        let hz = (self.shape.end_hz + (self.shape.start_hz - self.shape.end_hz) * fall) * self.tune;
        self.phase = (self.phase + hz / self.sample_rate).fract();
        Some(level * (TAU * self.phase).sin())
    }
}
