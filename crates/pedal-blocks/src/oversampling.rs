//! 2x oversampling for the hard clippers (ADR 0053): a polyphase IIR half-band around a clipper,
//! with the dry path delayed to match so a Blend stays comb-free.
//!
//! The filter is two branches of two first-order allpass sections each, run at the host rate:
//! the even 2x samples are `A0(x)`, the odd ones `A1(x)`, and the way back down is
//! `y = (A0(even) + z^-1 A1(odd)) / 2`. Its round trip is `OVERSAMPLE_LATENCY` host samples. The
//! coefficients are the 2+2 search from the research (stopband -59.6 dB, passband ripple 0).

use crate::Adaa;

/// The delay the oversampler adds, round trip, in host samples. The dry path is
/// delayed by the same amount.
pub const OVERSAMPLE_LATENCY: usize = 3;

/// The even branch's allpass coefficients (`A0`), and the odd branch's (`A1`).
const EVEN_COEFFS: [f32; 2] = [0.5726287, 0.0895902];
const ODD_COEFFS: [f32; 2] = [0.8467317, 0.3099376];

/// `y = a x + x[n-1] - a y[n-1]`: a first-order allpass at the host rate.
#[derive(Clone, Copy, Debug, Default)]
struct Allpass {
    a: f32,
    x1: f32,
    y1: f32,
}

impl Allpass {
    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.a * x + self.x1 - self.a * self.y1;
        self.x1 = x;
        self.y1 = y;
        y
    }
}

/// One polyphase branch: two allpass sections in a row.
#[derive(Clone, Copy, Debug)]
struct Branch([Allpass; 2]);

impl Branch {
    fn new(a: [f32; 2]) -> Self {
        Self([Allpass { a: a[0], ..Allpass::default() }, Allpass { a: a[1], ..Allpass::default() }])
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let [first, second] = &mut self.0;
        second.process(first.process(x))
    }

    fn reset(&mut self) {
        for s in &mut self.0 {
            s.x1 = 0.0;
            s.y1 = 0.0;
        }
    }
}

/// A 2x oversampler around one memoryless clipper, per channel. `process` runs the whole
/// round trip; `up` and `down` are the two halves, for the tests.
#[derive(Clone, Copy, Debug)]
pub struct Oversampler {
    even_up: Branch,
    odd_up: Branch,
    even_down: Branch,
    odd_down: Branch,
    /// The odd branch's output from the previous host sample, which joins the even one.
    odd_prev: f32,
    /// First-order ADAA at the 2x rate: the clipper is averaged over each 2x step.
    adaa: Adaa,
}

impl Default for Oversampler {
    fn default() -> Self {
        Self::new()
    }
}

impl Oversampler {
    /// An oversampler at rest.
    pub fn new() -> Self {
        Self {
            even_up: Branch::new(EVEN_COEFFS),
            odd_up: Branch::new(ODD_COEFFS),
            even_down: Branch::new(EVEN_COEFFS),
            odd_down: Branch::new(ODD_COEFFS),
            odd_prev: 0.0,
            adaa: Adaa::default(),
        }
    }

    /// One host sample to its 2x pair, (even, odd).
    #[inline]
    pub fn up(&mut self, x: f32) -> [f32; 2] {
        [self.even_up.process(x), self.odd_up.process(x)]
    }

    /// The 2x pair back to one host sample.
    #[inline]
    pub fn down(&mut self, pair: [f32; 2]) -> f32 {
        let even = self.even_down.process(pair[0]);
        let odd = self.odd_down.process(pair[1]);
        let y = 0.5 * (even + self.odd_prev);
        self.odd_prev = odd;
        y
    }

    /// Upsample, clip at 2x with ADAA (`curve` and its antiderivative `anti`, which is 0 at 0),
    /// and downsample. The output is `OVERSAMPLE_LATENCY` host samples behind the input.
    #[inline]
    pub fn process(&mut self, x: f32, curve: fn(f32) -> f32, anti: fn(f32) -> f32) -> f32 {
        let [even, odd] = self.up(x);
        let even = self.adaa.process(even, curve, anti);
        let odd = self.adaa.process(odd, curve, anti);
        self.down([even, odd])
    }

