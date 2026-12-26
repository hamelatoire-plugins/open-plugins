//! Open Granular Delay: a granular delay and texture plugin for bass.
//!
//! This is the skeleton (see `docs/adr/0002-granular-delay-design.md`): the parameters exist and
//! the plugin passes audio through bit-exact. The grain engine comes in the next pull requests.

use nice_plug::prelude::*;
use std::sync::Arc;

/// The parameters, one per control in the design note. Only `Mix` does anything yet.
#[derive(Params)]
pub struct GranularParams {
    /// Dry/wet. At 0 the output is the input, bit for bit.
    #[id = "mix"]
    pub mix: FloatParam,
}

impl Default for GranularParams {
    fn default() -> Self {
        Self {
            mix: FloatParam::new("Mix", 0.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
        }
    }
}

pub struct OpenGranularDelay {
    params: Arc<GranularParams>,
}

impl Default for OpenGranularDelay {
    fn default() -> Self {
        Self { params: Arc::new(GranularParams::default()) }
    }
}

/// The main input and output, stereo or mono.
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

impl Plugin for OpenGranularDelay {
    const NAME: &'static str = "Open Granular Delay";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[layout(2), layout(1)];

    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    // No editor yet: the stompbox panel comes in its own pull request.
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
        // Pass-through until the grain engine lands. Reports zero latency.
        // Non-finite input is silence.
        for sample in buffer.as_slice().iter_mut().flat_map(|channel| channel.iter_mut()) {
            if !sample.is_finite() {
                *sample = 0.0;
            }
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for OpenGranularDelay {
    const CLAP_ID: &'static str = "com.hamelatoire.granular-delay";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A granular delay and texture plugin for bass");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Delay,
        ClapFeature::Stereo,
    ];
}

impl Vst3Plugin for OpenGranularDelay {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireGrnD_";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Delay];
}

nice_export_clap!(OpenGranularDelay);
nice_export_vst3!(OpenGranularDelay);

#[cfg(test)]
conformance::conforms!(OpenGranularDelay);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mix_starts_at_zero_so_the_plugin_is_a_bit_exact_bypass() {
        let params = GranularParams::default();
        assert_eq!(params.mix.value(), 0.0);
    }
}
