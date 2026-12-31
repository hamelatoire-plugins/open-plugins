//! The Noise module: vinyl crackle and pops, hiss and mains hum, added to the signal
//! (ADR 0006).
//!
//! Crackle is a random train of tiny clicks, each a burst of noise that dies in a fraction of
//! a millisecond. Pops are rarer, louder and duller. Their rate follows the density knob and
//! their size its own level knob. Hiss is softened white noise. Hum is the mains frequency
//! with the buzz of its second and third harmonics, the same on both channels.
//!
//! With "follow" on, everything scales with an envelope of the input, so the noise rises with
//! the music and sinks away in the gaps, the way a noisy channel only shows while it plays. Duck
//! uses the same envelope the other way round: the noise falls as the music rises (ADR 0020).
//!
//! That is the original kind. In the others the crackle and the hiss come from `record.rs` or
//! `radio.rs`, and the radio has a hum of its own (ADR 0020).

use super::delay::{flush, OnePoleLowPass};
use super::movement::move_octaves;
use super::radio::{supply_hum, Radio, RadioSettings};
use super::record::{Record, RecordSettings};
use crusher::quantize::Noise;
use std::f64::consts::TAU;

pub const MAX_CHANNELS: usize = 2;

/// Clicks per second at the density's bottom and top (squared in between).
pub const MIN_CRACKLE_RATE: f32 = 2.0;
pub const MAX_CRACKLE_RATE: f32 = 300.0;
/// One pop for this many clicks.
const POPS_PER_CLICK: f32 = 1.0 / 25.0;
/// The tallest click and pop at full level.
pub const CRACKLE_PEAK: f32 = 0.35;
pub const POP_PEAK: f32 = 0.6;
/// The hiss's and the hum's level at full, as a gain (about -24 and -30 dBFS RMS).
pub const HISS_GAIN: f32 = 0.11;
pub const HUM_GAIN: f32 = 0.045;
/// How fast clicks and pops die away.
const CLICK_TAU_S: f32 = 0.000_15;
const POP_TAU_S: f32 = 0.002;
const POP_TONE_HZ: f32 = 900.0;
const HISS_TONE_HZ: f32 = 9_000.0;
/// The follower's times, and the envelope level at which the noise is at full level (-12 dBFS).
const FOLLOW_ATTACK_S: f32 = 0.005;
const FOLLOW_RELEASE_S: f32 = 0.25;
const FOLLOW_FULL: f32 = 0.25;
/// How far ducking at full turns the noise down under an input at `FOLLOW_FULL`, in dB.
pub const MAX_DUCK_DB: f32 = 24.0;
/// How long the follow switch takes to fade.
const FOLLOW_FADE_S: f32 = 0.05;
/// How long a change of kind takes to fade.
const KIND_FADE_S: f32 = 0.05;
/// How far drift moves the knobs at full, either way. Both are squared on their way to the sound, so
/// this is about four times as many clicks or a quarter, and 6 dB of hiss and hum.
pub const DRIFT_DENSITY_OCTAVES: f32 = 1.0;
pub const DRIFT_LEVEL_OCTAVES: f32 = 0.5;

/// The mains frequency.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mains {
    #[default]
    Hz50,
    Hz60,
}

impl Mains {
    pub fn hz(self) -> f64 {
        match self {
            Mains::Hz50 => 50.0,
            Mains::Hz60 => 60.0,
        }
    }
}

/// What the crackle and the hiss come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NoiseKind {
    /// The plugin's first noise (ADR 0006).
    #[default]
    Original,
    /// A worn record: dust, and the groove's surface noise (ADR 0020).
    Record,
    /// A cheap AM radio: static crashes, and hiss in a narrow band (ADR 0020).
    Radio,
}

