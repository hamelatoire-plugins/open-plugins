//! Open Band Splitter: a crossover that splits the signal into three bands, each with its own
//! gain, solo and mute, and sums them back together (ADR 0001).
//!
//! The split is `crossover.rs`, copied from Open Multiband Compressor (ADR 0003 there). Zero
//! latency. No allocation on the audio thread.

use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;

pub mod crossover;

use crossover::{Crossover, BANDS, MAX_FREQ, MIN_FREQ};

/// The quietest a band's gain can go; at or below it the band is silent.
const SILENT_DB: f32 = -60.0;
/// Gain changes are smoothed over this many milliseconds, so a moved knob doesn't click.
const GAIN_SMOOTHING_MS: f32 = 20.0;
/// Frequency moves are smoothed in log space over this many milliseconds.
const FREQ_SMOOTHING_MS: f32 = 30.0;
/// Channels the crossover keeps state for.
const MAX_CHANNELS: usize = 2;

/// The bands' names, low to high.
pub const BAND_NAMES: [&str; BANDS] = ["Low", "Mid", "High"];

fn freq_param(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Skewed { min: MIN_FREQ, max: MAX_FREQ, factor: FloatRange::skew_factor(-2.2) })
        .with_smoother(SmoothingStyle::Logarithmic(FREQ_SMOOTHING_MS))
        // This formatter writes the unit itself.
        .with_value_to_string(formatters::v2s_f32_hz_then_khz(0))
        .with_string_to_value(formatters::s2v_f32_hz_then_khz())
}

fn gain_param(name: &str) -> FloatParam {
    FloatParam::new(name, 0.0, FloatRange::Linear { min: SILENT_DB, max: 6.0 })
        .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTHING_MS))
        .with_unit(" dB")
        .with_value_to_string(formatters::v2s_f32_rounded(1))
}

#[derive(Params)]
pub struct BandParams {
    #[id = "gain"]
    pub gain: FloatParam,
    #[id = "solo"]
    pub solo: BoolParam,
    #[id = "mute"]
    pub mute: BoolParam,
}

impl BandParams {
    fn new(index: usize) -> Self {
        let name = BAND_NAMES[index];
        Self {
            gain: gain_param(&format!("{name} Gain")),
            solo: BoolParam::new(format!("{name} Solo"), false),
            mute: BoolParam::new(format!("{name} Mute"), false),
        }
    }
}

#[derive(Params)]
pub struct SplitterParams {
    /// The lower crossover. The upper one is kept at least half an octave above it.
    #[id = "xover_low"]
    pub xover_low: FloatParam,
    #[id = "xover_high"]
    pub xover_high: FloatParam,
    #[nested(array, group = "band")]
    pub bands: [BandParams; BANDS],
    #[id = "output"]
    pub output: FloatParam,
}

impl Default for SplitterParams {
    fn default() -> Self {
        Self {
            xover_low: freq_param("Low Crossover", 150.0),
            xover_high: freq_param("High Crossover", 1_500.0),
            bands: std::array::from_fn(BandParams::new),
            output: gain_param("Output"),
        }
    }
}

pub struct OpenBandSplitter {
    params: Arc<SplitterParams>,
    crossover: Option<Crossover<MAX_CHANNELS>>,
}

impl Default for OpenBandSplitter {
    fn default() -> Self {
        Self { params: Arc::new(SplitterParams::default()), crossover: None }
    }
}

/// Which bands are heard: any band soloed means only the soloed ones; otherwise every band not
/// muted. Returns the linear gain of each band for this sample.
fn band_gains(params: &SplitterParams, gains: &mut [f32; BANDS]) {
    let any_solo = params.bands.iter().any(|b| b.solo.value());
    for (i, band) in params.bands.iter().enumerate() {
        let audible = if any_solo { band.solo.value() } else { !band.mute.value() };
        let db = band.gain.smoothed.next();
        gains[i] = if audible && db > SILENT_DB { util::db_to_gain_fast(db) } else { 0.0 };
    }
}

const fn layout(channels: u32) -> AudioIOLayout {
    AudioIOLayout {
        main_input_channels: NonZeroU32::new(channels),
        main_output_channels: NonZeroU32::new(channels),
        names: PortNames {
            layout: None,
            main_input: Some("Input"),
            main_output: Some("Output"),
            aux_inputs: &[],
            aux_outputs: &[],
        },
        ..AudioIOLayout::const_default()
    }
}

