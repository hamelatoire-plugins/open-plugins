//! A cheap AM radio between stations: lightning's static crashes and the receiver's own hiss, both
//! through its narrow band (ADR 0020).
//!
//! A flash of lightning is a few strokes, 40 to 50 ms apart. Each stroke is a burst of sparse spikes,
//! so it tears rather than hisses, and dies away in milliseconds. The hiss swells and sinks slowly as
//! the reception fades. It's all one channel, as from one speaker. The hum is a mix of its own, whose
//! second harmonic leads as from a cheap supply; `noise.rs` adds it at the level it gives every hum.
//!
//! Everything comes from fixed seeds, so the same settings give the same radio after every reset.
//! Nothing here allocates, and all timing counts samples.

use super::delay::{flush, OnePoleLowPass};
use super::filters::{Pass, Svf, SvfCoefficients};
use super::movement::Wander;
use super::record::{under_the_ceiling, Random};
use std::f64::consts::TAU;

/// Flashes per second at the density's bottom and top.
pub const MIN_FLASH_RATE: f32 = 0.1;
pub const MAX_FLASH_RATE: f32 = 6.0;
/// The time from one stroke of a flash to the next.
const MIN_STROKE_GAP_S: f32 = 0.040;
const MAX_STROKE_GAP_S: f32 = 0.050;
/// How fast a stroke dies away.
const STROKE_TAU_S: f32 = 0.012;
/// The most flashes at once.
const FLASHES: usize = 6;
/// Spikes per second inside a stroke. Between them there's only a little smooth noise.
const SPIKE_RATE: f32 = 5_760.0;
/// The band of an average AM receiver: a Butterworth low-pass, and a gentle low cut.
const HIGH_CUT_HZ: f32 = 2_450.0;
const LOW_CUT_HZ: f32 = 150.0;
/// How far the hiss swells either way, and how many new levels it heads for a second.
const SWELL_DB: f32 = 6.0;
const SWELL: [(u32, f64); 1] = [(0x4ad1_0004, 1.0 / 3.0)];
/// The level under which a stroke is over.
const SILENT: f32 = 1e-6;
/// The rate the levels of the noises were set at.
const REFERENCE_RATE: f32 = 48_000.0;

/// The radio's settings, each 0 to 1.
#[derive(Debug, Clone, Copy, Default)]
pub struct RadioSettings {
    /// How loud the crashes are.
    pub crackle: f32,
    /// How many flashes there are.
    pub density: f32,
    pub hiss: f32,
}

/// One flash of lightning. Free while it has no strokes left.
#[derive(Debug, Clone, Copy, Default)]
struct Flash {
    /// Samples until its next stroke.
    wait: u32,
    strokes: u32,
    size: f32,
}

#[derive(Debug, Clone)]
pub struct Radio {
    sample_rate: f32,
    flashes: [Flash; FLASHES],
    next_flash: usize,
    /// How loud the strokes are now, before the crackle knob.
    burst: f32,
    burst_decay: f32,
    /// The lightning, the inside of its strokes and the hiss, each with a source of its own, so a knob
    /// doesn't change what the others draw.
    lightning: Random,
    grain: Random,
    hiss: Random,
    swell: Wander<1>,
    band: SvfCoefficients,
    high_cut: Svf,
    low_cut: OnePoleLowPass,
    /// Keeps the smooth noises at the same level in the band at any sample rate.
    noise_scale: f32,
    /// The same for the spikes, of which there are as many a second at any rate.
    spike_scale: f32,
}

impl Radio {
    pub fn new(sample_rate: f32) -> Self {
        let mut radio = Self {
            sample_rate,
            flashes: [Flash::default(); FLASHES],
            next_flash: 0,
            burst: 0.0,
            burst_decay: (-1.0 / (STROKE_TAU_S * sample_rate)).exp(),
            lightning: Random::new(1),
            grain: Random::new(1),
            hiss: Random::new(1),
            swell: Wander::new(SWELL, sample_rate),
            band: SvfCoefficients::new(HIGH_CUT_HZ, std::f32::consts::SQRT_2, sample_rate),
            high_cut: Svf::default(),
            low_cut: OnePoleLowPass::new(LOW_CUT_HZ, sample_rate),
            noise_scale: (sample_rate / REFERENCE_RATE).sqrt(),
            spike_scale: sample_rate / REFERENCE_RATE,
        };
        radio.reset();
        radio
    }

    /// Starts the weather and the reception again from the seeds.
    pub fn reset(&mut self) {
        self.lightning = Random::new(0x4ad1_0002);
        self.grain = Random::new(0x4ad1_0005);
        self.hiss = Random::new(0x4ad1_0003);
        self.swell.reset();
        self.flashes = [Flash::default(); FLASHES];
        self.next_flash = 0;
        self.burst = 0.0;
        self.high_cut.reset();
        self.low_cut.reset();
    }

