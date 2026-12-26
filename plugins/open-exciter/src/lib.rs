use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;

pub mod dsp;

use dsp::exciter::{Exciter, Settings, MAX_CHANNELS};

/// Where the crossover may sit, in Hz. The low end below the lowest setting is never touched.
pub const MIN_CROSSOVER_HZ: f32 = 300.0;
pub const MAX_CROSSOVER_HZ: f32 = 6000.0;
pub const MAX_DRIVE_DB: f32 = 24.0;

fn format_hz(hz: f32) -> String {
    // Switch at the value that rounds up, so "1.00 kHz" is never also "1000 Hz".
    if hz >= 999.5 {
        format!("{:.2} kHz", hz / 1000.0)
    } else {
        format!("{hz:.0} Hz")
    }
}

#[derive(Params)]
pub struct ExciterParams {
    #[id = "crossover"]
    pub crossover: FloatParam,
    #[id = "drive"]
    pub drive: FloatParam,
    #[id = "bias"]
    pub bias: FloatParam,
    #[id = "amount"]
    pub amount: FloatParam,
    #[id = "output"]
    pub output: FloatParam,
}

impl Default for ExciterParams {
    fn default() -> Self {
        Self {
            crossover: FloatParam::new(
                "Crossover",
                1500.0,
                FloatRange::Skewed {
                    min: MIN_CROSSOVER_HZ,
                    max: MAX_CROSSOVER_HZ,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_smoother(SmoothingStyle::Logarithmic(30.0))
            .with_value_to_string(Arc::new(format_hz))
            .with_string_to_value(Arc::new(|text| {
                let t = text.trim().to_lowercase();
                let (number, scale) = match t.strip_suffix("khz").or_else(|| t.strip_suffix('k')) {
                    Some(k) => (k, 1000.0),
                    None => (t.strip_suffix("hz").unwrap_or(&t), 1.0),
                };
                number.trim().parse::<f32>().ok().map(|v| v * scale)
            })),
            drive: FloatParam::new("Drive", 6.0, FloatRange::Linear { min: 0.0, max: MAX_DRIVE_DB })
                .with_smoother(SmoothingStyle::Linear(30.0))
                .with_step_size(0.1)
                .with_unit(" dB"),
            bias: FloatParam::new("Bias", 0.0, FloatRange::Linear { min: 0.0, max: 0.5 })
                .with_smoother(SmoothingStyle::Linear(30.0))
                .with_step_size(0.01),
            amount: FloatParam::new("Amount", 0.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(30.0))
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
            output: FloatParam::new("Output", 0.0, FloatRange::Linear { min: -24.0, max: 6.0 })
                .with_smoother(SmoothingStyle::Linear(30.0))
                .with_step_size(0.1)
                .with_unit(" dB")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
        }
    }
}

impl ExciterParams {
    fn settings(&self) -> Settings {
        Settings {
            crossover_hz: self.crossover.value(),
            drive: util::db_to_gain(self.drive.value()),
            bias: self.bias.value(),
            amount: self.amount.value(),
            output: util::db_to_gain(self.output.value()),
        }
    }

    /// The smoothed settings, [`CONTROL_BLOCK`] samples on.
    fn next_settings(&self) -> Settings {
        Settings {
            crossover_hz: self.crossover.smoothed.next_step(CONTROL_BLOCK as u32),
            drive: util::db_to_gain_fast(self.drive.smoothed.next_step(CONTROL_BLOCK as u32)),
            bias: self.bias.smoothed.next_step(CONTROL_BLOCK as u32),
            amount: self.amount.smoothed.next_step(CONTROL_BLOCK as u32),
            output: util::db_to_gain_fast(self.output.smoothed.next_step(CONTROL_BLOCK as u32)),
        }
    }
}

pub struct ExciterPlugin {
    params: Arc<ExciterParams>,
    exciter: Option<Exciter>,
    /// Samples since the last control update. Kept between blocks, so a glide takes as long at any block size.
    since_update: usize,
}

impl Default for ExciterPlugin {
    fn default() -> Self {
        Self { params: Arc::new(ExciterParams::default()), exciter: None, since_update: CONTROL_BLOCK }
    }
}

/// How often the crossover and the other settings are recalculated, in samples.
const CONTROL_BLOCK: usize = 16;

impl Plugin for ExciterPlugin {
    const NAME: &'static str = "Open Exciter";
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

    fn activate(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        let mut exciter = Exciter::new(buffer_config.sample_rate);
        exciter.update(&self.params.settings());
        self.exciter = Some(exciter);
        true
    }

    fn reset(&mut self) {
        if let Some(exciter) = self.exciter.as_mut() {
            exciter.reset();
        }
        self.since_update = CONTROL_BLOCK;
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let Some(exciter) = self.exciter.as_mut() else {
            return ProcessStatus::Normal;
        };
        for mut samples in buffer.iter_samples() {
            if self.since_update >= CONTROL_BLOCK {
                exciter.update(&self.params.next_settings());
                self.since_update = 0;
            }
            self.since_update += 1;

            let channels = samples.len().min(MAX_CHANNELS);
            let mut frame = [0.0_f32; MAX_CHANNELS];
            for (ch, value) in frame.iter_mut().enumerate().take(channels) {
                *value = samples.get_mut(ch).map_or(0.0, |s| *s);
            }
            exciter.process(&mut frame[..channels]);
            for (ch, &value) in frame.iter().enumerate().take(channels) {
                if let Some(s) = samples.get_mut(ch) {
                    *s = value;
                }
            }
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for ExciterPlugin {
    const CLAP_ID: &'static str = "com.hamelatoire.exciter";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A harmonic exciter that adds air above a crossover and leaves the lows alone");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Distortion,
        ClapFeature::Mono,
        ClapFeature::Stereo,
    ];
}

impl Vst3Plugin for ExciterPlugin {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireExcit";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Distortion];
}

nice_export_clap!(ExciterPlugin);
nice_export_vst3!(ExciterPlugin);

#[cfg(test)]
conformance::conforms!(ExciterPlugin);
