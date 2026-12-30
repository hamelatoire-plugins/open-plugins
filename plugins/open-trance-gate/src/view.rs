//! What the audio thread tells the window: where the song is, the gate's gain, and which slices had to pass
//! the live sound. Only atomics are shared, so neither thread waits for the other.

use crate::song::{Block, Place};
use look::InOutPeaks;
use nice_plug::prelude::AtomicF32;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

pub struct Shared {
    pub levels: InOutPeaks,
    playing: AtomicBool,
    bar_beat: AtomicF32,
    bar_beats: AtomicF32,
    tempo_bpm: AtomicF32,
    host_tempo: AtomicBool,
    gain: AtomicF32,
    missed: AtomicU32,
}

impl Default for Shared {
    fn default() -> Self {
        Self {
            levels: InOutPeaks::default(),
            playing: AtomicBool::new(false),
            bar_beat: AtomicF32::new(0.0),
            // What the engine uses when the host says nothing.
            bar_beats: AtomicF32::new(4.0),
            tempo_bpm: AtomicF32::new(120.0),
            host_tempo: AtomicBool::new(false),
            gain: AtomicF32::new(1.0),
            missed: AtomicU32::new(0),
        }
    }
}

/// The song and the gate as the window sees them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    /// Beats since the bar started, or `None` while the host is stopped.
    pub bar_beat: Option<f32>,
    /// The bar's length, in quarter notes.
    pub bar_beats: f32,
    pub tempo_bpm: f32,
    /// Whether the tempo is the host's.
    pub host_tempo: bool,
    /// The gate's gain, 0 to 1.
    pub gain: f32,
    /// A bit for each of the bar's eighths that passed the live sound though the slicer has an earlier one there.
    pub missed: u32,
}

impl Shared {
    /// Hands over a block's last sample. `place` is `None` while the host is stopped.
    pub fn tell(&self, place: Option<Place>, block: &Block, sample_rate: f32, host_tempo: bool, gain: f32, missed: u32) {
        self.playing.store(place.is_some(), Relaxed);
        if let Some(place) = place {
            self.bar_beat.store(place.bar_beat as f32, Relaxed);
        }
        self.bar_beats.store(block.bar_beats() as f32, Relaxed);
        self.tempo_bpm.store(block.tempo_bpm(sample_rate) as f32, Relaxed);
        self.host_tempo.store(host_tempo, Relaxed);
        self.gain.store(gain, Relaxed);
        self.missed.store(missed, Relaxed);
    }

    pub fn seen(&self) -> Seen {
        Seen {
            bar_beat: self.playing.load(Relaxed).then(|| self.bar_beat.load(Relaxed)),
            bar_beats: self.bar_beats.load(Relaxed),
            tempo_bpm: self.tempo_bpm.load(Relaxed),
            host_tempo: self.host_tempo.load(Relaxed),
            gain: self.gain.load(Relaxed),
            missed: self.missed.load(Relaxed),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::gate::Pattern;
    use crate::slicer::Order;
    use crate::tests::{set, Host};

    /// At 120 BPM and 48 kHz.
    const BEAT: usize = 24_000;

    #[test]
    fn the_window_follows_the_song_and_the_gate() {
        let mut host = Host::new(480);
        host.depth(1.0);
        set(&host.plugin.params.pattern, Pattern::Straight);
        (host.beat, host.signature) = (4.0, Some((3, 4)));
        // Two beats, and most of a closed sixteenth.
        host.play(&vec![0.5; 2 * BEAT + BEAT / 2 - 480]);
        let seen = host.plugin.shared.seen();
        // Four beats and 2.48 more are 0.48 into the third bar of three.
        assert!((seen.bar_beat.unwrap() - 0.48).abs() < 1e-3, "{seen:?}");
        assert!(seen.gain < 0.01 && seen.host_tempo, "{seen:?}");
        assert_eq!((seen.bar_beats, seen.tempo_bpm.round()), (3.0, 120.0));
        host.playing = false;
        host.play(&vec![0.5; BEAT]);
        let seen = host.plugin.shared.seen();
        assert!(seen.bar_beat.is_none() && seen.gain > 0.99, "{seen:?}");
    }

    #[test]
    fn a_slice_that_was_not_heard_is_marked_until_it_is() {
        let mut host = Host::new(512);
        set(&host.plugin.params.slicer, Order::TurnBack);
        // From the third beat, so the bar's last four eighths have nothing earlier to play but their own half.
        host.beat = 2.0;
        host.play(&vec![0.5; 2 * BEAT - 512]);
        assert_eq!(host.plugin.shared.seen().missed, 0b1111_0000);
        host.play(&vec![0.5; 4 * BEAT]);
        assert_eq!(host.plugin.shared.seen().missed, 0);
        // Another order starts with nothing marked.
        host.beat = 2.0;
        host.play(&vec![0.5; 2 * BEAT - 512]);
        set(&host.plugin.params.slicer, Order::Off);
        host.play(&vec![0.5; 512]);
        assert_eq!(host.plugin.shared.seen().missed, 0);
    }
}
