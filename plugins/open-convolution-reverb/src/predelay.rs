//! Pre-delay: a delay line in front of the convolution. Nothing here allocates after `new`.

use convolution::engine::MAX_CHANNELS;

/// The longest pre-delay, in ms.
pub const MAX_PREDELAY_MS: f32 = 250.0;

/// Delays each channel by a whole number of samples. A new delay fades in beside the old one, so
/// turning the knob neither clicks nor bends the pitch.
pub struct PreDelay {
    lines: [Vec<f32>; MAX_CHANNELS],
    write: usize,
    /// The delay heard, and the one fading in, in samples. `None` until the first `advance`, which
    /// starts at its delay.
    now: Option<usize>,
    next: usize,
    /// How far the fade is, from 0 (at rest) to 1.
    fade: f32,
    step: f32,
}

impl PreDelay {
    /// Room for [`MAX_PREDELAY_MS`]. A change fades over `fade_len` samples.
    pub fn new(sample_rate: f32, fade_len: usize) -> Self {
        let len = (MAX_PREDELAY_MS / 1000.0 * sample_rate).ceil() as usize + 1;
        Self { lines: std::array::from_fn(|_| vec![0.0; len]), write: 0, now: None, next: 0, fade: 0.0, step: 1.0 / fade_len.max(1) as f32 }
    }

    /// Clears the sound held.
    pub fn reset(&mut self) {
        for line in &mut self.lines {
            line.fill(0.0);
        }
        self.now = None;
        self.fade = 0.0;
    }

    /// Moves one sample on, heading for a delay of `delay` samples. Then `process` each channel once.
    #[inline]
    pub fn advance(&mut self, delay: usize) {
        self.write = (self.write + 1) % self.lines[0].len();
        if self.fade > 0.0 {
            self.fade += self.step;
            if self.fade >= 1.0 {
                self.now = Some(self.next);
                self.fade = 0.0;
            }
        }
        if self.fade == 0.0 && *self.now.get_or_insert(delay) != delay {
            self.next = delay;
            self.fade = self.step;
        }
    }

    /// Takes one sample of `channel` and returns the delayed one.
    #[inline]
    pub fn process(&mut self, channel: usize, x: f32) -> f32 {
        let write = self.write;
        let line = &mut self.lines[channel.min(MAX_CHANNELS - 1)];
        line[write] = x;
        let len = line.len();
        let read = |delay: usize| line[(write + len - delay.min(len - 1)) % len];
        let now = read(self.now.unwrap_or(0));
        if self.fade > 0.0 {
            now + (read(self.next) - now) * self.fade
        } else {
            now
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delays_by_its_samples_and_not_at_all_at_zero() {
        for delay in [0, 1, 960, 12_000] {
            let mut line = PreDelay::new(48_000.0, 100);
            let out: Vec<f32> = (0..13_000)
                .map(|i| {
                    line.advance(delay);
                    line.process(0, if i == 10 { 1.0 } else { 0.0 })
                })
                .collect();
            assert_eq!(out.iter().position(|&x| x == 1.0), Some(10 + delay));
        }
    }

    #[test]
    fn a_new_delay_fades_in_without_a_click() {
        let mut line = PreDelay::new(48_000.0, 1_440);
        let mut last = 0.0;
        for i in 0..20_000 {
            line.advance(if i < 10_000 { 0 } else { 5_000 });
            let y = line.process(0, (std::f32::consts::TAU * 50.0 * i as f32 / 48_000.0).sin());
            // The sine moves 0.0066 a sample, and the fade between its two ends 0.0014.
            assert!((y - last).abs() < 0.0085, "a jump of {} at {i}", (y - last).abs());
            last = y;
        }
    }
}
