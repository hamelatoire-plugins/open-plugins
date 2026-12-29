//! The whole chain: Wobble, Saturate, Wear, Degrade, Noise, Tone, Space, then the dry/wet mix and the
//! output gain (ADR 0003).
//!
//! Every module fades in and out over `FADE_SECONDS` when switched, and counts as off while its
//! amount is zero. A module that's fully off is skipped, so its signal passes through
//! untouched. The chain's latency is fixed by the wobble's centre delay plus the oversampler's
//! round trip; the dry signal, and Saturate when it's off, are delayed to match, so the mix
//! never combs.

use super::degrade::{Degrade, DegradeSettings};
use super::delay::FixedDelay;
use super::movement::Wander;
use super::noise::{NoiseSettings, NoiseSource};
use super::oversampling::{Factor, Oversampler};
use super::saturate::{Saturate, SaturateSettings};
use super::space::{Space, SpaceSettings};
use super::tone::{Tone, ToneSettings};
use super::wear::{Wear, WearSettings};
use super::wobble::{Wobble, WobbleSettings};

pub const MAX_CHANNELS: usize = 2;
/// How many modules the chain has.
pub const MODULES: usize = 7;
/// How long switching a module on or off takes.
pub const FADE_SECONDS: f32 = 0.01;

/// The seed of each value the Drift knobs move, and how many new places it picks a second. Slower
/// than the wear, and all different, so no two modules move together.
const SATURATE_WANDER: [(u32, f64); 1] = [(0x3c6e_f372, 0.7)];
/// The bits and the rate.
const DEGRADE_WANDER: [(u32, f64); 2] = [(0xa54f_f53a, 0.8), (0x510e_527f, 0.5)];
/// The density, the hiss and the hum.
const NOISE_WANDER: [(u32, f64); 3] = [(0x9b05_688c, 1.1), (0x1f83_d9ab, 0.6), (0x5be0_cd19, 0.4)];
/// The low and the high cut.
const TONE_WANDER: [(u32, f64); 2] = [(0xcbbb_9d5d, 0.35), (0x629a_292a, 0.45)];
/// The room's size and its tone.
const SPACE_WANDER: [(u32, f64); 2] = [(0x9159_015a, 0.3), (0x152f_ecd8, 0.4)];

/// The modules, in the order the signal meets them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Module {
    Wobble,
    Saturate,
    Wear,
    Degrade,
    Noise,
    Tone,
    Space,
}

impl Module {
    pub const ALL: [Module; MODULES] =
        [Module::Wobble, Module::Saturate, Module::Wear, Module::Degrade, Module::Noise, Module::Tone, Module::Space];
}

/// The chain's settings for one sample: every amount already scaled by the macro.
#[derive(Debug, Clone, Copy, Default)]
pub struct Settings {
    /// Each module's switch, in `Module::ALL` order.
    pub enabled: [bool; MODULES],
    pub wobble: WobbleSettings,
    pub saturate: SaturateSettings,
    pub wear: WearSettings,
    pub degrade: DegradeSettings,
    pub noise: NoiseSettings,
    pub tone: ToneSettings,
    pub space: SpaceSettings,
    /// 0 (dry) to 1 (wet).
    pub mix: f32,
    /// The output gain, as a factor.
    pub output: f32,
}

impl Settings {
    /// The amount each module runs at, in `Module::ALL` order.
    pub fn amounts(&self) -> [f32; MODULES] {
        [
            self.wobble.amount,
            self.saturate.amount,
            self.wear.amount,
            self.degrade.amount,
            self.noise.amount,
            self.tone.amount,
            self.space.amount,
        ]
    }
}

/// A linear fade between 0 and 1.
#[derive(Debug, Clone, Copy)]
struct Fade {
    value: f32,
    step: f32,
}

impl Fade {
    #[inline]
    fn next(&mut self, on: bool) -> f32 {
        self.value = if on { (self.value + self.step).min(1.0) } else { (self.value - self.step).max(0.0) };
        self.value
    }
}

pub struct Engine {
    wobble: Wobble,
    saturate: Saturate,
    /// Saturate's stand-in while it's off: the oversampler's latency.
    saturate_bypass: [FixedDelay; MAX_CHANNELS],
    wear: Wear,
    degrade: Degrade,
    noise: NoiseSource,
    tone: Tone,
    space: Space,
    dry: [FixedDelay; MAX_CHANNELS],
    fades: [Fade; MODULES],
    saturate_wander: Wander<1>,
    degrade_wander: Wander<2>,
    noise_wander: Wander<3>,
    tone_wander: Wander<2>,
    space_wander: Wander<2>,
}

