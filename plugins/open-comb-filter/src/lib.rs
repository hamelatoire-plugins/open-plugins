use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;

pub mod comb;

use comb::{note_to_hz, Comb, MAX_FEEDBACK};

/// Stereo at most: one resonator per channel.
const MAX_CHANNELS: usize = 2;

#[derive(Params)]
pub struct CombParams {
    /// The tuned note, as a MIDI note number (28 is E1, about 41 Hz).
    #[id = "note"]
    pub note: FloatParam,
    /// Fine tuning, in cents.
    #[id = "cents"]
    pub cents: FloatParam,
    /// Loop gain. Positive rings the notes; negative rings the notes an octave-and-a-half
    /// of harmonics out of phase (the hollow sound).
    #[id = "feedback"]
    pub feedback: FloatParam,
    /// The loop's low-pass corner, in Hz: lower dies away faster.
    #[id = "damping"]
    pub damping: FloatParam,
    /// Dry against the resonator. At 0% the dry signal comes through bit for bit.
    #[id = "mix"]
    pub mix: FloatParam,
    #[id = "output"]
    pub output: FloatParam,
}

impl Default for CombParams {
    fn default() -> Self {
        Self {
            note: FloatParam::new("Note", 28.0, FloatRange::Linear { min: 28.0, max: 64.0 })
                .with_step_size(1.0),
            cents: FloatParam::new("Fine", 0.0, FloatRange::Linear { min: -50.0, max: 50.0 })
                .with_unit(" ct")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
            feedback: FloatParam::new("Feedback", 0.7, FloatRange::Linear { min: -MAX_FEEDBACK, max: MAX_FEEDBACK })
                .with_unit(" %")
                // Adding 0.0 turns -0.0 into 0.0, which would otherwise read "-0 %".
                .with_value_to_string(Arc::new(|v| format!("{:.0}", (v * 100.0).round() + 0.0)))
                .with_string_to_value(formatters::s2v_f32_percentage()),
            damping: FloatParam::new(
                "Damping",
                8_000.0,
                FloatRange::Skewed { min: 200.0, max: 20_000.0, factor: FloatRange::skew_factor(-1.0) },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),
            mix: FloatParam::new("Mix", 0.5, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
            output: FloatParam::new("Output", 0.0, FloatRange::Linear { min: -24.0, max: 6.0 })
                .with_unit(" dB")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
        }
    }
}

pub struct OpenCombFilter {
    params: Arc<CombParams>,
    /// Created in `activate()`, once the sample rate is known.
    sample_rate: f32,
    combs: [Comb; MAX_CHANNELS],
}

impl Default for OpenCombFilter {
    fn default() -> Self {
        Self {
            params: Arc::new(CombParams::default()),
            sample_rate: 48_000.0,
            combs: [Comb::new(48_000.0), Comb::new(48_000.0)],
        }
    }
}

const fn layout(channels: u32) -> AudioIOLayout {
    AudioIOLayout {
        main_input_channels: NonZeroU32::new(channels),
        main_output_channels: NonZeroU32::new(channels),
        names: PortNames { layout: None, main_input: Some("Input"), main_output: Some("Output"), aux_inputs: &[], aux_outputs: &[] },
        ..AudioIOLayout::const_default()
    }
}

impl Plugin for OpenCombFilter {
    const NAME: &'static str = "Open Comb Filter";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[layout(2), layout(1)];

    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type Editor = ();
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        // The egui editor comes in a later pull request; the skeleton runs headless.
        None
    }

    fn activate(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        // A resonator adds no delay to the dry path, so there's no latency to report.
        context.set_latency_samples(0);
        self.sample_rate = buffer_config.sample_rate;
        self.combs = [Comb::new(self.sample_rate), Comb::new(self.sample_rate)];
        true
    }

    fn reset(&mut self) {
        for comb in self.combs.iter_mut() {
            comb.reset();
        }
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let params = &*self.params;
        let sr = self.sample_rate;
        let freq = note_to_hz(params.note.value(), params.cents.value());
        let feedback = params.feedback.value();
        let mix = params.mix.value();
        let output = util::db_to_gain(params.output.value());
        for comb in self.combs.iter_mut() {
            comb.set_frequency(sr, freq);
            comb.set_damping(sr, params.damping.value());
        }

        for mut samples in buffer.iter_samples() {
            let channels = samples.len().min(MAX_CHANNELS);
            for c in 0..channels {
                if let Some(sample) = samples.get_mut(c) {
                    let dry = if sample.is_finite() { *sample } else { 0.0 };
                    let wet = self.combs[c].process(dry, feedback);
                    // At zero mix this is exactly the dry input, times 1.0 gain.
                    let mixed = dry * (1.0 - mix) + wet * mix;
                    *sample = mixed * output;
                }
            }
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for OpenCombFilter {
    const CLAP_ID: &'static str = "com.hamelatoire.comb-filter";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A comb filter and resonator tuned to a note, with damping for bass");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::AudioEffect, ClapFeature::Stereo, ClapFeature::Mono];
}

impl Vst3Plugin for OpenCombFilter {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireCombF";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Filter];
}

nice_export_clap!(OpenCombFilter);
nice_export_vst3!(OpenCombFilter);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn param_defaults_are_sane() {
        let p = CombParams::default();
        assert!((p.note.default_plain_value() - 28.0).abs() < f32::EPSILON);
        assert!(p.mix.default_plain_value() >= 0.0 && p.mix.default_plain_value() <= 1.0);
    }

    /// clap-validator's `param-conversions`, over more values.
    #[test]
    fn every_parameter_text_round_trips() {
        let params = CombParams::default();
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