    /// The next sample of the radio, the same for every channel.
    #[inline]
    pub fn next(&mut self, s: &RadioSettings) -> f32 {
        self.watch_the_sky(s.density);
        let [swell] = self.swell.step();
        let hiss = s.hiss.clamp(0.0, 1.0).powi(2) * 0.12 * self.noise_scale;
        let mut x = self.hiss.white() * hiss * 10f32.powf(SWELL_DB * swell / 20.0);
        if self.burst > 0.0 {
            x += self.burst * self.tear() * s.crackle.clamp(0.0, 1.0) * 0.9;
            self.burst *= self.burst_decay;
            if self.burst < SILENT {
                self.burst = 0.0;
            }
        }
        let y = self.high_cut.process(x, &self.band, Pass::Low);
        under_the_ceiling(flush(y - self.low_cut.process(y)))
    }

    /// Starts new flashes, and the strokes of those under way.
    #[inline]
    fn watch_the_sky(&mut self, density: f32) {
        if density > 0.0 {
            let rate = MIN_FLASH_RATE * (MAX_FLASH_RATE / MIN_FLASH_RATE).powf(density.min(1.0));
            if self.lightning.unit() < rate / self.sample_rate {
                self.flash();
            }
        }
        for flash in &mut self.flashes {
            if flash.strokes == 0 {
                continue;
            }
            flash.wait = flash.wait.saturating_sub(1);
            if flash.wait == 0 {
                self.burst = self.burst.max(flash.size * self.lightning.log(0.4, 1.0));
                flash.strokes -= 1;
                flash.wait = (self.lightning.log(MIN_STROKE_GAP_S, MAX_STROKE_GAP_S) * self.sample_rate) as u32;
            }
        }
    }

    fn flash(&mut self) {
        let r = &mut self.lightning;
        // Mostly far away and small, now and then a near one.
        let size = (0.12 * r.unit().max(1e-6).powf(-1.0 / 1.25)).min(1.0);
        // From 1 to 6, mostly 3 or 4.
        let strokes = 1 + (r.unit() * 2.0 + r.unit() * 3.0 + 0.5) as u32;
        self.flashes[self.next_flash] = Flash { wait: 1, strokes, size };
        self.next_flash = (self.next_flash + 1) % FLASHES;
    }

    /// The sound inside a stroke, before it dies away.
    #[inline]
    fn tear(&mut self) -> f32 {
        if self.grain.unit() < SPIKE_RATE / self.sample_rate {
            self.grain.normal() * 2.2 * self.spike_scale
        } else {
            self.grain.normal() * 0.35 * self.noise_scale
        }
    }
}

