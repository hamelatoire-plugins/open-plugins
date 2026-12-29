//! Helpers that make the digital pedals sound more like the analogue ones they stand for (ADR 0025).
//!
//! Everything here is zero-latency and allocation-free, so it runs inside `process` and the board
//! keeps reporting no latency.
//!
//! - **Anti-aliased clipping** is `pedal_blocks::Adaa`, and its tests on the pedals' own clippers
//!   are here.
//! - **Tape wow and flutter** (`TapeWobble`): a slow and a fast wobble of the delay time, so a
//!   repeat's pitch drifts a few cents the way a tape transport's does.
//! - **Bucket-brigade tone** (`BBD_TONE_HZ`): a BBD chorus's wet signal is band-limited by its
//!   sample-and-hold clocking. The chorus rolls its top end off with this low-pass.
//! - **Tape loop saturation** (`tape_saturate`): the repeats in a tape loop round off their peaks.

use std::f64::consts::TAU;

/// The wow and flutter of a tape transport, shared by both channels, as a relative change of the
/// delay time: -1 to 1 for each of the two wobbles.
#[derive(Clone, Copy, Debug, Default)]
pub struct TapeWobble {
    wow: f64,
    flutter: f64,
}

/// The wow's depth as a fraction of the delay time at its peak (0.15 %, about 3 cents on a bass).
pub const WOW_DEPTH: f32 = 0.0015;
/// The flutter's depth as a fraction of the delay time at its peak (0.03 %).
pub const FLUTTER_DEPTH: f32 = 0.0003;
const WOW_HZ: f64 = 0.55;
const FLUTTER_HZ: f64 = 6.3;

