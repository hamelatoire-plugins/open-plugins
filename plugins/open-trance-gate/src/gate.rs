//! The trance gate's patterns and its gain.
//!
//! A pattern is a row of steps, each open or closed, that repeats from the start of every bar. The gain
//! follows it through a one-pole smoother, so a change of step bends over `edge_ms` rather than
//! jumping. See docs/adr/0001-trance-gate-design.md.

use nice_plug::prelude::Enum;

/// The built-in patterns.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pattern {
    /// Eighth notes, each open for a sixteenth.
    #[id = "straight"]
    #[name = "Straight"]
    Straight,
    /// Notes of three sixteenths across the beat, brought back into line by two eighths.
    #[id = "dotted"]
    #[name = "Dotted"]
    Dotted,
    /// Three notes a beat.
    #[id = "triplet"]
    #[name = "Triplet"]
    Triplet,
    /// Eighth notes with every second one late, on the triplet.
    #[id = "swing"]
    #[name = "Swing"]
    Swing,
    /// Closed on the beat and open after it.
    #[id = "offbeat"]
    #[name = "Offbeat"]
    Offbeat,
    /// An eighth, then two sixteenths.
    #[id = "gallop"]
    #[name = "Gallop"]
    Gallop,
}

impl Pattern {
    /// The steps in one beat, and which steps are open.
    pub fn steps(self) -> (usize, &'static [bool]) {
        const X: bool = true;
        const O: bool = false;
        match self {
            Self::Straight => (4, &[X, O]),
            Self::Dotted => (4, &[X, X, O, X, X, O, X, X, O, X, X, O, X, O, X, O]),
            Self::Triplet => (6, &[X, O]),
            Self::Swing => (6, &[X, X, O, O, X, O]),
            Self::Offbeat => (4, &[O, O, X, X]),
            Self::Gallop => (8, &[X, X, X, O, X, O, X, O]),
        }
    }

    /// Whether the gate is open `bar_beat` beats into the bar.
    #[inline]
    pub fn is_open(self, bar_beat: f64) -> bool {
        let (per_beat, steps) = self.steps();
        let step = (bar_beat * per_beat as f64) as usize % steps.len();
        steps[step]
    }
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

    /// The gain it's at now.
    pub fn gain(&self) -> f32 {
        self.gain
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

    /// The pattern over a 4/4 bar, one character a step: `x` open, `.` closed.
    fn drawn(pattern: Pattern, per_beat: usize) -> String {
        (0..4 * per_beat).map(|i| if pattern.is_open((i as f64 + 0.5) / per_beat as f64) { 'x' } else { '.' }).collect()
    }

    #[test]
    fn each_pattern_opens_where_it_should() {
        assert_eq!(drawn(Pattern::Straight, 4), "x.x.x.x.x.x.x.x.");
        assert_eq!(drawn(Pattern::Dotted, 4), "xx.xx.xx.xx.x.x.");
        assert_eq!(drawn(Pattern::Triplet, 6), "x.x.x.".repeat(4));
        assert_eq!(drawn(Pattern::Swing, 6), "xx..x.".repeat(4));
        assert_eq!(drawn(Pattern::Offbeat, 4), "..xx".repeat(4));
        assert_eq!(drawn(Pattern::Gallop, 8), "xxx.x.x.".repeat(4));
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
            let open = Pattern::Straight.is_open(beat);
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
