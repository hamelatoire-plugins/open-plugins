//! Open Bass DI Preamp: the pedalboard's DI preamp as a plugin of its own, with a mid band that
//! sweeps. The sound is `crates/di-preamp`; this file holds the parameters and the plugin.

use di_preamp::{Settings, MAX_CHANNELS};
use engine::Engine;
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};

mod editor;
mod engine;
pub mod presets;

/// The Mid band's range, in Hz (ADR 0001).
pub const MID_MIN_HZ: f32 = 250.0;
pub const MID_MAX_HZ: f32 = 1_500.0;
/// The tone bands' range either side of flat, in dB.
pub const TONE_DB: f32 = 12.0;

/// What the audio thread hands to the editor.
pub struct Shared {
    /// The highest samples per channel since the editor last took them, as gains.
    pub input_peak: [AtomicF32; MAX_CHANNELS],
    pub output_peak: [AtomicF32; MAX_CHANNELS],
    pub sample_rate: AtomicF32,
    pub channels: AtomicUsize,
}

impl Default for Shared {
    fn default() -> Self {
        Self {
            input_peak: Default::default(),
            output_peak: Default::default(),
            sample_rate: AtomicF32::new(48_000.0),
            channels: AtomicUsize::new(MAX_CHANNELS),
        }
    }
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Voicing {
    /// A symmetric clipper: odd harmonics only.
    #[id = "tight"]
    #[name = "Tight"]
    Tight,
    /// A lopsided clipper, which adds even harmonics.
    #[id = "valve"]
    #[name = "Valve"]
    Valve,
}

/// The pedal's four choices of high-pass before the clipper.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum LowCut {
    #[id = "off"]
    #[name = "Off"]
    Off,
    #[id = "90"]
    #[name = "90 Hz"]
    Hz90,
    #[id = "120"]
    #[name = "120 Hz"]
    Hz120,
    #[id = "160"]
    #[name = "160 Hz"]
    Hz160,
}

impl LowCut {
    /// The cut's frequency, or 0 for off.
    pub fn hz(self) -> f32 {
        match self {
            Self::Off => 0.0,
            Self::Hz90 => 90.0,
            Self::Hz120 => 120.0,
            Self::Hz160 => 160.0,
        }
    }
}

#[derive(Params)]
pub struct PreampParams {
    #[id = "bypass"]
    pub bypass: BoolParam,
    #[id = "drive"]
    pub drive: FloatParam,
    #[id = "voicing"]
    pub voicing: EnumParam<Voicing>,
    #[id = "low_cut"]
    pub low_cut: EnumParam<LowCut>,
    #[id = "grunt"]
    pub grunt: FloatParam,
    #[id = "mid"]
    pub mid: FloatParam,
    #[id = "mid_freq"]
    pub mid_freq: FloatParam,
    #[id = "attack"]
    pub attack: FloatParam,
    #[id = "presence"]
    pub presence: FloatParam,
    #[id = "blend"]
    pub blend: FloatParam,
    #[id = "level"]
    pub level: FloatParam,

    /// The user preset last loaded or saved, so the menu still shows it after the editor or
    /// the project is reopened.
    #[persist = "user-preset"]
    pub user_preset: Arc<RwLock<String>>,
}

fn percent(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_smoother(SmoothingStyle::Linear(30.0))
        .with_unit(" %")
        .with_value_to_string(formatters::v2s_f32_percentage(0))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

fn decibels(name: &str, default: f32, min: f32, max: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min, max })
        .with_smoother(SmoothingStyle::Linear(30.0))
        .with_step_size(0.1)
        .with_unit(" dB")
        .with_value_to_string(formatters::v2s_f32_rounded(1))
}

impl Default for PreampParams {
    /// The pedal's defaults, with the mid at its lower position, and the level lowered to about the
    /// input's (ADR 0001).
    fn default() -> Self {
        Self {
            bypass: BoolParam::new("Bypass", false).make_bypass(),
            drive: percent("Drive", 0.5),
            voicing: EnumParam::new("Voicing", Voicing::Tight),
            low_cut: EnumParam::new("Low cut", LowCut::Hz120),
            grunt: decibels("Grunt", 0.0, -TONE_DB, TONE_DB),
            mid: decibels("Mid", 0.0, -TONE_DB, TONE_DB),
            mid_freq: FloatParam::new(
                "Mid frequency",
                500.0,
                FloatRange::Skewed { min: MID_MIN_HZ, max: MID_MAX_HZ, factor: FloatRange::skew_factor(-1.0) },
            )
            .with_smoother(SmoothingStyle::Logarithmic(30.0))
            .with_step_size(1.0)
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),
            attack: decibels("Attack", 0.0, -TONE_DB, TONE_DB),
            presence: decibels("Presence", 0.0, -TONE_DB, TONE_DB),
            blend: percent("Blend", 0.0),
            level: decibels("Level", -12.0, -24.0, 12.0),
            user_preset: Arc::new(RwLock::new(String::new())),
        }
    }
}

