//! What the audio thread tells the window: the sound it has just heard, and the loop it holds. Only
//! atomics are shared, so neither thread waits for the other. The window may see half of a new loop
//! for one frame.

use crate::freeze::{Freeze, FREEZE_SECONDS};
use look::InOutPeaks;
use nice_plug::prelude::AtomicF32;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// The steps a waveform is drawn in.
pub const STEPS: usize = 512;

/// A waveform: the lowest and the highest sample of each step.
pub struct Wave([(AtomicF32, AtomicF32); STEPS]);

impl Default for Wave {
    fn default() -> Self {
        Self(std::array::from_fn(|_| Default::default()))
    }
}

impl Wave {
    fn set(&self, step: usize, (low, high): (f32, f32)) {
        if let Some(at) = self.0.get(step) {
            at.0.store(low, Ordering::Relaxed);
            at.1.store(high, Ordering::Relaxed);
        }
    }

    /// Every step, starting from `first` and coming round to it.
    pub fn from(&self, first: usize) -> Vec<(f32, f32)> {
        let at = |i: usize| &self.0[(first + i) % STEPS];
        (0..STEPS).map(|i| (at(i).0.load(Ordering::Relaxed), at(i).1.load(Ordering::Relaxed))).collect()
    }
}

#[derive(Default)]
pub struct Shared {
    pub levels: InOutPeaks,
    /// The last quarter of a second heard, as a ring, and the step it writes next.
    pub heard: Wave,
    pub next: AtomicUsize,
    pub holding: AtomicBool,
    /// The held loop, its length in seconds and its note in Hz.
    pub held: Wave,
    pub loop_seconds: AtomicF32,
    pub note_hz: AtomicF32,
    /// Where in the loop the held sound and the octave layer are, 0 to 1.
    pub position: AtomicF32,
    pub octave_position: AtomicF32,
    /// How far the held sound has swelled in, 0 to 1.
    pub swelled: AtomicF32,
}

/// The audio thread's side.
#[derive(Default)]
pub struct Watch {
    sample_rate: f32,
    /// The samples in a step of what's heard, and how many of this one's have come.
    step_samples: usize,
    count: usize,
    range: Option<(f32, f32)>,
    /// The loop the window has.
    told: Option<u32>,
}

impl Watch {
    pub fn new(sample_rate: f32) -> Self {
        let step_samples = ((FREEZE_SECONDS * sample_rate / STEPS as f32).round() as usize).max(1);
        Self { sample_rate, step_samples, ..Self::default() }
    }

    /// Takes in one sample of the first channel's input.
    #[inline]
    pub fn hear(&mut self, shared: &Shared, x: f32) {
        self.range = Some(widen(self.range, x));
        self.count += 1;
        if self.count >= self.step_samples {
            let step = shared.next.load(Ordering::Relaxed) % STEPS;
            shared.heard.set(step, self.range.take().unwrap_or_default());
            shared.next.store((step + 1) % STEPS, Ordering::Release);
            self.count = 0;
        }
    }

    /// Tells the window what the freeze is doing, once a block, and draws a new loop for it.
    pub fn tell(&mut self, shared: &Shared, engine: &Freeze) {
        shared.holding.store(engine.holding(), Ordering::Relaxed);
        shared.swelled.store(engine.swelled(), Ordering::Relaxed);
        let (position, octave) = engine.positions();
        shared.position.store(position, Ordering::Relaxed);
        shared.octave_position.store(octave, Ordering::Relaxed);
        let (length, period) = engine.loop_samples();
        if self.told == Some(engine.taken()) || length <= 0.0 {
            return;
        }
        self.told = Some(engine.taken());
        shared.loop_seconds.store(length / self.sample_rate, Ordering::Relaxed);
        shared.note_hz.store(self.sample_rate / period, Ordering::Relaxed);
        let each = (length as usize / STEPS).max(1);
        for step in 0..STEPS {
            let position = |i: usize| (step as f32 + i as f32 / each as f32) / STEPS as f32;
            let range = (0..=each).fold(None, |range, i| Some(widen(range, engine.held(position(i)))));
            shared.held.set(step, range.unwrap_or_default());
        }
    }

    /// The window has closed: it needs the loop again when it opens.
    pub fn forget(&mut self) {
        self.told = None;
    }
}

fn widen(range: Option<(f32, f32)>, x: f32) -> (f32, f32) {
    range.map_or((x, x), |(low, high)| (low.min(x), high.max(x)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::freeze::Settings;

    const SR: f32 = 48_000.0;

    /// Plays a sine and then freezes it, telling the window every 64 samples.
    fn freeze(hz: f32, seconds: f32) -> (Freeze, Watch, Shared) {
        let (mut engine, mut watch, shared) = (Freeze::new(SR), Watch::new(SR), Shared::default());
        for i in 0..(seconds * SR) as usize {
            let x = 0.5 * (std::f32::consts::TAU * hz * i as f32 / SR).sin();
            watch.hear(&shared, x);
            engine.process(&mut [x; 2], 2);
        }
        engine.set(&Settings { on: true, ..Settings::default() });
        (engine, watch, shared)
    }

    #[test]
    fn the_window_sees_the_loop_and_its_note() {
        let (engine, mut watch, shared) = freeze(55.0, 1.0);
        watch.tell(&shared, &engine);
        assert!(shared.holding.load(Ordering::Relaxed));
        assert!((shared.note_hz.load(Ordering::Relaxed) - 55.0).abs() < 0.2);
        // Fourteen whole periods are the first to be over a quarter of a second.
        assert!((shared.loop_seconds.load(Ordering::Relaxed) - 14.0 / 55.0).abs() < 1e-3);
        for wave in [&shared.held, &shared.heard] {
            let (low, high) = wave.from(0).into_iter().fold((0.0f32, 0.0f32), |(l, h), (low, high)| (l.min(low), h.max(high)));
            assert!((low + 0.5).abs() < 0.01 && (high - 0.5).abs() < 0.01, "{low} to {high}");
        }
    }

    #[test]
    fn a_window_that_opens_again_gets_the_loop_again() {
        let (engine, mut watch, shared) = freeze(110.0, 0.6);
        watch.tell(&shared, &engine);
        shared.note_hz.store(0.0, Ordering::Relaxed);
        watch.tell(&shared, &engine);
        assert_eq!(shared.note_hz.load(Ordering::Relaxed), 0.0, "the same loop was told twice");
        watch.forget();
        watch.tell(&shared, &engine);
        assert!(shared.note_hz.load(Ordering::Relaxed) > 100.0);
    }

    #[test]
    fn telling_the_window_never_allocates() {
        let (engine, mut watch, shared) = freeze(110.0, 0.6);
        nice_assert_no_alloc::assert_no_alloc(|| {
            watch.tell(&shared, &engine);
            (0..1_000).for_each(|i| watch.hear(&shared, i as f32 * 0.001));
        });
    }
}
