//! The clap: noise around 1.1 kHz, in three short bursts, as hands that don't quite meet, then a
//! longer tail for the room (ADR 0004).

use crate::voice::{Decay, Hit, Noise};
use pedal_blocks::{Biquad, Coeffs};

/// The bursts, and the time from one to the next. The tail starts where a fourth would.
const BURSTS: u32 = 3;
const GAP_SECONDS: f32 = 0.011;
const BURST_SECONDS: f32 = 0.0035;
const TAIL_SECONDS: f32 = 0.07;
const BURST_LEVEL: f32 = 1.7;
const TAIL_LEVEL: f32 = 1.35;
const CENTRE_HZ: f32 = 1_100.0;

pub struct Clap {
    sample_rate: f32,
    hit: Hit,
    /// The bursts begun so far, and the samples since the last one.
    burst: u32,
    since: u32,
    level: Decay,
    noise: Noise,
    low: Biquad,
    high: Biquad,
}

impl Clap {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            hit: Hit::default(),
            burst: 0,
            since: 0,
            level: Decay::default(),
            noise: Noise::new(2, sample_rate),
            low: Biquad::new(Coeffs::PASS),
            high: Biquad::new(Coeffs::PASS),
        }
    }

    pub fn trigger(&mut self, hit: &Hit) {
        self.hit = *hit;
        self.burst = 0;
        self.low.set(Coeffs::highpass(self.sample_rate, CENTRE_HZ * 0.8 * hit.tune, 1.1));
        self.high.set(Coeffs::lowpass(self.sample_rate, CENTRE_HZ * 1.6 * hit.tune, 0.9));
        self.next_burst();
    }

    fn next_burst(&mut self) {
        self.since = 0;
        let (level, seconds) = if self.burst < BURSTS { (BURST_LEVEL, BURST_SECONDS) } else { (TAIL_LEVEL, TAIL_SECONDS * self.hit.decay) };
        self.level = Decay::new(level * self.hit.velocity, seconds, self.sample_rate);
        self.burst += 1;
    }

    pub fn next_sample(&mut self) -> Option<f32> {
        if self.burst <= BURSTS && self.since >= (GAP_SECONDS * self.sample_rate) as u32 {
            self.next_burst();
        }
        self.since += 1;
        let level = match self.level.next_level() {
            Some(level) => level,
            // A burst that has died away before the next one.
            None if self.burst <= BURSTS => 0.0,
            None => return None,
        };
        Some(level * self.high.process(self.low.process(self.noise.next_sample())))
    }
}