/// The module's settings, already smoothed and scaled by the macro.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoiseSettings {
    pub kind: NoiseKind,
    /// 0 to 1: scales every source.
    pub amount: f32,
    /// 0 to 1: how many clicks and pops.
    pub density: f32,
    /// 0 to 1: how loud they are.
    pub crackle: f32,
    pub hiss: f32,
    pub hum: f32,
    /// 0 to 1: the turntable's rumble, in every kind.
    pub rumble: f32,
    /// 0 to 1: how many scratches come round, and how loud, in every kind.
    pub scratches: f32,
    pub mains: Mains,
    pub follow: bool,
    /// 0 to 1: how far the input turns the noise down.
    pub duck: f32,
    /// 0 to 1: how far the module's settings wander, see `drifted`.
    pub drift: f32,
}

impl NoiseSettings {
    /// The settings with the density, the hiss and the hum moved to where `wander` (each -1 to 1) has
    /// them, within the knobs' ranges (ADR 0019). What's at zero stays silent.
    #[inline]
    pub fn drifted(&self, [density, hiss, hum]: [f32; 3]) -> Self {
        if self.drift <= 0.0 {
            return *self;
        }
        Self {
            density: move_octaves(self.density, self.drift * density * DRIFT_DENSITY_OCTAVES, 0.0, 1.0),
            hiss: move_octaves(self.hiss, self.drift * hiss * DRIFT_LEVEL_OCTAVES, 0.0, 1.0),
            hum: move_octaves(self.hum, self.drift * hum * DRIFT_LEVEL_OCTAVES, 0.0, 1.0),
            ..*self
        }
    }
}

/// One channel's crackle: clicks and pops.
#[derive(Debug, Clone)]
struct Crackle {
    noise: Noise,
    click: f32,
    pop: f32,
    pop_tone: OnePoleLowPass,
}

impl Crackle {
    fn new(seed: u32, sample_rate: f32) -> Self {
        Self { noise: Noise::new(seed), click: 0.0, pop: 0.0, pop_tone: OnePoleLowPass::new(POP_TONE_HZ, sample_rate) }
    }

    #[inline]
    fn next(&mut self, probability: f32, level: f32, click_decay: f32, pop_decay: f32) -> f32 {
        let roll = self.noise.uniform() as f32 + 0.5;
        if roll < probability {
            // Mostly small clicks, now and then a big one; either polarity.
            let size = (self.noise.uniform() as f32 + 0.5).powi(3);
            self.click = level * CRACKLE_PEAK * size.max(0.05);
        } else if roll > 1.0 - probability * POPS_PER_CLICK {
            let size = self.noise.uniform() as f32 + 0.5;
            self.pop = level * POP_PEAK * (0.3 + 0.7 * size);
        }
        let click = self.click * 2.0 * self.noise.uniform() as f32;
        let pop = self.pop_tone.process(self.pop * if self.noise.uniform() > 0.0 { 1.0 } else { -1.0 });
        self.click = flush(self.click * click_decay);
        self.pop = flush(self.pop * pop_decay);
        click + pop
    }

    fn reset(&mut self) {
        self.click = 0.0;
        self.pop = 0.0;
        self.pop_tone.reset();
    }
}

#[derive(Debug, Clone)]
pub struct NoiseSource {
    sample_rate: f32,
    crackle: [Crackle; MAX_CHANNELS],
    hiss_noise: [Noise; MAX_CHANNELS],
    hiss_tone: [OnePoleLowPass; MAX_CHANNELS],
    hum_phase: f64,
    envelope: f32,
    follow: f32,
    /// What the input's level does to the noise, from `track`.
    input_gain: f32,
    record: Record,
    /// How much of the crackle and hiss is the record's, 0 to 1.
    recorded: f32,
    radio: Radio,
    /// How much of the crackle, hiss and hum is the radio's, 0 to 1.
    received: f32,
    kind_step: f32,
    click_decay: f32,
    pop_decay: f32,
    attack: f32,
    release: f32,
    follow_step: f32,
}

