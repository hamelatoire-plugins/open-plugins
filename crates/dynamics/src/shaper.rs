//! The saturation curve: a waveshaper with odd and even harmonics, antialiased by averaging it over
//! each step (first-order antiderivative antialiasing), so it needs no oversampling.
//!
//! It's `(tanh(g·x) + e·tanh²(g·x)) / g`. The slope is one around zero, so quiet parts keep their
//! level. `g` sets how hard the peaks round off, and `e` adds even harmonics, with an offset for
//! the caller to remove.

/// `ln(cosh(y))` without overflow.
fn ln_cosh(y: f64) -> f64 {
    let a = y.abs();
    a + (-2.0 * a).exp().ln_1p() - std::f64::consts::LN_2
}

/// The waveshaper and its antiderivative.
#[derive(Debug, Clone, Copy)]
pub struct Shaper {
    /// The drive, at least [`MIN_DRIVE`].
    g: f64,
    e: f64,
}

/// The lowest drive the shaper uses, so its antiderivative stays well conditioned.
const MIN_DRIVE: f64 = 0.01;

impl Shaper {
    pub fn new(drive: f32, even: f32) -> Self {
        Self { g: (drive as f64).max(MIN_DRIVE), e: even as f64 }
    }

    /// The curve itself: `(tanh(g·x) + e·tanh²(g·x)) / g`.
    pub fn curve(&self, x: f64) -> f64 {
        let t = (self.g * x).tanh();
        (t + self.e * t * t) / self.g
    }

    /// Its antiderivative: `ln cosh(g·x) / g² + e·(x − tanh(g·x)/g) / g`.
    fn antiderivative(&self, x: f64) -> f64 {
        let y = self.g * x;
        ln_cosh(y) / (self.g * self.g) + self.e * (x - y.tanh() / self.g) / self.g
    }

    /// The antialiased output for the step from `x0` to `x1`: the curve's mean over the step.
    pub fn antialiased(&self, x0: f64, x1: f64) -> f64 {
        let d = x1 - x0;
        if d.abs() < 1e-5 {
            self.curve(0.5 * (x0 + x1))
        } else {
            (self.antiderivative(x1) - self.antiderivative(x0)) / d
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_antiderivative_is_right() {
        for (g, e) in [(0.5, 0.0), (4.0, 0.3), (12.0, 0.6), (0.01, 0.1)] {
            let s = Shaper::new(g, e);
            for i in -40..40 {
                let x = i as f64 * 0.05;
                let h = 1e-5;
                let slope = (s.antiderivative(x + h) - s.antiderivative(x - h)) / (2.0 * h);
                assert!((slope - s.curve(x)).abs() < 1e-5, "g {g} e {e} at {x}: {slope} vs {}", s.curve(x));
            }
        }
    }
}