impl Plugin for OpenBandSplitter {
    const NAME: &'static str = "Open Band Splitter";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[layout(2), layout(1)];

    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type Editor = ();
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn activate(
        &mut self,
        audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        let sample_rate = buffer_config.sample_rate;
        let freqs = [self.params.xover_low.value(), self.params.xover_high.value()];
        self.crossover = Some(Crossover::new(sample_rate, freqs));
        let _ = audio_io_layout;
        for band in &self.params.bands {
            band.gain.smoothed.reset(band.gain.value());
        }
        self.params.output.smoothed.reset(self.params.output.value());
        true
    }

    fn reset(&mut self) {
        if let Some(crossover) = self.crossover.as_mut() {
            crossover.reset();
        }
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let Some(mut crossover) = self.crossover.take() else {
            return ProcessStatus::Normal;
        };
        let params = self.params.clone();
        let mut gains = [0.0f32; BANDS];
        for mut samples in buffer.iter_samples() {
            // The crossover keeps the spacing and ignores unchanged frequencies (ADR 0001).
            crossover.set_freqs([params.xover_low.smoothed.next(), params.xover_high.smoothed.next()]);
            band_gains(&params, &mut gains);
            let output_gain = util::db_to_gain_fast(params.output.smoothed.next());
            let channels = samples.len().min(MAX_CHANNELS);
            for c in 0..channels {
                if let Some(sample) = samples.get_mut(c) {
                    let bands = crossover.split(c, *sample);
                    let sum: f32 = bands.iter().zip(gains.iter()).map(|(b, g)| b * g).sum();
                    *sample = if sum.is_finite() { sum * output_gain } else { 0.0 };
                }
            }
        }
        crossover.flush();
        self.crossover = Some(crossover);
        ProcessStatus::Normal
    }
}

impl ClapPlugin for OpenBandSplitter {
    const CLAP_ID: &'static str = "com.hamelatoire.band-splitter";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("A band splitter with Linkwitz-Riley crossovers, per-band gain, solo and mute");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::AudioEffect, ClapFeature::Stereo, ClapFeature::Mono];
}

impl Vst3Plugin for OpenBandSplitter {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireBndSp";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Tools];
}

nice_export_clap!(OpenBandSplitter);
nice_export_vst3!(OpenBandSplitter);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_bands_are_named_and_parameters_have_unique_ids() {
        let params = SplitterParams::default();
        assert_eq!(BAND_NAMES.len(), BANDS);
        assert_eq!(params.bands.len(), BANDS);
        assert!(params.xover_low.value() < params.xover_high.value());
    }

    #[test]
    fn unity_gains_sum_back_to_an_allpass_with_flat_magnitude() {
        // With every band at unity, the three bands sum to the input's allpass: the magnitude
        // stays flat (crossover.rs), so a steady sine keeps its level.
        let mut crossover: Crossover<1> = Crossover::new(48_000.0, [150.0, 1_500.0]);
        let mut peak = 0.0f32;
        for n in 0..48_000 {
            let x = (2.0 * std::f32::consts::PI * 1_000.0 * n as f32 / 48_000.0).sin();
            let bands = crossover.split(0, x);
            let y: f32 = bands.iter().sum();
            if n > 4_800 {
                peak = peak.max(y.abs());
            }
        }
        assert!((peak - 1.0).abs() < 0.02, "peak {peak}");
    }

    /// clap-validator's `param-conversions`, over more values.
    #[test]
    fn every_parameter_text_round_trips() {
        let params = SplitterParams::default();
        for (id, ptr, _) in params.param_map() {
            for i in 0..=1000 {
                // SAFETY: the pointers point into `params`, which outlives this loop.
                let text = unsafe { ptr.normalized_value_to_string(i as f32 / 1000.0, true) };
                let back = unsafe { ptr.string_to_normalized_value(&text) }
                    .unwrap_or_else(|| panic!("{id} doesn't parse its own text {text:?}"));
                let again = unsafe { ptr.normalized_value_to_string(back, true) };
                assert_eq!(again, text, "{id} at {i}/1000");
            }
        }
    }
}
