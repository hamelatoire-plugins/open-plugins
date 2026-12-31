//! The slicer (ADR 0002): each eighth note of the bar can play an earlier eighth of the same bar.
//!
//! It only looks back, so it adds no latency: a slice is a delay of a whole number of eighths, held
//! until the next slice. A change of delay crossfades over [`FADE_MS`], and one that comes during a
//! crossfade waits for its end, so nothing jumps. The buffer is allocated in [`Slicer::new`] and
//! nothing here allocates after it.

use crate::song::Place;
use nice_plug::prelude::Enum;

/// A slice's length, in beats: an eighth note.
pub const SLICE_BEATS: f64 = 0.5;
/// Slices in an order, which is a 4/4 bar.
pub const SLICES: usize = 8;
/// The longest delay the buffer holds: seven eighths at 40 BPM is 5.25 seconds.
pub const MAX_SECONDS: f32 = 5.5;
/// The crossfade between two slices.
pub const FADE_MS: f32 = 3.0;
const MAX_CHANNELS: usize = 2;

/// Which slice of the bar plays in each one's place.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    #[id = "off"]
    #[name = "Off"]
    Off,
    /// Each beat's first eighth twice.
    #[id = "repeat"]
    #[name = "Repeat"]
    Repeat,
    /// Each odd beat twice.
    #[id = "double"]
    #[name = "Double"]
    Double,
    #[id = "shuffle"]
    #[name = "Shuffle"]
    Shuffle,
    /// The first half of the bar, then its slices from last to first.
    #[id = "turn_back"]
    #[name = "Turn back"]
    TurnBack,
}

impl Order {
    /// The slice each one plays. None can be later than its own place: it hasn't been heard yet.
    pub const fn slices(self) -> [usize; SLICES] {
        match self {
            Self::Off => [0, 1, 2, 3, 4, 5, 6, 7],
            Self::Repeat => [0, 0, 2, 2, 4, 4, 6, 6],
            Self::Double => [0, 1, 0, 1, 4, 5, 4, 5],
            Self::Shuffle => [0, 1, 1, 0, 2, 4, 3, 5],
            Self::TurnBack => [0, 1, 2, 3, 3, 2, 1, 0],
        }
    }

    /// How many slices back the bar's slice `n` looks.
    pub fn back(self, n: usize) -> usize {
        let n = n % SLICES;
        n.saturating_sub(self.slices()[n])
    }
}

pub struct Slicer {
    ring: [Vec<f32>; MAX_CHANNELS],
    write: usize,
    /// How many samples have been recorded since the song last started or jumped, up to the ring's length.
    heard: usize,
    /// The slice and the order that `wanted` was worked out for.
    playing: Option<(usize, Order)>,
    /// The delay to move to, in samples, once no crossfade is running.
    wanted: usize,
    /// The order last played, and a bit for each of the bar's slices that had to pass the live sound
    /// the last time it came round. Only the window reads it.
    missed: (Order, u32),
    delay: usize,
    /// The delay a crossfade comes from, and how many samples of it are left.
    from: usize,
    fade_left: usize,
    fade_len: usize,
}

impl Slicer {
    pub fn new(sample_rate: f32) -> Self {
        let len = (sample_rate * MAX_SECONDS).ceil() as usize + 1;
        Self {
            ring: std::array::from_fn(|_| vec![0.0; len]),
            write: 0,
            heard: 0,
            playing: None,
            wanted: 0,
            missed: (Order::Off, 0),
            delay: 0,
            from: 0,
            fade_left: 0,
            fade_len: ((sample_rate * FADE_MS * 0.001) as usize).max(1),
        }
    }

    pub fn reset(&mut self) {
        for channel in &mut self.ring {
            channel.fill(0.0);
        }
        (self.write, self.heard, self.playing) = (0, 0, None);
        self.missed = (Order::Off, 0);
        (self.wanted, self.delay, self.from, self.fade_left) = (0, 0, 0, 0);
    }

    /// The bar's slices that passed the live sound the last time they came round, though the order has an
    /// earlier one there. One bit each, for the first 32.
    pub fn missed(&self) -> u32 {
        self.missed.1
    }

    /// Plays one sample of each channel, in place. `place` is `None` while the host is stopped, when the
    /// sound passes. With the order off, the sound passes bit for bit once the last crossfade is over.
    #[inline]
    pub fn process(&mut self, place: Option<Place>, beats_per_sample: f64, order: Order, frame: &mut [f32]) {
        match place {
            Some(place) => {
                if place.jumped {
                    self.heard = 0;
                    self.playing = None;
                }
                let slice = (place.bar_beat / SLICE_BEATS) as usize;
                if self.playing != Some((slice, order)) {
                    self.playing = Some((slice, order));
                    let delay = (order.back(slice) as f64 * SLICE_BEATS / beats_per_sample).round() as usize;
                    // What wasn't heard, or no longer fits, can't be played: the sound passes instead.
                    self.wanted = if delay <= self.heard && delay < self.ring[0].len() { delay } else { 0 };
                    if self.missed.0 != order {
                        self.missed = (order, 0);
                    }
                    let bit = 1u32.checked_shl(slice as u32).unwrap_or(0);
                    self.missed.1 = if delay > 0 && self.wanted == 0 { self.missed.1 | bit } else { self.missed.1 & !bit };
                }
            }
            None => (self.heard, self.playing, self.wanted) = (0, None, 0),
        }
        if self.fade_left == 0 && self.wanted != self.delay {
            (self.from, self.delay, self.fade_left) = (self.delay, self.wanted, self.fade_len);
        }

        let len = self.ring[0].len();
        let behind = |delay: usize| (self.write + len - delay) % len;
        let (to, from) = (behind(self.delay), behind(self.from));
        let left = self.fade_left as f32 / self.fade_len as f32;
        for (sample, ring) in frame.iter_mut().zip(&mut self.ring) {
            ring[self.write] = *sample;
            *sample = ring[to];
            if self.fade_left > 0 {
                *sample += (ring[from] - ring[to]) * left;
            }
        }
        self.fade_left = self.fade_left.saturating_sub(1);
        self.write = (self.write + 1) % len;
        self.heard = (self.heard + 1).min(len);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_order_plays_a_slice_before_it_is_heard() {
        for order in [Order::Off, Order::Repeat, Order::Double, Order::Shuffle, Order::TurnBack] {
            for (place, slice) in order.slices().into_iter().enumerate() {
                assert!(slice <= place, "{order:?} plays slice {slice} in place {place}");
            }
        }
    }

    #[test]
    fn the_buffer_holds_the_longest_look_back_at_40_bpm() {
        let most = (0..SLICES).map(|n| Order::TurnBack.back(n)).max().unwrap();
        assert_eq!(most, 7);
        assert!(most as f64 * SLICE_BEATS * 60.0 / 40.0 < MAX_SECONDS as f64);
    }
}
