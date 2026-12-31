use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};

pub mod display;
mod editor;
pub mod eq;
pub mod filter;
pub mod makeup;
pub mod presets;
pub mod region;
pub mod spectrum;

pub use eq::MAX_GAIN;
use eq::{Equalizer, Placement, BANDS};
use filter::{BandSettings, FilterType, Slope};
use region::Dynamics;
use spectrum::SpectrumAnalyzer;

/// How often the parameters are read and the bands redesigned, in samples. The coefficients
/// still glide every sample in between (ADR 0003).
const CONTROL_BLOCK: usize = 16;
/// The analyzer's averaging time constant, in seconds.
const ANALYZER_AVERAGING: f32 = 0.25;

/// The latest spectra before and after the EQ, copied out of the audio thread for the editor.
#[derive(Default)]
pub struct SpectrumFrame {
    /// Averaged power per bin, where 1.0 is a full-scale sine. Sized when the plugin
    /// activates; only `..bins` is in use.
    pub pre: Vec<f32>,
    pub post: Vec<f32>,
    pub bins: usize,
    pub bin_hz: f32,
    pub generation: u64,
}

/// What the audio thread hands to the editor.
pub struct Shared {
    /// The audio thread only ever `try_lock`s this and skips a frame if the editor holds it.
    pub spectrum: Mutex<SpectrumFrame>,
    pub generation: AtomicU64,
    pub sample_rate: AtomicF32,
    /// The highest output sample since the editor last took it, as a gain.
    pub output_peak: AtomicF32,
    /// What each band's dynamics add to its gain, in dB.
    pub offsets: [AtomicF32; BANDS],
    /// The band the editor listens to, or `NOT_LISTENING`. Never saved.
    pub listen: AtomicUsize,
}

/// `Shared::listen` when the whole sound plays.
pub const NOT_LISTENING: usize = usize::MAX;

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum BandType {
    #[id = "bell"]
    #[name = "Bell"]
    Bell,
    #[id = "low_shelf"]
    #[name = "Low Shelf"]
    LowShelf,
    #[id = "high_shelf"]
    #[name = "High Shelf"]
    HighShelf,
    #[id = "low_cut"]
    #[name = "Low Cut"]
    LowCut,
    #[id = "high_cut"]
    #[name = "High Cut"]
    HighCut,
    #[id = "notch"]
    #[name = "Notch"]
    Notch,
    #[id = "band_pass"]
    #[name = "Band Pass"]
    BandPass,
    #[id = "tilt"]
    #[name = "Tilt"]
    Tilt,
    #[id = "all_pass"]
    #[name = "All Pass"]
    AllPass,
}

impl BandType {
    pub fn filter(self) -> FilterType {
        match self {
            Self::Bell => FilterType::Bell,
            Self::LowShelf => FilterType::LowShelf,
            Self::HighShelf => FilterType::HighShelf,
            Self::LowCut => FilterType::LowCut,
            Self::HighCut => FilterType::HighCut,
            Self::Notch => FilterType::Notch,
            Self::BandPass => FilterType::BandPass,
            Self::Tilt => FilterType::Tilt,
            Self::AllPass => FilterType::AllPass,
        }
    }
}

/// In the order they were added, as hosts and presets count them. The editor lists `BY_STEEPNESS`.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum BandSlope {
    #[id = "6"]
    #[name = "6 dB/oct"]
    Db6,
    #[id = "12"]
    #[name = "12 dB/oct"]
    Db12,
    #[id = "24"]
    #[name = "24 dB/oct"]
    Db24,
    #[id = "48"]
    #[name = "48 dB/oct"]
    Db48,
    #[id = "18"]
    #[name = "18 dB/oct"]
    Db18,
    #[id = "36"]
    #[name = "36 dB/oct"]
    Db36,
    #[id = "72"]
    #[name = "72 dB/oct"]
    Db72,
    #[id = "96"]
    #[name = "96 dB/oct"]
    Db96,
}

impl BandSlope {
    pub const BY_STEEPNESS: [Self; 8] = [Self::Db6, Self::Db12, Self::Db18, Self::Db24, Self::Db36, Self::Db48, Self::Db72, Self::Db96];

