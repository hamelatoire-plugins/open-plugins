//! A gain computer that measures the output, as many analogue compressors do (ADR 0023).
//!
//! The gain reduction depends on the output's level, which depends on the gain reduction. Using
//! the last sample's reduction would ring at fast attacks and high ratios, so [`Feedback::solve`]
//! finds the one that agrees with itself, in closed form.

use super::gain_computer::GainComputer;

/// The highest ratio the loop reaches. A true ∞:1 would need an infinite gain in it.
pub const MAX_RATIO: f32 = 20.0;

/// The curve of [`GainComputer`], with its threshold and knee on the output's level instead of the
/// input's. Above the knee both give the same line. Across it the ratio rises slowly, since the
/// output climbs through the knee far more slowly than the input does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Feedback {
    threshold_db: f32,
    knee_db: f32,
    /// How many dB of reduction the loop asks for per dB the output is over: the ratio less one.
    gain: f32,
}

impl Feedback {
    pub fn new(curve: GainComputer) -> Self {
        Self { threshold_db: curve.threshold_db, knee_db: curve.knee_db.max(0.0), gain: curve.ratio.clamp(1.0, MAX_RATIO) - 1.0 }
    }

    /// How many times faster the loop settles than what smooths it, above the knee.
    pub fn loop_speed(&self) -> f32 {
        1.0 + self.gain
    }

    /// The input levels the knee starts and ends at, in dB.
    pub fn knee(&self) -> (f32, f32) {
        let half = self.knee_db / 2.0;
        (self.threshold_db - half, self.threshold_db + half * (1.0 + self.gain))
    }

    /// The reduction called for at an output level, in dB. Zero or negative.
    pub fn target(&self, output_db: f32) -> f32 {
        let over = output_db - self.threshold_db;
        let half = self.knee_db / 2.0;
        if over <= -half {
            0.0
        } else if over < half {
            -self.gain * (over + half).powi(2) / (2.0 * self.knee_db)
        } else {
            -self.gain * over
        }
    }

    /// The reduction `g`, in dB, with `g = held + step * target(input_db + g)`: a smoothing step
    /// that already hears its own result. `held` is zero or negative, and `step` is 0 to 1.
    pub fn solve(&self, input_db: f32, held: f32, step: f32) -> f32 {
        let half = self.knee_db / 2.0;
        let gain = step * self.gain;
        // How far into the knee the output would be with only what's held.
        let into = input_db + held - self.threshold_db + half;
        if into <= 0.0 || gain <= 0.0 {
            return held;
        }
        let line = (held - gain * (input_db - self.threshold_db)) / (1.0 + gain);
        if input_db + line >= self.threshold_db + half {
            return line;
        }
        // In the knee: `into - u = k * u²`, where `u` is how far into it the output ends up.
        let k = gain / (2.0 * self.knee_db);
        let u = 2.0 * into / (1.0 + (1.0 + 4.0 * k * into).sqrt());
        held - k * u * u
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_solution_agrees_with_itself() {
        for (ratio, knee) in [(1.0, 6.0), (2.0, 0.0), (4.0, 6.0), (20.0, 18.0), (f32::INFINITY, 0.0), (f32::INFINITY, 24.0)] {
            let curve = Feedback::new(GainComputer { threshold_db: -20.0, ratio, knee_db: knee });
            for held in [0.0, -3.0, -25.0] {
                for step in [0.0, 0.001, 0.3, 1.0] {
                    for i in -120..=20 {
                        let x = i as f32;
                        let g = curve.solve(x, held, step);
                        let back = held + step * curve.target(x + g);
                        assert!((g - back).abs() < 2e-3, "{ratio}:1, knee {knee}, held {held}, step {step}, {x} dB: {g} and {back}");
                    }
                }
            }
        }
    }

    #[test]
    fn above_the_knee_it_settles_on_the_ratios_own_line() {
        let knobs = GainComputer { threshold_db: -30.0, ratio: 4.0, knee_db: 6.0 };
        let curve = Feedback::new(knobs);
        let top = curve.knee().1;
        assert!((top + 18.0).abs() < 1e-4, "{top}");
        for x in [top, -10.0, 0.0, 12.0] {
            assert!((curve.solve(x, 0.0, 1.0) - knobs.gain_reduction(x)).abs() < 1e-3, "{x} dB");
        }
    }
}
