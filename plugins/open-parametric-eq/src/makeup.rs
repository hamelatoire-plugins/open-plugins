//! Auto gain: how much the bands change the loudness of typical music, worked out from their
//! curves rather than measured, so it doesn't move with the sound (ADR 0017). Nothing here
//! allocates.

use crate::eq::{Placement, BANDS};
use crate::filter::{power_at_w, warp, Coefs};

/// Where the curves are read, evenly spaced in octaves, so each octave counts the same, as in
/// pink noise.
const PROBES: usize = 24;
const LOWEST_HZ: f32 = 40.0;
const HIGHEST_HZ: f32 = 16_000.0;
/// The most it turns up or down, in dB. A narrow band-pass would otherwise ask for far more.
pub const MAX_MAKEUP_DB: f32 = 12.0;

pub struct Makeup {
    warped: [f64; PROBES],
    /// Each band's gain at each probe, as a power.
    bands: [[f64; PROBES]; BANDS],
}

impl Makeup {
    pub fn new(sample_rate: f32) -> Self {
        let step = (HIGHEST_HZ / LOWEST_HZ).powf(1.0 / (PROBES - 1) as f32);
        Self { warped: std::array::from_fn(|i| warp(LOWEST_HZ * step.powi(i as i32), sample_rate)), bands: [[1.0; PROBES]; BANDS] }
    }

    /// Reads a band's curve. `None` for a band that's off.
    pub fn set_band(&mut self, index: usize, stages: Option<&[Coefs]>, placement: Placement) {
        // How much of the sound the band reaches, taking it to be mostly in the middle.
        let share = match placement {
            Placement::Stereo | Placement::Mid => 1.0,
            Placement::Left | Placement::Right => 0.5,
            Placement::Side => 0.0,
        };
        for (gain, &w) in self.bands[index].iter_mut().zip(&self.warped) {
            *gain = stages.map_or(1.0, |stages| 1.0 + share * (power_at_w(stages, w) - 1.0));
        }
    }

    /// The gain that puts the loudness back, as a factor.
    pub fn gain(&self) -> f32 {
        let total: f64 = (0..PROBES).map(|i| self.bands.iter().map(|band| band[i]).product::<f64>()).sum();
        let most = dynamics::db_to_gain(MAX_MAKEUP_DB);
        ((PROBES as f64 / total.max(1e-12)).sqrt() as f32).clamp(1.0 / most, most)
    }
}
