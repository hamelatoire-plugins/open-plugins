//! Anti-aliased clipping for the fuzz (ADR 0025): first-order antiderivative anti-aliasing.
//!
//! Copied from Open Bass Pedalboard's `src/analogue.rs`, where only the `Adaa` and `ln_cosh`
//! parts are needed here. A fix goes there too.
//!
//! Zero latency and allocation-free, so it runs inside `process`.

use std::f32::consts::LN_2;

/// Below this change in input between two samples, the antiderivative's slope is undefined, so
/// the clipper is evaluated at the midpoint instead.
const ADAA_EPS: f32 = 1e-3;

/// `ln(cosh(v))`, computed without overflow: `|v| + ln(1 + e^(-2|v|)) - ln 2`.
#[inline]
pub fn ln_cosh(v: f32) -> f32 {
    let a = v.abs();
    a + (-2.0 * a).exp().ln_1p() - LN_2
}

/// First-order antiderivative anti-aliasing for a memoryless clipper `y = curve(x)`, where
/// `anti` is an antiderivative of `curve` with `anti(0) = 0`. The output is the clipper's average
/// over the step from the previous input to this one.
#[derive(Clone, Copy, Debug, Default)]
pub struct Adaa {
    x1: f32,
    f1: f32,
}

impl Adaa {
    #[inline]
    pub fn process(&mut self, x: f32, curve: impl Fn(f32) -> f32, anti: impl Fn(f32) -> f32) -> f32 {
        let dx = x - self.x1;
        let f0 = anti(x);
        let y = if dx.abs() < ADAA_EPS { curve(0.5 * (x + self.x1)) } else { (f0 - self.f1) / dx };
        self.x1 = x;
        self.f1 = f0;
        y
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}
