use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;

pub mod generator;

use pedal_blocks::Fade;

use generator::{Generator, Source, MAX_HZ, MIN_HZ};

pub const LEVEL_MIN_DB: f32 = -60.0;
pub const LEVEL_MAX_DB: f32 = 0.0;
pub const SWEEP_MIN_S: f32 = 0.5;
pub const SWEEP_MAX_S: f32 = 60.0;

/// What the generator does with the signal coming in (ADR 0001).
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// The generator replaces the input: a test source on its own.
    #[name = "Replace"]
    Replace,
    /// The generator is added to the input, for a noise bed or a tone on top of a bass.
    #[name = "Add"]
    Add,
}

pub struct TestToneGenerator {
    params: Arc<TestToneParams>,
    /// Created in `activate()`, once the sample rate is known.
    generator: Option<Generator>,
    /// The fade of the On switch, created with the generator.
    fade: Fade,
}

#[derive(Params)]
pub struct TestToneParams {
    /// Whether the generator is on. Off, the plugin is a bit-exact bypass (see AGENTS.md), after
    /// a 10 ms fade.
    #[id = "on"]
    pub on: BoolParam,
    #[id = "source"]
    pub source: EnumParam<Source>,
    #[id = "mode"]
    pub mode: EnumParam<Mode>,
    /// The sine's pitch, in hertz.
    #[id = "freq"]
    pub frequency: FloatParam,
    /// How long one sweep from 20 Hz to 20 kHz takes, in seconds.
    #[id = "sweep"]
    pub sweep_seconds: FloatParam,
    /// The generator's level, in dB below full scale.
    #[id = "level"]
    pub level: FloatParam,
}

impl Default for TestToneParams {
    fn default() -> Self {
        Self {
            on: BoolParam::new("On", false),
            source: EnumParam::new("Source", Source::Sine),
            mode: EnumParam::new("Mode", Mode::Replace),
            frequency: FloatParam::new(
                "Frequency",
                55.0,
                FloatRange::Skewed { min: MIN_HZ, max: MAX_HZ, factor: FloatRange::skew_factor(-2.0) },
            )
            .with_unit(" Hz")
            .with_step_size(0.1),
            sweep_seconds: FloatParam::new(
                "Sweep Time",
                10.0,
                FloatRange::Skewed { min: SWEEP_MIN_S, max: SWEEP_MAX_S, factor: FloatRange::skew_factor(-1.0) },
            )
            .with_unit(" s")
            .with_step_size(0.1),
            level: FloatParam::new("Level", -18.0, FloatRange::Linear { min: LEVEL_MIN_DB, max: LEVEL_MAX_DB })
                .with_unit(" dB")
                .with_step_size(0.1),
        }
    }
}

impl Default for TestToneGenerator {
    fn default() -> Self {
        Self { params: Arc::new(TestToneParams::default()), generator: None, fade: Fade::new(false, 48_000.0) }
    }
}

impl Plugin for TestToneGenerator {
    const NAME: &'static str = "Open Test Tone";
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

    type Editor = ();
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    /// No latency, so none is reported (ADR 0001).
    fn activate(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.generator = Some(Generator::new(buffer_config.sample_rate));
        self.fade = Fade::new(self.params.on.value(), buffer_config.sample_rate);
        true
    }

