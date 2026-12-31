//! What the audio thread tells the window: the playing grains, and the level of what the buffer holds. Only
//! atomics are shared, so the audio thread never waits.

use crate::grains::{GranularDelay, Playing, MAX_DELAY_S, MAX_GRAINS, MAX_GRAIN_S, SPREAD_S};
use look::InOutPeaks;
use nice_plug::prelude::AtomicF32;
use std::sync::atomic::{fence, AtomicBool, AtomicU32, AtomicUsize, Ordering::*};

/// The length of one step of the buffer's picture.
pub const STEP_S: f32 = 0.005;
/// As far back as the window looks: past the furthest a grain starts.
pub const STEPS: usize = 600;
const _: () = assert!(STEPS as f32 * STEP_S > MAX_DELAY_S + SPREAD_S + MAX_GRAIN_S);
/// A few steps more, so the ones the window reads aren't written to meanwhile.
const RING: usize = STEPS + 40;
/// How often the window tries again when the grains change while it reads them.
const TRIES: usize = 4;

#[derive(Default)]
struct Slot {
    number: AtomicU32,
    age_s: AtomicF32,
    length_s: AtomicF32,
    fade_s: AtomicF32,
    delay_s: AtomicF32,
    rate: AtomicF32,
    pan: AtomicF32,
}

/// The playing grains, all from the same moment.
#[derive(Clone, Copy, Debug, Default)]
pub struct Grains {
    slots: [Playing; MAX_GRAINS],
    count: usize,
}

impl Grains {
    pub fn iter(&self) -> impl Iterator<Item = &Playing> {
        self.slots[..self.count].iter()
    }
}

pub struct Shared {
    pub levels: InOutPeaks,
    stereo: AtomicBool,
    /// Odd while the grains are being written. Without it a grain that moves to another slot, as the one
    /// before it ends, could show twice or not at all.
    version: AtomicU32,
    count: AtomicUsize,
    slots: [Slot; MAX_GRAINS],
    /// The peaks of the input and of the feedback in each step of the buffer.
    history: [[AtomicF32; 2]; RING],
    /// How many steps have been written.
    steps: AtomicUsize,
}

impl Default for Shared {
    fn default() -> Self {
        Self {
            levels: InOutPeaks::default(),
            stereo: AtomicBool::new(true),
            version: AtomicU32::new(0),
            count: AtomicUsize::new(0),
            slots: Default::default(),
            history: std::array::from_fn(|_| Default::default()),
            steps: AtomicUsize::new(0),
        }
    }
}

impl Shared {
    pub fn set_channels(&self, channels: usize) {
        self.levels.set_channels(channels);
        self.stereo.store(channels > 1, Relaxed);
    }

    /// Whether the grains are panned. On a mono track they aren't.
    pub fn is_stereo(&self) -> bool {
        self.stereo.load(Relaxed)
    }

    /// Forgets the buffer's picture, as the engine has its buffer.
    pub fn clear(&self) {
        self.history.iter().flatten().for_each(|peak| peak.store(0.0, Relaxed));
        self.write_grains([].into_iter());
    }

    /// Hands over the grains as they are at a block's end.
    pub fn tell(&self, engine: &GranularDelay) {
        self.write_grains(engine.playing());
    }

    /// Only the audio thread calls this, so there is one writer.
    fn write_grains(&self, grains: impl Iterator<Item = Playing>) {
        let version = self.version.load(Relaxed);
        self.version.store(version.wrapping_add(1), Relaxed);
        fence(Release);
        let mut count = 0;
        for (slot, grain) in self.slots.iter().zip(grains) {
            slot.number.store(grain.number, Relaxed);
            slot.age_s.store(grain.age_s, Relaxed);
            slot.length_s.store(grain.length_s, Relaxed);
            slot.fade_s.store(grain.fade_s, Relaxed);
            slot.delay_s.store(grain.delay_s, Relaxed);
            slot.rate.store(grain.rate, Relaxed);
            slot.pan.store(grain.pan, Relaxed);
            count += 1;
        }
        self.count.store(count, Relaxed);
        self.version.store(version.wrapping_add(2), Release);
    }

    /// The grains, or `None` if the audio thread was writing them each time, so the last ones still do.
    pub fn grains(&self) -> Option<Grains> {
        (0..TRIES).find_map(|_| {
            let before = self.version.load(Acquire);
            let grains = Grains {
                slots: self.slots.each_ref().map(|slot| Playing {
                    number: slot.number.load(Relaxed),
                    age_s: slot.age_s.load(Relaxed),
                    length_s: slot.length_s.load(Relaxed),
                    fade_s: slot.fade_s.load(Relaxed),
                    delay_s: slot.delay_s.load(Relaxed),
                    rate: slot.rate.load(Relaxed),
                    pan: slot.pan.load(Relaxed),
                }),
                count: self.count.load(Relaxed).min(MAX_GRAINS),
            };
            fence(Acquire);
            (before.is_multiple_of(2) && self.version.load(Relaxed) == before).then_some(grains)
        })
    }