    /// Clears the filters, as if the input had always been silent.
    pub fn reset(&mut self) {
        for b in [&mut self.even_up, &mut self.odd_up, &mut self.even_down, &mut self.odd_down] {
            b.reset();
        }
        self.odd_prev = 0.0;
        self.adaa.reset();
    }
}

/// Delays the dry path by `OVERSAMPLE_LATENCY`, so it lines up with a clipper's oversampled wet path.
#[derive(Clone, Copy, Debug, Default)]
pub struct Aligned {
    buf: [f32; OVERSAMPLE_LATENCY],
}

impl Aligned {
    /// Takes one sample and returns the one from `OVERSAMPLE_LATENCY` samples ago.
    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let out = self.buf[OVERSAMPLE_LATENCY - 1];
        self.buf.copy_within(0..OVERSAMPLE_LATENCY - 1, 1);
        self.buf[0] = x;
        out
    }

    /// Clears the delay.
    pub fn reset(&mut self) {
        self.buf = [0.0; OVERSAMPLE_LATENCY];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use realfft::num_complex::Complex;
    use std::f64::consts::PI;

    /// The response at `f` (cycles per 2x sample) of one branch: `P(w) = prod (a + w) / (1 + a w)`,
    /// with `w = e^{-j 4 pi f}`, the host-rate delay.
    fn branch_response(a: [f32; 2], f: f64) -> Complex<f64> {
        let w = Complex::from_polar(1.0, -4.0 * PI * f);
        a.iter().fold(Complex::new(1.0, 0.0), |p, &c| {
            let c = f64::from(c);
            p * (Complex::new(c, 0.0) + w) / (Complex::new(1.0, 0.0) + w * c)
        })
    }

    /// The half-band's response at `f` (cycles per 2x sample): `(P0 + e^{-j 2 pi f} P1) / 2`.
    fn half_band(f: f64) -> Complex<f64> {
        let p0 = branch_response(EVEN_COEFFS, f);
        let p1 = branch_response(ODD_COEFFS, f);
        (p0 + Complex::from_polar(1.0, -2.0 * PI * f) * p1) * 0.5
    }

    /// The half-band has a stopband from 0.3 of the 2x rate (-55 dB or better), and its passband
    /// is flat to within 0.05 dB from DC to 0.2 of the 2x rate.
    #[test]
    fn the_half_band_has_a_stopband_and_a_flat_passband() {
        let stop = (0..=200).map(|i| 0.3 + 0.2 * f64::from(i) / 200.0).map(|f| half_band(f).norm()).fold(0.0, f64::max);
        let ripple = (0..=100).map(|i| 0.2 * f64::from(i) / 100.0).map(|f| (20.0 * half_band(f).norm().log10()).abs()).fold(0.0, f64::max);
        assert!(20.0 * stop.log10() < -55.0, "stopband {} dB", 20.0 * stop.log10());
        assert!(ripple < 0.05, "passband ripple {ripple} dB");
    }

    /// The oversampler's round trip, from the impulse peak, is the delay the dry path is aligned to.
    #[test]
    fn the_round_trip_is_the_reported_latency() {
        let mut o = Oversampler::new();
        let mut peak = (0usize, 0.0f32);
        for k in 0..512 {
            let x = if k == 100 { 1.0 } else { 0.0 };
            let pair = o.up(x);
            let y = o.down(pair);
            if y.abs() > peak.1.abs() {
                peak = (k, y);
            }
        }
        assert_eq!(peak.0 - 100, OVERSAMPLE_LATENCY);
    }

    /// The round trip keeps DC at unity gain: the branches are allpass, so the half-band is too.
    #[test]
    fn the_round_trip_passes_dc_at_unity_gain() {
        let mut o = Oversampler::new();
        let mut y = 0.0;
        for _ in 0..2000 {
            let pair = o.up(0.5);
            y = o.down(pair);
        }
        assert!((y - 0.5).abs() < 1e-4, "{y}");
    }

    #[test]
    fn aligned_delays_by_the_latency() {
        let mut a = Aligned::default();
        let out: Vec<f32> = (0..10).map(|k| a.process(if k == 0 { 1.0 } else { 0.0 })).collect();
        let peak = out.iter().position(|&v| v == 1.0).unwrap();
        assert_eq!(peak, OVERSAMPLE_LATENCY);
    }
}