    fn reset(&mut self) {
        if let Some(generator) = self.generator.as_mut() {
            generator.reset();
        }
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, _context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        // Non-finite input is silence.
        for sample in buffer.as_slice().iter_mut().flat_map(|channel| channel.iter_mut()) {
            if !sample.is_finite() {
                *sample = 0.0;
            }
        }

        // Off is a bit-exact bypass: nothing else touches the buffer.
        self.fade.set(self.params.on.value());
        if self.fade.off() {
            return ProcessStatus::Normal;
        }
        let Some(generator) = self.generator.as_mut() else {
            return ProcessStatus::Normal;
        };
        let source = self.params.source.value();
        let mode = self.params.mode.value();
        let level = util::db_to_gain(self.params.level.value());
        let frequency = self.params.frequency.value();
        let sweep = self.params.sweep_seconds.value();

        for mut samples in buffer.iter_samples() {
            // Checked on each sample, so the generator stops at the same one at any block size.
            if self.fade.off() {
                break;
            }
            let tone = generator.next(source, frequency, sweep) * level;
            let on = self.fade.next();
            for sample in samples.iter_mut() {
                *sample = match mode {
                    Mode::Replace => *sample * (1.0 - on) + tone * on,
                    Mode::Add => *sample + tone * on,
                };
            }
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for TestToneGenerator {
    const CLAP_ID: &'static str = "com.hamelatoire.test-tone";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Sine, sweep, white and pink noise test sources");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::AudioEffect, ClapFeature::Stereo, ClapFeature::Mono, ClapFeature::Utility];
}

impl Vst3Plugin for TestToneGenerator {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireTnTn_";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Tools];
}

nice_export_clap!(TestToneGenerator);
nice_export_vst3!(TestToneGenerator);

#[cfg(test)]
conformance::conforms!(TestToneGenerator);

#[cfg(test)]
mod tests {
    use super::*;
    use nice_plug::context::process::{SendEventError, Transport};
    use nice_plug::context::PluginApi;

    const SR: f32 = 48_000.0;

    /// What the plugin sees of the host.
    struct Context {
        transport: Transport,
    }

    impl Context {
        fn new() -> Self {
            Self { transport: Transport::new(SR) }
        }
    }

    impl ActivateContext<TestToneGenerator> for Context {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Clap
        }
        fn execute(&self, _: ()) {}
        fn set_latency_samples(&self, _: u32) {}
        fn set_current_voice_capacity(&self, _: u32) {}
    }

    impl ProcessContext<TestToneGenerator> for Context {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Clap
        }
        fn execute_background(&self, _: ()) {}
        fn execute_gui(&self, _: ()) {}
        fn transport(&self) -> &Transport {
            &self.transport
        }
        fn next_event(&mut self) -> Option<NoteEvent<()>> {
            None
        }
        fn try_send_event(&mut self, _: NoteEvent<()>) -> Result<(), (NoteEvent<()>, SendEventError)> {
            Ok(())
        }
        fn set_latency_samples(&self, _: u32) {}
        fn request_restart(&self) {}
        fn set_current_voice_capacity(&self, _: u32) {}
    }

    /// Plays one block of `samples`, the same in both channels, and returns the left output.
    fn play(plugin: &mut TestToneGenerator, context: &mut Context, samples: &[f32]) -> Vec<f32> {
        let (mut left, mut right) = (samples.to_vec(), samples.to_vec());
        let mut buffer = Buffer::default();
        // SAFETY: both channels are `samples.len()` long and outlive the buffer.
        unsafe {
            buffer.set_slices(samples.len(), |slices| {
                slices.clear();
                slices.extend([&mut left[..], &mut right[..]]);
            })
        };
        plugin.process(&mut buffer, &mut AuxiliaryBuffers { inputs: &mut [], outputs: &mut [] }, context);
        left
    }

    /// Sets a parameter as the host's automation does.
    fn set<T: Param>(param: &T, value: T::Plain) {
        // SAFETY: the parameter outlives the call, and nothing else uses it.
        unsafe { param.as_ptr()._internal_set_normalized_value(param.preview_normalized(value)) };
    }

    #[test]
    fn switching_on_or_off_does_not_click() {
        let (mut plugin, mut context) = (TestToneGenerator::default(), Context::new());
        let config = BufferConfig { sample_rate: SR, min_buffer_size: None, max_buffer_size: 512, process_mode: ProcessMode::Realtime };
        assert!(plugin.activate(&TestToneGenerator::AUDIO_IO_LAYOUTS[0], &config, &mut context));
        // A steady input that the tone replaces, so a bare switch is a jump of 0.5.
        let mut out = Vec::new();
        for on in [false, true, false] {
            set(&plugin.params.on, on);
            for _ in 0..4 {
                out.extend(play(&mut plugin, &mut context, &[0.5; 512]));
            }
        }
        let jump = out.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        assert!(jump < 0.02, "a jump of {jump}");
        assert_eq!(out[..2_048], [0.5; 2_048], "off is the input, bit for bit");
        assert_eq!(out[5_632..], [0.5; 512], "off again is the input, bit for bit");
    }
}
