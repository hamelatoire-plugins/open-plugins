//! Stereo correlation: how alike the left and right channels are over a short window.
//!
//! The reading is the normalised cross-correlation of L and R, smoothed with a one-pole
//! filter so it moves at a readable rate: +1 for identical channels (mono), 0 for
//! unrelated ones, -1 for one channel the exact inverse of the other (phase cancels).
//! Silence reads 0, not NaN. The means fade together when a signal stops, so their ratio would hold
//! its last value for minutes: once both channels have been quiet for as long as the smoothing, the
//! means are cleared. Everything is allocation-free, so it's safe on the audio thread.

/// The smoothing time constant in seconds. About 300 ms, a readable pace for a meter.
pub const WINDOW_SECONDS: f64 = 0.3;
/// A sample under this on both channels is quiet: -80 dBFS, as a gain.
const QUIET: f32 = 1e-4;

#[derive(Clone, Debug)]
pub struct Correlation {
    coeff: f64,
    lr: f64,
    ll: f64,
    rr: f64,
    /// How many frames in a row have been quiet, up to `window`.
    quiet: u32,
    /// [`WINDOW_SECONDS`] in frames.
    window: u32,
}

impl Correlation {
    pub fn new(sample_rate: f64) -> Self {
        let frames = WINDOW_SECONDS * sample_rate.max(1.0);
        let window = frames.ceil() as u32;
        Self { coeff: (-1.0 / frames).exp(), lr: 0.0, ll: 0.0, rr: 0.0, quiet: window, window }
    }

    pub fn reset(&mut self) {
        self.lr = 0.0;
        self.ll = 0.0;
        self.rr = 0.0;
        self.quiet = self.window;
    }

    /// Feeds one stereo frame.
    pub fn push(&mut self, left: f32, right: f32) {
        if left.abs().max(right.abs()) >= QUIET {
            self.quiet = 0;
        } else if self.is_silent() {
            return;
        } else {
            self.quiet += 1;
            if self.is_silent() {
                self.reset();
                return;
            }
        }
        let (l, r) = (left as f64, right as f64);
        let k = self.coeff;
        self.lr = k * self.lr + (1.0 - k) * l * r;
        self.ll = k * self.ll + (1.0 - k) * l * l;
        self.rr = k * self.rr + (1.0 - k) * r * r;
    }

    /// Whether there's nothing to measure: both channels have been quiet for [`WINDOW_SECONDS`].
    pub fn is_silent(&self) -> bool {
        self.quiet >= self.window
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
                ((2.0 * std::f64::consts::PI * 110.0 * t).sin() as f32, (2.0 * std::f64::consts::PI * 173.0 * t).sin() as f32)
            }),
        );
        assert!(c.value().abs() < 0.15, "got {}", c.value());
    }

    /// The reading once two seconds of a pair of signals, each a function of time, have settled.
    fn settled(rate: f64, pair: impl Fn(f64) -> (f64, f64)) -> f32 {
        let mut c = Correlation::new(rate);
        for i in 0..(2.0 * rate) as usize {
            let (l, r) = pair(i as f64 / rate);
            c.push(l as f32, r as f32);
        }
        c.value()
    }

    // Two sines of one frequency correlate by the cosine of the angle between them, whatever their
    // levels.
    #[test]
    fn a_phase_shift_reads_its_cosine_at_every_sample_rate_and_level() {
        use std::f64::consts::PI;
        for rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
            for degrees in [0.0f64, 45.0, 60.0, 90.0, 120.0, 180.0] {
                for right_level in [1.0, 0.01] {
                    let shift = degrees.to_radians();
                    let got = settled(rate, |t| {
                        let phase = 2.0 * PI * 1_000.0 * t;
                        (phase.sin(), right_level * (phase + shift).sin())
                    });
                    let expected = shift.cos() as f32;
                    assert!((got - expected).abs() < 0.01, "{degrees}° at {rate} Hz: {got}, not {expected}");
                }
            }
        }
    }

    // Right is left plus as much of something unrelated: half its energy is shared, so 1/√2.
    #[test]
    fn a_half_shared_signal_reads_0_71() {
        use std::f64::consts::PI;
        let got = settled(SR, |t| {
            let (a, b) = ((2.0 * PI * 1_000.0 * t).sin(), (2.0 * PI * 1_370.0 * t).sin());
            (a, a + b)
        });
        assert!((got - 0.707).abs() < 0.01, "got {got}");
    }

    // From +1 to -1, a one-pole of 300 ms crosses 0 after ln 2 of it: 208 ms.
    #[test]
    fn the_reading_moves_with_a_300_ms_time_constant() {
        let mut c = Correlation::new(SR);
        run(&mut c, (0..96_000).map(|i| (sine(i), sine(i))));
        let crossed = (0..48_000).find(|&i| {
            c.push(sine(i), -sine(i));
            c.value() <= 0.0
        });
        let ms = crossed.expect("it never crossed 0") as f64 / SR * 1_000.0;
        assert!((ms - 208.0).abs() < 5.0, "crossed 0 after {ms} ms");
    }

    #[test]
    fn a_signal_that_stops_reads_zero_after_the_window() {
        // Digital silence, and noise far under anything you'd hear.
        for floor in [0.0, 1e-6] {
            let mut c = Correlation::new(SR);
            run(&mut c, (0..48_000).map(|i| (sine(i), sine(i))));
            run(&mut c, (0..9_600).map(|_| (floor, floor)));
            assert!(c.value() > 0.99 && !c.is_silent(), "a short gap cleared it");
            run(&mut c, (0..9_600).map(|_| (floor, floor)));
            assert!(c.is_silent());
            assert_eq!(c.value(), 0.0);
        }
    }

    #[test]
    fn reset_clears_the_reading() {
        let mut c = Correlation::new(SR);
        run(&mut c, (0..48_000).map(|i| (sine(i), -sine(i))));
        c.reset();
        assert_eq!(c.value(), 0.0);
    }
}