    pub fn slope(self) -> Slope {
        match self {
            Self::Db6 => Slope::Db6,
            Self::Db12 => Slope::Db12,
            Self::Db24 => Slope::Db24,
            Self::Db48 => Slope::Db48,
            Self::Db18 => Slope::Db18,
            Self::Db36 => Slope::Db36,
            Self::Db72 => Slope::Db72,
            Self::Db96 => Slope::Db96,
        }
    }
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum BandPlacement {
    #[id = "stereo"]
    #[name = "Stereo"]
    Stereo,
    #[id = "mid"]
    #[name = "Mid"]
    Mid,
    #[id = "side"]
    #[name = "Side"]
    Side,
    #[id = "left"]
    #[name = "Left"]
    Left,
    #[id = "right"]
    #[name = "Right"]
    Right,
}

impl BandPlacement {
    pub fn placement(self) -> Placement {
        match self {
            Self::Stereo => Placement::Stereo,
            Self::Mid => Placement::Mid,
            Self::Side => Placement::Side,
            Self::Left => Placement::Left,
            Self::Right => Placement::Right,
        }
    }
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnalyzerMode {
    #[id = "off"]
    #[name = "Off"]
    Off,
    #[id = "post"]
    #[name = "Post"]
    Post,
    #[id = "pre_post"]
    #[name = "Pre + Post"]
    PrePost,
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayRange {
    #[id = "6"]
    #[name = "±6 dB"]
    Db6,
    #[id = "12"]
    #[name = "±12 dB"]
    Db12,
    #[id = "24"]
    #[name = "±24 dB"]
    Db24,
}

impl DisplayRange {
    pub fn db(self) -> f32 {
        match self {
            Self::Db6 => 6.0,
            Self::Db12 => 12.0,
            Self::Db24 => 24.0,
        }
    }
}

/// One band's parameters. The derive appends the band's number to each ID: `freq_1` …
#[derive(Params)]
pub struct BandParams {
    #[id = "on"]
    pub enabled: BoolParam,
    #[id = "type"]
    pub kind: EnumParam<BandType>,
    #[id = "slope"]
    pub slope: EnumParam<BandSlope>,
    #[id = "freq"]
    pub freq: FloatParam,
    #[id = "gain"]
    pub gain: FloatParam,
    #[id = "q"]
    pub q: FloatParam,
    #[id = "place"]
    pub placement: EnumParam<BandPlacement>,
    /// How far the band's gain moves when its part of the input is loud. 0 for a static band.
    #[id = "dyn"]
    pub dynamics: FloatParam,
    #[id = "thresh"]
    pub threshold: FloatParam,
}

pub const MIN_FREQ: f32 = 20.0;
pub const MAX_FREQ: f32 = 20_000.0;
pub const MIN_Q: f32 = 0.1;
pub const MAX_Q: f32 = 18.0;
/// The bands' starting frequencies and types, spread like a console EQ.
const DEFAULTS: [(f32, BandType, bool); BANDS] = [
    (30.0, BandType::LowCut, false),
    (100.0, BandType::LowShelf, true),
    (250.0, BandType::Bell, true),
    (600.0, BandType::Bell, true),
    (1500.0, BandType::Bell, true),
    (4000.0, BandType::Bell, true),
    (9000.0, BandType::HighShelf, true),
    (18_000.0, BandType::HighCut, false),
];

fn format_hz(hz: f32) -> String {
    if hz >= 1000.0 {
        format!("{:.2} kHz", hz / 1000.0)
    } else {
        format!("{hz:.1} Hz")
    }
}

fn parse_hz(text: &str) -> Option<f32> {
    let text = text.trim().to_lowercase();
    let (number, scale) = if let Some(k) = text.strip_suffix("khz").or_else(|| text.strip_suffix('k')) {
        (k, 1000.0)
    } else {
        (text.strip_suffix("hz").unwrap_or(&text), 1.0)
    };
    number.trim().parse::<f32>().ok().map(|v| v * scale)
}

impl BandParams {
    fn new(index: usize) -> Self {
        let (freq, kind, enabled) = DEFAULTS[index];
        let n = index + 1;
        Self {
            enabled: BoolParam::new(format!("Band {n} On"), enabled),
            kind: EnumParam::new(format!("Band {n} Type"), kind),
            slope: EnumParam::new(format!("Band {n} Slope"), BandSlope::Db12),
            freq: FloatParam::new(
                format!("Band {n} Frequency"),
                freq,
                FloatRange::Skewed { min: MIN_FREQ, max: MAX_FREQ, factor: FloatRange::skew_factor(-2.0) },
            )
            .with_smoother(SmoothingStyle::Logarithmic(20.0))
            .with_value_to_string(Arc::new(format_hz))
            .with_string_to_value(Arc::new(parse_hz)),
            gain: FloatParam::new(format!("Band {n} Gain"), 0.0, FloatRange::Linear { min: -MAX_GAIN, max: MAX_GAIN })
                .with_smoother(SmoothingStyle::Linear(20.0))
                .with_step_size(0.1)
                .with_unit(" dB")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
            q: FloatParam::new(
                format!("Band {n} Q"),
                std::f32::consts::FRAC_1_SQRT_2,
                FloatRange::Skewed { min: MIN_Q, max: MAX_Q, factor: FloatRange::skew_factor(-2.0) },
            )
            .with_smoother(SmoothingStyle::Logarithmic(20.0))
            .with_value_to_string(Arc::new(|q| format!("{q:.2}"))),
            placement: EnumParam::new(format!("Band {n} Placement"), BandPlacement::Stereo),
            dynamics: FloatParam::new(format!("Band {n} Dynamics"), 0.0, FloatRange::Linear { min: -MAX_GAIN, max: MAX_GAIN })
                .with_step_size(0.1)
                .with_unit(" dB")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
            threshold: FloatParam::new(format!("Band {n} Threshold"), -30.0, FloatRange::Linear { min: -80.0, max: 0.0 })
                .with_step_size(0.1)
                .with_unit(" dB")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
        }
    }

    /// The band's settings at their unsmoothed values, as the editor draws them, with the gain
    /// scaled by `scale`.
    pub fn settings(&self, scale: f32) -> BandSettings {
        BandSettings {
            kind: self.kind.value().filter(),
            slope: self.slope.value().slope(),
            freq: self.freq.value(),
            gain_db: scaled(self.gain.value(), scale),
            q: self.q.value(),
        }
    }

    /// The smoothed settings, `steps` samples on.
    fn smoothed_settings(&self, steps: u32, scale: f32) -> BandSettings {
        BandSettings {
            freq: self.freq.smoothed.next_step(steps),
            gain_db: scaled(self.gain.smoothed.next_step(steps), scale),
            q: self.q.smoothed.next_step(steps),
            ..self.settings(scale)
        }
    }

    pub fn dynamics(&self, scale: f32) -> Dynamics {
        Dynamics { range_db: scaled(self.dynamics.value(), scale), threshold_db: self.threshold.value() }
    }
}

/// A gain in dB with the gain scale applied, within what a band can do.
fn scaled(gain_db: f32, scale: f32) -> f32 {
    (gain_db * scale).clamp(-MAX_GAIN, MAX_GAIN)
}

#[derive(Params)]
pub struct EqParams {
    #[nested(array, group = "Band")]
    pub bands: [BandParams; BANDS],

    #[id = "output"]
    pub output: FloatParam,

    /// Multiplies every band's gain and dynamics, in dB (ADR 0017).
    #[id = "scale"]
    pub scale: FloatParam,

    /// Turns the output down by what the curve adds, or up by what it takes (ADR 0017).
    #[id = "auto_gain"]
    pub auto_gain: BoolParam,

    /// What the analyzer behind the curve shows.
    #[id = "analyzer"]
    pub analyzer: EnumParam<AnalyzerMode>,

    /// How many dB the graph spans above and below 0.
    #[id = "range"]
    pub range: EnumParam<DisplayRange>,

    /// The user preset last loaded or saved, so the menu still shows it after the editor or
    /// the project is reopened (ADR 0016).
    #[persist = "user-preset"]
    pub user_preset: Arc<RwLock<String>>,
}

impl Default for EqParams {
    fn default() -> Self {
        Self {
            bands: std::array::from_fn(BandParams::new),
            output: FloatParam::new("Output", 0.0, FloatRange::Linear { min: -24.0, max: 24.0 })
                .with_smoother(SmoothingStyle::Linear(20.0))
                .with_step_size(0.1)
                .with_unit(" dB")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
            scale: FloatParam::new("Gain Scale", 1.0, FloatRange::Linear { min: 0.0, max: 2.0 })
                .with_smoother(SmoothingStyle::Linear(20.0))
                .with_step_size(0.01)
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
            auto_gain: BoolParam::new("Auto Gain", false),
            analyzer: EnumParam::new("Analyzer", AnalyzerMode::PrePost).non_automatable(),
            range: EnumParam::new("Display Range", DisplayRange::Db12).non_automatable(),
            user_preset: Arc::new(RwLock::new(String::new())),
        }
    }
}

pub struct EqPlugin {
    params: Arc<EqParams>,
    shared: Arc<Shared>,
    editor_state: Arc<EguiEditorState>,

    /// Created in `activate()`, once the sample rate is known.
    eq: Option<Equalizer>,
    pre: Option<SpectrumAnalyzer>,
    post: Option<SpectrumAnalyzer>,
    output_peak: f32,
    /// Samples since the last control update. Kept between blocks, so a glide takes as long at any block size.
    since_update: usize,
    /// The host is rendering, so listening to a band is ignored and never ends up in the file.
    rendering: bool,
}

impl Default for EqPlugin {
    fn default() -> Self {
        Self {
            params: Arc::new(EqParams::default()),
            shared: Arc::new(Shared {
                spectrum: Mutex::new(SpectrumFrame::default()),
                generation: AtomicU64::new(0),
                sample_rate: AtomicF32::new(48_000.0),
                output_peak: AtomicF32::new(0.0),
                offsets: std::array::from_fn(|_| AtomicF32::new(0.0)),
                listen: AtomicUsize::new(NOT_LISTENING),
            }),
            editor_state: editor::default_state(),
            eq: None,
            pre: None,
            post: None,
            output_peak: 0.0,
            since_update: CONTROL_BLOCK,
            rendering: false,
        }
    }
}

impl EqPlugin {
    /// Points every band at its smoothed parameters, `steps` samples on.
    fn update_bands(&mut self, steps: u32) {
        let Some(eq) = self.eq.as_mut() else {
            return;
        };
        let scale = self.params.scale.smoothed.next_step(steps);
        for (i, band) in self.params.bands.iter().enumerate() {
            eq.set_band(i, band.smoothed_settings(steps, scale), band.enabled.value(), band.placement.value().placement());
            eq.set_dynamics(i, band.dynamics(scale));
            self.shared.offsets[i].store(eq.offset_db(i), Ordering::Relaxed);
        }
        eq.set_auto_gain(self.params.auto_gain.value());
        let listen = self.shared.listen.load(Ordering::Relaxed);
        eq.listen_to((listen < BANDS && !self.rendering).then_some(listen));
    }

    fn publish(&mut self) {
        let (Some(pre), Some(post)) = (self.pre.as_ref(), self.post.as_ref()) else {
            return;
        };
        let peak = self.shared.output_peak.load(Ordering::Relaxed);
        if self.output_peak > peak {
            self.shared.output_peak.store(self.output_peak, Ordering::Relaxed);
        }
        self.output_peak = 0.0;
        // Never wait for the editor here: it's fine to skip a frame.
        if let Ok(mut frame) = self.shared.spectrum.try_lock() {
            let bins = post.bins();
            if frame.post.len() >= bins && frame.pre.len() >= bins {
                frame.pre[..bins].copy_from_slice(pre.averaged());
                frame.post[..bins].copy_from_slice(post.averaged());
                frame.bins = bins;
                frame.bin_hz = post.bin_hz();
                frame.generation = self.shared.generation.fetch_add(1, Ordering::Relaxed) + 1;
            }
        }
    }
}

impl Plugin for EqPlugin {
    const NAME: &'static str = "Open Parametric EQ";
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

    fn activate(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        let sample_rate = buffer_config.sample_rate;
        self.shared.sample_rate.store(sample_rate, Ordering::Relaxed);
        self.eq = Some(Equalizer::new(sample_rate));
        let pre = SpectrumAnalyzer::new(sample_rate);
        {
            let mut frame = self.shared.spectrum.lock().unwrap_or_else(|e| e.into_inner());
            frame.pre = vec![spectrum::POWER_FLOOR; pre.max_bins()];
            frame.post = frame.pre.clone();
            frame.bins = 0;
            frame.bin_hz = pre.bin_hz();
        }
        self.pre = Some(pre);
        self.post = Some(SpectrumAnalyzer::new(sample_rate));
        // Jump straight to the saved settings rather than gliding there from flat.
        self.rendering = buffer_config.process_mode == ProcessMode::Offline;
        self.update_bands(0);
        if let Some(eq) = self.eq.as_mut() {
            eq.reset();
        }
        true
    }

    fn reset(&mut self) {
        if let Some(eq) = self.eq.as_mut() {
            eq.reset();
        }
        for analyzer in [self.pre.as_mut(), self.post.as_mut()].into_iter().flatten() {
            analyzer.reset();
        }
        self.output_peak = 0.0;
        self.since_update = CONTROL_BLOCK;
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, _context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        let analyze = self.editor_state.is_open() && self.params.analyzer.value() != AnalyzerMode::Off;

        for mut samples in buffer.iter_samples() {
            if self.since_update >= CONTROL_BLOCK {
                self.update_bands(CONTROL_BLOCK as u32);
                self.since_update = 0;
            }
            self.since_update += 1;
            let gain = util::db_to_gain_fast(self.params.output.smoothed.next());

            let stereo = samples.len() > 1;
            // Non-finite input is silence.
            let clean = |s: &mut f32| if s.is_finite() { *s } else { 0.0 };
            let left = samples.get_mut(0).map_or(0.0, clean);
            let right = if stereo { samples.get_mut(1).map_or(left, clean) } else { left };
            let Some(eq) = self.eq.as_mut() else {
                continue;
            };
            let (out_l, out_r) = eq.process(left, right);
            let (out_l, out_r) = (out_l * gain, out_r * gain);
            if let Some(s) = samples.get_mut(0) {
                *s = out_l;
            }
            if stereo {
                if let Some(s) = samples.get_mut(1) {
                    *s = out_r;
                }
            }

            if analyze {
                self.output_peak = self.output_peak.max(out_l.abs()).max(out_r.abs());
                let pre_measured = self.pre.as_mut().is_some_and(|a| a.push(0.5 * (left + right), ANALYZER_AVERAGING));
                let _ = self.post.as_mut().map(|a| a.push(0.5 * (out_l + out_r), ANALYZER_AVERAGING));
                if pre_measured {
                    self.publish();
                }
            }
        }

        ProcessStatus::Normal
    }
}

impl ClapPlugin for EqPlugin {
    const CLAP_ID: &'static str = "com.hamelatoire.parametric-eq";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("An eight-band parametric equalizer");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::Equalizer, ClapFeature::Filter, ClapFeature::Mono, ClapFeature::Stereo];
}

impl Vst3Plugin for EqPlugin {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoirePeqz_";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Eq];
}

nice_export_clap!(EqPlugin);
nice_export_vst3!(EqPlugin);

#[cfg(test)]
conformance::conforms!(EqPlugin);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frequencies_parse_with_or_without_units() {
        assert_eq!(parse_hz("440"), Some(440.0));
        assert_eq!(parse_hz("2.5k"), Some(2500.0));
        assert_eq!(parse_hz(" 1.2 kHz"), Some(1200.0));
        assert_eq!(parse_hz("80 Hz"), Some(80.0));
        assert_eq!(format_hz(1500.0), "1.50 kHz");
    }

    #[test]
    fn a_session_saved_with_the_old_view_setting_still_opens() {
        let saved_params = EqParams::default();
        *saved_params.user_preset.write().unwrap() = "Mine".into();
        let mut saved = saved_params.serialize_fields();
        saved.insert("advanced_view".into(), "true".into());
        let loaded = EqParams::default();
        loaded.deserialize_fields(&saved);
        assert_eq!(*loaded.user_preset.read().unwrap(), "Mine");
        assert!(!loaded.serialize_fields().contains_key("advanced_view"));
    }

    #[test]
    fn a_session_saved_before_the_dynamics_sounds_the_same() {
        let params = EqParams::default();
        for band in &params.bands {
            assert_eq!(band.dynamics(params.scale.value()).range_db, 0.0);
            assert_eq!(band.settings(params.scale.value()).gain_db, band.gain.value());
        }
        assert!(!params.auto_gain.value());
        // Presets and automation count the choices, so the old ones keep their places.
        assert_eq!(BandSlope::variants()[..4], ["6 dB/oct", "12 dB/oct", "24 dB/oct", "48 dB/oct"]);
        assert_eq!(BandType::variants()[6], "Band Pass");
    }

    #[test]
    fn band_parameter_ids_are_numbered() {
        let params = EqParams::default();
        let ids: Vec<String> = params.param_map().into_iter().map(|(id, _, _)| id).collect();
        for n in 1..=BANDS {
            for name in ["on", "type", "slope", "freq", "gain", "q", "place", "dyn", "thresh"] {
                assert!(ids.contains(&format!("{name}_{n}")), "{name}_{n} missing from {ids:?}");
            }
        }
    }
}