impl Engine {
    pub fn new(sample_rate: f32, factor: Factor) -> Self {
        let wobble = Wobble::new(sample_rate);
        let most = wobble.center() + Oversampler::latency_for(Factor::X8);
        let step = 1.0 / (FADE_SECONDS * sample_rate).max(1.0);
        let mut engine = Self {
            wobble,
            saturate: Saturate::new(factor, sample_rate),
            saturate_bypass: std::array::from_fn(|_| FixedDelay::new(Oversampler::latency_for(Factor::X8))),
            wear: Wear::new(sample_rate),
            degrade: Degrade::new(sample_rate),
            noise: NoiseSource::new(sample_rate),
            tone: Tone::new(sample_rate),
            space: Space::new(sample_rate),
            dry: std::array::from_fn(|_| FixedDelay::new(most)),
            fades: [Fade { value: 0.0, step }; MODULES],
            saturate_wander: Wander::new(SATURATE_WANDER, sample_rate),
            degrade_wander: Wander::new(DEGRADE_WANDER, sample_rate),
            noise_wander: Wander::new(NOISE_WANDER, sample_rate),
            tone_wander: Wander::new(TONE_WANDER, sample_rate),
            space_wander: Wander::new(SPACE_WANDER, sample_rate),
        };
        engine.set_oversampling(factor);
        engine
    }

    /// The chain's delay in samples, which the plugin reports to the host.
    pub fn latency(&self) -> usize {
        self.wobble.center() + self.saturate.latency()
    }

    pub fn oversampling(&self) -> Factor {
        self.saturate.factor()
    }

    /// Changes the oversampling, and with it the latency. Clears the saturation's filters.
    pub fn set_oversampling(&mut self, factor: Factor) {
        self.saturate.set_factor(factor);
        let latency = self.saturate.latency();
        for d in &mut self.saturate_bypass {
            d.set_delay(latency);
        }
        let total = self.latency();
        for d in &mut self.dry {
            d.set_delay(total);
        }
    }

    /// Clears every module's state, and starts each module at its current switch, unfaded.
    pub fn reset(&mut self, settings: &Settings) {
        self.wobble.reset();
        self.saturate.reset(settings.saturate.kind);
        for d in self.saturate_bypass.iter_mut().chain(&mut self.dry) {
            d.reset();
        }
        self.wear.reset(settings.wear.linked);
        self.degrade.reset();
        self.noise.reset(settings.noise.kind);
        self.tone.reset();
        self.space.reset();
        self.saturate_wander.reset();
        self.degrade_wander.reset();
        self.noise_wander.reset();
        self.tone_wander.reset();
        self.space_wander.reset();
        let amounts = settings.amounts();
        for (i, fade) in self.fades.iter_mut().enumerate() {
            fade.value = if settings.enabled[i] && amounts[i] > 0.0 { 1.0 } else { 0.0 };
        }
    }

    /// Each module's fade, from 0 (off) to 1 (on).
    pub fn fades(&self) -> [f32; MODULES] {
        self.fades.map(|f| f.value)
    }

    /// How far the wobble has each channel's delay from the centre, in ms.
    pub fn wobble_ms(&self) -> [f32; MAX_CHANNELS] {
        self.wobble.excursion_ms()
    }

    /// How much level the wear takes from each channel now, in dB: 0 or more.
    pub fn wear_db(&self) -> [f32; MAX_CHANNELS] {
        self.wear.loss_db()
    }

    /// Where the drift has Saturate's drive, for `SaturateSettings::drifted`.
    pub fn saturate_wander(&self) -> [f32; 1] {
        self.saturate_wander.values()
    }

    /// Where the drift has Degrade's settings, for `DegradeSettings::drifted`.
    pub fn degrade_wander(&self) -> [f32; 2] {
        self.degrade_wander.values()
    }

    /// Where the drift has Tone's settings, for `ToneSettings::drifted`.
    pub fn tone_wander(&self) -> [f32; 2] {
        self.tone_wander.values()
    }

    /// Where the drift has Space's settings, for `SpaceSettings::drifted`.
    pub fn space_wander(&self) -> [f32; 2] {
        self.space_wander.values()
    }