impl PreampParams {
    /// The settings with each knob read by `value`.
    fn settings_by(&self, value: impl Fn(&FloatParam) -> f32) -> Settings {
        Settings {
            on: !self.bypass.value(),
            blend: value(&self.blend),
            drive: value(&self.drive),
            valve: self.voicing.value() == Voicing::Valve,
            low_cut_hz: self.low_cut.value().hz(),
            grunt_db: value(&self.grunt),
            mid_db: value(&self.mid),
            mid_hz: value(&self.mid_freq),
            attack_db: value(&self.attack),
            presence_db: value(&self.presence),
            level_db: value(&self.level),
        }
    }

    /// The settings at the parameters' unsmoothed values, as the editor draws them.
    pub fn settings(&self) -> Settings {
        self.settings_by(FloatParam::value)
    }
}

pub struct BassDiPreamp {
    params: Arc<PreampParams>,
    shared: Arc<Shared>,
    editor_state: Arc<EguiEditorState>,
    /// Created in `activate`, once the sample rate is known.
    engine: Option<Engine>,
}

impl Default for BassDiPreamp {
    fn default() -> Self {
        Self {
            params: Arc::new(PreampParams::default()),
            shared: Arc::new(Shared::default()),
            editor_state: editor::default_state(),
            engine: None,
        }
    }
}

/// Raises a peak the editor reads.
fn publish(peak: &AtomicF32, value: f32) {
    if value > peak.load(Ordering::Relaxed) {
        peak.store(value, Ordering::Relaxed);
    }
}

