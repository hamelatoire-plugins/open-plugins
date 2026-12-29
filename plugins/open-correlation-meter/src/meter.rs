//! What the audio thread measures, and how the window gets it: through atomics, so neither waits for
//! the other. [`Meter::new`] allocates; nothing else here does.

use crate::correlation::Correlation;
use crate::true_peak::{History, TruePeak};
use nice_plug::prelude::AtomicF32;
use std::sync::atomic::{AtomicBool, Ordering};

/// The readings, written by the audio thread and read by the window. Peaks are gains, for left and
/// right.
pub struct Shared {
    /// From -1 to +1.
    pub correlation: AtomicF32,
    /// Both channels are silent, so the correlation says nothing.
    pub silent: AtomicBool,
    /// The highest true peak since the window last took it, which it does by swapping in 0.
    pub recent_peak: [AtomicF32; 2],
    /// The highest true peak since the user's last reset. Stopping or restarting the host keeps it.
    pub max_peak: [AtomicF32; 2],
}

impl Default for Shared {
    fn default() -> Self {
        let zeros = || [AtomicF32::new(0.0), AtomicF32::new(0.0)];
        Self { correlation: AtomicF32::new(0.0), silent: AtomicBool::new(true), recent_peak: zeros(), max_peak: zeros() }
    }
}

impl Shared {
    /// Forgets the highest peaks. The window calls it.
    pub fn reset_max(&self) {
        for peak in &self.max_peak {
            peak.store(0.0, Ordering::Relaxed);
        }
    }
}

/// Measures a stereo signal.
pub struct Meter {
    correlation: Correlation,
    detector: TruePeak,
    histories: [History; 2],
    /// The true peaks since the last [`Self::publish`].
    peaks: [f64; 2],
}

impl Meter {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            correlation: Correlation::new(sample_rate),
            detector: TruePeak::new(sample_rate),
            histories: Default::default(),
            peaks: [0.0; 2],
        }
    }

    pub fn reset(&mut self) {
        self.correlation.reset();
        self.histories = Default::default();
        self.peaks = [0.0; 2];
    }

    /// Measures one frame of finite samples.
    pub fn push(&mut self, left: f32, right: f32) {
        self.correlation.push(left, right);
        for ((history, peak), x) in self.histories.iter_mut().zip(&mut self.peaks).zip([left, right]) {
            *peak = peak.max(history.push(&self.detector, x as f64));
        }
    }

    /// Hands the readings to the window.
    pub fn publish(&mut self, shared: &Shared) {
        shared.correlation.store(self.correlation.value(), Ordering::Relaxed);
        shared.silent.store(self.correlation.is_silent(), Ordering::Relaxed);
        for (channel, peak) in std::mem::take(&mut self.peaks).into_iter().enumerate() {
            shared.recent_peak[channel].fetch_max(peak as f32, Ordering::Relaxed);
            shared.max_peak[channel].fetch_max(peak as f32, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_channel_keeps_its_highest_peak_until_the_user_resets_it() {
        let shared = Shared::default();
        let mut meter = Meter::new(48_000.0);
        let mut play = |levels: [f32; 2]| {
            for n in 0..4_800 {
                let x = (std::f32::consts::TAU * 100.0 * n as f32 / 48_000.0).sin();
                meter.push(levels[0] * x, levels[1] * x);
            }
            // As a host does when it stops.
            meter.publish(&shared);
            meter.reset();
        };
        let near = |peaks: &[AtomicF32; 2], expected: [f32; 2]| {
            let got = peaks.each_ref().map(|peak| peak.load(Ordering::Relaxed));
            assert!(got.iter().zip(expected).all(|(got, expected)| (got - expected).abs() < 0.005), "{got:?}, not {expected:?}");
        };
        play([0.8, 0.4]);
        play([0.2, 0.1]);
        near(&shared.max_peak, [0.8, 0.4]);
        near(&shared.recent_peak, [0.8, 0.4]);
        shared.reset_max();
        near(&shared.max_peak, [0.0, 0.0]);
        play([0.2, 0.1]);
        near(&shared.max_peak, [0.2, 0.1]);
    }
}
