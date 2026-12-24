use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;

pub mod dyneq;

use dyneq::{Direction, DynamicBand, Settings, MAX_FREQ, MIN_FREQ};

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirectionParam {
    #[id = "cut"]
    #[name = "Cut"]
    Cut,
    #[id = "boost"]
    #[name = "Boost"]
    Boost,
}

impl From<DirectionParam> for Direction {
    fn from(d: DirectionParam) -> Self {
        match d {
            DirectionParam::Cut => Direction::Cut,
            DirectionParam::Boost => Direction::Boost,
        }
    }
}

#[derive(Params)]
pub struct DynamicEqParams {
    #[id = "freq"]
    pub freq: FloatParam,

    #[id = "q"]
    pub q: FloatParam,

    #[id = "direction"]
    pub direction: EnumParam<DirectionParam>,

    #[id = "threshold"]
    pub threshold: FloatParam,

    #[id = "ratio"]
    pub ratio: FloatParam,

    #[id = "range"]
    pub range: FloatParam,

    #[id = "attack"]
    pub attack: FloatParam,

    #[id = "release"]
    pub release: FloatParam,
}

impl Default for DynamicEqParams {
    fn default() -> Self {
        let defaults = Settings::default();
        Self {
            freq: FloatParam::new(
                "Frequency",
                defaults.freq,
                FloatRange::Skewed {
                    min: MIN_FREQ,
                    max: MAX_FREQ,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_unit(" Hz")
            .with_step_size(1.0),
            q: FloatParam::new("Q", defaults.q, FloatRange::Skewed { min: 0.3, max: 8.0, factor: FloatRange::skew_factor(-1.0) })
                .with_step_size(0.01),
            direction: EnumParam::new("Direction", DirectionParam::Cut),
            threshold: FloatParam::new("Threshold", defaults.threshold_db, FloatRange::Linear { min: -60.0, max: 0.0 })
                .with_unit(" dB")
                .with_value_to_string(formatters::v2s_f32_rounded(1))
                .with_step_size(0.1),
            ratio: FloatParam::new("Ratio", defaults.ratio, FloatRange::Skewed { min: 1.0, max: 20.0, factor: FloatRange::skew_factor(-1.5) })
                .with_value_to_string(formatters::v2s_compression_ratio(1))
                .with_string_to_value(formatters::s2v_compression_ratio())
                .with_step_size(0.1),
            range: FloatParam::new("Range", defaults.range_db, FloatRange::Linear { min: 0.0, max: 24.0 })
                .with_unit(" dB")
                .with_step_size(0.1),
            attack: FloatParam::new(
                "Attack",
                defaults.attack_ms,
                FloatRange::Skewed { min: 0.05, max: 200.0, factor: FloatRange::skew_factor(-2.0) },
            )
            .with_unit(" ms")
            .with_step_size(0.05),
            release: FloatParam::new(
                "Release",
                defaults.release_ms,
                FloatRange::Skewed { min: 5.0, max: 1000.0, factor: FloatRange::skew_factor(-2.0) },
            )
            .with_unit(" ms")
            .with_step_size(1.0),
        }
    }
}

impl DynamicEqParams {
    pub fn settings(&self) -> Settings {
        Settings {
            freq: self.freq.value(),
            q: self.q.value(),
            direction: self.direction.value().into(),
            threshold_db: self.threshold.value(),
            ratio: self.ratio.value(),
            range_db: self.range.value(),
            attack_ms: self.attack.value(),
            release_ms: self.release.value(),
        }
    }
}

pub struct DynamicEqPlugin {
    params: Arc<DynamicEqParams>,
    band: Option<DynamicBand>,
}

impl Default for DynamicEqPlugin {
    fn default() -> Self {
        Self { params: Arc::new(DynamicEqParams::default()), band: None }
    }
}

impl Plugin for DynamicEqPlugin {
    const NAME: &'static str = "Open Dynamic EQ";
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

    // No editor yet (see docs/adr/0001): the host shows its generic controls.
    type Editor = ();
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        None
    }

    fn activate(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.band = Some(DynamicBand::new(buffer_config.sample_rate, self.params.settings()));
        true
    }

    fn reset(&mut self) {
        if let Some(band) = self.band.as_mut() {
            band.reset();
        }
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let Some(band) = self.band.as_mut() else {
            return ProcessStatus::Normal;
        };
        band.set(self.params.settings());
        for mut samples in buffer.iter_samples() {
            let n = samples.len().min(2);
            let mut frame = [0.0f32; 2];
            for (ch, value) in frame.iter_mut().enumerate().take(n) {
                *value = samples.get_mut(ch).map_or(0.0, |s| *s);
            }
            band.process(&mut frame[..n]);
            for (ch, value) in frame.iter().enumerate().take(n) {
                if let Some(s) = samples.get_mut(ch) {
                    *s = *value;
                }
            }
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for DynamicEqPlugin {
    const CLAP_ID: &'static str = "com.hamelatoire.dynamic-eq";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("A dynamic EQ band that cuts or boosts with its own level");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Equalizer,
        ClapFeature::Mono,
        ClapFeature::Stereo,
    ];
}

impl Vst3Plugin for DynamicEqPlugin {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireDynEq";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Eq];
}

nice_export_clap!(DynamicEqPlugin);
nice_export_vst3!(DynamicEqPlugin);

#[cfg(test)]
mod tests {
    use super::*;

    /// clap-validator's `param-conversions`, over more values.
    #[test]
    fn every_parameter_text_round_trips() {
        let params = DynamicEqParams::default();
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