impl TapeWobble {
    /// The relative change of the delay time this sample, then advances the transport by one
    /// sample. Its magnitude is at most `WOW_DEPTH + FLUTTER_DEPTH`.
    #[inline]
    pub fn next(&mut self, sample_rate: f32) -> f32 {
        let wow = (TAU * self.wow).sin() as f32;
        let flutter = (TAU * self.flutter).sin() as f32;
        let step = 1.0 / sample_rate as f64;
        self.wow = (self.wow + WOW_HZ * step).fract();
        self.flutter = (self.flutter + FLUTTER_HZ * step).fract();
        WOW_DEPTH * wow + FLUTTER_DEPTH * flutter
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// The bucket-brigade's tone: a low-pass on the chorus's wet signal, in Hz. The brigade's own
/// filters (`pedal_blocks::BucketBrigade`) now do this job, so this is kept for the delay's notes.
pub const BBD_TONE_HZ: f32 = 6_500.0;

/// Buckets in the chorus's brigade: a 1024-stage chip clocked on two phases, so the delay is 512
/// samples of the brigade's own clock (ADR 0041).
pub const BBD_BUCKETS: usize = 512;

/// How hard a tape loop's repeats are pushed into their saturation.
const LOOP_DRIVE: f32 = 2.5;

/// The tape loop's soft saturation: `tanh` of the repeat, scaled back down by the drive. Quiet
/// repeats pass at unity and only the loud peaks round off, so it never adds gain.
#[inline]
pub fn tape_saturate(x: f32) -> f32 {
    (LOOP_DRIVE * x).tanh() / LOOP_DRIVE
}

#[cfg(test)]
mod tests {
    use super::*;
    use pedal_blocks::Adaa;

    #[test]
    fn tape_saturation_is_transparent_when_quiet_and_never_adds_gain() {
        assert!((tape_saturate(0.01) / 0.01 - 1.0).abs() < 0.01);
        for i in -300..=300 {
            let x = i as f32 / 100.0;
            assert!(tape_saturate(x).abs() <= x.abs() + 1e-6);
        }
    }

    /// The amplitude of one exact frequency in `x`, by a single DFT bin.
    fn bin_amp(x: &[f32], sr: f64, hz: f64) -> f64 {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (i, &v) in x.iter().enumerate() {
            let p = TAU * hz * i as f64 / sr;
            re += v as f64 * p.cos();
            im -= v as f64 * p.sin();
        }
        2.0 * (re * re + im * im).sqrt() / x.len() as f64
    }

    /// Clips a sine with `curve`, either straight or with the anti-aliasing, at `sr`.
    fn clipped_sine(curve: impl Fn(f32) -> f32, anti: Option<fn(f32) -> f32>, gain: f32, hz: f32, sr: f32) -> Vec<f32> {
        let mut a = Adaa::default();
        (0..sr as usize)
            .map(|i| {
                let u = gain * 0.5 * (std::f32::consts::TAU * hz * i as f32 / sr).sin();
                match anti {
                    Some(f) => a.process(u, &curve, f),
                    None => curve(u),
                }
            })
            .collect()
    }

    #[test]
    fn antiderivatives_have_the_clipper_as_their_slope() {
        let h = 1e-3f32;
        for i in -300..=300 {
            let x = i as f32 / 100.0;
            let d = (crate::pedals::drive_antiderivative(x + h) - crate::pedals::drive_antiderivative(x - h)) / (2.0 * h);
            assert!((d - crate::pedals::drive_curve(x)).abs() < 2e-3, "drive {x}");
            let d = (crate::effects::fuzz_antiderivative(x + h) - crate::effects::fuzz_antiderivative(x - h)) / (2.0 * h);
            assert!((d - crate::effects::fuzz_curve(x)).abs() < 2e-3, "fuzz {x}");
        }
    }

    #[test]
    fn anti_aliasing_cuts_the_harmonics_that_fold_back_on_the_overdrive() {
        // A 7.3 kHz sine clipped hard at 48 kHz: its 4th harmonic, at 29.2 kHz, folds back to
        // 18.8 kHz, which no harmonic of 7.3 kHz lands on. Anything there is aliasing.
        let sr = 48_000.0;
        let gain = 60.0f32; // drive = 1
        let fold = 18_800.0;
        let naive = clipped_sine(crate::pedals::drive_curve, None, gain, 7_300.0, sr);
        let adaa = clipped_sine(crate::pedals::drive_curve, Some(crate::pedals::drive_antiderivative), gain, 7_300.0, sr);
        let fund = bin_amp(&naive, sr as f64, 7_300.0);
        let alias_naive = bin_amp(&naive, sr as f64, fold) / fund;
        let alias_adaa = bin_amp(&adaa, sr as f64, fold) / fund;
        eprintln!("overdrive alias: naive {:.1} dBc, adaa {:.1} dBc", 20.0 * alias_naive.log10(), 20.0 * alias_adaa.log10());
        // First-order ADAA takes about 5 dB off the folded harmonic (measured: -46 to -52 dBc).
        assert!(alias_adaa < alias_naive * 0.6, "{alias_adaa} vs {alias_naive}");
        assert!(20.0 * alias_adaa.log10() < -50.0, "{}", 20.0 * alias_adaa.log10());
    }

    #[test]
    fn anti_aliasing_cuts_the_fuzz_fold_back_too() {
        let sr = 48_000.0;
        let gain = crate::effects::fuzz_gain(1.0);
        let fold = 18_800.0;
        let naive = clipped_sine(crate::effects::fuzz_curve, None, gain, 7_300.0, sr);
        let adaa = clipped_sine(crate::effects::fuzz_curve, Some(crate::effects::fuzz_antiderivative), gain, 7_300.0, sr);
        let fund = bin_amp(&naive, sr as f64, 7_300.0);
        let alias_naive = bin_amp(&naive, sr as f64, fold) / fund;
        let alias_adaa = bin_amp(&adaa, sr as f64, fold) / fund;
        eprintln!("fuzz alias: naive {:.1} dBc, adaa {:.1} dBc", 20.0 * alias_naive.log10(), 20.0 * alias_adaa.log10());
        // Measured -61.5 to -66.4 dBc: about 5 dB off.
        assert!(alias_adaa < alias_naive * 0.6, "{alias_adaa} vs {alias_naive}");
    }

    #[test]
    fn tape_wobble_stays_within_its_depth_and_wobbles_both_ways() {
        let sr = 48_000.0;
        let mut w = TapeWobble::default();
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for _ in 0..(sr as usize * 10) {
            let v = w.next(sr);
            lo = lo.min(v);
            hi = hi.max(v);
        }
        let depth = WOW_DEPTH + FLUTTER_DEPTH;
        assert!(lo >= -depth - 1e-6 && hi <= depth + 1e-6, "{lo} {hi}");
        assert!(lo < -0.5 * WOW_DEPTH && hi > 0.5 * WOW_DEPTH, "{lo} {hi}");
    }
}