/// The hum of a cheap supply at `phase` (0 to 1) of the mains cycle: strongest at twice the mains
/// frequency, with its harmonics.
#[inline]
pub fn supply_hum(phase: f64) -> f32 {
    let p = TAU * phase;
    ((0.25 * p.sin() + (2.0 * p).sin() + 0.5 * (4.0 * p).sin() + 0.3 * (6.0 * p).sin()) / 1.2) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::record::CEILING;

    const CALM: RadioSettings = RadioSettings { hiss: 0.4, crackle: 0.45, density: 0.4 };
    const FULL: RadioSettings = RadioSettings { hiss: 1.0, crackle: 1.0, density: 1.0 };
    const HISS: RadioSettings = RadioSettings { hiss: 1.0, crackle: 0.0, density: 0.0 };
    const CRASHES: RadioSettings = RadioSettings { hiss: 0.0, crackle: 0.45, density: 0.6 };

    fn play(s: &RadioSettings, sample_rate: f32, seconds: f32) -> Vec<f32> {
        let mut radio = Radio::new(sample_rate);
        (0..(seconds * sample_rate) as usize).map(|_| radio.next(s)).collect()
    }

    fn rms_db(x: &[f32]) -> f32 {
        10.0 * (x.iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / x.len() as f64).log10() as f32
    }

    /// The level of `x` around `hz`, in dB, averaged over windows of 1,024 samples.
    fn level_at(x: &[f32], hz: f32, sample_rate: f32) -> f32 {
        let step = std::f32::consts::TAU * hz / sample_rate;
        let energy: f32 = x
            .chunks_exact(1_024)
            .map(|w| {
                let (re, im) = w.iter().enumerate().fold((0.0, 0.0), |(re, im), (i, &v)| {
                    let hann = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / 1_024.0).cos();
                    let (sin, cos) = (step * i as f32).sin_cos();
                    (re + v * hann * cos, im + v * hann * sin)
                });
                re * re + im * im
            })
            .sum();
        10.0 * energy.log10()
    }

    #[test]
    fn every_knob_at_zero_is_silent() {
        assert!(play(&RadioSettings::default(), 48_000.0, 4.0).iter().all(|&x| x == 0.0));
        assert!(play(&RadioSettings { density: 1.0, ..RadioSettings::default() }, 48_000.0, 4.0).iter().all(|&x| x == 0.0));
    }

    /// The published average receiver is 3 dB down at 2,450 Hz and 10 dB down at 4,100 Hz.
    #[test]
    fn the_hiss_has_a_receivers_narrow_band() {
        let hiss = play(&HISS, 48_000.0, 60.0);
        let middle = level_at(&hiss, 700.0, 48_000.0);
        for (hz, down) in [(2_450.0, -3.0), (4_100.0, -10.0)] {
            let level = level_at(&hiss, hz, 48_000.0) - middle;
            assert!((level - down).abs() < 1.2, "{hz} Hz: {level} dB");
        }
    }

    #[test]
    fn the_hiss_swells_slowly_and_by_a_bounded_amount() {
        let hiss = play(&HISS, 48_000.0, 60.0);
        let levels: Vec<f32> = hiss.chunks_exact(24_000).map(rms_db).collect();
        let (low, high) = levels.iter().fold((0.0f32, -100.0f32), |(l, h), &x| (l.min(x), h.max(x)));
        // Up to 6 dB either way, and a little for what half a second of noise varies by itself.
        assert!((5.0..13.0).contains(&(high - low)), "{low} to {high}");
        assert!(levels.windows(2).all(|w| (w[1] - w[0]).abs() < 5.0), "{levels:?}");
    }

    #[test]
    fn density_brings_more_flashes_of_a_few_strokes_each() {
        for (density, rate, seconds) in [(0.5, 0.77, 120), (1.0, 6.0, 20)] {
            let mut radio = Radio::new(48_000.0);
            let s = RadioSettings { density, crackle: 1.0, hiss: 0.0 };
            let (mut flashes, mut strokes, mut last, mut gaps) = (0, 0, None, vec![]);
            for i in 0..48_000 * seconds {
                let (flash, burst) = (radio.next_flash, radio.burst);
                radio.next(&s);
                flashes += usize::from(radio.next_flash != flash);
                if radio.burst > burst {
                    strokes += 1;
                    gaps.push(last.map_or(0.0, |l| (i - l) as f32 / 48.0));
                    last = Some(i);
                }
            }
            let heard = flashes as f32 / seconds as f32;
            assert!((rate * 0.7..rate * 1.4).contains(&heard), "{density}: {heard} a second");
            if density == 0.5 {
                let each = strokes as f32 / flashes as f32;
                assert!((2.5..4.5).contains(&each), "{each} strokes a flash");
                gaps.sort_by(f32::total_cmp);
                assert!((40.0..50.0).contains(&gaps[gaps.len() / 2]), "{} ms apart", gaps[gaps.len() / 2]);
            }
        }
    }

    #[test]
    fn the_radio_never_passes_its_ceiling() {
        let loudest = play(&FULL, 48_000.0, 60.0).iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(loudest <= CEILING && loudest > 0.5, "{loudest}");
    }

    #[test]
    fn it_sounds_as_loud_at_any_sample_rate() {
        for (name, s) in [("hiss", HISS), ("crashes", CRASHES)] {
            let at_48k = rms_db(&play(&s, 48_000.0, 60.0));
            for sample_rate in [44_100.0, 192_000.0] {
                let db = rms_db(&play(&s, sample_rate, 60.0));
                // The crashes are few and random, so their level over a minute is too.
                let near = if name == "hiss" { 1.0 } else { 4.0 };
                assert!((db - at_48k).abs() < near, "{name} at {sample_rate}: {db} dB, not {at_48k} dB");
            }
        }
    }

    /// One stroke's level at each rate, without the weather's own randomness.
    #[test]
    fn a_stroke_is_as_loud_at_any_sample_rate() {
        let stroke = |sample_rate: f32| {
            let mut radio = Radio::new(sample_rate);
            let mut energy = 0.0f64;
            for _ in 0..200 {
                radio.burst = 0.5;
                for _ in 0..(0.05 * sample_rate) as usize {
                    energy += (radio.next(&RadioSettings { density: 0.0, ..CRASHES }) as f64).powi(2) / sample_rate as f64;
                }
            }
            10.0 * energy.log10()
        };
        for sample_rate in [44_100.0, 96_000.0, 192_000.0] {
            let off = stroke(sample_rate) - stroke(48_000.0);
            assert!(off.abs() < 0.7, "{sample_rate}: {off} dB off");
        }
    }

    #[test]
    fn the_hum_is_strongest_at_twice_the_mains_frequency() {
        let part = |n: f64| (0..1_000).map(|i| i as f64 / 1_000.0).map(|p| supply_hum(p) as f64 * (n * TAU * p).sin()).sum::<f64>();
        assert!([1.0, 3.0, 4.0, 6.0].iter().all(|&n| part(n).abs() < 0.6 * part(2.0)));
    }

    #[test]
    fn a_reset_starts_the_same_radio_again() {
        let mut radio = Radio::new(48_000.0);
        let mut run = || {
            radio.reset();
            (0..200_000).map(|_| radio.next(&CALM).to_bits()).collect::<Vec<_>>()
        };
        let first = run();
        assert!(first == run());
    }
}
