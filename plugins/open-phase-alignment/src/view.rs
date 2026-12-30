//! What the audio thread tells the window: both channels before and after, how well they line up, and how
//! Auto is getting on. Only atomics are shared, so neither thread waits for the other. The window may see a few
//! points of a newer moment, at the far end of what it reads.

use crate::alignment::{Miss, Search};
use nice_plug::prelude::AtomicF32;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// The points of each signal that are kept, and about how many a second has, so 85 ms.
const POINTS: usize = 1_024;
const POINTS_PER_SECOND: f32 = 12_000.0;
/// The points the window draws, about 40 ms: two cycles of a bass's open A, and enough to see a delay of 10.
pub const SHOWN: usize = 480;
/// How far back the window looks for a place to start, so the picture holds still.
const SEARCHED: usize = 400;

/// How fast the readings follow, in seconds: soon enough to turn a knob by, and over many cycles of a low note.
const AVERAGE_SECONDS: f32 = 0.3;
/// A channel under this mean square, -70 dB, is silent.
const SILENT: f32 = 1e-7;

/// How two channels add up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Together {
    /// -1 for upside down, 1 for in step.
    pub correlation: f32,
    /// What their sum loses against the same two in step, in dB: 0 or less.
    pub loss_db: f32,
}

/// The averages of A squared, B squared and their product.
type Sums = [f32; 3];

/// How they add up, or `None` when either is silent.
fn together([a, b, ab]: Sums) -> Option<Together> {
    if a < SILENT || b < SILENT {
        return None;
    }
    let level = (a * b).sqrt();
    let sum = ((a + b + 2.0 * ab) / (a + b + 2.0 * level)).clamp(1e-6, 1.0);
    Some(Together { correlation: (ab / level).clamp(-1.0, 1.0), loss_db: 10.0 * sum.log10() })
}

/// Why Auto has nothing yet, or how far it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Listening {
    /// How much of the second it needs it has, from 0 to 1. 0 while it waits for sound.
    pub progress: f32,
    pub miss: Option<Miss>,
}

pub struct Shared {
    /// A and B before, then A and B after, as a ring, and the point written next.
    points: [[AtomicF32; POINTS]; 4],
    next: AtomicUsize,
    /// How long the points the window draws last, in ms.
    shown_ms: AtomicF32,
    /// The averages before and after.
    sums: [[AtomicF32; 3]; 2],
    /// How far B is held back behind A, in ms, and whether it's inverted, as they're used now.
    held_back_ms: AtomicF32,
    inverted: AtomicBool,
    progress: AtomicF32,
    /// What Auto last missed by: NaN for nothing, -1 for too quiet, else the best correlation.
    miss: AtomicF32,
    /// The correlation of what Auto found, or NaN when it isn't known.
    matched: AtomicF32,
}

impl Default for Shared {
    fn default() -> Self {
        Self {
            points: std::array::from_fn(|_| std::array::from_fn(|_| AtomicF32::new(0.0))),
            next: AtomicUsize::new(0),
            shown_ms: AtomicF32::new(40.0),
            sums: Default::default(),
            held_back_ms: AtomicF32::new(0.0),
            inverted: AtomicBool::new(false),
            progress: AtomicF32::new(0.0),
            miss: AtomicF32::new(f32::NAN),
            matched: AtomicF32::new(f32::NAN),
        }
    }
}

impl Shared {
    /// How well the two matched where Auto found them, from -1 to 1. `None` for a result that was saved.
    pub fn set_match(&self, correlation: Option<f32>) {
        self.matched.store(correlation.unwrap_or(f32::NAN), Ordering::Relaxed);
    }

    pub fn matched(&self) -> Option<f32> {
        Some(self.matched.load(Ordering::Relaxed)).filter(|x| !x.is_nan())
    }

    pub fn listening(&self) -> Listening {
        let miss = self.miss.load(Ordering::Relaxed);
        let miss = (!miss.is_nan()).then_some(if miss < 0.0 { Miss::Quiet } else { Miss::Unlike(miss) });
        Listening { progress: self.progress.load(Ordering::Relaxed), miss }
    }

    /// How far B is held back behind A in ms, or A behind B when it's negative, and whether B is inverted.
    pub fn in_use(&self) -> (f32, bool) {
        (self.held_back_ms.load(Ordering::Relaxed), self.inverted.load(Ordering::Relaxed))
    }

    pub fn shown_ms(&self) -> f32 {
        self.shown_ms.load(Ordering::Relaxed)
    }

    /// How the two add up before and after.
    pub fn together(&self) -> [Option<Together>; 2] {
        self.sums.each_ref().map(|sums| together(sums.each_ref().map(|sum| sum.load(Ordering::Relaxed))))
    }

    /// A and B before, then after: the same [`SHOWN`] points of each, starting where A comes out rising through zero.
    pub fn picture(&self) -> [Vec<f32>; 4] {
        let next = self.next.load(Ordering::Acquire);
        let point = |signal: usize, back: usize| self.points[signal][(next + POINTS - back) % POINTS].load(Ordering::Relaxed);
        // From the newest point to older ones, so the height of a cycle is known once its start is reached.
        // The highest cycle wins, so the start of an overtone's doesn't.
        let (mut start, mut best, mut height) = (SHOWN, 0.0f32, 0.0f32);
        for back in 1..SHOWN + SEARCHED {
            let (now, before) = (point(2, back), point(2, back + 1));
            height = height.max(now);
            if before <= 0.0 && now > 0.0 {
                if back >= SHOWN && height > best * 1.1 {
                    (start, best) = (back, height);
                }
                height = 0.0;
            }
        }
        std::array::from_fn(|signal| (0..SHOWN).map(|i| point(signal, start - i)).collect())
    }
}

