//! RBJ biquad sections (Audio EQ Cookbook) in transposed direct form II.
//!
//! At 0 dB every section here has identical numerator and denominator coefficients, so it
//! passes the signal through bit for bit. That is what keeps a switched-off EQ a bit-exact
//! bypass.

use std::f32::consts::PI;

/// Normalised coefficients (a0 divided out).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coeffs {
    pub b0: f32,
    pub b1: f32,
    pub b2: f32,
    pub a1: f32,
    pub a2: f32,
}

impl Coeffs {
    pub const UNITY: Coeffs = Coeffs { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0 };

    fn normalised(b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) -> Self {
        let inv = 1.0 / a0;
        Self { b0: b0 * inv, b1: b1 * inv, b2: b2 * inv, a1: a1 * inv, a2: a2 * inv }
    }

    /// A low shelf with slope S = 1, `gain_db` at DC and unity above `freq`.
    pub fn low_shelf(sample_rate: f32, freq: f32, gain_db: f32) -> Self {
        let a = 10f32.powf(gain_db / 40.0);
        let (cos, alpha) = Self::cos_alpha(sample_rate, freq, std::f32::consts::SQRT_2 / 2.0);
        let tsa = 2.0 * a.sqrt() * alpha;
        Self::normalised(
            a * ((a + 1.0) - (a - 1.0) * cos + tsa),
            2.0 * a * ((a - 1.0) - (a + 1.0) * cos),
            a * ((a + 1.0) - (a - 1.0) * cos - tsa),
            (a + 1.0) + (a - 1.0) * cos + tsa,
            -2.0 * ((a - 1.0) + (a + 1.0) * cos),
            (a + 1.0) + (a - 1.0) * cos - tsa,
        )
    }

    /// A high shelf with slope S = 1, `gain_db` above `freq` and unity at DC.
    pub fn high_shelf(sample_rate: f32, freq: f32, gain_db: f32) -> Self {
        let a = 10f32.powf(gain_db / 40.0);
        let (cos, alpha) = Self::cos_alpha(sample_rate, freq, std::f32::consts::SQRT_2 / 2.0);
        let tsa = 2.0 * a.sqrt() * alpha;
        Self::normalised(
            a * ((a + 1.0) + (a - 1.0) * cos + tsa),
            -2.0 * a * ((a - 1.0) + (a + 1.0) * cos),
            a * ((a + 1.0) + (a - 1.0) * cos - tsa),
            (a + 1.0) - (a - 1.0) * cos + tsa,
            2.0 * ((a - 1.0) - (a + 1.0) * cos),
            (a + 1.0) - (a - 1.0) * cos - tsa,
        )
    }

    /// A peaking bell of `gain_db` at `freq` with quality `q`.
    pub fn bell(sample_rate: f32, freq: f32, q: f32, gain_db: f32) -> Self {
        let a = 10f32.powf(gain_db / 40.0);
        let (cos, alpha) = Self::cos_alpha(sample_rate, freq, 1.0 / (2.0 * q));
        Self::normalised(1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a, 1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a)
    }

    fn cos_alpha(sample_rate: f32, freq: f32, alpha_per_sin: f32) -> (f32, f32) {
        let w0 = 2.0 * PI * freq / sample_rate;
        (w0.cos(), w0.sin() * alpha_per_sin)
    }
}

/// A filter whose states are both under this (-400 dB) is cleared, so it decays to exact silence
/// and never into subnormals.
const SILENCE: f32 = 1e-20;

/// The filter state of one section for one channel.
#[derive(Clone, Copy, Debug, Default)]
pub struct Biquad {
    z1: f32,
    z2: f32,
}

impl Biquad {
    #[inline]
    pub fn process(&mut self, c: &Coeffs, x: f32) -> f32 {
        let y = c.b0 * x + self.z1;
        self.z1 = c.b1 * x - c.a1 * y + self.z2;
        self.z2 = c.b2 * x - c.a2 * y;
        // Together: clearing one alone would stop the other's decay and leave a tiny constant.
        if self.z1.abs() < SILENCE && self.z2.abs() < SILENCE {
            self.reset();
        }
        y
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    #[test]
    fn zero_gain_is_exactly_unity() {
        // Unity means the numerator equals the denominator, so the feedback cancels the feed-forward.
        for c in [
            Coeffs::low_shelf(FS, 500.0, 0.0),
            Coeffs::high_shelf(FS, 500.0, 0.0),
            Coeffs::bell(FS, 80.0, 0.7, 0.0),
        ] {
            assert_eq!(c.b0, 1.0);
            assert_eq!(c.b1, c.a1);
            assert_eq!(c.b2, c.a2);
        }
    }

    #[test]
    fn unity_sections_pass_the_signal_bit_for_bit() {
        let mut state = Biquad::default();
        let c = Coeffs::low_shelf(FS, 500.0, 0.0);
        for i in 0..1000 {
            let x = (i as f32 * 0.37).sin();
            assert_eq!(state.process(&c, x), x);
        }
    }

    #[test]
    fn low_shelf_boosts_dc_and_leaves_high_frequencies() {
        let c = Coeffs::low_shelf(FS, 200.0, 6.0);
        // Response at DC from the normalised coefficients: H(1) = (b0+b1+b2)/(1+a1+a2).
        let dc = (c.b0 + c.b1 + c.b2) / (1.0 + c.a1 + c.a2);
        assert!((20.0 * dc.log10() - 6.0).abs() < 0.05, "dc gain {} dB", 20.0 * dc.log10());
        // Nyquist: H(-1) = (b0-b1+b2)/(1-a1+a2) should be unity.
        let nyq = (c.b0 - c.b1 + c.b2) / (1.0 - c.a1 + c.a2);
        assert!((nyq - 1.0).abs() < 1e-3, "nyquist gain {nyq}");
    }
}
