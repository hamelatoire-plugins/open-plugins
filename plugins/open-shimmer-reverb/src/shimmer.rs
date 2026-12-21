//! The shimmer engine. A placeholder for now: it passes the input through, so the skeleton
//! builds and its mix is bit-transparent. The loop (ADR 0001) comes next.

/// One channel's worth of state, allocated once in `new`, never in `process`.
pub struct Shimmer {
    sample_rate: f32,
}

impl Shimmer {
    pub fn new(sample_rate: f32) -> Self {
        Self { sample_rate }
    }

    pub fn reset(&mut self) {}

    /// The sample rate the engine was built for.
    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// One sample through the mix. With the placeholder the wet signal is the input itself,
    /// so the result is the input at any mix.
    pub fn process(&mut self, input: f32, mix: f32) -> f32 {
        if !input.is_finite() {
            return 0.0;
        }
        let wet = input;
        input * (1.0 - mix) + wet * mix
    }
}
