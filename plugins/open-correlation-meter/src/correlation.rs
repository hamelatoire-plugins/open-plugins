//! Stereo correlation: how alike the left and right channels are over a short window.
//!
//! The reading is the normalised cross-correlation of L and R, smoothed with a one-pole
//! filter so it moves at a readable rate: +1 for identical channels (mono), 0 for
//! unrelated ones, -1 for one channel the exact inverse of the other (phase cancels).
//! Silence reads 0, not NaN. Everything is allocation-free, so it's safe on the audio thread.

/// The smoothing time constant in seconds. About 300 ms, a readable pace for a meter.
pub const WINDOW_SECONDS: f64 = 0.3;

#[derive(Clone, Debug)]
pub struct Correlation {
    coeff: f64,
    lr: f64,
    ll: f64,
    rr: f64,
}

impl Correlation {
    pub fn new(sample_rate: f64) -> Self {
        let mut c = Self {
            coeff: 0.0,
            lr: 0.0,
            ll: 0.0,
            rr: 0.0,
        };
        c.set_sample_rate(sample_rate);
        c
    }

    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        self.coeff = (-1.0 / (WINDOW_SECONDS * sample_rate.max(1.0))).exp();
    }

    pub fn reset(&mut self) {
        self.lr = 0.0;
        self.ll = 0.0;
        self.rr = 0.0;
    }

    /// Feeds one stereo frame.
    pub fn push(&mut self, left: f32, right: f32) {
        let (l, r) = (left as f64, right as f64);
        let k = self.coeff;
        self.lr = k * self.lr + (1.0 - k) * l * r;
        self.ll = k * self.ll + (1.0 - k) * l * l;
        self.rr = k * self.rr + (1.0 - k) * r * r;
    }

    /// The current correlation, in -1 to +1.
    pub fn value(&self) -> f32 {
        let denom = (self.ll * self.rr).sqrt();
        if denom <= f64::MIN_POSITIVE {
            return 0.0;
        }
        (self.lr / denom).clamp(-1.0, 1.0) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f64 = 48_000.0;

    fn run(c: &mut Correlation, frames: impl Iterator<Item = (f32, f32)>) {
        for (l, r) in frames {
            c.push(l, r);
        }
    }

    fn sine(i: usize) -> f32 {
        (2.0 * std::f64::consts::PI * 110.0 * i as f64 / SR).sin() as f32
    }

    #[test]
    fn identical_channels_read_plus_one() {
        let mut c = Correlation::new(SR);
        run(&mut c, (0..48_000).map(|i| (sine(i), sine(i))));
        assert!((c.value() - 1.0).abs() < 1e-3, "got {}", c.value());
    }

    #[test]
    fn inverted_channels_read_minus_one() {
        let mut c = Correlation::new(SR);
        run(&mut c, (0..48_000).map(|i| (sine(i), -sine(i))));
        assert!((c.value() + 1.0).abs() < 1e-3, "got {}", c.value());
    }

    #[test]
    fn silence_reads_zero_not_nan() {
        let mut c = Correlation::new(SR);
        run(&mut c, (0..4_800).map(|_| (0.0, 0.0)));
        assert_eq!(c.value(), 0.0);
    }

    #[test]
    fn one_silent_channel_reads_zero() {
        let mut c = Correlation::new(SR);
        run(&mut c, (0..48_000).map(|i| (sine(i), 0.0)));
        assert_eq!(c.value(), 0.0);
    }

    #[test]
    fn unrelated_channels_read_near_zero() {
        // Two sines at incommensurate frequencies average out to almost no correlation.
        let mut c = Correlation::new(SR);
        run(
            &mut c,
            (0..96_000).map(|i| {
                let t = i as f64 / SR;
                (
                    (2.0 * std::f64::consts::PI * 110.0 * t).sin() as f32,
                    (2.0 * std::f64::consts::PI * 173.0 * t).sin() as f32,
                )
            }),
        );
        assert!(c.value().abs() < 0.15, "got {}", c.value());
    }

    #[test]
    fn reset_clears_the_reading() {
        let mut c = Correlation::new(SR);
        run(&mut c, (0..48_000).map(|i| (sine(i), -sine(i))));
        c.reset();
        assert_eq!(c.value(), 0.0);
    }
}
