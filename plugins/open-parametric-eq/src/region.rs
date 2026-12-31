//! The part of the spectrum a band works on: measured for the band's dynamics, and played when
//! you listen to the band (ADR 0016). Nothing here allocates.

use crate::eq::{Placement, Stage};
use crate::filter::{Coefs, Svf};
use dynamics::gain_computer::GainComputer;
use dynamics::{coefficient, power_to_db};

/// How often the dynamics work out a new gain, in samples. The band's coefficients glide there.
const FOLLOW_BLOCK: usize = 16;
/// The level's smoothing: long enough that the ripple on a low note is small.
const DETECT_MS: f32 = 10.0;
const ATTACK_MS: f32 = 10.0;
const RELEASE_MS: f32 = 120.0;
/// Above the threshold, a band gives back two of every three dB, up to its range.
const RATIO: f32 = 3.0;
const KNEE_DB: f32 = 6.0;
/// A gain this close to where it's going has arrived, in dB.
const ARRIVED_DB: f32 = 1e-3;

/// How a band's gain follows the level of its part of the input.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Dynamics {
    /// The most the gain moves when the input is loud, in dB: down if negative, up if positive.
    /// Zero for a band that doesn't move.
    pub range_db: f32,
    /// The level where it starts, in dB, where a full-scale sine is 0.
    pub threshold_db: f32,
}

impl Dynamics {
    /// The gain to add to the band's own at a level, in dB.
    pub fn offset_db(&self, level_db: f32) -> f32 {
        let curve = GainComputer { threshold_db: self.threshold_db, ratio: RATIO, knee_db: KNEE_DB };
        (-curve.gain_reduction(level_db)).min(self.range_db.abs()) * self.range_db.signum()
    }
}

pub struct Region {
    stage: Stage,
    svf: [Svf; 2],
    /// The mean square of each channel.
    power: [f32; 2],
    offset_db: f32,
    since_follow: usize,
    running: bool,
    detect: f32,
    attack: f32,
    release: f32,
}

impl Region {
    pub fn new(sample_rate: f32) -> Self {
        // The gain moves once per `FOLLOW_BLOCK`.
        let follow_rate = sample_rate / FOLLOW_BLOCK as f32;
        Self {
            stage: Stage::new(Coefs::passthrough(0.1, 1.0)),
            svf: [Svf::default(); 2],
            power: [0.0; 2],
            offset_db: 0.0,
            since_follow: 0,
            running: false,
            detect: 1.0 - coefficient(DETECT_MS, sample_rate),
            attack: 1.0 - coefficient(ATTACK_MS, follow_rate),
            release: 1.0 - coefficient(RELEASE_MS, follow_rate),
        }
    }

    /// Points the filter at new coefficients. It glides there if it's running.
    pub fn aim(&mut self, target: Coefs) {
        if self.running {
            self.stage.aim(target);
        } else {
            self.stage = Stage::new(target);
        }
    }

    /// Forgets the signal, but not where the filter is.
    pub fn stop(&mut self) {
        if self.running {
            self.stage.jump();
            self.svf = Default::default();
            self.power = [0.0; 2];
            self.offset_db = 0.0;
            self.since_follow = 0;
            self.running = false;
        }
    }

    /// What the band's dynamics add to its gain now, in dB.
    pub fn offset_db(&self) -> f32 {
        self.offset_db
    }

    /// Filters one frame, and returns the region as it sounds in the left and right channels.
    #[inline]
    pub fn process(&mut self, left: f32, right: f32, placement: Placement, alpha: f32) -> (f32, f32) {
        self.running = true;
        self.stage.advance(alpha);
        let (a, b) = match placement {
            Placement::Stereo => (left, right),
            Placement::Left => (left, 0.0),
            Placement::Right => (0.0, right),
            Placement::Mid => (0.5 * (left + right), 0.0),
            Placement::Side => (0.0, 0.5 * (left - right)),
        };
        let out = [self.svf[0].process(self.stage.tick(), a), self.svf[1].process(self.stage.tick(), b)];
        for ((svf, power), x) in self.svf.iter_mut().zip(&mut self.power).zip(out) {
            svf.flush();
            *power += self.detect * (x * x - *power);
            if *power < 1e-20 {
                *power = 0.0;
            }
        }
        match placement {
            Placement::Mid => (out[0], out[0]),
            Placement::Side => (out[1], -out[1]),
            _ => (out[0], out[1]),
        }
    }

    /// Moves the dynamics on by a sample. True when the gain has changed.
    #[inline]
    pub fn follow(&mut self, dynamics: &Dynamics) -> bool {
        self.since_follow += 1;
        if self.since_follow < FOLLOW_BLOCK {
            return false;
        }
        self.since_follow = 0;
        // The louder channel moves both, so the image stays put. Twice the mean square, because a
        // full-scale sine's is a half.
        let level_db = power_to_db(2.0 * self.power[0].max(self.power[1]));
        let target = dynamics.offset_db(level_db);
        let before = self.offset_db;
        let step = if target.abs() > before.abs() { self.attack } else { self.release };
        self.offset_db += step * (target - before);
        if (target - self.offset_db).abs() < ARRIVED_DB {
            self.offset_db = target;
        }
        self.offset_db != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gain_moves_above_the_threshold_and_stops_at_the_range() {
        let cut = Dynamics { range_db: -6.0, threshold_db: -30.0 };
        assert_eq!(cut.offset_db(-34.0), 0.0);
        // 6 dB over at 3:1 is 4 dB.
        assert!((cut.offset_db(-24.0) + 4.0).abs() < 1e-4);
        assert_eq!(cut.offset_db(0.0), -6.0);
        let boost = Dynamics { range_db: 6.0, ..cut };
        assert!((boost.offset_db(-24.0) - 4.0).abs() < 1e-4);
        assert_eq!(boost.offset_db(0.0), 6.0);
    }
}
