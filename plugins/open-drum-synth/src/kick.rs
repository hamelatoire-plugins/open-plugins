//! The kick voice: a sine whose pitch falls from a punch to a sub-bass tail, under an
//! exponential amplitude decay. One voice, retriggered by each note (ADR 0003).

use std::f32::consts::TAU;

/// Where the pitch starts, the pitch the tail settles on, and how fast it falls.
const START_HZ: f32 = 150.0;
const END_HZ: f32 = 45.0;
const PITCH_DECAY_S: f32 = 0.03;
/// How fast the level falls, as a time constant.
const AMP_DECAY_S: f32 = 0.2;
/// Below this level the voice is finished and outputs silence.
const SILENCE: f32 = 1.0e-4;

pub struct Kick {
    sample_rate: f32,
    /// Seconds since the last trigger.
    time: f32,
    phase: f32,
    velocity: f32,
    active: bool,
}

impl Kick {
    pub fn new(sample_rate: f32) -> Self {
        Self { sample_rate, time: 0.0, phase: 0.0, velocity: 0.0, active: false }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.reset();
    }

    pub fn reset(&mut self) {
        self.time = 0.0;
        self.phase = 0.0;
        self.velocity = 0.0;
        self.active = false;
    }

    /// Starts the kick at a MIDI velocity from 0 to 1, restarting it if it is still sounding.
    pub fn trigger(&mut self, velocity: f32) {
        self.time = 0.0;
        self.phase = 0.0;
        self.velocity = velocity.clamp(0.0, 1.0);
        self.active = true;
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    /// The next sample. Silence when the voice has finished.
    pub fn next_sample(&mut self) -> f32 {
        if !self.active {
            return 0.0;
        }
        let t = self.time;
        let freq = END_HZ + (START_HZ - END_HZ) * (-t / PITCH_DECAY_S).exp();
        let amp = self.velocity * (-t / AMP_DECAY_S).exp();
        if amp < SILENCE {
            self.active = false;
            return 0.0;
        }
        self.phase += freq / self.sample_rate;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        self.time += 1.0 / self.sample_rate;
        amp * (TAU * self.phase).sin()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    #[test]
    fn silent_until_triggered() {
        let mut kick = Kick::new(SR);
        assert!((0..1000).all(|_| kick.next_sample() == 0.0));
        assert!(!kick.is_active());
    }

    #[test]
    fn triggered_kick_sounds_then_finishes() {
        let mut kick = Kick::new(SR);
        kick.trigger(1.0);
        let mut peak = 0.0f32;
        let mut n = 0;
        while kick.is_active() && n < SR as usize * 5 {
            let s = kick.next_sample();
            assert!(s.is_finite());
            peak = peak.max(s.abs());
            n += 1;
        }
        assert!(peak > 0.5, "the kick should be loud, peak was {peak}");
        assert!(!kick.is_active(), "the kick should finish within five seconds");
        assert!(n < SR as usize * 3, "the kick should not ring on for three seconds");
    }

    #[test]
    fn pitch_falls_from_the_punch_to_the_tail() {
        // Count zero crossings in an early and a late window: the early one is faster.
        let mut kick = Kick::new(SR);
        kick.trigger(1.0);
        let window = |kick: &mut Kick, n: usize| {
            let mut prev = kick.next_sample();
            let mut crossings = 0;
            for _ in 0..n {
                let s = kick.next_sample();
                if (prev < 0.0) != (s < 0.0) {
                    crossings += 1;
                }
                prev = s;
            }
            crossings
        };
        let early = window(&mut kick, SR as usize / 50);
        for _ in 0..(SR as usize / 10) {
            kick.next_sample();
        }
        let late = window(&mut kick, SR as usize / 50);
        assert!(early > late, "early {early} should cross zero more often than late {late}");
    }

    #[test]
    fn velocity_scales_the_level() {
        let peak = |velocity: f32| {
            let mut kick = Kick::new(SR);
            kick.trigger(velocity);
            (0..2000).map(|_| kick.next_sample().abs()).fold(0.0f32, f32::max)
        };
        assert!(peak(0.5) < peak(1.0) * 0.6);
    }
}
