//! Open Fuzz: a bass fuzz with a bias that sags with the note (ADR 0001).
//!
//! This is the plugin skeleton: the parameters, the fuzz's DSP and the nice-plug shell. The editor
//! is not built yet (ADR 0001, "Next").

use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;

pub mod analogue;
pub mod dsp;
pub mod fuzz;
pub mod oversampling;

use fuzz::{Fuzz, FuzzSettings, MAX_CHANNELS};
use oversampling::OVERSAMPLE_LATENCY;

pub struct FuzzPlugin {
    params: Arc<FuzzParams>,
    /// Created in `activate()`, once the sample rate is known.
    fuzz: Option<Fuzz>,
}

#[derive(Params)]
pub struct FuzzParams {
    /// The footswitch.
    #[id = "on"]
    pub on: BoolParam,
    /// The clipper's gain, 0 to 100 %.
    #[id = "fuzz"]
    pub fuzz: FloatParam,
    /// The Tone low-pass, 0 to 100 %.
    #[id = "tone"]
    pub tone: FloatParam,
    /// Clean bass under the fuzz, 0 to 100 %.
    #[id = "blend"]
    pub blend: FloatParam,
    /// How far the note's level sags the clipper's bias, 0 to 100 % (ADR 0036).
    #[id = "bias"]
    pub bias: FloatParam,
    /// The output level, in dB.
    #[id = "level"]
    pub level: FloatParam,
}

impl Default for FuzzParams {
    fn default() -> Self {
        let percent = |name: &'static str, default: f32| {
            FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(20.0))
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage())
        };
        Self {
            on: BoolParam::new("Fuzz On", false),
            fuzz: percent("Fuzz", 0.5),
            tone: percent("Tone", 0.5),
            blend: percent("Blend", 0.5),
            bias: percent("Bias", 1.0),
            level: FloatParam::new(
                "Level",
                0.0,
                FloatRange::Linear { min: -24.0, max: 12.0 },
            )
            .with_step_size(0.1)
            .with_smoother(SmoothingStyle::Linear(20.0))
            .with_unit(" dB"),
        }
    }
}

impl FuzzParams {
    fn settings(&self) -> FuzzSettings {
        FuzzSettings {
            on: self.on.value(),
            fuzz: self.fuzz.value(),
            tone: self.tone.value(),
            blend: self.blend.value(),
            level_db: self.level.value(),
            bias: self.bias.value(),
        }
    }
}

impl Default for FuzzPlugin {
    fn default() -> Self {
        Self {
            params: Arc::new(FuzzParams::default()),
            fuzz: None,
        }
    }
}

impl Plugin for FuzzPlugin {
    const NAME: &'static str = "Open Fuzz";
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

    // No editor yet (ADR 0001, Next): nice-plug's `()` editor, and `editor()` returns None.
    type Editor = ();
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn activate(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        let mut fuzz = Fuzz::new(buffer_config.sample_rate);
        fuzz.set(&self.params.settings());
        self.fuzz = Some(fuzz);
        // The same whatever the settings, on or off, so the host never has to be told again (CLAP
        // forbids a latency change outside `activate`).
        context.set_latency_samples(OVERSAMPLE_LATENCY as u32);
        true
    }

    fn reset(&mut self) {
        if let Some(fuzz) = self.fuzz.as_mut() {
            fuzz.reset();
        }
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let Some(fuzz) = self.fuzz.as_mut() else {
            return ProcessStatus::Normal;
        };
        // TODO: smooth the knobs per sample as the pedalboard does; this takes one value a block.
        fuzz.set(&self.params.settings());
        for mut samples in buffer.iter_samples() {
            let mut frame = [0.0_f32; MAX_CHANNELS];
            let channels = samples.len().min(MAX_CHANNELS);
            for (i, slot) in frame.iter_mut().enumerate().take(channels) {
                if let Some(sample) = samples.get_mut(i) {
                    // Non-finite input is silence (the pedalboard's rule).
                    *slot = if sample.is_finite() { *sample } else { 0.0 };
                }
            }
            fuzz.process(&mut frame[..channels]);
            for (i, value) in frame.iter().enumerate().take(channels) {
                if let Some(sample) = samples.get_mut(i) {
                    *sample = *value;
                }
            }
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for FuzzPlugin {
    const CLAP_ID: &'static str = "com.hamelatoire.fuzz";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A bass fuzz with a bias that sags with the note, anti-aliased clipping and a clean low end");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Mono,
        ClapFeature::Distortion,
    ];
}

impl Vst3Plugin for FuzzPlugin {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireFzz__";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Distortion];
}

nice_export_clap!(FuzzPlugin);
nice_export_vst3!(FuzzPlugin);

#[cfg(test)]
conformance::conforms!(FuzzPlugin, except: [
    (Rule::ParameterText, "-0.0 dB reads back as 0.0 dB"),
]);

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// Keeps the latency the plugin reports from `activate`.
    struct Host(Cell<Option<u32>>);

    impl ActivateContext<FuzzPlugin> for Host {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Clap
        }
        fn execute(&self, _task: ()) {}
        fn set_latency_samples(&self, samples: u32) {
            self.0.set(Some(samples));
        }
        fn set_current_voice_capacity(&self, _capacity: u32) {}
    }

    #[test]
    fn activate_reports_the_latency_with_the_fuzz_off() {
        let mut host = Host(Cell::new(None));
        let mut plugin = FuzzPlugin::default();
        assert!(!plugin.params.on.value());
        let config = BufferConfig { sample_rate: 48_000.0, min_buffer_size: None, max_buffer_size: 64, process_mode: ProcessMode::Realtime };
        assert!(plugin.activate(&FuzzPlugin::AUDIO_IO_LAYOUTS[0], &config, &mut host));
        assert_eq!(host.0.get(), Some(OVERSAMPLE_LATENCY as u32));
    }
}
