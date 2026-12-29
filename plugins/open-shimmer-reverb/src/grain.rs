//! The pitch shifter in the shimmer's loop (ADR 0002): two overlapping grains that read a delay
//! line faster than it's written. Each new grain starts where its waveform lines up with the one
//! it takes over from, so a held note comes out steady and in tune instead of warbling.
//!
//! Nothing here allocates after `new`.

use reverb_blocks::DelayLine;
use std::f32::consts::PI;

/// How long a grain lasts, in ms. A new one starts every half of it.
pub const GRAIN_MS: f32 = 80.0;
/// The largest upward ratio, two octaves.
pub const MAX_RATIO: f32 = 4.0;
/// How far a grain's start can move to line up, in ms: a period of the lowest note that gets here,
/// 150 Hz.
const SEARCH_MS: f32 = 6.7;
/// The points compared at each place a grain could start.
const POINTS: usize = 64;

#[derive(Clone, Copy, Debug, Default)]
struct Grain {
    /// How far back it reads now, in samples.
    delay: f32,
    ratio: f32,
    /// Its place in the window. At the window's end it's silent.
    age: usize,
}

/// Shifts one channel up.
pub struct Shifter {
    line: DelayLine,
    /// A raised cosine over a grain. Two of them half a grain apart always add up to 1.
    window: Vec<f32>,
    grains: [Grain; 2],
    /// The first grain's age at the start, so two shifters don't change grains together.
    offset: usize,
    search: usize,
    /// The search's step, in samples: 1 at 48 kHz, so the search costs the same at any rate.
    step: usize,
}

impl Shifter {
    /// `stagger` (0 to 1) is how far into its grains it starts. Allocates.
    pub fn new(sample_rate: f32, stagger: f32) -> Self {
        let half = (0.5 * GRAIN_MS * 0.001 * sample_rate).round().max(8.0) as usize;
        let length = 2 * half;
        let search = (SEARCH_MS * 0.001 * sample_rate).ceil() as usize;
        let longest = (MAX_RATIO - 1.0) * length as f32 + search as f32 + 8.0;
        let window = (0..length).map(|k| (PI * (k as f32 + 0.5) / length as f32).sin().powi(2)).collect();
        let offset = (stagger.clamp(0.0, 0.99) * half as f32) as usize;
        let step = (sample_rate / 48_000.0).round().max(1.0) as usize;
        let mut shifter = Self { line: DelayLine::new(longest as usize), window, grains: [Grain::default(); 2], offset, search, step };
        shifter.reset();
        shifter
    }

    /// Clears the memory, as if the input had always been silent.
    pub fn reset(&mut self) {
        self.line.reset();
        let half = self.window.len() / 2;
        // Both read silence until they are replaced, one at a time.
        self.grains = [self.offset, self.offset + half].map(|age| Grain { delay: self.line.max_delay(), ratio: 1.0, age });
    }

    /// Takes one sample in and gives one out, `ratio` times higher (1 to `MAX_RATIO`). A new ratio
    /// starts with the next grain.
    #[inline]
    pub fn process(&mut self, x: f32, ratio: f32) -> f32 {
        self.line.push(x);
        let mut out = 0.0;
        for i in 0..2 {
            if self.grains[i].age >= self.window.len() {
                self.grains[i] = self.start(ratio, self.grains[1 - i]);
            }
            let grain = &mut self.grains[i];
            out += self.window[grain.age] * self.line.read(grain.delay);
            grain.delay -= grain.ratio - 1.0;
            grain.age += 1;
        }
        out
    }

    /// A new grain at the place that best matches what `other` is about to play.
    fn start(&self, ratio: f32, other: Grain) -> Grain {
        let ratio = if ratio.is_finite() { ratio.clamp(1.0, MAX_RATIO) } else { 1.0 };
        // It ends just before it would need a sample that hasn't arrived.
        let nearest = (ratio - 1.0) * self.window.len() as f32 + 2.0;
        // Only what both have already heard can be compared.
        let span = ((nearest - 1.0) / ratio).min((other.delay - 1.0) / other.ratio).max(0.0);
        let every = span / POINTS as f32;
        let mut target = [0.0; POINTS];
        for (j, t) in target.iter_mut().enumerate() {
            *t = self.line.tap((other.delay - j as f32 * every * other.ratio).round().max(0.0) as usize);
        }
        let (mut best, mut best_score) = (0, 0.0);
        for shift in (0..self.search).step_by(self.step) {
            let (mut match_, mut energy) = (0.0, 1e-20);
            for (j, t) in target.iter().enumerate() {
                let x = self.line.tap((nearest + shift as f32 - j as f32 * every * ratio).round().max(0.0) as usize);
                match_ += x * t;
                energy += x * x;
            }
            // The correlation, squared to save a square root. Out of phase is never a match.
            let score = match_ * match_.max(0.0) / energy;
            if score > best_score {
                (best, best_score) = (shift, score);
            }
        }
        Grain { delay: nearest + best as f32, ratio, age: 0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reverb_blocks::measure::{level_at, peak_hz, sine};

    #[test]
    fn a_held_note_comes_out_in_tune_at_every_interval() {
        for sr in [44_100.0, 48_000.0, 96_000.0] {
            for ratio in [2.0, 2f32.powf(19.0 / 12.0), 4.0] {
                for hz in [196.0, 440.0, 1_318.5] {
                    let mut shifter = Shifter::new(sr, 0.0);
                    let out: Vec<f32> = sine(hz, 0.5, sr, 2.0).iter().map(|&x| shifter.process(x, ratio)).collect();
                    let settled = &out[out.len() / 2..];
                    let peak = peak_hz(settled, sr, hz * ratio);
                    let cents = 1200.0 * (peak / (hz * ratio)).log2();
                    assert!(cents.abs() < 5.0, "{hz} Hz times {ratio} at {sr}: {cents} cents out");
                    // Nearly all of it is at the new pitch: the grains don't warble.
                    let rms = (settled.iter().map(|y| y * y).sum::<f32>() / settled.len() as f32).sqrt();
                    let there = level_at(settled, sr, peak) / std::f32::consts::SQRT_2;
                    assert!(there > 0.9 * rms, "{hz} Hz times {ratio} at {sr}: {there} of {rms}");
                }
            }
        }
    }

    #[test]
    fn it_never_adds_energy_to_noise() {
        for ratio in [2.0, 3.0, 4.0] {
            let mut shifter = Shifter::new(48_000.0, 0.5);
            let noise = reverb_blocks::measure::noise(96_000, 5);
            let energy: f32 = noise.iter().map(|x| x * x).sum();
            let out: f32 = noise.iter().map(|&x| shifter.process(x, ratio).powi(2)).sum();
            assert!(out < energy, "{ratio}: {out} from {energy}");
        }
    }
}
