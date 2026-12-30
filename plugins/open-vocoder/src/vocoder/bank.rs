//! The bank of band-pass filters that both the input and the carrier go through (ADR 0001).

use std::f64::consts::PI;

/// The number of bands.
pub const BANDS: usize = 16;
/// The centres of the lowest and the highest band, in Hz. The clean lows cover what's below.
pub const LOWEST_HZ: f64 = 100.0;
pub const HIGHEST_HZ: f64 = 8_000.0;

/// The highest centre a band may have, as a fraction of the sample rate. Above it the band is off.
const MAX_CENTRE: f64 = 0.45;

/// How many times higher each band's centre is than the last one's.
fn ratio() -> f64 {
    (HIGHEST_HZ / LOWEST_HZ).powf(1.0 / (BANDS - 1) as f64)
}

/// The bands' centres, in Hz, which are the same at every sample rate.
pub fn centres_hz() -> [f32; BANDS] {
    std::array::from_fn(|b| (LOWEST_HZ * ratio().powi(b as i32)) as f32)
}

/// The bands' centres and filter factors at one sample rate.
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    /// The bands' centres, in Hz.
    pub centres_hz: [f32; BANDS],
    /// Each band's width for noise, in Hz: a perfect filter this wide would let as much through.
    pub widths_hz: [f32; BANDS],
    a1: [f32; BANDS],
    a2: [f32; BANDS],
    a3: [f32; BANDS],
    /// The gain that brings a band's peak to 1. Every other band is upside down: neighbours are
    /// more than a quarter cycle apart where they meet, and would otherwise cancel there.
    gain: [f32; BANDS],
    /// 1/Q, which brings the first filter's peak to 1.
    k: f32,
}

impl Shape {
    pub fn new(sample_rate: f32) -> Self {
        let ratio = ratio();
        // Two filters in series, each down by 1.5 dB halfway to the next band, so the band is down by 3.
        let edge = (2f64.sqrt() - 1.0).sqrt();
        let q = edge * ratio.sqrt() / (ratio - 1.0);
        let k = 1.0 / q;
        let mut shape = Self {
            centres_hz: centres_hz(),
            widths_hz: [0.0; BANDS],
            a1: [0.0; BANDS],
            a2: [0.0; BANDS],
            a3: [0.0; BANDS],
            gain: [0.0; BANDS],
            k: k as f32,
        };
        for b in 0..BANDS {
            let centre = LOWEST_HZ * ratio.powi(b as i32);
            let g = (PI * (centre / sample_rate as f64).min(MAX_CENTRE)).tan();
            let a1 = 1.0 / (1.0 + g * (g + k));
            shape.widths_hz[b] = (PI * centre / (4.0 * q)) as f32;
            shape.a1[b] = a1 as f32;
            shape.a2[b] = (g * a1) as f32;
            shape.a3[b] = (g * g * a1) as f32;
            let on = centre <= MAX_CENTRE * sample_rate as f64;
            let sign = if b % 2 == 0 { 1.0 } else { -1.0 };
            shape.gain[b] = if on { (sign * k) as f32 } else { 0.0 };
        }
        shape
    }
}

/// One filter for each band, in Cytomic's trapezoidal state-variable form, as `Svf` in
/// `crates/pedal-blocks`. The bands are side by side so the compiler can do several at once.
#[derive(Clone, Copy, Debug, Default)]
struct Row {
    ic1: [f32; BANDS],
    ic2: [f32; BANDS],
}

/// Values too small to hear are silence, so the filters never run on denormals.
#[inline]
fn flush(x: f32) -> f32 {
    if x.abs() < 1e-20 {
        0.0
    } else {
        x
    }
}

impl Row {
    /// Filters each band's `x`, to a peak gain of Q.
    #[inline]
    fn process(&mut self, s: &Shape, x: &[f32; BANDS]) -> [f32; BANDS] {
        let mut y = [0.0; BANDS];
        for b in 0..BANDS {
            let v3 = x[b] - self.ic2[b];
            let v1 = s.a1[b] * self.ic1[b] + s.a2[b] * v3;
            let v2 = self.ic2[b] + s.a2[b] * self.ic1[b] + s.a3[b] * v3;
            self.ic1[b] = flush(2.0 * v1 - self.ic1[b]);
            self.ic2[b] = flush(2.0 * v2 - self.ic2[b]);
            y[b] = v1;
        }
        y
    }
}

/// The filters' memory for one signal.
#[derive(Clone, Copy, Debug, Default)]
pub struct Bank {
    first: Row,
    second: Row,
}

impl Bank {
    /// Splits one sample into the bands, each with a peak gain of 1.
    #[inline]
    pub fn split(&mut self, shape: &Shape, x: f32) -> [f32; BANDS] {
        let first = self.first.process(shape, &[x * shape.k; BANDS]);
        let mut bands = self.second.process(shape, &first);
        for (band, gain) in bands.iter_mut().zip(shape.gain) {
            *band *= gain;
        }
        bands
    }
}
