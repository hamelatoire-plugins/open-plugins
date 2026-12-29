//! 2x oversampling for the hard clippers (ADR 0053). The filter is `crates/pedal-blocks`, shared
//! with Open Amp Drive; the tests here measure it around the overdrive and fuzz clippers.

pub use pedal_blocks::{Aligned, Oversampler, OVERSAMPLE_LATENCY};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::{fuzz_antiderivative, fuzz_curve};
    use crate::pedals::{drive_antiderivative, drive_curve};
    use pedal_blocks::Adaa;
    use realfft::RealFftPlanner;

    /// The analysis length: at 48 kHz a bin is 2.93 Hz, so bin 511 is about 1497 Hz.
    const N: usize = 16_384;

    /// Aliasing in dB re the fundamental: the power in every bin that is not a harmonic of `bin`,
    /// over the fundamental's bin. The tone is on an exact bin, so the harmonics land on multiples.
    fn alias_db(y: &[f32], bin: usize) -> f64 {
        let mut planner = RealFftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(N);
        let mut input = y.to_vec();
        let mut spectrum = fft.make_output_vec();
        fft.process(&mut input, &mut spectrum).unwrap();
        let power: Vec<f64> = spectrum.iter().map(|c| f64::from(c.norm_sqr())).collect();
        let alias: f64 = (1..power.len()).filter(|k| k % bin != 0).map(|k| power[k]).sum();
        10.0 * (alias / power[bin]).log10()
    }

    /// A tone of amplitude `amp` on `bin`, run through a clipper three ways, and the last `N`
    /// samples analysed: naive, first-order ADAA, and 2x oversampled with ADAA.
    fn clipper_aliasing(curve: fn(f32) -> f32, anti: fn(f32) -> f32, amp: f32, bin: usize) -> [f64; 3] {
        let x: Vec<f32> = (0..2 * N).map(|i| amp * (2.0 * std::f64::consts::PI * bin as f64 * i as f64 / N as f64).sin() as f32).collect();
        let naive: Vec<f32> = x.iter().map(|&v| curve(v)).collect();
        let mut adaa = Adaa::default();
        let with_adaa: Vec<f32> = x.iter().map(|&v| adaa.process(v, curve, anti)).collect();
        let mut os = Oversampler::new();
        let oversampled: Vec<f32> = x.iter().map(|&v| os.process(v, curve, anti)).collect();
        let tail = |y: &[f32]| alias_db(&y[y.len() - N..], bin);
        [tail(&naive), tail(&with_adaa), tail(&oversampled)]
    }

    /// Hard overdrive at 1497 Hz: oversampling takes the fold-back well below the shipped ADAA.
    #[test]
    fn oversampling_cuts_the_overdrive_fold_back_below_adaa() {
        let [naive, adaa, os] = clipper_aliasing(drive_curve, drive_antiderivative, 3.0, 511);
        eprintln!("overdrive 1497 Hz hard: naive {naive:.1}, adaa {adaa:.1}, 2x {os:.1} dB");
        assert!(os < adaa - 10.0, "2x {os} vs adaa {adaa}");
        assert!(os < naive - 10.0, "2x {os} vs naive {naive}");
    }

    /// The fuzz's kink folds its harmonics slowly, so oversampling helps it most.
    #[test]
    fn oversampling_cuts_the_fuzz_fold_back_below_adaa() {
        let [naive, adaa, os] = clipper_aliasing(fuzz_curve, fuzz_antiderivative, 3.0, 511);
        eprintln!("fuzz 1497 Hz hard: naive {naive:.1}, adaa {adaa:.1}, 2x {os:.1} dB");
        assert!(os < adaa - 3.0, "2x {os} vs adaa {adaa}");
        assert!(os < naive - 10.0, "2x {os} vs naive {naive}");
    }

    /// At a note's fundamental nothing folds back, so the oversampler adds no alias there.
    #[test]
    fn oversampling_leaves_the_note_clean() {
        let [_, _, os] = clipper_aliasing(drive_curve, drive_antiderivative, 0.3, 19);
        assert!(os < -60.0, "{os}");
    }
}