    /// The input's and the feedback's peak in each of the last `steps` steps, the oldest first.
    pub fn history(&self, steps: usize) -> Vec<[f32; 2]> {
        let steps = steps.min(STEPS);
        // A whole ring ahead, so it can't go below zero before the first round is over.
        let next = self.steps.load(Acquire) % RING + RING;
        (next - steps..next).map(|step| self.history[step % RING].each_ref().map(|peak| peak.load(Relaxed))).collect()
    }
}

/// The audio thread's side of the buffer's picture: the peaks of the step it's in.
pub struct History {
    /// In samples.
    step: usize,
    since: usize,
    peaks: [f32; 2],
}

impl Default for History {
    fn default() -> Self {
        Self::new(48_000.0)
    }
}

impl History {
    /// For a sample rate in Hz.
    pub fn new(sample_rate: f32) -> Self {
        Self { step: ((STEP_S * sample_rate).round() as usize).max(1), since: 0, peaks: [0.0; 2] }
    }

    /// Takes the input's and the feedback's level in one sample, and hands over each step it finishes.
    #[inline]
    pub fn push(&mut self, shared: &Shared, written: [f32; 2]) {
        self.peaks = std::array::from_fn(|i| self.peaks[i].max(written[i]));
        self.since += 1;
        if self.since < self.step {
            return;
        }
        let steps = shared.steps.load(Relaxed);
        for (to, peak) in shared.history[steps % RING].iter().zip(self.peaks) {
            to.store(peak, Relaxed);
        }
        // Wraps where the ring does, however long it runs.
        shared.steps.store((steps + 1) % RING, Release);
        (self.since, self.peaks) = (0, [0.0; 2]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grains::Settings;

    const SR: f32 = 48_000.0;

    struct Rig {
        engine: GranularDelay,
        history: History,
        shared: Shared,
    }

    impl Rig {
        fn new() -> Self {
            Self { engine: GranularDelay::new(SR), history: History::new(SR), shared: Shared::default() }
        }

        fn play(&mut self, settings: &Settings, samples: usize, level: f32) {
            nice_assert_no_alloc::assert_no_alloc(|| {
                for _ in 0..samples {
                    self.engine.process(settings, &mut [level, -level]);
                    self.history.push(&self.shared, self.engine.written());
                }
                self.shared.tell(&self.engine);
            });
        }
    }

    #[test]
    fn the_window_sees_each_grains_place_pitch_and_size() {
        let mut rig = Rig::new();
        let settings = Settings { spread: 0.0, pitch_st: 12.0, grain_ms: 200.0, delay_s: 0.5, density_hz: 10.0, ..Settings::default() };
        // The first starts at once and the second 100 ms later.
        rig.play(&settings, 7_200, 0.0);
        let grains = rig.shared.grains().unwrap();
        let seen: Vec<_> = grains.iter().collect();
        assert_eq!(seen.len(), 2);
        for (i, (grain, age)) in seen.iter().zip([0.15, 0.05]).enumerate() {
            assert_eq!(grain.number, i as u32);
            assert!((grain.age_s - age).abs() < 1e-3 && (grain.length_s - 0.2).abs() < 1e-4, "{grain:?}");
            // An octave up it reads twice as fast, so it catches up with the input as it ages.
            assert!((grain.rate - 2.0).abs() < 1e-6 && (grain.delay_s - (0.5 - age)).abs() < 2e-3, "{grain:?}");
        }
        assert_eq!((seen[0].level(0.0), seen[0].level(0.1)), (0.0, 1.0));
        rig.shared.clear();
        assert_eq!(rig.shared.grains().unwrap().iter().count(), 0);
    }

    #[test]
    fn the_buffers_picture_tells_the_input_from_the_feedback() {
        let mut rig = Rig::new();
        let settings = Settings { spread: 0.0, feedback: 0.9, ..Settings::default() };
        // A click, then silence: 0.25 s later it's fed back.
        rig.play(&settings, 480, 0.5);
        rig.play(&settings, 28_800, 0.0);
        let history = rig.shared.history(122);
        assert_eq!(history.len(), 122);
        assert_eq!([history[0], history[1], history[3]], [[0.5, 0.0], [0.5, 0.0], [0.0, 0.0]]);
        let loudest = (0..history.len()).max_by(|&a, &b| history[a][1].total_cmp(&history[b][1])).unwrap();
        assert!((48..56).contains(&loudest) && history[loudest][1] > 0.1, "step {loudest}: {:?}", history[loudest]);
    }

    #[test]
    fn grains_that_are_being_written_are_not_read() {
        let shared = Shared::default();
        shared.version.store(3, Relaxed);
        assert!(shared.grains().is_none());
        shared.version.store(4, Relaxed);
        assert!(shared.grains().is_some());
    }
}
