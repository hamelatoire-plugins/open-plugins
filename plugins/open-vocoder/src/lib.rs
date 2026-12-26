//! Open Vocoder: skeleton. The engine is a placeholder that passes the input through; the
//! filterbank, envelope followers and carrier are designed in docs/adr/0001 and not built yet.

use nice_plug::prelude::*;
use std::sync::Arc;

/// The number of bands the design's filterbank will split the input into (ADR 0001).
pub const BANDS: usize = 16;

/// The lowest and highest edge of the filterbank (ADR 0001). Below the lowest, the clean lows
/// blend keeps the fundamental.
pub const BAND_LOW_HZ: f32 = 100.0;
pub const BAND_HIGH_HZ: f32 = 8_000.0;

#[derive(Params)]
pub struct VocoderParams {
    /// Dry/wet mix. Zero is bit-transparent (ADR 0001).
    #[id = "mix"]
    pub mix: FloatParam,

    /// Output gain.
    #[id = "output"]
    pub output: FloatParam,
}

impl Default for VocoderParams {
    fn default() -> Self {
        Self {
            mix: FloatParam::new("Mix", 1.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
            output: FloatParam::new(
                "Output",
                util::db_to_gain(0.0),
                FloatRange::Skewed {
                    min: util::db_to_gain(-30.0),
                    max: util::db_to_gain(12.0),
                    factor: FloatRange::gain_skew_factor(-30.0, 12.0),
                },
            )
            .with_smoother(SmoothingStyle::Logarithmic(50.0))
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_gain_to_db(1))
            .with_string_to_value(formatters::s2v_f32_gain_to_db()),
        }
    }
}

pub struct OpenVocoder {
    params: Arc<VocoderParams>,
}

impl Default for OpenVocoder {
    fn default() -> Self {
        Self { params: Arc::new(VocoderParams::default()) }
    }
}

impl Plugin for OpenVocoder {
    const NAME: &'static str = "Open Vocoder";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "https://github.com/hamelatoire-plugins/open-vocoder";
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

    const MIDI_INPUT: MidiConfig = MidiConfig::None;
    const SAMPLE_ACCURATE_AUTOMATION: bool = true;

    /// No editor yet; the design's editor is a later step (ADR 0001).
    type Editor = ();
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        // Placeholder: the vocoder isn't built yet, so only the output gain is applied. The mix
        // parameter exists for the engine to use (ADR 0001).
        for channel_samples in buffer.iter_samples() {
            let output_gain = self.params.output.smoothed.next();
            for sample in channel_samples {
                // Non-finite input is silence.
                *sample = if sample.is_finite() { *sample * output_gain } else { 0.0 };
            }
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for OpenVocoder {
    const CLAP_ID: &'static str = "com.hamelatoire.open-vocoder";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("A bass vocoder");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::AudioEffect, ClapFeature::Stereo, ClapFeature::Mono];
}

impl Vst3Plugin for OpenVocoder {
    const VST3_CLASS_ID: [u8; 16] = *b"OpenVocoderHmlt!";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx];
}

nice_export_clap!(OpenVocoder);
nice_export_vst3!(OpenVocoder);

#[cfg(test)]
conformance::conforms!(OpenVocoder);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_mix_and_output_are_unity() {
        let p = VocoderParams::default();
        assert_eq!(p.mix.default_plain_value(), 1.0);
        assert!((p.output.default_plain_value() - 1.0).abs() < 1e-6);
    }
}
