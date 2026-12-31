use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};

pub mod accessibility;
pub mod characters;
pub mod compressor;
pub mod dynamics;
mod editor;
pub mod matching;
pub mod presets;
pub mod saturation;

use crate::characters::{Character, Curve};
use crate::dynamics::detector::Detection;
use crate::dynamics::gain_computer::GainComputer;
use crate::dynamics::{gain_to_db, FLOOR_DB};
use compressor::{lookahead_samples, Compressor, Settings, MAX_CHANNELS, MAX_LOOKAHEAD_MS};

/// How many points the gain reduction history keeps: one every 10 ms, so about 4 seconds.
pub const GRAPH_LENGTH: usize = 400;
/// How long Lookahead has to hold still before the host is asked to restart the plugin.
const LOOKAHEAD_SETTLE_SECONDS: f32 = 0.5;
/// Ratio values at or above this are ∞:1.
pub const RATIO_INFINITE: f32 = 40.0;

/// What the audio thread hands to the editor. Levels are in dB.
pub struct Shared {
    /// The peak of each input and output channel since the editor last read it. The editor
    /// swaps them back to the floor, so peaks between frames aren't lost.
    pub input_peak: [AtomicF32; MAX_CHANNELS],
    pub output_peak: [AtomicF32; MAX_CHANNELS],
    /// The deepest gain reduction since the editor last read it.
    pub gain_reduction: AtomicF32,
    /// The detector's highest level in the last block, for the dot on the transfer curve.
    pub level: AtomicF32,
    pub channels: AtomicUsize,
    /// Whether the host feeds the sidechain input anything.
    pub sidechain_connected: AtomicBool,
    /// The latency of the lookahead, in seconds.
    pub latency_seconds: AtomicF32,
    /// Whether Lookahead is set to something other than what's running, which takes a restart
    /// by the host (ADR 0017).
    pub lookahead_pending: AtomicBool,
    /// The input's peak and the deepest gain reduction for each 10 ms, in rings that
    /// `graph_head` points one past the end of.
    pub graph_input: Box<[AtomicF32]>,
    pub graph_reduction: Box<[AtomicF32]>,
    pub graph_head: AtomicUsize,
}

impl Default for Shared {
    fn default() -> Self {
        let floor = || AtomicF32::new(FLOOR_DB);
        Self {
            input_peak: [floor(), floor()],
            output_peak: [floor(), floor()],
            gain_reduction: AtomicF32::new(0.0),
            level: floor(),
            channels: AtomicUsize::new(2),
            sidechain_connected: AtomicBool::new(false),
            latency_seconds: AtomicF32::new(0.0),
            lookahead_pending: AtomicBool::new(false),
            graph_input: (0..GRAPH_LENGTH).map(|_| floor()).collect(),
            graph_reduction: (0..GRAPH_LENGTH).map(|_| AtomicF32::new(0.0)).collect(),
            graph_head: AtomicUsize::new(0),
        }
    }
}

fn store_max(atomic: &AtomicF32, value: f32) {
    if value > atomic.load(Ordering::Relaxed) {
        atomic.store(value, Ordering::Relaxed);
    }
}

