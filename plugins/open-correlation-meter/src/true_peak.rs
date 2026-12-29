//! True peaks after ITU-R BS.1770-4 annex 2: the signal is oversampled four times with a
//! windowed-sinc interpolator, and the largest interpolated value is the true peak.
//!
//! Copied from Open Loudness Meter's `src/meter.rs`, as Open Limiter's is, so a fix goes in all three
//! (ADR 0001). [`TruePeak::new`] allocates; nothing else here does.

use std::f64::consts::PI;

/// Taps in each phase of the interpolator.
const TAPS: usize = 24;

/// Finds the peaks between samples by oversampling with a windowed-sinc interpolator.
pub struct TruePeak {
    /// One per step of the oversampling: `phases[p][k]` is tap `p + k * factor` of the prototype
    /// low pass.
    phases: Vec<[f64; TAPS]>,
}

impl TruePeak {
    pub fn new(sample_rate: f64) -> Self {
        // With few taps per phase, 2x leaves too wide a transition band at 96 kHz, so it stays at 4x there.
        let factor = if sample_rate < 192_000.0 { 4 } else { 2 };
        let len = factor * TAPS;
        let center = (len - 1) as f64 / 2.0;
        // Cut off at the original Nyquist frequency.
        let cutoff = 0.5 / factor as f64;
        let beta = 7.0;
        let mut proto: Vec<f64> = (0..len)
            .map(|n| {
                let t = n as f64 - center;
                let sinc = if t == 0.0 { 2.0 * cutoff } else { (2.0 * PI * cutoff * t).sin() / (PI * t) };
                let r = t / (center + 1.0);
                sinc * bessel_i0(beta * (1.0 - r * r).max(0.0).sqrt()) / bessel_i0(beta)
            })
            .collect();
        // Zero stuffing divides the level by the factor, so the filter makes it back up.
        let sum: f64 = proto.iter().sum();
        for tap in &mut proto {
            *tap *= factor as f64 / sum;
        }

        let phases = (0..factor)
            .map(|p| {
                let mut phase = [0.0; TAPS];
                for (k, tap) in phase.iter_mut().enumerate() {
                    *tap = proto[p + k * factor];
                }
                phase
            })
            .collect();
        Self { phases }
    }

    /// The largest absolute interpolated value around the middle of `history`, where `history[0]` is
    /// the newest sample.
    fn peak(&self, history: &[f64; TAPS]) -> f64 {
        self.phases.iter().map(|phase| phase.iter().zip(history).map(|(h, x)| h * x).sum::<f64>().abs()).fold(0.0, f64::max)
    }
}

/// The recent samples of one channel, newest first.
#[derive(Clone, Copy, Default)]
pub struct History([f64; TAPS]);

impl History {
    /// Adds a sample and returns the larger of its own level and the true peak around it, as a gain.
    pub fn push(&mut self, detector: &TruePeak, x: f64) -> f64 {
        self.0.copy_within(0..TAPS - 1, 1);
        self.0[0] = x;
        detector.peak(&self.0).max(x.abs())
    }
}

fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    let half = x / 2.0;
    for k in 1..50 {
        term *= half / k as f64;
        sum += term * term;
        if term * term < sum * 1e-16 {
            break;
        }
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The highest sample and the true peak, in dB, of a second of a sine that fades in over 10 ms.
    fn peaks(rate: f64, level: f64, hz: f64, degrees: f64) -> (f64, f64) {
        let detector = TruePeak::new(rate);
        let mut history = History::default();
        let (mut sample, mut true_peak) = (0.0f64, 0.0f64);
        for n in 0..rate as usize {
            let fade = (n as f64 / (0.01 * rate)).min(1.0);
            let x = fade * level * (2.0 * PI * hz * n as f64 / rate + degrees.to_radians()).sin();
            sample = sample.max(x.abs());
            true_peak = true_peak.max(history.push(&detector, x));
        }
        (20.0 * sample.log10(), 20.0 * true_peak.log10())
    }

    // EBU Tech 3341's true-peak cases 15 to 19, with the tolerance it gives a meter.
    #[test]
    fn the_ebu_test_tones_read_within_their_tolerance() {
        for rate in [44_100.0, 48_000.0, 96_000.0] {
            for (case, level, divisor, degrees, expected) in [
                (15, 0.5, 4.0, 0.0, -6.0),
                (16, 0.5, 4.0, 45.0, -6.0),
                (17, 0.5, 6.0, 60.0, -6.0),
                (18, 0.5, 8.0, 67.5, -6.0),
                (19, 1.41, 4.0, 45.0, 3.0),
            ] {
                let (_, got) = peaks(rate, level, rate / divisor, degrees);
                assert!((-0.4..=0.2).contains(&(got - expected)), "case {case} at {rate} Hz: {got:.2} dBTP, not {expected}");
            }
        }
    }

    // At a quarter of the sample rate and 45° off its crests, a full-scale sine's samples are all
    // 3 dB under its peaks.
    #[test]
    fn a_full_scale_sine_reads_0_dbtp_where_its_samples_read_minus_3() {
        let (sample, true_peak) = peaks(48_000.0, 1.0, 12_000.0, 45.0);
        assert!((sample + 3.01).abs() < 0.01, "samples at {sample:.2} dBFS");
        assert!((-0.4..=0.2).contains(&true_peak), "{true_peak:.2} dBTP");
    }

    #[test]
    fn a_bass_note_reads_its_own_level() {
        for rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
            let (_, got) = peaks(rate, 0.5, 41.2, 0.0);
            assert!((got + 6.02).abs() < 0.05, "{got:.2} dBTP at {rate} Hz");
        }
    }
}
