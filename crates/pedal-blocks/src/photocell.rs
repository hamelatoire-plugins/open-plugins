//! The photocell of an optical tremolo: a lamp follows the LFO, and a cell that sees it turns the
//! sound down (ADR 0044).

use crate::one_pole;

/// How fast the cell answers the lamp lighting up, in seconds. This and the fall are a model, not
/// measured from a real unit.
pub const PHOTOCELL_ATTACK_S: f32 = 0.010;
/// How slowly it lets go again, in seconds.
pub const PHOTOCELL_RELEASE_S: f32 = 0.150;
/// The smallest swing of the light that still reaches the full depth. Below it, at fast rates,
/// the dip shrinks, as a real cell's does.
const SMALLEST_SWING: f32 = 0.25;

/// One channel's photocell. It rises fast and falls slowly, so a dip is quick and the swell after
/// it slow.
#[derive(Clone, Copy, Debug)]
pub struct Photocell {
    attack: f32,
    release: f32,
    /// The light the cell sees, 0 to 1.
    light: f32,
    /// The light's lowest and highest in the last cycle of the LFO, and so far in this one.
    lo: f32,
    hi: f32,
    cur_lo: f32,
    cur_hi: f32,
}

impl Photocell {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            attack: one_pole(sample_rate, PHOTOCELL_ATTACK_S),
            release: one_pole(sample_rate, PHOTOCELL_RELEASE_S),
            light: 0.5,
            lo: 0.0,
            hi: 1.0,
            cur_lo: 0.5,
            cur_hi: 0.5,
        }
    }

    /// Runs on at another sample rate in Hz, keeping what the cell has seen.
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.attack = one_pole(sample_rate, PHOTOCELL_ATTACK_S);
        self.release = one_pole(sample_rate, PHOTOCELL_RELEASE_S);
    }

    /// Back to where `new` starts.
    pub fn reset(&mut self) {
        *self = Self { attack: self.attack, release: self.release, ..Self::new(48_000.0) };
    }

    /// The light the cell sees after one more sample of the lamp at `lamp` (0 to 1).
    #[inline]
    pub fn follow(&mut self, lamp: f32) -> f32 {
        let k = if lamp > self.light { self.attack } else { self.release };
        self.light += k * (lamp - self.light);
        self.light
    }

    /// How far the sound dips after one more sample of the lamp, 0 (not at all) to 1 (the full
    /// depth). The light's own swing over the LFO's last cycle counts as the full depth, so slow
    /// and medium rates reach it. `new_cycle` is true on the first sample of each cycle.
    #[inline]
    pub fn dip(&mut self, lamp: f32, new_cycle: bool) -> f32 {
        let light = self.follow(lamp);
        if new_cycle {
            self.lo = self.cur_lo;
            self.hi = self.cur_hi;
            self.cur_lo = light;
            self.cur_hi = light;
        }
        self.cur_lo = self.cur_lo.min(light);
        self.cur_hi = self.cur_hi.max(light);
        let range = (self.hi - self.lo).max(SMALLEST_SWING);
        ((light - self.lo) / range).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    /// The last of `cycles` cycles of the dip, with the lamp a sine at `hz`.
    fn last_cycle(hz: f32, cycles: usize) -> Vec<f32> {
        let mut cell = Photocell::new(SR);
        let n = (SR / hz) as usize;
        let all: Vec<f32> = (0..cycles * n)
            .map(|i| cell.dip(0.5 + 0.5 * (std::f32::consts::TAU * (i % n) as f32 / n as f32).sin(), i % n == 0 && i > 0))
            .collect();
        all[(cycles - 1) * n..].to_vec()
    }

    fn span(x: &[f32]) -> (f32, f32) {
        x.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &v| (lo.min(v), hi.max(v)))
    }

    #[test]
    fn the_dip_is_quicker_than_the_swell() {
        let x = last_cycle(4.0, 12);
        let at = |v: f32| x.iter().position(|&y| y == v).unwrap();
        let (lo, hi) = span(&x);
        // From the least dip to the deepest, against the way back, around the cycle.
        let down = (at(hi) + x.len() - at(lo)) % x.len();
        let up = x.len() - down;
        assert!(up as f32 > 1.3 * down as f32, "dips in {down} samples, swells in {up}");
    }

    #[test]
    fn medium_rates_reach_the_full_dip_and_fast_ones_do_not() {
        let (lo, hi) = span(&last_cycle(4.0, 12));
        assert!(lo < 0.02 && hi > 0.98, "4 Hz: {lo} to {hi}");
        let (lo, hi) = span(&last_cycle(30.0, 90));
        assert!(hi - lo < 0.9, "30 Hz: {lo} to {hi}");
    }

    #[test]
    fn a_reset_cell_is_a_new_one() {
        let mut cell = Photocell::new(SR);
        for i in 0..1_000 {
            cell.dip(1.0, i == 500);
        }
        cell.reset();
        assert_eq!(format!("{cell:?}"), format!("{:?}", Photocell::new(SR)));
    }
}
