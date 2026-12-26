//! Open Bass Overdrive: the bass pedalboard's overdrive (ADR 0072 there) as a plugin. A 4th-order
//! Linkwitz-Riley crossover keeps the lows dry, and only the highs go through the clipper.

use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;

pub mod analogue;
pub mod clip;
pub mod dsp;
pub mod overdrive;

use overdrive::{BassOverdrive, BassOverdriveSettings};

pub struct OverdrivePlugin {
    params: Arc<OverdriveParams>,
    /// Created in `activate()`, once the sample rate is known.
    pedal: Option<BassOverdrive>,
}

#[derive(Params)]
pub struct OverdriveParams {
    /// The footswitch: off is a bit-exact bypass (ADR 0003 there).
    #[id = "on"]
    pub on: BoolParam,
    /// How hard the high band is pushed into the clipper.
    #[id = "drive"]
    pub drive: FloatParam,
    /// The top end after the clipper, dark to bright.
    #[id = "tone"]
    pub tone: FloatParam,
    /// How much of the dry low band is summed under the clipped high band.
    #[id = "lows"]
    pub lows: FloatParam,
    /// The output level, in dB.
    #[id = "level"]
    pub level: FloatParam,
    /// The Thin voice: an op-amp's mid hump in the gain path.
    #[id = "thin"]
    pub thin: BoolParam,
}

impl Default for OverdriveParams {
    fn default() -> Self {
        let unit = |name: &str, default: f32| {
            FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(30.0))
                .with_value_to_string(Arc::new(|v| format!("{:.0}", v * 100.0)))
                .with_string_to_value(Arc::new(|s| s.trim().trim_end_matches('%').trim().parse::<f32>().ok().map(|v| v / 100.0)))
                .with_unit(" %")
        };
        Self {
            on: BoolParam::new("Overdrive", false),
            drive: unit("Drive", 0.5),
            tone: unit("Tone", 0.5),
            lows: unit("Lows", 1.0),
            level: FloatParam::new("Level", 0.0, FloatRange::Linear { min: -24.0, max: 12.0 })
                .with_smoother(SmoothingStyle::Linear(30.0))
                .with_step_size(0.1)
                .with_unit(" dB")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
            thin: BoolParam::new("Thin", false),
        }
    }
}

impl OverdriveParams {
    /// The settings as they are now. Read once per block, so the pedal's filters are not rebuilt
    /// for every sample.
    fn settings(&self) -> BassOverdriveSettings {
        BassOverdriveSettings {
            on: self.on.value(),
            drive: self.drive.value(),
            tone: self.tone.value(),
            lows: self.lows.value(),
            level_db: self.level.value(),
            thin: self.thin.value(),
        }
    }
}

impl Default for OverdrivePlugin {
    fn default() -> Self {
        Self { params: Arc::new(OverdriveParams::default()), pedal: None }
    }
}

impl Plugin for OverdrivePlugin {
    const NAME: &'static str = "Open Bass Overdrive";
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

    // No editor yet: the controls are the host's generic ones for now.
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
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        // Allocates the filters here, off the audio thread.
        self.pedal = Some(BassOverdrive::new(buffer_config.sample_rate));
        true
    }

    fn reset(&mut self) {
        if let Some(pedal) = self.pedal.as_mut() {
            pedal.reset();
        }
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let Some(pedal) = self.pedal.as_mut() else {
            return ProcessStatus::Normal;
        };
        pedal.set(&self.params.settings());
        for mut samples in buffer.iter_samples() {
            let channels = samples.len().min(2);
            let mut frame = [0.0_f32; 2];
            for (i, slot) in frame.iter_mut().enumerate().take(channels) {
                if let Some(sample) = samples.get_mut(i) {
                    // Non-finite input is silence.
                    *slot = if sample.is_finite() { *sample } else { 0.0 };
                }
            }
            pedal.process(&mut frame, channels);
            for (i, value) in frame.iter().enumerate().take(channels) {
                if let Some(sample) = samples.get_mut(i) {
                    *sample = *value;
                }
            }
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for OverdrivePlugin {
    const CLAP_ID: &'static str = "com.hamelatoire.open-bass-overdrive";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A bass overdrive whose low band stays dry: a crossover keeps the lows out of the clipper");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Mono,
        ClapFeature::Distortion,
    ];
}

impl Vst3Plugin for OverdrivePlugin {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireBOvd_";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Distortion];
}

nice_export_clap!(OverdrivePlugin);
nice_export_vst3!(OverdrivePlugin);

#[cfg(test)]
conformance::conforms!(OverdrivePlugin);