impl Plugin for BassDiPreamp {
    const NAME: &'static str = "Open Bass DI Preamp";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(1),
            ..AudioIOLayout::const_default()
        },
    ];

    type Editor = editor::Editor;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        editor::create(self.editor_state.clone(), self.params.clone(), self.shared.clone())
    }

    fn activate(&mut self, layout: &AudioIOLayout, buffer_config: &BufferConfig, _context: &mut impl ActivateContext<Self>) -> bool {
        let sample_rate = buffer_config.sample_rate;
        self.shared.sample_rate.store(sample_rate, Ordering::Relaxed);
        let channels = layout.main_output_channels.map_or(MAX_CHANNELS, |n| n.get() as usize);
        self.shared.channels.store(channels, Ordering::Relaxed);
        self.engine = Some(Engine::new(sample_rate, &self.params.settings()));
        true
    }

    fn reset(&mut self) {
        if let Some(engine) = self.engine.as_mut() {
            engine.reset();
        }
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, _context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        let Some(engine) = self.engine.as_mut() else {
            return ProcessStatus::Normal;
        };
        let (mut input_peak, mut output_peak) = ([0.0_f32; MAX_CHANNELS], [0.0_f32; MAX_CHANNELS]);
        for mut samples in buffer.iter_samples() {
            let settings = self.params.settings_by(|p| p.smoothed.next());
            let channels = samples.len().min(MAX_CHANNELS);
            let mut frame = [0.0_f32; MAX_CHANNELS];
            for ((x, sample), peak) in frame.iter_mut().zip(samples.iter_mut()).zip(&mut input_peak) {
                // Non-finite input is silence.
                *x = if sample.is_finite() { *sample } else { 0.0 };
                *peak = peak.max(x.abs());
            }
            engine.process(&settings, &mut frame[..channels]);
            for ((x, sample), peak) in frame.iter().zip(samples.iter_mut()).zip(&mut output_peak) {
                // An input near the largest number there is overflows in the drive.
                *sample = if x.is_finite() { *x } else { 0.0 };
                *peak = peak.max(sample.abs());
            }
        }
        if self.editor_state.is_open() {
            for (shared, peak) in self.shared.input_peak.iter().zip(input_peak).chain(self.shared.output_peak.iter().zip(output_peak)) {
                publish(shared, peak);
            }
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for BassDiPreamp {
    const CLAP_ID: &'static str = "com.hamelatoire.bass-di-preamp";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("A bass DI preamp with two voicings, a sweepable mid and a clean blend");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::Distortion, ClapFeature::Equalizer, ClapFeature::Mono, ClapFeature::Stereo];
}

impl Vst3Plugin for BassDiPreamp {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireBDiP_";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Distortion, Vst3SubCategory::Eq];
}

nice_export_clap!(BassDiPreamp);
nice_export_vst3!(BassDiPreamp);

#[cfg(test)]
conformance::conforms!(BassDiPreamp);

#[cfg(test)]
mod tests {
    use super::*;
    use presets::{KEPT, PRESETS};
    use user_presets::current;

    const SR: f32 = 48_000.0;

    fn set_plain<P: Param>(param: &P, value: P::Plain) {
        // SAFETY: the parameter outlives the call, and nothing else reads it meanwhile.
        unsafe { param.as_ptr()._internal_set_normalized_value(param.preview_normalized(value)) };
    }

    /// Sets every parameter the preset sets, as applying it through the host would.
    fn load(params: &PreampParams, preset: &user_presets::Preset) {
        for (ptr, t) in preset.targets(params, &KEPT) {
            // SAFETY: the pointers are into `params`, which outlives them.
            unsafe { ptr._internal_set_normalized_value(t) };
        }
    }

    /// One second of a plucked bass line: E, A, D and G with a few harmonics.
    fn bass_line() -> Vec<f32> {
        (0..SR as usize)
            .map(|i| {
                let note = i / 12_000;
                let t = (i % 12_000) as f32 / SR;
                let f0 = [41.2, 55.0, 73.4, 98.0][note % 4];
                let partials = [0.5, 0.35, 0.2, 0.12, 0.08, 0.05, 0.03, 0.02];
                let wave: f32 = partials
                    .iter()
                    .enumerate()
                    .map(|(k, a)| {
                        let n = (k + 1) as f32;
                        a * (std::f32::consts::TAU * f0 * n * t).sin() * (-t * 2.0 * n).exp()
                    })
                    .sum();
                0.4 * wave * (t / 0.002).min(1.0)
            })
            .collect()
    }

    fn play(s: &Settings, input: &[f32]) -> Vec<f32> {
        let mut engine = Engine::new(SR, s);
        input
            .iter()
            .map(|&x| {
                let mut frame = [x];
                engine.process(s, &mut frame);
                frame[0]
            })
            .collect()
    }

    /// The level above 60 Hz-ish, where a small speaker or an ear at low volume hears a bass: the
    /// low cut takes energy off the bottom that hardly counts towards loudness.
    fn loudness_db(x: &[f32]) -> f32 {
        let mut filter = pedal_blocks::Biquad::new(pedal_blocks::Coeffs::highpass(SR, 100.0, 0.5));
        let power: f32 = x.iter().map(|&v| filter.process(v).powi(2)).sum::<f32>() / x.len() as f32;
        10.0 * power.log10()
    }

    #[test]
    fn param_defaults_are_the_pedals_but_for_the_level() {
        // Open Bass Pedalboard's `Settings::default`, but on, and with its level of 0 dB lowered.
        let pedal = Settings {
            on: true,
            blend: 0.0,
            drive: 0.5,
            valve: false,
            low_cut_hz: 120.0,
            grunt_db: 0.0,
            mid_db: 0.0,
            mid_hz: 500.0,
            attack_db: 0.0,
            presence_db: 0.0,
            level_db: -12.0,
        };
        assert_eq!(PreampParams::default().settings(), pedal);
    }

    #[test]
    fn the_mid_sweeps_over_its_whole_range_on_the_audio_path() {
        // The band's gain at its own frequency, set through the parameters.
        let gain = |params: &PreampParams, hz: f32| {
            let input: Vec<f32> = (0..24_000).map(|i| 1e-3 * (std::f32::consts::TAU * hz * i as f32 / SR).sin()).collect();
            let y = play(&params.settings(), &input);
            y[12_000..].iter().fold(0f32, |a, v| a.max(v.abs()))
        };
        for hz in [MID_MIN_HZ, 500.0, 800.0, MID_MAX_HZ] {
            let params = PreampParams::default();
            set_plain(&params.mid_freq, hz);
            assert!((params.mid_freq.value() - hz).abs() < 1.0);
            let flat = gain(&params, hz);
            set_plain(&params.mid, 9.0);
            let db = 20.0 * (gain(&params, hz) / flat).log10();
            assert!((db - 9.0).abs() < 0.2, "{db} dB at {hz} Hz");
        }
    }

    #[test]
    fn the_defaults_and_every_preset_are_about_as_loud_as_the_bass_they_are_given() {
        let input = bass_line();
        let dry = loudness_db(&input);
        let mut wrong = Vec::new();
        for preset in std::iter::once(None).chain(PRESETS.iter().map(Some)) {
            let params = PreampParams::default();
            if let Some(preset) = preset {
                load(&params, preset);
            }
            let name = preset.map_or("The defaults", |p| p.name);
            let y = play(&params.settings(), &input);
            assert!(y.iter().all(|v| v.is_finite()), "{name}");
            let over = loudness_db(&y) - dry;
            let peak = y.iter().fold(0f32, |a, v| a.max(v.abs()));
            println!("{name:<20} {over:+.1} dB, peak {peak:.2}");
            if over.abs() > 1.0 || peak > 1.0 {
                wrong.push(format!("{name}: {over:+.1} dB, peak {peak:.2}"));
            }
        }
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    #[test]
    fn presets_name_real_parameters_in_range() {
        let params = PreampParams::default();
        let map = params.param_map();
        let mut names: Vec<_> = PRESETS.iter().map(|p| p.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), PRESETS.len(), "preset names must be unique");
        for preset in &PRESETS {
            for &(id, plain) in preset.values {
                assert!(!KEPT.contains(&id), "{}: sets kept parameter {id}", preset.name);
                let (_, ptr, _) = map.iter().find(|(i, _, _)| i == id).unwrap_or_else(|| panic!("{}: no parameter {id}", preset.name));
                // SAFETY: the pointers are into `params`, which outlives them.
                let back = unsafe { ptr.preview_plain(ptr.preview_normalized(plain)) };
                assert!((back - plain).abs() <= plain.abs() * 1e-3 + 1e-3, "{}: {id} = {plain} comes back as {back}", preset.name);
            }
        }
    }

    #[test]
    fn an_applied_preset_is_recognised_until_a_knob_moves() {
        let params = PreampParams::default();
        for preset in &PRESETS {
            load(&params, preset);
            set_plain(&params.bypass, true);
            assert_eq!(current(&PRESETS, &params, &KEPT).map(|p| p.name), Some(preset.name), "the bypass doesn't count");
        }
        set_plain(&params.drive, 0.99);
        assert!(current(&PRESETS, &params, &KEPT).is_none());
    }

    #[test]
    fn the_selected_user_preset_is_saved_with_the_session() {
        let params = PreampParams::default();
        *params.user_preset.write().unwrap() = "My DI".to_owned();
        let saved = params.serialize_fields();
        assert!(saved.contains_key("user-preset"));
        let loaded = PreampParams::default();
        loaded.deserialize_fields(&saved);
        assert_eq!(loaded.user_preset.read().unwrap().as_str(), "My DI");
    }

    #[test]
    fn saved_identities_are_the_ones_the_adr_lists() {
        // ADR 0002.
        let ids: Vec<String> = PreampParams::default().param_map().into_iter().map(|(id, _, _)| id).collect();
        assert_eq!(ids, ["bypass", "drive", "voicing", "low_cut", "grunt", "mid", "mid_freq", "attack", "presence", "blend", "level"]);
        assert_eq!(Voicing::ids(), Some(&["tight", "valve"][..]));
        assert_eq!(LowCut::ids(), Some(&["off", "90", "120", "160"][..]));
        assert_eq!(BassDiPreamp::CLAP_ID, "com.hamelatoire.bass-di-preamp");
        assert_eq!(&BassDiPreamp::VST3_CLASS_ID, b"HamelatoireBDiP_");
        assert_eq!(BassDiPreamp::NAME, "Open Bass DI Preamp", "it names the user presets' folder");
    }

    #[test]
    fn processing_never_allocates() {
        let params = PreampParams::default();
        let mut engine = Engine::new(SR, &params.settings());
        nice_assert_no_alloc::assert_no_alloc(|| {
            for i in 0..9_600 {
                let mut s = params.settings_by(|p| p.smoothed.next());
                s.valve = i % 3_000 < 1_500;
                s.on = i % 4_000 < 3_000;
                engine.process(&s, &mut [0.3, -0.3]);
            }
            engine.reset();
        });
    }

    #[test]
    fn extreme_settings_stay_finite() {
        for valve in [false, true] {
            for low_cut_hz in [0.0, 160.0] {
                for mid_hz in [MID_MIN_HZ, MID_MAX_HZ] {
                    let s = Settings {
                        drive: 1.0,
                        valve,
                        low_cut_hz,
                        mid_hz,
                        grunt_db: TONE_DB,
                        mid_db: TONE_DB,
                        attack_db: TONE_DB,
                        presence_db: TONE_DB,
                        level_db: 12.0,
                        ..PreampParams::default().settings()
                    };
                    let input: Vec<f32> = (0..9_600).map(|i| if i / 200 % 2 == 0 { 4.0 } else { -4.0 }).collect();
                    assert!(play(&s, &input).iter().all(|v| v.is_finite()), "{s:?}");
                }
            }
        }
    }
}
