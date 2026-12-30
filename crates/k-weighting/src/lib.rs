//! The K-weighting filter of ITU-R BS.1770-4, which makes a measured level follow how loud a sound
//! seems, and the loudness of what comes out of it. Shared by the loudness meters and by what
//! rides a level (ADR 0005). Nothing here allocates.

use std::f64::consts::PI;

/// The loudness, in LUFS, of a mean energy: the mean square of each channel after [`KWeighting`],
/// summed over the channels. Silence is minus infinity.
pub fn energy_to_lufs(energy: f64) -> f64 {
    if energy > 0.0 {
        -0.691 + 10.0 * energy.log10()
    } else {
        f64::NEG_INFINITY
    }
}

/// A second-order filter in transposed direct form II.
#[derive(Clone, Copy, Default)]
struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl Biquad {
    fn process(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }

    fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }
}

/// The K-weighting filter: a high shelf for the head, then a high pass, recomputed for any
/// sample rate so it matches the 48 kHz coefficients in BS.1770.
#[derive(Clone, Copy)]
pub struct KWeighting {
    shelf: Biquad,
    high_pass: Biquad,
}

impl KWeighting {
    /// For audio at `sample_rate`, in Hz.
    pub fn new(sample_rate: f64) -> Self {
        let f0 = 1_681.974_450_955_533;
        let gain_db = 3.999_843_853_973_347;
        let q = 0.707_175_236_955_419_6;
        let k = (PI * f0 / sample_rate).tan();
        let vh = 10f64.powf(gain_db / 20.0);
        let vb = vh.powf(0.499_666_774_154_541_6);
        let a0 = 1.0 + k / q + k * k;
        let shelf = Biquad {
            b0: (vh + vb * k / q + k * k) / a0,
            b1: 2.0 * (k * k - vh) / a0,
            b2: (vh - vb * k / q + k * k) / a0,
            a1: 2.0 * (k * k - 1.0) / a0,
            a2: (1.0 - k / q + k * k) / a0,
            ..Default::default()
        };

        let f0 = 38.135_470_876_024_44;
        let q = 0.500_327_037_323_877_3;
        let k = (PI * f0 / sample_rate).tan();
        let a0 = 1.0 + k / q + k * k;
        let high_pass =
            Biquad { b0: 1.0, b1: -2.0, b2: 1.0, a1: 2.0 * (k * k - 1.0) / a0, a2: (1.0 - k / q + k * k) / a0, ..Default::default() };

        Self { shelf, high_pass }
    }

    /// One sample of one channel.
    pub fn process(&mut self, x: f64) -> f64 {
        self.high_pass.process(self.shelf.process(x))
    }

    pub fn reset(&mut self) {
        self.shelf.reset();
        self.high_pass.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Without this, `assert_no_alloc` checks nothing.
    #[global_allocator]
    static ALLOCATOR: nice_assert_no_alloc::AllocDisabler = nice_assert_no_alloc::AllocDisabler;

    #[test]
    fn at_48_khz_the_coefficients_are_the_standards_own() {
        let filter = KWeighting::new(48_000.0);
        let (shelf, high_pass) = (filter.shelf, filter.high_pass);
        let ours = [shelf.b0, shelf.b1, shelf.b2, shelf.a1, shelf.a2, high_pass.a1, high_pass.a2];
        // BS.1770-4, tables 1 and 2.
        let printed = [
            1.53512485958697,
            -2.69169618940638,
            1.19839281085285,
            -1.69065929318241,
            0.73248077421585,
            -1.99004745483398,
            0.99007225036621,
        ];
        for (ours, printed) in ours.iter().zip(printed) {
            assert!((ours - printed).abs() < 1e-7, "{ours} isn't {printed}");
        }
    }

    #[test]
    fn a_full_scale_1_khz_tone_in_one_channel_reads_3_lufs_under_full_scale() {
        for rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
            let mut filter = KWeighting::new(rate);
            let samples = rate as usize;
            let energy = nice_assert_no_alloc::assert_no_alloc(|| {
                (0..samples).map(|i| filter.process((2.0 * PI * 1_000.0 * i as f64 / rate).sin()).powi(2)).sum::<f64>()
            });
            let lufs = energy_to_lufs(energy / samples as f64);
            assert!((lufs + 3.01).abs() < 0.05, "{lufs} at {rate} Hz");
        }
        assert_eq!(energy_to_lufs(0.0), f64::NEG_INFINITY);
    }
}
