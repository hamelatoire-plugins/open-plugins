//! Open Looper: a tempo-synced looper. This is the skeleton (ADR 0001): a stereo passthrough
//! with one output gain, so the plugin builds, bundles and loads. The loop engine comes next.

use nice_plug::prelude::*;
use std::sync::Arc;

#[derive(Params)]
pub struct LooperParams {
    #[id = "gain"]
    pub gain: FloatParam,
}

impl Default for LooperParams {
    fn default() -> Self {
        Self {
            gain: FloatParam::new("Gain", 0.0, FloatRange::Linear { min: -24.0, max: 6.0 })
                .with_unit(" dB")
                .with_step_size(0.1)
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
        }
    }
}

pub struct OpenLooper {
    params: Arc<LooperParams>,
}

impl Default for OpenLooper {
    fn default() -> Self {
        Self {
            params: Arc::new(LooperParams::default()),
        }
    }
}

impl Plugin for OpenLooper {
    const NAME: &'static str = "Open Looper";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: NonZeroU32::new(2),
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];

    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    // No editor window yet (the skeleton); the host shows its generic view.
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
        for mut samples in buffer.iter_samples() {
            let gain = util::db_to_gain_fast(self.params.gain.smoothed.next());
            for sample in samples.iter_mut() {
                // Non-finite input is silence.
                *sample = if sample.is_finite() { *sample * gain } else { 0.0 };
            }
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for OpenLooper {
    const CLAP_ID: &'static str = "com.hamelatoire.looper";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A tempo-synced looper: record, overdub and loop a phrase that locks to the host's bars");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
    ];
}

impl Vst3Plugin for OpenLooper {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireLoop_";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx];
}

nice_export_clap!(OpenLooper);
nice_export_vst3!(OpenLooper);

#[cfg(test)]
conformance::conforms!(OpenLooper);