/// The audio thread's side.
pub struct Watch {
    /// The samples in a point, those so far, and their sums.
    step: usize,
    taken: usize,
    sum: [f32; 4],
    averages: [Sums; 2],
    follow: f32,
    shown_ms: f32,
}

impl Watch {
    pub fn new(sample_rate: f32) -> Self {
        let step = ((sample_rate / POINTS_PER_SECOND).round() as usize).max(1);
        Self {
            step,
            shown_ms: (SHOWN * step) as f32 * 1000.0 / sample_rate,
            taken: 0,
            sum: [0.0; 4],
            averages: [[0.0; 3]; 2],
            follow: 1.0 / (AVERAGE_SECONDS * sample_rate).max(1.0),
        }
    }

    /// Takes in one sample of A and B, before and after.
    #[inline]
    pub fn hear(&mut self, shared: &Shared, before: [f32; 2], after: [f32; 2]) {
        for (averages, [a, b]) in self.averages.iter_mut().zip([before, after]) {
            for (average, x) in averages.iter_mut().zip([a * a, b * b, a * b]) {
                *average += (x - *average) * self.follow;
            }
        }
        for (sum, x) in self.sum.iter_mut().zip(before.into_iter().chain(after)) {
            *sum += x;
        }
        self.taken += 1;
        if self.taken >= self.step {
            let next = shared.next.load(Ordering::Relaxed) % POINTS;
            for (points, sum) in shared.points.iter().zip(&mut self.sum) {
                points[next].store(*sum / self.taken as f32, Ordering::Relaxed);
                *sum = 0.0;
            }
            shared.next.store((next + 1) % POINTS, Ordering::Release);
            self.taken = 0;
        }
    }

    /// Hands over the rest, once a block.
    pub fn tell(&mut self, shared: &Shared, held_back_ms: f32, inverted: bool, search: &Search) {
        for (to, averages) in shared.sums.iter().zip(&mut self.averages) {
            for (to, average) in to.iter().zip(averages) {
                // Silence decays to nothing, never to denormals. This also keeps out what isn't a number.
                if !average.is_finite() || average.abs() < 1e-20 {
                    *average = 0.0;
                }
                to.store(*average, Ordering::Relaxed);
            }
        }
        shared.shown_ms.store(self.shown_ms, Ordering::Relaxed);
        shared.held_back_ms.store(held_back_ms, Ordering::Relaxed);
        shared.inverted.store(inverted, Ordering::Relaxed);
        shared.progress.store(search.progress(), Ordering::Relaxed);
        let miss = match search.miss() {
            None => f32::NAN,
            Some(Miss::Quiet) => -1.0,
            Some(Miss::Unlike(best)) => best,
        };
        shared.miss.store(miss, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    const SR: f32 = 48_000.0;

    fn note(i: f32) -> f32 {
        (TAU * 55.0 * i / SR).sin() + 0.5 * (TAU * 110.0 * i / SR).sin()
    }

    /// Two seconds of a note, with B `late` samples behind before, and lined up after.
    fn play(late: f32, level: f32) -> Shared {
        let (shared, mut watch, search) = (Shared::default(), Watch::new(SR), Search::new(480, SR));
        nice_assert_no_alloc::assert_no_alloc(|| {
            for i in 0..96_000 {
                let (a, b) = (note(i as f32), level * note(i as f32 - late));
                watch.hear(&shared, [a, b], [a, level * a]);
            }
            watch.tell(&shared, 0.0, false, &search);
        });
        shared
    }

    #[test]
    fn the_readings_say_how_the_two_add_up() {
        let [before, after] = play(436.4, 0.3).together().map(Option::unwrap);
        // Half a cycle at 55 Hz is a whole one at 110, which has a fifth of the energy.
        assert!((before.correlation + 0.6).abs() < 0.02, "{before:?}");
        assert!(before.loss_db < -2.0);
        assert!(after.correlation > 0.999 && after.loss_db > -0.01, "{after:?}");
        assert_eq!(play(0.0, 0.0).together(), [None, None]);
    }

    #[test]
    fn two_equal_ones_upside_down_lose_everything() {
        let lost = together([0.5, 0.5, -0.5]).unwrap();
        assert_eq!((lost.correlation, lost.loss_db), (-1.0, -60.0));
        // A quarter of a cycle apart, their sum is 3 dB under.
        assert!((together([0.5, 0.5, 0.0]).unwrap().loss_db + 3.01).abs() < 0.01);
    }

    #[test]
    fn the_picture_starts_where_a_rises_and_shows_b_as_late_as_it_is() {
        let [a, b, a_after, b_after] = play(48.0, 1.0).picture();
        assert_eq!(a, a_after);
        assert_eq!(a_after, b_after);
        assert!(a[0].abs() < 0.1 && a[10] > 0.3, "{:?}", &a[..10]);
        // 48 samples are 12 points.
        assert!((12..SHOWN).all(|i| (b[i] - a[i - 12]).abs() < 1e-3));
    }
}
