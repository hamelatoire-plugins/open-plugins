//! What runs on the audio thread: where each sample is in the song, and the ring that hands the
//! samples to the window. Nothing here locks, and nothing allocates after construction.

use nice_plug::prelude::Transport;
use std::sync::atomic::{AtomicU64, Ordering};

/// For a host that gives no tempo, in BPM.
const DEFAULT_TEMPO: f64 = 120.0;
/// How close to a loop's end, in samples, a sample already belongs to its start. Hosts round.
const LOOP_ROUNDING: f64 = 1e-3;

/// One sample of both signals, and where it is in the song.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    /// The track and the sidechain, as gains.
    pub signals: [f32; 2],
    /// In quarter notes from the start of the song.
    pub beat: f64,
}

/// Hands frames from the audio thread, its only writer, to the window, its only reader.
pub struct Ring {
    /// The track in the upper half and the sidechain in the lower, so they can't come apart.
    signals: Box<[AtomicU64]>,
    beats: Box<[AtomicU64]>,
    written: AtomicU64,
}

impl Ring {
    pub fn new(frames: usize) -> Self {
        let zeros = || (0..frames).map(|_| AtomicU64::new(0)).collect();
        Self { signals: zeros(), beats: zeros(), written: AtomicU64::new(0) }
    }

    /// Adds a frame. Only one thread may write.
    pub fn push(&self, frame: Frame) {
        let n = self.written.load(Ordering::Relaxed);
        let at = (n % self.signals.len() as u64) as usize;
        let [track, sidechain] = frame.signals.map(|x| x.to_bits() as u64);
        self.signals[at].store(track << 32 | sidechain, Ordering::Relaxed);
        self.beats[at].store(frame.beat.to_bits(), Ordering::Relaxed);
        self.written.store(n + 1, Ordering::Release);
    }

    /// How many frames were ever written.
    pub fn written(&self) -> u64 {
        self.written.load(Ordering::Acquire)
    }

    /// The most frames [`Self::read`] gives at once: half the ring, so the writer has the other half
    /// to go before it reaches them.
    pub fn readable(&self) -> u64 {
        self.signals.len() as u64 / 2
    }

    /// Calls `f` with every frame from number `from` to number `to`, oldest first. False if the
    /// writer overwrote some meanwhile.
    pub fn read(&self, from: u64, to: u64, mut f: impl FnMut(Frame)) -> bool {
        for n in from..to {
            let at = (n % self.signals.len() as u64) as usize;
            let signals = self.signals[at].load(Ordering::Relaxed);
            let beat = f64::from_bits(self.beats[at].load(Ordering::Relaxed));
            f(Frame { signals: [f32::from_bits((signals >> 32) as u32), f32::from_bits(signals as u32)], beat });
        }
        self.written() < from + self.signals.len() as u64
    }
}

/// Where a block is in the song.
#[derive(Clone, Copy, Debug)]
pub struct Block {
    start: f64,
    beats_per_sample: f64,
    looping: Option<(f64, f64)>,
    /// Whether the place comes from the host's song rather than from [`Clock`].
    pub in_song: bool,
}

impl Block {
    /// The beat of the block's sample `i`.
    pub fn beat(&self, i: usize) -> f64 {
        let beat = self.start + i as f64 * self.beats_per_sample;
        match self.looping {
            Some((start, end)) if self.start < end && beat + LOOP_ROUNDING * self.beats_per_sample >= end => {
                start + (beat - end).max(0.0) % (end - start)
            }
            _ => beat,
        }
    }
}

/// Counts the beats, from the song while it plays and by itself while it doesn't.
#[derive(Default)]
pub struct Clock {
    beat: f64,
}

impl Clock {
    /// The place of the next `samples` samples.
    pub fn next(&mut self, transport: &Transport, samples: usize) -> Block {
        let tempo = transport.tempo.filter(|tempo| tempo.is_finite() && *tempo > 0.0).unwrap_or(DEFAULT_TEMPO);
        let song = transport.pos_beats().filter(|beat| transport.playing && beat.is_finite());
        let looping = transport.loop_range_beats().filter(|(start, end)| start.is_finite() && end.is_finite() && end > start);
        let block = Block {
            start: song.unwrap_or(self.beat),
            beats_per_sample: tempo / (60.0 * transport.sample_rate as f64),
            looping: looping.filter(|_| song.is_some()),
            in_song: song.is_some(),
        };
        self.beat = block.beat(samples);
        block
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(beat: f64) -> Transport {
        let mut transport = Transport::new(48_000.0);
        (transport.playing, transport.tempo, transport.pos_beats) = (true, Some(120.0), Some(beat));
        transport
    }

    #[test]
    fn a_frame_comes_out_of_the_ring_as_it_went_in() {
        let ring = Ring::new(8);
        let frame = |n: u64| Frame { signals: [n as f32, -(n as f32)], beat: n as f64 / 3.0 };
        for n in 0..11 {
            ring.push(frame(n));
        }
        let mut read = Vec::new();
        assert!(ring.read(7, 11, |frame| read.push(frame)));
        assert_eq!(read, (7..11).map(frame).collect::<Vec<_>>());
        assert!(!ring.read(2, 11, |_| ()), "frame 2 was overwritten");
    }

    #[test]
    fn a_loop_that_ends_inside_a_block_goes_on_from_its_start() {
        let mut transport = song(7.999);
        transport.loop_range_beats = Some((4.0, 8.0));
        let block = Clock::default().next(&transport, 512);
        // A beat is 24000 samples, so the loop ends after 24.
        assert!((block.beat(23) - (7.999 + 23.0 / 24_000.0)).abs() < 1e-9);
        assert!((block.beat(24) - 4.0).abs() < 1e-9, "{}", block.beat(24));
        assert!((block.beat(48) - 4.001).abs() < 1e-9);
    }

    #[test]
    fn the_beats_run_on_when_the_song_stops() {
        let mut clock = Clock::default();
        assert!(clock.next(&song(12.0), 24_000).in_song);
        let mut stopped = song(12.0);
        stopped.playing = false;
        let block = clock.next(&stopped, 100);
        assert!(!block.in_song);
        assert!((block.beat(0) - 13.0).abs() < 1e-9 && (block.beat(24_000) - 14.0).abs() < 1e-9);
    }

    #[test]
    fn a_host_with_no_song_or_a_broken_one_still_gives_beats() {
        for (tempo, beat) in [(None, None), (Some(0.0), Some(f64::NAN)), (Some(f64::NAN), Some(f64::INFINITY))] {
            let mut transport = song(0.0);
            (transport.tempo, transport.pos_beats) = (tempo, beat);
            let block = Clock::default().next(&transport, 64);
            assert!((block.beat(24_000) - 1.0).abs() < 1e-9 && !block.in_song);
        }
    }
}