    /// The gain the input's level gives the noise now, through follow and duck.
    pub fn noise_input_gain(&self) -> f32 {
        self.noise.input_gain()
    }

    /// Processes one frame: `input` and `output` have one sample per channel, one or two.
    #[inline]
    pub fn process(&mut self, s: &Settings, input: &[f32], output: &mut [f32]) {
        let n = input.len().min(MAX_CHANNELS);
        let amounts = s.amounts();
        let mut w = [0.0f32; MODULES];
        for i in 0..MODULES {
            let was = self.fades[i].value;
            w[i] = self.fades[i].next(s.enabled[i] && amounts[i] > 0.0);
            // A module coming back on starts from silence, not from where it stopped.
            if was == 0.0 && w[i] > 0.0 {
                self.clear(Module::ALL[i], s);
            }
        }
        // Non-finite input is treated as silence, so one bad sample can't poison the room.
        let mut x = [0.0f32; MAX_CHANNELS];
        for c in 0..n {
            x[c] = if input[c].is_finite() { input[c] } else { 0.0 };
        }
        let clean = x;
        let mut a = [0.0f32; MAX_CHANNELS];
        let mut b = [0.0f32; MAX_CHANNELS];

        // Wobble: always pushes through the line, so a still line keeps the latency.
        self.wobble.process(&s.wobble, w[0] > 0.0, &x[..n], &mut a[..n], &mut b[..n]);
        for c in 0..n {
            x[c] = if w[0] >= 1.0 { a[c] } else { b[c] + w[0] * (a[c] - b[c]) };
        }

        // Saturate: the bypass delay always runs, so switching never jumps in time.
        for c in 0..n {
            b[c] = self.saturate_bypass[c].process(x[c]);
        }
        if w[1] > 0.0 {
            a = x;
            self.saturate.process(&s.saturate.drifted(self.saturate_wander.step()), &mut a[..n]);
            for c in 0..n {
                x[c] = b[c] + w[1] * (a[c] - b[c]);
            }
        } else {
            x = b;
        }

        // The dry signal, delayed by the chain's latency.
        let mut dry = [0.0f32; MAX_CHANNELS];
        for c in 0..n {
            dry[c] = self.dry[c].process(clean[c]);
        }
        self.noise.track(&dry[..n], s.noise.follow, s.noise.duck);

        if w[2] > 0.0 {
            a = x;
            self.wear.process(&s.wear, &mut a[..n]);
            mix_into(&mut x[..n], &a[..n], w[2]);
        }

        if w[3] > 0.0 {
            a = x;
            self.degrade.process(&s.degrade.drifted(self.degrade_wander.step()), &mut a[..n]);
            mix_into(&mut x[..n], &a[..n], w[3]);
        }

        if w[4] > 0.0 {
            self.noise.next(&s.noise.drifted(self.noise_wander.step()), w[4], &mut a[..n]);
            for c in 0..n {
                x[c] += a[c];
            }
        }

        if w[5] > 0.0 {
            a = x;
            self.tone.process(&s.tone.drifted(self.tone_wander.step()), &mut a[..n]);
            mix_into(&mut x[..n], &a[..n], w[5]);
        }

        if w[6] > 0.0 {
            let space = s.space.drifted(self.space_wander.step());
            self.space.process(&space, &x[..n], &mut a[..n]);
            let level = w[6] * space.amount.clamp(0.0, 1.0);
            for c in 0..n {
                x[c] += level * a[c];
            }
        }

        let mix = s.mix.clamp(0.0, 1.0);
        for c in 0..n {
            let y = if mix >= 1.0 { x[c] } else { dry[c] + mix * (x[c] - dry[c]) };
            output[c] = y * s.output;
        }
    }

    fn clear(&mut self, module: Module, s: &Settings) {
        match module {
            Module::Wobble => {}
            Module::Saturate => self.saturate.reset(s.saturate.kind),
            Module::Wear => {}
            Module::Degrade => self.degrade.reset(),
            Module::Noise => {}
            Module::Tone => self.tone.reset(),
            Module::Space => self.space.reset(),
        }
    }
}

/// Crossfades `x` towards `wet` by `w`, leaving it exactly `wet` at 1.
#[inline]
fn mix_into(x: &mut [f32], wet: &[f32], w: f32) {
    for (x, &y) in x.iter_mut().zip(wet) {
        *x = if w >= 1.0 { y } else { *x + w * (y - *x) };
    }
}