fn store_min(atomic: &AtomicF32, value: f32) {
    if value < atomic.load(Ordering::Relaxed) {
        atomic.store(value, Ordering::Relaxed);
    }
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetectionParam {
    #[id = "peak"]
    #[name = "Peak"]
    Peak,
    #[id = "rms"]
    #[name = "RMS"]
    Rms,
}

/// The kinds of compressor (ADR 0023).
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharacterParam {
    #[id = "clean"]
    #[name = "Clean"]
    Clean,
    #[id = "optical"]
    #[name = "Optical"]
    Optical,
    #[id = "fet"]
    #[name = "FET"]
    Fet,
    #[id = "vca"]
    #[name = "VCA"]
    Vca,
    #[id = "valve"]
    #[name = "Valve"]
    Valve,
}

impl CharacterParam {
    pub fn character(self) -> Character {
        match self {
            CharacterParam::Clean => Character::Clean,
            CharacterParam::Optical => Character::Optical,
            CharacterParam::Fet => Character::Fet,
            CharacterParam::Vca => Character::Vca,
            CharacterParam::Valve => Character::Valve,
        }
    }
}

#[derive(Params)]
pub struct CompressorParams {
    /// The user preset last loaded or saved, so the menu still shows it after the editor or
    /// the project is reopened (ADR 0015). Not a parameter: it isn't part of the sound.
    #[persist = "user-preset"]
    pub user_preset: Arc<RwLock<String>>,
    #[id = "threshold"]
    pub threshold: FloatParam,
    /// 1:1 up to [`RATIO_INFINITE`], which is ∞:1.
    #[id = "ratio"]
    pub ratio: FloatParam,
    /// The width of the soft knee, centred on the threshold. Zero is a hard knee.
    #[id = "knee"]
    pub knee: FloatParam,
    #[id = "attack"]
    pub attack: FloatParam,
    #[id = "release"]
    pub release: FloatParam,
    /// Program-dependent release in place of the Release knob.
    #[id = "auto_release"]
    pub auto_release: BoolParam,
    #[id = "detection"]
    pub detection: EnumParam<DetectionParam>,
    #[id = "makeup"]
    pub makeup: FloatParam,
    /// Makeup worked out from the curve, in place of the Makeup knob.
    #[id = "auto_makeup"]
    pub auto_makeup: BoolParam,
    /// The compressed sound over the dry one, for parallel compression.
    #[id = "mix"]
    pub mix: FloatParam,
    #[id = "link"]
    pub link: FloatParam,
    /// Detect on the sidechain input instead of the main input.
    #[id = "sidechain"]
    pub sidechain: BoolParam,
    #[id = "sc_hpf"]
    pub sidechain_hpf: BoolParam,
    #[id = "sc_hpf_freq"]
    pub sidechain_hpf_freq: FloatParam,
    /// Hear the (filtered) sidechain.
    #[id = "sc_listen"]
    pub listen: BoolParam,
    #[id = "lookahead"]
    pub lookahead: FloatParam,
    /// The kind of compressor.
    #[id = "character"]
    pub character: EnumParam<CharacterParam>,
    /// How much of the character's harmonics.
    #[id = "saturation"]
    pub saturation: FloatParam,
    /// Compresses more at about the same loudness.
    #[id = "compression"]
    pub compression: FloatParam,
}

fn percent(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_smoother(SmoothingStyle::Linear(30.0))
        .with_unit("%")
        .with_value_to_string(formatters::v2s_f32_percentage(0))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

/// Each switch to fewer decimals is where the rounded text reaches it, so the text reads back as itself.
fn milliseconds(name: &str, default: f32, min: f32, max: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Skewed { min, max, factor: FloatRange::skew_factor(-2.0) })
        .with_unit(" ms")
        .with_value_to_string(Arc::new(|v| {
            if v < 9.995 {
                format!("{v:.2}")
            } else if v < 99.95 {
                format!("{v:.1}")
            } else {
                format!("{v:.0}")
            }
        }))
}

/// "4.0:1", or "∞:1" at the top of the range. Just under the top keeps its decimal: "40:1" would
/// read back as ∞.
pub fn ratio_to_string(ratio: f32) -> String {
    if ratio >= RATIO_INFINITE {
        "∞:1".to_owned()
    } else if ratio < 10.0 || ratio >= RATIO_INFINITE - 0.5 {
        format!("{ratio:.1}:1")
    } else {
        format!("{ratio:.0}:1")
    }
}

fn string_to_ratio(text: &str) -> Option<f32> {
    let text = text.trim().trim_end_matches(":1").trim();
    if matches!(text, "∞" | "inf" | "Inf") {
        Some(RATIO_INFINITE)
    } else {
        text.parse().ok()
    }
}

/// The ratio a parameter value means: the top of the range is ∞.
pub fn ratio_value(param: f32) -> f32 {
    if param >= RATIO_INFINITE {
        f32::INFINITY
    } else {
        param
    }
}

impl Default for CompressorParams {
    fn default() -> Self {
        Self {
            user_preset: Arc::new(RwLock::new(String::new())),
            threshold: FloatParam::new("Threshold", -18.0, FloatRange::Linear { min: -60.0, max: 0.0 })
                .with_smoother(SmoothingStyle::Linear(20.0))
                .with_step_size(0.1)
                .with_unit(" dB")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
            ratio: FloatParam::new(
                "Ratio",
                4.0,
                FloatRange::Skewed { min: 1.0, max: RATIO_INFINITE, factor: FloatRange::skew_factor(-2.0) },
            )
            .with_step_size(0.1)
            .with_value_to_string(Arc::new(ratio_to_string))
            .with_string_to_value(Arc::new(string_to_ratio)),
            knee: FloatParam::new("Knee", 6.0, FloatRange::Linear { min: 0.0, max: 24.0 }).with_step_size(0.1).with_unit(" dB"),
            attack: milliseconds("Attack", 10.0, 0.05, 250.0),
            release: milliseconds("Release", 150.0, 5.0, 2_500.0),
            auto_release: BoolParam::new("Auto release", false),
            detection: EnumParam::new("Detection", DetectionParam::Peak),
            makeup: FloatParam::new("Makeup", 0.0, FloatRange::Linear { min: -12.0, max: 24.0 })
                .with_smoother(SmoothingStyle::Linear(30.0))
                .with_step_size(0.1)
                .with_unit(" dB")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
            auto_makeup: BoolParam::new("Auto makeup", false),
            mix: percent("Mix", 1.0),
            link: percent("Stereo link", 1.0),
            sidechain: BoolParam::new("External sidechain", false),
            sidechain_hpf: BoolParam::new("Sidechain filter", false),
            sidechain_hpf_freq: FloatParam::new(
                "Sidechain filter frequency",
                100.0,
                FloatRange::Skewed { min: 20.0, max: 1_000.0, factor: FloatRange::skew_factor(-1.5) },
            )
            .with_step_size(1.0)
            .with_unit(" Hz"),
            listen: BoolParam::new("Sidechain listen", false),
            lookahead: FloatParam::new("Lookahead", 0.0, FloatRange::Linear { min: 0.0, max: MAX_LOOKAHEAD_MS })
                .with_step_size(0.1)
                .with_unit(" ms"),
            character: EnumParam::new("Character", CharacterParam::Clean),
            saturation: percent("Saturation", 0.0),
            compression: percent("Compression", 0.0),
        }
    }
}

impl CompressorParams {
    /// The static curve that is applied, without smoothing.
    pub fn curve(&self) -> Curve {
        self.settings().applied_curve()
    }

    /// The settings the knobs are at, without smoothing.
    pub fn settings(&self) -> Settings {
        Settings {
            curve: GainComputer {
                threshold_db: self.threshold.value(),
                ratio: ratio_value(self.ratio.value()),
                knee_db: self.knee.value(),
            },
            attack_ms: self.attack.value(),
            release_ms: self.release.value(),
            auto_release: self.auto_release.value(),
            detection: match self.detection.value() {
                DetectionParam::Peak => Detection::Peak,
                DetectionParam::Rms => Detection::Rms,
            },
            makeup_db: self.makeup.value(),
            auto_makeup: self.auto_makeup.value(),
            mix: self.mix.value(),
            link: self.link.value(),
            sidechain_hpf_hz: self.sidechain_hpf.value().then(|| self.sidechain_hpf_freq.value()),
            listen: self.listen.value(),
            lookahead_ms: self.lookahead.value(),
            character: self.character.value().character(),
            saturation: self.saturation.value(),
            compression: self.compression.value(),
        }
    }

    /// The settings for the next sample, with the smoothed values advanced by one.
    fn next_settings(&self) -> Settings {
        let settings = self.settings();
        Settings {
            curve: GainComputer { threshold_db: self.threshold.smoothed.next(), ..settings.curve },
            makeup_db: self.makeup.smoothed.next(),
            mix: self.mix.smoothed.next(),
            link: self.link.smoothed.next(),
            saturation: self.saturation.smoothed.next(),
            compression: self.compression.smoothed.next(),
            ..settings
        }
    }
}

pub struct OpenCompressor {
    params: Arc<CompressorParams>,
    editor_state: Arc<EguiEditorState>,
    shared: Arc<Shared>,
    /// Created in `activate()`, once the sample rate is known.
    compressor: Option<Compressor>,
    sample_rate: f32,
    /// The lookahead that's running, fixed in `activate()` with the latency it adds (ADR 0017).
    lookahead_ms: f32,
    /// A different lookahead the knob asks for, in samples, and for how many samples it has.
    wanted_lookahead: usize,
    wanted_for: usize,
    /// The lookahead, in samples, the host has been asked to restart for.
    restart_requested: usize,
    /// The input's peak and the deepest gain reduction since the last graph point, and how
    /// many samples they cover.
    graph_input: f32,
    graph_reduction: f32,
    graph_count: usize,
}

impl Default for OpenCompressor {
    fn default() -> Self {
        Self {
            params: Arc::new(CompressorParams::default()),
            editor_state: editor::default_state(),
            shared: Arc::new(Shared::default()),
            compressor: None,
            sample_rate: 48_000.0,
            lookahead_ms: 0.0,
            wanted_lookahead: 0,
            wanted_for: 0,
            restart_requested: 0,
            graph_input: 0.0,
            graph_reduction: 0.0,
            graph_count: 0,
        }
    }
}

impl OpenCompressor {
    fn publish_latency(&self, samples: usize) {
        self.shared.latency_seconds.store(samples as f32 / self.sample_rate, Ordering::Relaxed);
    }

    /// Asks the host to restart the plugin once Lookahead has settled on a value other than the
    /// running one, since the latency may only change in `activate()` (ADR 0017). Waiting for it
    /// to settle keeps a knob drag from restarting the plugin over and over.
    fn follow_lookahead(&mut self, block: usize, running: usize, context: &mut impl ProcessContext<Self>) {
        let wanted = lookahead_samples(self.params.lookahead.value(), self.sample_rate);
        self.shared.lookahead_pending.store(wanted != running, Ordering::Relaxed);
        if wanted != self.wanted_lookahead {
            self.wanted_lookahead = wanted;
            self.wanted_for = 0;
        }
        if wanted == running {
            self.restart_requested = running;
        } else if wanted != self.restart_requested {
            self.wanted_for += block;
            if self.wanted_for >= (self.sample_rate * LOOKAHEAD_SETTLE_SECONDS) as usize {
                self.restart_requested = wanted;
                context.request_restart();
            }
        }
    }
}

/// The main input and output with a sidechain input of the same width.
const fn layout(channels: u32, sidechain: &'static [NonZeroU32]) -> AudioIOLayout {
    AudioIOLayout {
        main_input_channels: NonZeroU32::new(channels),
        main_output_channels: NonZeroU32::new(channels),
        aux_input_ports: sidechain,
        names: PortNames {
            layout: None,
            main_input: Some("Input"),
            main_output: Some("Output"),
            aux_inputs: &["Sidechain"],
            aux_outputs: &[],
        },
        ..AudioIOLayout::const_default()
    }
}

impl Plugin for OpenCompressor {
    const NAME: &'static str = "Open Compressor";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[layout(2, &[new_nonzero_u32(2)]), layout(1, &[new_nonzero_u32(1)])];

    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type Editor = editor::Editor;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        editor::create(self.editor_state.clone(), self.params.clone(), self.shared.clone())
    }

    fn activate(
        &mut self,
        audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.sample_rate = buffer_config.sample_rate;
        let mut compressor = Compressor::new(self.sample_rate);
        self.lookahead_ms = self.params.lookahead.value();
        compressor.set(&self.params.next_settings());
        // Starts with the saturation and the Compression knob's match where they are, not on their way.
        compressor.reset();
        self.wanted_lookahead = compressor.latency();
        self.restart_requested = compressor.latency();
        self.wanted_for = 0;
        self.shared.lookahead_pending.store(false, Ordering::Relaxed);
        context.set_latency_samples(compressor.latency() as u32);
        self.publish_latency(compressor.latency());
        self.compressor = Some(compressor);
        let channels = audio_io_layout.main_output_channels.map_or(2, |c| c.get() as usize);
        self.shared.channels.store(channels.min(MAX_CHANNELS), Ordering::Relaxed);
        true
    }

    fn reset(&mut self) {
        if let Some(compressor) = self.compressor.as_mut() {
            compressor.reset();
        }
    }

    fn process(&mut self, buffer: &mut Buffer, aux: &mut AuxiliaryBuffers, context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        let Some(mut compressor) = self.compressor.take() else {
            return ProcessStatus::Normal;
        };
        let params = self.params.clone();
        let shared = self.shared.clone();
        let graph_block = (self.sample_rate / 100.0) as usize;

        let sidechain = aux.inputs.first().map(|b| b.as_slice_immutable()).filter(|s| !s.is_empty());
        let external = params.sidechain.value() && sidechain.is_some();
        let connected = sidechain.is_some_and(|s| s.iter().any(|c| c.iter().any(|&x| x != 0.0)));
        if connected {
            shared.sidechain_connected.store(true, Ordering::Relaxed);
        }

        // Non-finite input is silence, in the sidechain too.
        let clean = |x: f32| if x.is_finite() { x } else { 0.0 };
        let mut input = [0.0; MAX_CHANNELS];
        let mut key = [0.0; MAX_CHANNELS];
        let mut output = [0.0; MAX_CHANNELS];
        let mut in_peak = [0.0f32; MAX_CHANNELS];
        let mut out_peak = [0.0f32; MAX_CHANNELS];
        let mut deepest = 0.0f32;
        let mut level = FLOOR_DB;
        for (i, mut samples) in buffer.iter_samples().enumerate() {
            let mut settings = params.next_settings();
            settings.lookahead_ms = self.lookahead_ms;
            compressor.set(&settings);
            let channels = samples.len().min(MAX_CHANNELS);
            for c in 0..channels {
                input[c] = samples.get_mut(c).copied().map_or(0.0, clean);
                in_peak[c] = in_peak[c].max(input[c].abs());
            }
            let key_channels = match (external, sidechain) {
                (true, Some(sc)) => {
                    let n = sc.len().min(MAX_CHANNELS);
                    for (c, k) in key[..n].iter_mut().enumerate() {
                        *k = sc[c].get(i).copied().map_or(0.0, clean);
                    }
                    n
                }
                _ => {
                    key[..channels].copy_from_slice(&input[..channels]);
                    channels
                }
            };
            let frame = compressor.process(&input[..channels], &key[..key_channels], &mut output[..channels]);
            for c in 0..channels {
                if let Some(sample) = samples.get_mut(c) {
                    *sample = output[c];
                }
                out_peak[c] = out_peak[c].max(output[c].abs());
            }
            deepest = deepest.min(frame.gain_reduction_db);
            level = level.max(frame.level_db);

            self.graph_input = self.graph_input.max(input[..channels].iter().fold(0.0, |m, x| m.max(x.abs())));
            self.graph_reduction = self.graph_reduction.min(frame.gain_reduction_db);
            self.graph_count += 1;
            if self.graph_count >= graph_block {
                let head = shared.graph_head.load(Ordering::Relaxed);
                shared.graph_input[head].store(gain_to_db(self.graph_input), Ordering::Relaxed);
                shared.graph_reduction[head].store(self.graph_reduction, Ordering::Relaxed);
                shared.graph_head.store((head + 1) % GRAPH_LENGTH, Ordering::Relaxed);
                self.graph_input = 0.0;
                self.graph_reduction = 0.0;
                self.graph_count = 0;
            }
        }

        self.follow_lookahead(buffer.samples(), compressor.latency(), context);
        for c in 0..MAX_CHANNELS {
            store_max(&shared.input_peak[c], gain_to_db(in_peak[c]));
            store_max(&shared.output_peak[c], gain_to_db(out_peak[c]));
        }
        store_min(&shared.gain_reduction, deepest);
        shared.level.store(level, Ordering::Relaxed);
        self.compressor = Some(compressor);
        ProcessStatus::Normal
    }
}

