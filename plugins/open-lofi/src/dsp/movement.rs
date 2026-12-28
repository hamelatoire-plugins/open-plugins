//! The slow random movement behind the Drift knob of Saturate, Degrade, Noise, Tone and Space
//! (ADR 0019). Wobble and Wear have movement of their own.
//!
//! A `Wander` holds one random value for each setting a module moves. It only says where each value
//! is, from -1 to 1. How far that moves a setting is up to the `drifted` function of the module's
//! settings, which the engine and the editor's displays share. It's stepped once a sample, so the
//! host's block size doesn't matter, and nothing here allocates.

use super::wobble::SmoothRandom;

/// `N` random values, each gliding from one random point to the next at its own speed.
#[derive(Debug, Clone)]
pub struct Wander<const N: usize> {
    seeds: [u32; N],
    /// How much of the way to its next point each value goes in a sample.
    increments: [f64; N],
    sources: [SmoothRandom; N],
    values: [f32; N],
}

impl<const N: usize> Wander<N> {
    /// `sources` has each value's seed and how many new points it picks a second.
    pub fn new(sources: [(u32, f64); N], sample_rate: f32) -> Self {
        Self {
            seeds: sources.map(|(seed, _)| seed),
            increments: sources.map(|(_, hz)| hz / sample_rate as f64),
            sources: sources.map(|(seed, _)| SmoothRandom::new(seed)),
            values: [0.0; N],
        }
    }

    /// Starts again from the seeds, with every value at 0.
    pub fn reset(&mut self) {
        self.sources = self.seeds.map(SmoothRandom::new);
        self.values = [0.0; N];
    }

    /// Steps by one sample and returns the values, each within -1..1.
    #[inline]
    pub fn step(&mut self) -> [f32; N] {
        for ((value, source), &increment) in self.values.iter_mut().zip(&mut self.sources).zip(&self.increments) {
            *value = source.next(increment) as f32;
        }
        self.values
    }

    /// The values at the last sample.
    pub fn values(&self) -> [f32; N] {
        self.values
    }
}

/// `value` moved by up to `octaves` either way and kept within `min..=max`.
#[inline]
pub fn move_octaves(value: f32, octaves: f32, min: f32, max: f32) -> f32 {
    (value * octaves.exp2()).clamp(min, max)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCES: [(u32, f64); 2] = [(0x1357_9bdf, 0.5), (0x2468_ace1, 2.0)];

    #[test]
    fn it_starts_at_rest_and_wanders_smoothly_within_its_bounds() {
        for sr in [44_100.0, 48_000.0, 192_000.0] {
            let mut wander = Wander::new(SOURCES, sr);
            assert_eq!(wander.values(), [0.0; 2]);
            let mut last = [0.0; 2];
            let mut most = [0.0f32; 2];
            for _ in 0..(sr as usize * 20) {
                let now = wander.step();
                for i in 0..2 {
                    assert!((-1.0..=1.0).contains(&now[i]));
                    // A smoothstep over the full range of 2 is at most 1.5 times as steep as a line.
                    let steepest = 2.0 * 1.5 * SOURCES[i].1 as f32 / sr;
                    assert!((now[i] - last[i]).abs() <= steepest + 1e-6, "{last:?} to {now:?}");
                    most[i] = most[i].max(now[i].abs());
                }
                last = now;
            }
            assert!(most.iter().all(|&m| m > 0.6), "{most:?}");
        }
    }

    #[test]
    fn it_wanders_the_same_way_after_a_reset() {
        let mut wander = Wander::new(SOURCES, 48_000.0);
        let mut run = || {
            wander.reset();
            (0..480_000).map(|_| wander.step().map(f32::to_bits)).collect::<Vec<_>>()
        };
        let first = run();
        assert!(first == run());
    }
}
