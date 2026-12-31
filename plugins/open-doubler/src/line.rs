//! The delay line every voice reads from, between samples. Nothing here allocates after construction.

use std::f64::consts::PI;

/// Samples each read is made of. Half of them are newer than the place that's read.
const TAPS: usize = 16;
/// Places between two samples the table has a kernel for. Reads in between blend two.
const PHASES: usize = 256;
/// The shortest delay that has all its samples.
pub const MIN_DELAY: f64 = (TAPS / 2) as f64;

pub struct Line {
    ring: Vec<f32>,
    mask: usize,
    /// Where the newest sample is.
    newest: usize,
    /// A windowed sinc for each place between two samples, and one more to blend the last with.
    kernels: Vec<[f32; TAPS]>,
}

impl Line {
    /// Holds at least `samples`.
    pub fn new(samples: usize) -> Self {
        let size = (samples + 2 * TAPS).next_power_of_two();
        let kernels = (0..=PHASES)
            .map(|p| {
                let mut kernel: [f64; TAPS] = std::array::from_fn(|i| sinc(i as f64 - (TAPS / 2 - 1) as f64 - p as f64 / PHASES as f64));
                let sum: f64 = kernel.iter().sum();
                kernel.iter_mut().for_each(|k| *k /= sum);
                kernel.map(|k| k as f32)
            })
            .collect();
        Self { ring: vec![0.0; size], mask: size - 1, newest: 0, kernels }
    }

    pub fn reset(&mut self) {
        self.ring.fill(0.0);
    }

    pub fn push(&mut self, x: f32) {
        self.newest = (self.newest + 1) & self.mask;
        self.ring[self.newest] = x;
    }

    /// The sample `delay` samples ago, to the nearest one.
    pub fn nearest(&self, delay: f64) -> f32 {
        self.ring[self.newest.wrapping_sub(delay.max(0.0).round() as usize) & self.mask]
    }

    /// The sound `delay` samples ago, [`MIN_DELAY`] or more. A whole number gives that very sample.
    pub fn read(&self, delay: f64) -> f32 {
        let delay = delay.max(MIN_DELAY);
        let whole = delay.ceil();
        // How far past the sample `whole` ago the place is, towards the newer ones.
        let past = whole - delay;
        let start = self.newest.wrapping_sub(whole as usize);
        if past == 0.0 {
            return self.ring[start & self.mask];
        }
        let phase = past * PHASES as f64;
        let index = (phase as usize).min(PHASES - 1);
        let blend = (phase - index as f64) as f32;
        let (a, b) = (&self.kernels[index], &self.kernels[index + 1]);
        let first = start.wrapping_sub(TAPS / 2 - 1);
        let mut out = 0.0;
        for (i, (a, b)) in a.iter().zip(b).enumerate() {
            out += self.ring[first.wrapping_add(i) & self.mask] * (a + blend * (b - a));
        }
        out
    }
}

/// A sinc under a Blackman window as wide as the read.
fn sinc(x: f64) -> f64 {
    let half = (TAPS / 2) as f64;
    if x.abs() >= half {
        return 0.0;
    }
    let window = 0.42 + 0.5 * (PI * x / half).cos() + 0.08 * (2.0 * PI * x / half).cos();
    window * if x == 0.0 { 1.0 } else { (PI * x).sin() / (PI * x) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_whole_delay_gives_the_very_sample() {
        let mut line = Line::new(1_000);
        (0..5_000).for_each(|i| line.push(i as f32));
        assert_eq!(line.read(8.0), 4_991.0);
        assert_eq!(line.read(1_000.0), 3_999.0);
        assert_eq!(line.nearest(8.4), 4_991.0);
    }

    #[test]
    fn between_samples_the_top_end_stays_level() {
        // A linear read loses 2 dB of 10 kHz half way between two samples, and 6 dB of 15 kHz.
        for (hz, most) in [(1_000.0, 0.001), (10_000.0, 0.02), (15_000.0, 0.35)] {
            let step = 2.0 * PI * hz / 48_000.0;
            let mut line = Line::new(1_000);
            (0..5_000).for_each(|i| line.push((step * i as f64).sin() as f32));
            for tenth in 1..10 {
                let delay = 100.0 + tenth as f64 / 10.0;
                let (sin, cos) = (step * (4_999.0 - delay)).sin_cos();
                // Two reads a sample apart give the level whatever the phase.
                let (a, b) = (line.read(delay) as f64, line.read(delay + 1.0) as f64);
                let (s2, c2) = (step * (4_999.0 - delay - 1.0)).sin_cos();
                let det = sin * c2 - s2 * cos;
                let level = ((a * c2 - b * cos) / det).hypot((b * sin - a * s2) / det);
                assert!((20.0 * level.log10()).abs() < most, "{hz} Hz is off by {} dB", 20.0 * level.log10());
            }
        }
    }
}
