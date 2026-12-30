//! What the audio thread tells the window: the voice's and the carrier's level in each band, and the input's
//! own lows. Only atomics are shared, so neither thread waits for the other.

use crate::vocoder::{centres_hz, Vocoder, BANDS};
use look::{Falling, InOutPeaks, Peak, FLOOR_DB};
use nice_plug::prelude::AtomicF32;
use std::sync::atomic::Ordering::Relaxed;

#[derive(Default)]
pub struct Shared {
    pub levels: InOutPeaks,
    voice: [Peak; BANDS],
    lows: Peak,
    /// Linear. The carrier plays all the time, so there is no peak to miss.
    carrier: [AtomicF32; BANDS],
}

impl Shared {
    /// Hands over what the engine did in a block.
    pub fn tell(&self, engine: &mut Vocoder) {
        self.lows.store(engine.take_lows_peak());
        for (peak, level) in self.voice.iter().zip(engine.voice()) {
            peak.store(level);
        }
        for (to, level) in self.carrier.iter().zip(engine.carrier()) {
            to.store(level, Relaxed);
        }
    }
}

/// The bands as they're drawn, in dB.
#[derive(Clone, Copy, Debug, Default)]
pub struct Bands {
    voice: [Falling; BANDS],
    lows: Falling,
    carrier_db: [f32; BANDS],
}

impl Bands {
    /// Takes the new levels, once a frame. `fall_db` is how far a level falls in the time since the last one.
    pub fn follow(&mut self, shared: &Shared, fall_db: f32) {
        self.voice.iter_mut().zip(&shared.voice).for_each(|(level, peak)| level.follow(peak, fall_db));
        self.lows.follow(&shared.lows, fall_db);
        self.carrier_db = shared.carrier.each_ref().map(|level| (20.0 * level.load(Relaxed).log10()).max(FLOOR_DB));
    }

    /// The voice's level in a band.
    pub fn voice_db(&self, band: usize) -> f32 {
        self.voice[band].0.max(FLOOR_DB)
    }

    /// The carrier's level in a band, before the voice shapes it.
    pub fn carrier_db(&self, band: usize) -> f32 {
        self.carrier_db[band]
    }

    /// The carrier's level in a band once the voice has shaped it: the engine multiplies the two.
    pub fn shaped_db(&self, band: usize) -> f32 {
        (self.voice_db(band) + self.carrier_db(band)).max(FLOOR_DB)
    }

    /// The input's own lows, under the crossover.
    pub fn lows_db(&self) -> f32 {
        self.lows.0.max(FLOOR_DB)
    }

    /// The voice's loudest band above the crossover, where the carrier is heard.
    pub fn loudest_db(&self, crossover_hz: f32) -> f32 {
        let centres = centres_hz();
        (0..BANDS).filter(|&band| centres[band] > crossover_hz).map(|band| self.voice_db(band)).fold(FLOOR_DB, f32::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vocoder::{Settings, Wave};

    const SR: f32 = 48_000.0;

    /// Plays a sine for half a second, telling the window after each block.
    fn play(settings: &Settings, hz: f32) -> Bands {
        let (mut engine, shared) = (Vocoder::new(SR), Shared::default());
        nice_assert_no_alloc::assert_no_alloc(|| {
            for i in 0..24_000 {
                let mut frame = [0.5 * (std::f32::consts::TAU * hz * i as f32 / SR).sin(), 0.0];
                engine.process(settings, &mut frame);
                if i % 480 == 0 {
                    shared.tell(&mut engine);
                }
                if i == 12_000 {
                    // What the start itself put in every band isn't what's measured.
                    Bands::default().follow(&shared, 0.0);
                }
            }
        });
        let mut bands = Bands::default();
        bands.follow(&shared, 0.0);
        bands
    }

    #[test]
    fn a_tone_shows_in_its_own_band_and_shapes_the_carrier_there() {
        let bands = play(&Settings { wave: Wave::Noise, ..Settings::default() }, centres_hz()[8]);
        let loudest = (0..BANDS).max_by(|&a, &b| bands.voice_db(a).total_cmp(&bands.voice_db(b)));
        assert_eq!(loudest, Some(8));
        // An envelope of a sine at half of full scale is between its mean and its peak.
        assert!((-10.0..-6.0).contains(&bands.voice_db(8)), "{}", bands.voice_db(8));
        assert!(bands.voice_db(2) < bands.voice_db(8) - 40.0, "{}", bands.voice_db(2));
        // The engine brings every band of the carrier to the level of a sine at full scale.
        for band in 0..BANDS {
            assert!(bands.carrier_db(band).abs() < 4.0, "band {band} is at {}", bands.carrier_db(band));
        }
        assert!(bands.lows_db() < -50.0, "{}", bands.lows_db());
    }

    #[test]
    fn a_high_saw_leaves_the_low_bands_empty() {
        let bands = play(&Settings { pitch_hz: 400.0, ..Settings::default() }, 100.0);
        assert!(bands.voice_db(0) > -12.0, "{}", bands.voice_db(0));
        assert!(bands.shaped_db(0) < bands.voice_db(0) - 30.0, "{}", bands.shaped_db(0));
        // The crossover at 150 Hz takes a little off a tone at 100 Hz.
        assert!((-8.5..-6.0).contains(&bands.lows_db()), "{}", bands.lows_db());
    }
}
