//! The trance gate's DSP, with no plugin types, so the tests can run it directly.
//!
//! The pattern is 16 steps per bar of four beats, so a step is a sixteenth note. Each step is
//! open or closed; the gain follows the pattern through a one-pole smoother, so a change of
//! step bends over `edge_ms` rather than jumping. See docs/adr/0001-trance-gate-design.md.

/// Steps in one bar.
pub const STEPS: usize = 16;

/// Beats (quarter notes) in one bar, in 4/4.
pub const BEATS_PER_BAR: f64 = 4.0;

/// The straight factory pattern: open on the first and third eighths of each beat's pulse, a
/// rhythm most trance gates start from.
pub const STRAIGHT: [bool; STEPS] = [
    true, false, true, false, true, false, true, false, true, false, true, false, true, false, true, false,
];

/// Which pattern step the song is on, from the song position in beats. Positions before the
/// bar line count from the bar's start, so a negative position still lands on a step.
pub fn step_at(pos_beats: f64) -> usize {
    let sixteenths = (pos_beats * (STEPS as f64 / BEATS_PER_BAR)).floor() as i64;
    sixteenths.rem_euclid(STEPS as i64) as usize
}

/// One gate for one channel: the gain the pattern asks for, smoothed.
#[derive(Clone, Copy, Debug)]
pub struct Gate {
    gain: f32,
    coeff: f32,
}

impl Gate {
    /// A gate at unity, with `edge_ms` as the time it takes to move most of the way to a new
    /// level (a one-pole smoother's time constant).
    pub fn new(sample_rate: f32, edge_ms: f32) -> Self {
        Self { gain: 1.0, coeff: coefficient(sample_rate, edge_ms) }
    }

    pub fn set_edge(&mut self, sample_rate: f32, edge_ms: f32) {
        self.coeff = coefficient(sample_rate, edge_ms);
    }

    pub fn reset(&mut self) {
        self.gain = 1.0;
    }

    /// The gain for one sample. `open` is the pattern's step; `depth` is 0 for no gating (exact
    /// unity, bit for bit) and 1 for full silence on closed steps.
    #[inline]
    pub fn next(&mut self, open: bool, depth: f32) -> f32 {
        let depth = depth.clamp(0.0, 1.0);
        let target = if open { 1.0 } else { 1.0 - depth };
        self.gain += (target - self.gain) * self.coeff;
        if self.gain.abs() < 1.0e-30 {
            self.gain = 0.0;
        }
        self.gain
    }
}

fn coefficient(sample_rate: f32, edge_ms: f32) -> f32 {
    let tau = (edge_ms.max(0.01) * 0.001 * sample_rate).max(1.0);
    1.0 - (-1.0 / tau).exp()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_is_a_sixteenth_note() {
        assert_eq!(step_at(0.0), 0);
        assert_eq!(step_at(0.25), 1);
        assert_eq!(step_at(0.99), 3);
        assert_eq!(step_at(1.0), 4);
        assert_eq!(step_at(4.0), 0, "the next bar starts at step 0");
        assert_eq!(step_at(-0.25), 15, "a position before the bar counts from its end");
    }

    #[test]
    fn zero_depth_is_exact_unity() {
        let mut gate = Gate::new(48_000.0, 3.0);
        for i in 0..10_000 {
            assert_eq!(gate.next(i % 3 == 0, 0.0), 1.0);
        }
    }

    #[test]
    fn full_depth_closes_the_gate_to_silence() {
        let mut gate = Gate::new(48_000.0, 1.0);
        let mut last = 1.0;
        for _ in 0..5_000 {
            last = gate.next(false, 1.0);
        }
        assert!(last < 1.0e-6, "closed gate settles to silence, got {last}");
    }

    #[test]
    fn edges_are_smooth_not_jumps() {
        let sr = 48_000.0;
        let mut gate = Gate::new(sr, 3.0);
        let mut worst = 0.0f32;
        let mut prev = 1.0f32;
        for n in 0..(sr as usize * 2) {
            let beat = n as f64 / sr as f64 * 2.0; // 120 BPM
            let open = STRAIGHT[step_at(beat)];
            let g = gate.next(open, 1.0);
            worst = worst.max((g - prev).abs());
            prev = g;
        }
        // A one-pole with a 3 ms time constant moves at most a few percent a sample across a step.
        assert!(worst < 0.05, "largest jump between samples was {worst}");
    }

    #[test]
    fn output_is_always_finite_and_in_range() {
        let mut gate = Gate::new(44_100.0, 0.01);
        for n in 0..100_000 {
            let g = gate.next(n % 7 < 3, (n % 11) as f32 / 10.0);
            assert!(g.is_finite() && (0.0..=1.0).contains(&g), "gain {g} at {n}");
        }
    }
}
