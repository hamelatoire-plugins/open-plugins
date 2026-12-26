use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;

pub mod clipper;

use clipper::{Clipper, Settings, Shape, MAX_CHANNELS, OVERSAMPLE_LATENCY};

pub const MAX_DRIVE_DB: f32 = 36.0;
pub const MIN_CEILING_DB: f32 = -24.0;

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeType {
    #[id = "soft"]
    #[name = "Soft"]
    Soft,
    #[id = "hard"]
    #[name = "Hard"]
    Hard,
}

impl ShapeType {
    pub fn shape(self) -> Shape {
        match self {
            Self::Soft => Shape::Soft,
            Self::Hard => Shape::Hard,
        }
    }
}

#[derive(Params)]
pub struct ClipperParams {
    #[id = "drive"]
    pub drive: FloatParam,
    #[id = "shape"]
    pub shape: EnumParam<ShapeType>,
    #[id = "ceiling"]
    pub ceiling: FloatParam,
    #[id = "mix"]
    pub mix: FloatParam,
}

impl Default for ClipperParams {
    fn default() -> Self {
        Self {
            drive: FloatParam::new("Drive", 12.0, FloatRange::Linear { min: 0.0, max: MAX_DRIVE_DB })
                .with_smoother(SmoothingStyle::Linear(30.0))
                .with_step_size(0.1)
                .with_unit(" dB"),
            shape: EnumParam::new("Shape", ShapeType::Soft),
            ceiling: FloatParam::new("Ceiling", -1.0, FloatRange::Linear { min: MIN_CEILING_DB, max: 0.0 })
                .with_smoother(SmoothingStyle::Linear(30.0))
                .with_step_size(0.1)
                .with_unit(" dB")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
            mix: FloatParam::new("Mix", 1.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(30.0))
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
        }
    }
}

pub struct ClipperPlugin {
    params: Arc<ClipperParams>,
    clippers: [Clipper; MAX_CHANNELS],
}

impl Default for ClipperPlugin {
    fn default() -> Self {
        Self { params: Arc::new(ClipperParams::default()), clippers: [Clipper::default(); MAX_CHANNELS] }
    }
}

impl Plugin for ClipperPlugin {
    const NAME: &'static str = "Open Clipper";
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

    // No editor yet: the skeleton has no GUI (see README).
    type Editor = ();
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn activate(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        _buffer_config: &BufferConfig,
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        // Only the oversampler adds latency, and it's there whatever the settings are, so the
        // host never has to be told again (CLAP forbids a latency change outside activate).
        context.set_latency_samples(OVERSAMPLE_LATENCY as u32);
        true
    }

    fn reset(&mut self) {
        for c in &mut self.clippers {
            c.reset();
        }
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let shape = self.params.shape.value().shape();
        for mut samples in buffer.iter_samples() {
            let settings = Settings {
                drive_db: self.params.drive.smoothed.next(),
                ceiling_db: self.params.ceiling.smoothed.next(),
                shape,
                mix: self.params.mix.smoothed.next(),
            };
            let channels = samples.len().min(MAX_CHANNELS);
            for ch in 0..channels {
                if let Some(s) = samples.get_mut(ch) {
                    *s = self.clippers[ch].process(*s, &settings);
                }
            }
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for ClipperPlugin {
    const CLAP_ID: &'static str = "com.hamelatoire.clipper";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Soft and hard clipping, oversampled");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Distortion,
        ClapFeature::Mono,
        ClapFeature::Stereo,
    ];
}

impl Vst3Plugin for ClipperPlugin {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireClipr";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Distortion];
}

nice_export_clap!(ClipperPlugin);
nice_export_vst3!(ClipperPlugin);

#[cfg(test)]
conformance::conforms!(ClipperPlugin);
