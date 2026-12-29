//! Open Shimmer Reverb: the parameters and the plugin. The engine is in `shimmer.rs`, and its
//! pitch shifter in `grain.rs` (ADR 0001, ADR 0002).

use nice_plug::prelude::*;
use std::sync::Arc;

pub mod grain;
#[cfg(test)]
mod measure;
pub mod shimmer;

use shimmer::{Settings, Shimmer, MAX_CHANNELS};

/// How far up each round of the shimmer goes. The ids are saved in sessions.
#[derive(Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interval {
    #[id = "octave"]
    #[name = "Octave"]
    Octave,
    #[id = "octave_fifth"]
    #[name = "Octave + fifth"]
    OctaveAndFifth,
    #[id = "two_octaves"]
    #[name = "Two octaves"]
    TwoOctaves,
}

impl Interval {
    /// The interval as a frequency ratio.
    pub fn ratio(self) -> f32 {
        match self {
            Interval::Octave => 2.0,
            Interval::OctaveAndFifth => 2f32.powf(19.0 / 12.0),
            Interval::TwoOctaves => 4.0,
        }
    }
}

#[derive(Params)]
pub struct ShimmerParams {
    /// Dry/wet mix. 0 is bit-transparent.
    #[id = "mix"]
    pub mix: FloatParam,
    /// How much of the wet tail is fed back, pitched up, into the reverb. Kept below 1 so the
    /// shimmer always decays.
    #[id = "shimmer"]
    pub shimmer: FloatParam,
    /// How far up each round goes (ADR 0002).
    #[id = "interval"]
    pub interval: EnumParam<Interval>,
    /// RT60 of the reverb, in seconds.
    #[id = "decay"]
    pub decay: FloatParam,
    /// The high-pass on the reverb's input and on the shifted signal, so the lows never enter
    /// the loop (ADR 0001).
    #[id = "low_cut"]
    pub low_cut: FloatParam,
    /// The low-pass on the wet signal.
    #[id = "high_cut"]
    pub high_cut: FloatParam,
    #[id = "output"]
    pub output: FloatParam,
}

impl Default for ShimmerParams {
    fn default() -> Self {
        Self {
            mix: FloatParam::new("Mix", 0.3, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(30.0))
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
            shimmer: FloatParam::new("Shimmer", 0.4, FloatRange::Linear { min: 0.0, max: 0.9 })
                .with_smoother(SmoothingStyle::Linear(30.0))
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
            interval: EnumParam::new("Interval", Interval::Octave),
            decay: FloatParam::new("Decay", 3.0, FloatRange::Skewed { min: 0.2, max: 20.0, factor: FloatRange::skew_factor(-1.0) })
                .with_smoother(SmoothingStyle::Logarithmic(50.0))
                .with_unit(" s")
                .with_value_to_string(formatters::v2s_f32_rounded(2)),
            low_cut: FloatParam::new(
                "Low cut",
                200.0,
                FloatRange::Skewed { min: 25.0, max: 1_000.0, factor: FloatRange::skew_factor(-1.0) },
            )
            .with_smoother(SmoothingStyle::Logarithmic(30.0))
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),
            high_cut: FloatParam::new(
                "High cut",
                9_000.0,
                FloatRange::Skewed { min: 1_000.0, max: 20_000.0, factor: FloatRange::skew_factor(-1.0) },
            )
            .with_smoother(SmoothingStyle::Logarithmic(30.0))
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),
            output: FloatParam::new("Output", 0.0, FloatRange::Linear { min: -24.0, max: 12.0 })
                .with_smoother(SmoothingStyle::Linear(30.0))
                .with_unit(" dB")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
        }
    }
}

pub struct OpenShimmerReverb {
    params: Arc<ShimmerParams>,
    engine: Option<Shimmer>,
}

impl Default for OpenShimmerReverb {
    fn default() -> Self {
        Self { params: Arc::new(ShimmerParams::default()), engine: None }
    }
}

const fn layout(channels: u32) -> AudioIOLayout {
    AudioIOLayout {
        main_input_channels: NonZeroU32::new(channels),
        main_output_channels: NonZeroU32::new(channels),
        ..AudioIOLayout::const_default()
    }
}

impl Plugin for OpenShimmerReverb {
    const NAME: &'static str = "Open Shimmer Reverb";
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

    fn activate(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        // The dry path is never delayed, and the shifter works inside the loop, so nothing is
        // reported (ADR 0001).
        context.set_latency_samples(0);
        // Buffers are allocated here, never in `process`.
        self.engine = Some(Shimmer::new(buffer_config.sample_rate));
        true
    }

    fn reset(&mut self) {
        if let Some(engine) = self.engine.as_mut() {
            engine.reset();
        }
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, _context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        let Some(engine) = self.engine.as_mut() else {
            return ProcessStatus::Normal;
        };
        let params = &*self.params;
        let ratio = params.interval.value().ratio();
        for mut channels in buffer.iter_samples() {
            let settings = Settings {
                mix: params.mix.smoothed.next(),
                shimmer: params.shimmer.smoothed.next(),
                ratio,
                decay_s: params.decay.smoothed.next(),
                low_cut_hz: params.low_cut.smoothed.next(),
                high_cut_hz: params.high_cut.smoothed.next(),
                output_gain: util::db_to_gain(params.output.smoothed.next()),
            };
            let count = channels.len().min(MAX_CHANNELS);
            let mut frame = [0.0; MAX_CHANNELS];
            for (x, sample) in frame.iter_mut().zip(channels.iter_mut()) {
                *x = *sample;
            }
            engine.process(&settings, &mut frame[..count]);
            for (x, sample) in frame.iter().zip(channels) {
                *sample = *x;
            }
        }
        // A tail goes on after the input stops, so never report silence.
        ProcessStatus::KeepAlive
    }
}

impl ClapPlugin for OpenShimmerReverb {
    const CLAP_ID: &'static str = "com.hamelatoire.shimmer";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A stereo shimmer reverb: each repeat of the tail is pitched up an octave, with the lows kept out of the loop");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::AudioEffect, ClapFeature::Reverb, ClapFeature::Mono, ClapFeature::Stereo];
}

impl Vst3Plugin for OpenShimmerReverb {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireShmr_";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Reverb];
}

nice_export_clap!(OpenShimmerReverb);
nice_export_vst3!(OpenShimmerReverb);

#[cfg(test)]
conformance::conforms!(OpenShimmerReverb);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parameters_start_where_the_engine_does() {
        let params = ShimmerParams::default();
        let from_params = Settings {
            mix: params.mix.value(),
            shimmer: params.shimmer.value(),
            ratio: params.interval.value().ratio(),
            decay_s: params.decay.value(),
            low_cut_hz: params.low_cut.value(),
            high_cut_hz: params.high_cut.value(),
            output_gain: util::db_to_gain(params.output.value()),
        };
        assert_eq!(from_params, Settings::default());
    }

    #[test]
    fn the_saved_ids_never_change() {
        let params = ShimmerParams::default();
        let ids: Vec<String> = params.param_map().into_iter().map(|(id, _, _)| id).collect();
        assert_eq!(ids, ["mix", "shimmer", "interval", "decay", "low_cut", "high_cut", "output"]);
        assert_eq!(Interval::ids(), Some(&["octave", "octave_fifth", "two_octaves"][..]));
    }
}