impl NoiseSource {
    pub fn new(sample_rate: f32) -> Self {
        let decay = |tau: f32| (-1.0 / (tau * sample_rate)).exp();
        Self {
            sample_rate,
            crackle: [Crackle::new(0x2545_f491, sample_rate), Crackle::new(0x6c07_8965, sample_rate)],
            hiss_noise: [Noise::new(0x0bad_5eed), Noise::new(0x5eed_0bad)],
            hiss_tone: [OnePoleLowPass::new(HISS_TONE_HZ, sample_rate); MAX_CHANNELS],
            hum_phase: 0.0,
            envelope: 0.0,
            follow: 0.0,
            input_gain: 1.0,
            record: Record::new(sample_rate),
            recorded: 0.0,
            radio: Radio::new(sample_rate),
            received: 0.0,
            kind_step: 1.0 / (KIND_FADE_S * sample_rate),
            click_decay: decay(CLICK_TAU_S),
            pop_decay: decay(POP_TAU_S),
            attack: 1.0 - decay(FOLLOW_ATTACK_S),
            release: 1.0 - decay(FOLLOW_RELEASE_S),
            follow_step: 1.0 / (FOLLOW_FADE_S * sample_rate),
        }
    }

    /// Clears the noise and starts it at `kind`, unfaded.
    pub fn reset(&mut self, kind: NoiseKind) {
        self.record.reset();
        self.recorded = if kind == NoiseKind::Record { 1.0 } else { 0.0 };
        self.radio.reset();
        self.received = if kind == NoiseKind::Radio { 1.0 } else { 0.0 };
        for c in &mut self.crackle {
            c.reset();
        }
        for t in &mut self.hiss_tone {
            t.reset();
        }
        self.hum_phase = 0.0;
        self.envelope = 0.0;
    }

    /// The gain the input's level gives the noise now: 1 with follow off and no ducking.
    pub fn input_gain(&self) -> f32 {
        self.input_gain
    }

    /// Tracks the input's level. Runs every sample, even while the module is off, so the
    /// follower is ready when it comes on.
    #[inline]
    pub fn track(&mut self, input: &[f32], follow: bool, duck: f32) {
        let level = input.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        let coef = if level > self.envelope { self.attack } else { self.release };
        self.envelope = flush(self.envelope + coef * (level - self.envelope));
        let target = if follow { 1.0 } else { 0.0 };
        self.follow =
            if self.follow < target { (self.follow + self.follow_step).min(target) } else { (self.follow - self.follow_step).max(target) };
        let tracked = (self.envelope / FOLLOW_FULL).min(1.0);
        self.input_gain = 1.0 + (tracked - 1.0) * self.follow;
        // Skipped at zero, so the noise is then exactly what it was without ducking.
        if duck > 0.0 {
            self.input_gain *= 10f32.powf(-MAX_DUCK_DB * duck.min(1.0) * tracked / 20.0);
        }
    }

