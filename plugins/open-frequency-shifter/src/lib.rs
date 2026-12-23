use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;

pub mod hilbert;
pub mod shifter;

use shifter::{SampleSettings, Shifter, MAX_CROSSOVER_HZ, MAX_FINE_HZ, MAX_SHIFT_HZ, MIN_CROSSOVER_HZ};

#[derive(Params)]
pub struct FrequencyShifterParams {
    /// The coarse shift of the highs, in Hz. Positive moves them up.
    #[id = "shift"]
    pub shift: FloatParam,

    /// The fine shift, added to the coarse one, in Hz.
    #[id = "fine"]
    pub fine: FloatParam,

    /// Where the lows stop being dry and the highs start to shift, in Hz. Not smoothed: the
    /// filters are recomputed once a block.
    #[id = "crossover"]
    pub crossover: FloatParam,

    /// Dry input (0) to shifted highs (1).
    #[id = "mix"]
    pub mix: FloatParam,

    /// Output gain, in dB.
    #[id = "output"]
    pub output: FloatParam,
}

impl Default for FrequencyShifterParams {
    fn default() -> Self {
        Self {
            shift: FloatParam::new("Shift", 0.0, FloatRange::Linear { min: -MAX_SHIFT_HZ, max: MAX_SHIFT_HZ })
                .with_unit(" Hz")
                .with_value_to_string(formatters::v2s_f32_rounded(1))
                .with_smoother(SmoothingStyle::Linear(30.0)),
            fine: FloatParam::new("Fine", 0.0, FloatRange::Linear { min: -MAX_FINE_HZ, max: MAX_FINE_HZ })
                .with_unit(" Hz")
                .with_value_to_string(formatters::v2s_f32_rounded(2))
                .with_smoother(SmoothingStyle::Linear(30.0)),
            crossover: FloatParam::new(
                "Lows below",
                150.0,
                FloatRange::Skewed {
                    min: MIN_CROSSOVER_HZ,
                    max: MAX_CROSSOVER_HZ,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),
            mix: FloatParam::new("Mix", 1.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage())
                .with_smoother(SmoothingStyle::Linear(30.0)),
            output: FloatParam::new("Output", 0.0, FloatRange::Linear { min: -24.0, max: 12.0 })
                .with_unit(" dB")
                .with_value_to_string(formatters::v2s_f32_rounded(1))
                .with_smoother(SmoothingStyle::Linear(30.0)),
        }
    }
}

impl FrequencyShifterParams {
    /// The per-sample settings, advancing the smoothers by one sample.
    fn next_sample_settings(&self) -> SampleSettings {
        SampleSettings {
            shift_hz: self.shift.smoothed.next() + self.fine.smoothed.next(),
            mix: self.mix.smoothed.next(),
            output_gain: util::db_to_gain(self.output.smoothed.next()),
        }
    }
}

pub struct FrequencyShifter {
    params: Arc<FrequencyShifterParams>,
    engine: Option<Shifter>,
}

impl Default for FrequencyShifter {
    fn default() -> Self {
        Self { params: Arc::new(FrequencyShifterParams::default()), engine: None }
    }
}

/// A channel layout with `channels` inputs and outputs, mono or stereo.
const fn layout(channels: u32) -> AudioIOLayout {
    AudioIOLayout {
        main_input_channels: NonZeroU32::new(channels),
        main_output_channels: NonZeroU32::new(channels),
        names: PortNames { layout: None, main_input: Some("Input"), main_output: Some("Output"), aux_inputs: &[], aux_outputs: &[] },
        ..AudioIOLayout::const_default()
    }
}

impl Plugin for FrequencyShifter {
    const NAME: &'static str = "Open Frequency Shifter";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[layout(2), layout(1)];

    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    // The skeleton has no editor yet: hosts show their generic controls for the parameters.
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
        // The Hilbert network and the crossover are IIR filters with no lookahead, so there's
        // no latency to report (ADR 0003).
        context.set_latency_samples(0);
        let mut engine = Shifter::new(buffer_config.sample_rate);
        engine.set_crossover(self.params.crossover.value());
        self.engine = Some(engine);
        true
    }

    fn reset(&mut self) {
        if let Some(engine) = self.engine.as_mut() {
            engine.set_crossover(self.params.crossover.value());
            engine.reset();
        }
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let Some(engine) = self.engine.as_mut() else {
            return ProcessStatus::Normal;
        };
        engine.set_crossover(self.params.crossover.value());

        let mut input = [0.0f32; 2];
        let mut output = [0.0f32; 2];
        for mut samples in buffer.iter_samples() {
            let settings = self.params.next_sample_settings();
            let channels = samples.len().min(2);
            for (c, x) in input.iter_mut().enumerate().take(channels) {
                *x = samples.get_mut(c).copied().unwrap_or(0.0);
            }
            engine.process(&settings, &input[..channels], &mut output[..channels]);
            for (c, &y) in output.iter().enumerate().take(channels) {
                if let Some(sample) = samples.get_mut(c) {
                    *sample = y;
                }
            }
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for FrequencyShifter {
    const CLAP_ID: &'static str = "com.hamelatoire.frequency-shifter";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("A bass-voiced frequency shifter that keeps the lows dry");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::AudioEffect, ClapFeature::Stereo, ClapFeature::Mono, ClapFeature::Filter];
}

impl Vst3Plugin for FrequencyShifter {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireFrqsh";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Modulation];
}

nice_export_clap!(FrequencyShifter);
nice_export_vst3!(FrequencyShifter);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_params_default_to_a_neutral_shift_on_the_full_mix() {
        let p = FrequencyShifterParams::default();
        assert_eq!(p.shift.default_plain_value(), 0.0);
        assert_eq!(p.fine.default_plain_value(), 0.0);
        assert_eq!(p.mix.default_plain_value(), 1.0);
        assert_eq!(p.output.default_plain_value(), 0.0);
        assert_eq!(p.crossover.default_plain_value(), 150.0);
    }

    #[test]
    fn the_crossover_range_keeps_the_lows_dry_from_60_hz() {
        let p = FrequencyShifterParams::default();
        assert_eq!(p.crossover.preview_plain(0.0), MIN_CROSSOVER_HZ);
        assert_eq!(p.crossover.preview_plain(1.0), MAX_CROSSOVER_HZ);
    }

    /// clap-validator's `param-conversions`, over more values.
    #[test]
    fn every_parameter_text_round_trips() {
        let params = FrequencyShifterParams::default();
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
