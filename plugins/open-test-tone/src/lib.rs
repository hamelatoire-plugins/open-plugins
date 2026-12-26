use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;

pub mod generator;

use generator::{Generator, Source, MAX_HZ, MIN_HZ};

pub const LEVEL_MIN_DB: f32 = -60.0;
pub const LEVEL_MAX_DB: f32 = 0.0;
pub const SWEEP_MIN_S: f32 = 0.5;
pub const SWEEP_MAX_S: f32 = 60.0;

/// What the generator does with the signal coming in (ADR 0002 in this repository).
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
}

#[derive(Params)]
pub struct TestToneParams {
    /// Whether the generator is on. Off, the plugin is a bit-exact bypass (see AGENTS.md).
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
                FloatRange::Skewed {
                    min: MIN_HZ,
                    max: MAX_HZ,
                    factor: FloatRange::skew_factor(-2.0),
                },
            )
            .with_unit(" Hz")
            .with_step_size(0.1),
            sweep_seconds: FloatParam::new(
                "Sweep Time",
                10.0,
                FloatRange::Skewed {
                    min: SWEEP_MIN_S,
                    max: SWEEP_MAX_S,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_unit(" s")
            .with_step_size(0.1),
            level: FloatParam::new(
                "Level",
                -18.0,
                FloatRange::Linear {
                    min: LEVEL_MIN_DB,
                    max: LEVEL_MAX_DB,
                },
            )
            .with_unit(" dB")
            .with_step_size(0.1),
        }
    }
}

impl Default for TestToneGenerator {
    fn default() -> Self {
        Self {
            params: Arc::new(TestToneParams::default()),
            generator: None,
        }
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

    /// No latency, so none is reported (ADR 0003 in this repository).
    fn activate(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.generator = Some(Generator::new(buffer_config.sample_rate));
        true
    }

    fn reset(&mut self) {
        if let Some(generator) = self.generator.as_mut() {
            generator.reset();
        }
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        // Non-finite input is silence.
        for sample in buffer.as_slice().iter_mut().flat_map(|channel| channel.iter_mut()) {
            if !sample.is_finite() {
                *sample = 0.0;
            }
        }

        // Off is a bit-exact bypass: nothing else touches the buffer.
        if !self.params.on.value() {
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
            let tone = generator.next(source, frequency, sweep) * level;
            for sample in samples.iter_mut() {
                *sample = match mode {
                    Mode::Replace => tone,
                    Mode::Add => *sample + tone,
                };
            }
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for TestToneGenerator {
    const CLAP_ID: &'static str = "com.hamelatoire.test-tone";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Sine, sweep, white and pink noise test sources");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Mono,
        ClapFeature::Utility,
    ];
}

impl Vst3Plugin for TestToneGenerator {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireTnTn_";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Tools];
}

nice_export_clap!(TestToneGenerator);
nice_export_vst3!(TestToneGenerator);

#[cfg(test)]
conformance::conforms!(TestToneGenerator);
