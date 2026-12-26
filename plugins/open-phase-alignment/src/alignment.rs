//! The alignment maths: a delay line, and the lag and polarity between two signals.
//!
//! Nothing here allocates after `Delay::new`, so the delay can run on the audio thread. The lag
//! search is a plain brute-force correlation for now: it is fine off the audio thread (the
//! tests and the planned analysis) but too slow to run per block on long windows. See
//! `docs/design.md`.

/// A delay line: the sample written `delay` samples ago comes back out.
pub struct Delay {
    buffer: Vec<f32>,
    write: usize,
}

impl Delay {
    /// A delay line that can hold back up to `max_delay` samples (0 passes straight through).
    pub fn new(max_delay: usize) -> Self {
        Self { buffer: vec![0.0; max_delay + 1], write: 0 }
    }

    pub fn clear(&mut self) {
        self.buffer.fill(0.0);
        self.write = 0;
    }

    /// Pushes `input` and returns the sample from `delay` samples ago. `delay` is clamped to the
    /// line's capacity, so a larger value never reads out of bounds.
    #[inline]
    pub fn process(&mut self, input: f32, delay: usize) -> f32 {
        let len = self.buffer.len();
        self.buffer[self.write] = input;
        let read = (self.write + len - delay.min(len - 1)) % len;
        self.write = (self.write + 1) % len;
        self.buffer[read]
    }
}

/// How `b` relates to `a`: `b` is `a` delayed by `lag` samples (negative when `b` is earlier),
/// and `correlation` is their normalised correlation at that lag, from -1 to 1. A negative
/// correlation means `b` is polarity-inverted against `a`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Alignment {
    pub lag: isize,
    pub correlation: f32,
}

/// Finds the lag within `±max_lag` samples at which `b` best matches `a`, judged by the
/// magnitude of the normalised correlation, so an inverted match counts as well as an upright
/// one. Returns a zero lag and zero correlation when either signal is silent.
pub fn best_lag(a: &[f32], b: &[f32], max_lag: usize) -> Alignment {
    let n = a.len().min(b.len());
    let mut best = Alignment { lag: 0, correlation: 0.0 };
    for lag in -(max_lag as isize)..=(max_lag as isize) {
        let (mut ab, mut aa, mut bb) = (0.0f64, 0.0f64, 0.0f64);
        for (i, &y) in b[..n].iter().enumerate() {
            let j = i as isize - lag;
            if j < 0 || j >= n as isize {
                continue;
            }
            let x = f64::from(a[j as usize]);
            let y = f64::from(y);
            ab += x * y;
            aa += x * x;
            bb += y * y;
        }
        let denom = (aa * bb).sqrt();
        if denom <= f64::EPSILON {
            continue;
        }
        let correlation = (ab / denom) as f32;
        if correlation.abs() > best.correlation.abs() {
            best = Alignment { lag, correlation };
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deterministic white noise, so the tests need no random-number crate.
    fn noise(len: usize, mut seed: u32) -> Vec<f32> {
        (0..len)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 8) as f32 / (1u32 << 23) as f32 - 1.0
            })
            .collect()
    }

    #[test]
    fn delay_returns_the_sample_from_that_many_samples_ago() {
        let mut d = Delay::new(8);
        let input: Vec<f32> = (1..=10).map(|i| i as f32).collect();
        let out: Vec<f32> = input.iter().map(|&x| d.process(x, 3)).collect();
        assert_eq!(&out[..3], &[0.0, 0.0, 0.0]);
        assert_eq!(&out[3..], &input[..7]);
    }

    #[test]
    fn zero_delay_passes_straight_through() {
        let mut d = Delay::new(4);
        for x in [0.5, -0.25, 1.0] {
            assert_eq!(d.process(x, 0), x);
        }
    }

    #[test]
    fn delay_beyond_capacity_is_clamped_not_out_of_bounds() {
        let mut d = Delay::new(2);
        let _ = d.process(1.0, 100);
        assert!(d.process(0.0, 100).is_finite());
    }

    #[test]
    fn finds_a_known_lag_and_upright_polarity() {
        let a = noise(4_096, 1);
        let mut b = vec![0.0; a.len()];
        b[7..].copy_from_slice(&a[..a.len() - 7]);
        let found = best_lag(&a, &b, 32);
        assert_eq!(found.lag, 7);
        assert!(found.correlation > 0.99, "correlation {}", found.correlation);
    }

    #[test]
    fn finds_an_inverted_match_as_a_negative_correlation() {
        let a = noise(4_096, 2);
        let b: Vec<f32> = a.iter().map(|x| -x).collect();
        let found = best_lag(&a, &b, 8);
        assert_eq!(found.lag, 0);
        assert!(found.correlation < -0.99, "correlation {}", found.correlation);
    }

    #[test]
    fn an_earlier_signal_gives_a_negative_lag() {
        let a = noise(4_096, 3);
        let mut b = vec![0.0; a.len()];
        b[..a.len() - 5].copy_from_slice(&a[5..]);
        assert_eq!(best_lag(&a, &b, 16).lag, -5);
    }

    #[test]
    fn silence_gives_no_lag_and_no_correlation() {
        let a = vec![0.0; 512];
        let b = noise(512, 4);
        assert_eq!(best_lag(&a, &b, 8), Alignment { lag: 0, correlation: 0.0 });
    }
}