impl ClapPlugin for OpenCompressor {
    const CLAP_ID: &'static str = "com.hamelatoire.compressor";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("A compressor with soft knee, sidechain, lookahead and parallel mix");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::Compressor, ClapFeature::Mono, ClapFeature::Stereo];
}

impl Vst3Plugin for OpenCompressor {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireCompr";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Dynamics];
}

nice_export_clap!(OpenCompressor);
nice_export_vst3!(OpenCompressor);

#[cfg(test)]
conformance::conforms!(OpenCompressor);

#[cfg(test)]
mod character_tests;
#[cfg(test)]
mod host_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratio_text_round_trips() {
        assert_eq!(ratio_to_string(4.0), "4.0:1");
        assert_eq!(ratio_to_string(20.0), "20:1");
        assert_eq!(ratio_to_string(RATIO_INFINITE), "∞:1");
        assert_eq!(ratio_to_string(39.6), "39.6:1");
        assert_eq!(string_to_ratio("39.6:1"), Some(39.6));
        assert_eq!(string_to_ratio("4:1"), Some(4.0));
        assert_eq!(string_to_ratio("∞:1"), Some(RATIO_INFINITE));
        assert!(ratio_value(RATIO_INFINITE).is_infinite());
        assert_eq!(ratio_value(2.5), 2.5);
    }

    #[test]
    fn a_threshold_just_under_zero_shows_no_minus_sign() {
        let threshold = CompressorParams::default().threshold;
        assert_eq!(threshold.normalized_value_to_string(threshold.preview_normalized(-0.04), true), "0.0 dB");
    }

    /// Sets a parameter the way a host does.
    fn set_plain<P: Param>(param: &P, value: P::Plain) {
        // SAFETY: the parameter outlives the call, and nothing else reads it meanwhile.
        unsafe { param.as_ptr()._internal_set_normalized_value(param.preview_normalized(value)) };
    }

    #[test]
    fn a_session_saved_with_the_old_view_setting_still_opens() {
        let params = CompressorParams::default();
        *params.user_preset.write().unwrap() = "Mine".into();
        let mut saved = params.serialize_fields();
        saved.insert("advanced_view".into(), "true".into());
        let loaded = CompressorParams::default();
        loaded.deserialize_fields(&saved);
        assert_eq!(*loaded.user_preset.read().unwrap(), "Mine");
        assert!(!loaded.serialize_fields().contains_key("advanced_view"));
    }

    /// Sets every parameter a preset sets, the way a host does.
    fn load(params: &CompressorParams, preset: &user_presets::Preset) {
        for (ptr, t) in preset.targets(params, &presets::KEPT) {
            // SAFETY: the parameters outlive the call, and nothing else reads them meanwhile.
            unsafe { ptr._internal_set_normalized_value(t) };
        }
    }

    #[test]
    fn nan_free_through_every_preset() {
        for preset in &presets::PRESETS {
            let params = CompressorParams::default();
            load(&params, preset);
            for p in [&params.threshold, &params.makeup, &params.mix, &params.link, &params.saturation, &params.compression] {
                p.smoothed.reset(p.value());
            }
            let mut compressor = Compressor::new(48_000.0);
            let mut deepest = 0.0f32;
            let mut out = [0.0; 2];
            // A loud tone with bursts and silences, so every preset compresses and releases.
            for i in 0..96_000 {
                let burst = if (i / 6_000) % 2 == 0 { 1.0 } else { 0.05 };
                let x = burst * (i as f32 * 0.03).sin();
                compressor.set(&params.next_settings());
                let frame = compressor.process(&[x, -0.5 * x], &[x, -0.5 * x], &mut out);
                assert!(out.iter().all(|v| v.is_finite()), "{}: {out:?} at {i}", preset.name);
                deepest = deepest.min(frame.gain_reduction_db);
            }
            assert!(deepest < -1.0, "{} never compresses: {deepest} dB", preset.name);
        }
    }

    #[test]
    fn presets_name_real_parameters_in_range() {
        let params = CompressorParams::default();
        let map = params.param_map();
        let names: Vec<_> = presets::PRESETS.iter().map(|p| p.name).collect();
        let unique: std::collections::BTreeSet<_> = names.iter().collect();
        assert_eq!(names.len(), unique.len(), "{names:?}");
        for preset in &presets::PRESETS {
            for &(id, plain) in preset.values {
                assert!(!presets::KEPT.contains(&id), "{}: sets kept {id}", preset.name);
                let (_, ptr, _) = map.iter().find(|(i, _, _)| i == id).unwrap_or_else(|| panic!("{}: no parameter {id}", preset.name));
                let back = unsafe { ptr.preview_plain(ptr.preview_normalized(plain)) };
                assert!((back - plain).abs() <= plain.abs() * 1e-3 + 1e-3, "{}: {id} = {plain} comes back as {back}", preset.name);
            }
        }
    }

    #[test]
    fn an_applied_preset_is_recognised_until_a_knob_moves() {
        let params = CompressorParams::default();
        assert!(user_presets::current(&presets::PRESETS, &params, &presets::KEPT).is_none());
        for preset in &presets::PRESETS {
            load(&params, preset);
            assert_eq!(user_presets::current(&presets::PRESETS, &params, &presets::KEPT).map(|p| p.name), Some(preset.name));
            // The kept controls don't count.
            set_plain(&params.sidechain, true);
            set_plain(&params.listen, true);
            assert_eq!(user_presets::current(&presets::PRESETS, &params, &presets::KEPT).map(|p| p.name), Some(preset.name));
        }
        set_plain(&params.threshold, -33.3);
        assert!(user_presets::current(&presets::PRESETS, &params, &presets::KEPT).is_none());
    }

    #[test]
    fn the_parameters_defaults_are_the_engines() {
        assert_eq!(CompressorParams::default().settings(), Settings::default());
    }

    /// Hosts save these, so they never change (ADR 0010 at the root). A user preset saves the index.
    #[test]
    fn the_saved_ids_of_the_characters_stay() {
        assert_eq!(CharacterParam::ids(), Some(&["clean", "optical", "fet", "vca", "valve"][..]));
        let map = CompressorParams::default().param_map();
        for id in ["character", "saturation", "compression"] {
            assert!(map.iter().any(|(i, _, _)| i == id), "{id}");
        }
    }

    #[test]
    fn default_params_report_no_latency() {
        let params = CompressorParams::default();
        let compressor = {
            let mut c = Compressor::new(48_000.0);
            c.set(&params.next_settings());
            c
        };
        assert_eq!(compressor.latency(), 0);
    }
}