    /// The next frame of noise, scaled by `gain` (the module's fade).
    #[inline]
    pub fn next(&mut self, s: &NoiseSettings, gain: f32, out: &mut [f32]) {
        let channels = out.len().min(MAX_CHANNELS);
        let level = s.amount.clamp(0.0, 1.0) * gain * self.input_gain;
        let density = s.density.clamp(0.0, 1.0);
        let rate = MIN_CRACKLE_RATE + (MAX_CRACKLE_RATE - MIN_CRACKLE_RATE) * density * density;
        let probability = if density > 0.0 && s.crackle > 0.0 { rate / self.sample_rate } else { 0.0 };
        let crackle = s.crackle.clamp(0.0, 1.0);

        self.hum_phase = (self.hum_phase + s.mains.hz() / self.sample_rate as f64).fract();
        let hiss = s.hiss.clamp(0.0, 1.0).powi(2) * HISS_GAIN;

        // One fades in as fast as another fades out, so the shares never add up to more than 1.
        let fade = |share: f32, kind: NoiseKind| {
            if s.kind == kind {
                (share + self.kind_step).min(1.0)
            } else {
                (share - self.kind_step).max(0.0)
            }
        };
        self.recorded = fade(self.recorded, NoiseKind::Record);
        self.received = fade(self.received, NoiseKind::Radio);
        let original = (1.0 - self.recorded - self.received).max(0.0);
        // The rumble and the scratches come from the record in every kind. Without them, or any of its
        // crackle and hiss, it's skipped, and the original noise is what it always was.
        let mut kinds = [0.0; MAX_CHANNELS];
        if self.recorded > 0.0 || s.rumble > 0.0 || s.scratches > 0.0 || self.record.is_ringing() {
            let settings = RecordSettings {
                crackle: crackle * self.recorded,
                density,
                surface: s.hiss.clamp(0.0, 1.0) * self.recorded.sqrt(),
                rumble: s.rumble,
                scratches: s.scratches,
            };
            self.record.next(&settings, &mut kinds);
        }
        // The radio has a hum of its own, and its noise is the same on both channels.
        let mut hum = 0.0;
        // At zero its sines would be worked out for nothing.
        if s.hum > 0.0 {
            let p = TAU * self.hum_phase;
            hum = (p.sin() + 0.3 * (2.0 * p).sin() + 0.45 * (3.0 * p).sin()) as f32 / 1.4;
            if self.received > 0.0 {
                hum += (supply_hum(self.hum_phase) - hum) * self.received;
            }
        }
        if self.received > 0.0 {
            let radio = self.radio.next(&RadioSettings { crackle, density, hiss: s.hiss });
            kinds.iter_mut().for_each(|y| *y += radio * self.received);
        }
        let hum = hum * s.hum.clamp(0.0, 1.0).powi(2) * HUM_GAIN;
        if original == 0.0 {
            for c in 0..channels {
                out[c] = level * (kinds[c] + hum);
            }
            return;
        }

        for c in 0..channels {
            let clicks = self.crackle[c].next(probability, crackle, self.click_decay, self.pop_decay);
            // Uniform noise has 1/√12 of its peak as RMS: bring it back to the knob's level.
            let white = self.hiss_noise[c].uniform() as f32 * 3.46;
            let hissing = self.hiss_tone[c].process(white) * hiss;
            out[c] = level * ((clicks + hissing) * original + hum + kinds[c]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> NoiseSettings {
        NoiseSettings { amount: 1.0, density: 0.5, crackle: 1.0, hiss: 1.0, hum: 1.0, ..NoiseSettings::default() }
    }

    #[test]
    fn zero_gain_or_amount_is_silent() {
        let mut n = NoiseSource::new(48_000.0);
        let mut out = [1.0; 2];
        for _ in 0..48_000 {
            n.next(&settings(), 0.0, &mut out);
            assert_eq!(out, [0.0, 0.0]);
            n.next(&NoiseSettings { amount: 0.0, ..settings() }, 1.0, &mut out);
            assert_eq!(out, [0.0, 0.0]);
        }
    }

    #[test]
    fn every_source_makes_noise_and_stays_bounded() {
        let sr = 48_000.0;
        let only = |f: fn(&mut NoiseSettings)| {
            let mut s = NoiseSettings { density: 0.0, crackle: 0.0, hiss: 0.0, hum: 0.0, ..settings() };
            f(&mut s);
            s
        };
        for s in [
            only(|s| {
                s.density = 0.5;
                s.crackle = 1.0
            }),
            only(|s| s.hiss = 1.0),
            only(|s| s.hum = 1.0),
            settings(),
        ] {
            let mut n = NoiseSource::new(sr);
            let mut out = [0.0; 2];
            let (mut peak, mut energy) = (0.0f32, 0.0f64);
            for _ in 0..(sr as usize * 2) {
                n.next(&s, 1.0, &mut out);
                for v in out {
                    assert!(v.is_finite());
                    peak = peak.max(v.abs());
                    energy += (v * v) as f64;
                }
            }
            assert!(energy > 1e-3, "{s:?}");
            assert!(peak < 1.0, "{peak} {s:?}");
        }
    }

    #[test]
    fn following_a_silent_input_fades_the_noise_out() {
        let mut n = NoiseSource::new(48_000.0);
        let mut out = [0.0; 2];
        for _ in 0..48_000 {
            n.track(&[0.0, 0.0], true, 0.0);
        }
        assert_eq!(n.input_gain(), 0.0);
        n.next(&settings(), 1.0, &mut out);
        assert_eq!(out, [0.0, 0.0]);
        for _ in 0..48_000 {
            n.track(&[0.5, 0.5], true, 0.0);
        }
        assert!((n.input_gain() - 1.0).abs() < 1e-3);
    }

    /// The noise's gain in dB once an input at `level` has settled.
    fn settled_db(level: f32, follow: bool, duck: f32) -> f32 {
        let mut n = NoiseSource::new(48_000.0);
        for _ in 0..96_000 {
            n.track(&[level, -level], follow, duck);
        }
        20.0 * n.input_gain().log10()
    }

    #[test]
    fn ducking_turns_the_noise_down_under_the_input_and_not_in_silence() {
        for duck in [0.25, 0.5, 1.0] {
            // Full depth from -12 dBFS up, half of it 6 dB below that, none in silence.
            assert!((settled_db(FOLLOW_FULL, false, duck) + MAX_DUCK_DB * duck).abs() < 0.1);
            assert!((settled_db(1.0, false, duck) + MAX_DUCK_DB * duck).abs() < 0.1);
            assert!((settled_db(FOLLOW_FULL / 2.0, false, duck) + MAX_DUCK_DB * duck / 2.0).abs() < 0.1);
            assert_eq!(settled_db(0.0, false, duck), 0.0);
        }
        assert_eq!(settled_db(1.0, false, 0.0), 0.0);
        // With follow on as well, the two gains multiply.
        assert!((settled_db(FOLLOW_FULL / 2.0, true, 1.0) + 6.02 + MAX_DUCK_DB / 2.0).abs() < 0.1);
    }

    /// Samples of the noise as v0.4.0 made it: saved projects must keep it. Without the hum, whose sine
    /// may differ in its last bits between systems.
    #[test]
    fn the_original_noise_is_what_it_was_before_the_kinds() {
        const BEFORE: [(usize, [f32; 2]); 9] = [
            (1, [1.2272775e-1, 3.1115863e-4]),
            (6_273, [3.785081e-2, -1.2208169e-3]),
            (23_224, [-1.3270184e-3, -8.869594e-2]),
            (23_740, [-4.2339724e-2, -6.577727e-4]),
            (43_887, [4.0920176e-2, -1.549606e-3]),
            (51_474, [-3.411344e-2, 1.292798e-3]),
            (75_496, [-7.8099765e-2, -2.292488e-3]),
            (88_418, [-8.6399907e-4, -5.8872994e-2]),
            (93_239, [3.8565777e-2, -6.2335574e-4]),
        ];
        let s = NoiseSettings { amount: 0.7, density: 0.45, crackle: 0.6, hiss: 0.15, hum: 0.0, ..settings() };
        let mut n = NoiseSource::new(48_000.0);
        let mut out = [0.0; 2];
        let mut next = BEFORE.iter().peekable();
        for i in 0..96_000 {
            n.track(&[0.5, 0.5], false, 0.0);
            n.next(&s, 1.0, &mut out);
            if let Some((_, before)) = next.next_if(|(at, _)| *at == i) {
                assert!((0..2).all(|c| (out[c] - before[c]).abs() < 1e-6), "sample {i}: {out:?} isn't {before:?}");
            }
        }
        assert!(next.peek().is_none());
    }

    #[test]
    fn a_change_of_kind_fades_and_ends_as_the_other_kind_alone() {
        let quiet = NoiseSettings { density: 0.0, crackle: 0.0, hum: 0.0, ..settings() };
        let mut n = NoiseSource::new(48_000.0);
        let mut out = [0.0; 2];
        for (kind, shares) in [
            (NoiseKind::Record, [1.0, 0.0]),
            (NoiseKind::Radio, [0.0, 1.0]),
            (NoiseKind::Original, [0.0, 0.0]),
            (NoiseKind::Radio, [0.0, 1.0]),
            (NoiseKind::Record, [1.0, 0.0]),
        ] {
            for i in 0..2_401 {
                n.next(&NoiseSettings { kind, ..quiet }, 1.0, &mut out);
                assert!(n.recorded + n.received <= 1.0 + 1e-3);
                assert!(i > 2_300 || [n.recorded, n.received] != shares);
            }
            assert_eq!([n.recorded, n.received], shares);
        }
    }

    /// Samples of the record as it was made before the radio, taken from the code of 28 December 2026.
    #[test]
    fn the_record_is_what_it_was_before_the_radio() {
        const BEFORE: [(usize, [f32; 2]); 7] = [
            (41_154, [7.2996065e-2, 5.021344e-2]),
            (48_007, [1.4453032e-4, 1.3942227e-2]),
            (57_668, [-7.530493e-2, -9.880873e-2]),
            (71_815, [-1.6277142e-2, 1.5418603e-1]),
            (79_566, [-1.3023806e-1, -5.4103296e-2]),
            (84_007, [2.3658669e-2, 1.1167187e-3]),
            (86_694, [-7.3780045e-2, -6.453569e-2]),
        ];
        let kind = NoiseKind::Record;
        let s = NoiseSettings {
            kind,
            amount: 0.7,
            density: 0.62,
            crackle: 0.6,
            hiss: 0.5,
            hum: 0.0,
            rumble: 0.45,
            scratches: 0.4,
            ..settings()
        };
        let mut n = NoiseSource::new(48_000.0);
        n.reset(kind);
        let mut out = [0.0; 2];
        let mut next = BEFORE.iter().peekable();
        for i in 0..96_000 {
            n.next(&s, 1.0, &mut out);
            if let Some((_, before)) = next.next_if(|(at, _)| *at == i) {
                // The ticks are sines, whose last bits may differ between systems.
                assert!((0..2).all(|c| (out[c] - before[c]).abs() < 1e-5), "sample {i}: {out:?} isn't {before:?}");
            }
        }
        assert!(next.peek().is_none());
    }

    #[test]
    fn the_radio_is_the_same_on_both_channels() {
        let s = NoiseSettings { kind: NoiseKind::Radio, ..settings() };
        let mut n = NoiseSource::new(48_000.0);
        n.reset(NoiseKind::Radio);
        let mut out = [0.0; 2];
        for _ in 0..96_000 {
            n.next(&s, 1.0, &mut out);
            assert_eq!(out[0], out[1]);
        }
    }

    /// Turning the scratches off leaves the last one ringing, and then nothing.
    #[test]
    fn scratches_turned_off_ring_out() {
        let s = NoiseSettings { density: 0.0, crackle: 0.0, hiss: 0.0, hum: 0.0, scratches: 1.0, ..settings() };
        let mut n = NoiseSource::new(48_000.0);
        let mut out = [0.0; 2];
        while !n.record.is_ringing() {
            n.next(&s, 1.0, &mut out);
        }
        for _ in 0..48_000 {
            n.next(&NoiseSettings { scratches: 0.0, ..s }, 1.0, &mut out);
        }
        assert!(!n.record.is_ringing());
        assert_eq!(out, [0.0, 0.0]);
    }
}
