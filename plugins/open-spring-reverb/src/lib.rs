//! Open Spring Reverb: the parameters and the plugin. The engine is in `spring.rs` (ADR 0001, ADR
//! 0002).

use look::{InOutPeaks, Peak};
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::atomic::Ordering;
use std::sync::Arc;

mod editor;
pub mod spring;

use spring::{Settings, Spring, MAX_CHANNELS};

#[derive(Params)]
pub struct SpringParams {
    /// Dry against wet. At 0 the dry signal comes through bit for bit (ADR 0001).
    #[id = "mix"]
    pub mix: FloatParam,
    /// RT60 in seconds.
    #[id = "decay"]
    pub decay: FloatParam,
    /// How much the tank disperses: low is a soft, dark tank, high a bright, chirpy one (ADR 0002).
    #[id = "tension"]
    pub tension: FloatParam,
    /// How much the springs rattle when a note starts.
    #[id = "drip"]
    pub drip: FloatParam,
    /// The high-pass on the wet signal, in Hz. 20 Hz leaves the bass in (ADR 0001).
    #[id = "low_cut"]
    pub low_cut: FloatParam,
    /// The low-pass on the wet signal, in Hz.
    #[id = "high_cut"]
    pub high_cut: FloatParam,
    #[id = "output"]
    pub output: FloatParam,
}

fn percent(name: &'static str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_smoother(SmoothingStyle::Linear(30.0))
        .with_unit("%")
        .with_value_to_string(formatters::v2s_f32_percentage(0))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

impl Default for SpringParams {
    fn default() -> Self {
        Self {
            mix: percent("Mix", 0.3),
            decay: FloatParam::new("Decay", 2.0, FloatRange::Skewed { min: 0.3, max: 8.0, factor: FloatRange::skew_factor(-2.0) })
                .with_smoother(SmoothingStyle::Logarithmic(50.0))
                .with_unit(" s")
                .with_value_to_string(formatters::v2s_f32_rounded(2)),
            tension: percent("Tension", 0.5),
            drip: percent("Drip", 0.3),
            low_cut: FloatParam::new(
                "Low cut",
                180.0,
                FloatRange::Skewed { min: 20.0, max: 1_000.0, factor: FloatRange::skew_factor(-1.5) },
            )
            .with_smoother(SmoothingStyle::Logarithmic(30.0))
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),
            high_cut: FloatParam::new(
                "High cut",
                8_000.0,
                FloatRange::Skewed { min: 1_000.0, max: 20_000.0, factor: FloatRange::skew_factor(-1.5) },
            )
            .with_smoother(SmoothingStyle::Logarithmic(30.0))
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),
            output: FloatParam::new("Output", 0.0, FloatRange::Linear { min: -24.0, max: 6.0 })
                .with_smoother(SmoothingStyle::Linear(30.0))
                .with_unit(" dB")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
        }
    }
}

impl SpringParams {
    /// The parameters as the engine takes them, without their smoothing.
    fn settings(&self) -> Settings {
        Settings {
            mix: self.mix.value(),
            decay_s: self.decay.value(),
            tension: self.tension.value(),
            drip: self.drip.value(),
            low_cut_hz: self.low_cut.value(),
            high_cut_hz: self.high_cut.value(),
            output_gain: util::db_to_gain(self.output.value()),
        }
    }
}

/// What the audio thread hands to the window, at the end of each block.
#[derive(Default)]
pub struct Shared {
    pub sample_rate: AtomicF32,
    pub levels: InOutPeaks,
    /// The input again, for the level over time.
    pub dry: Peak,
    /// The springs before the mix.
    pub wet: Peak,
    /// How hard the drip pushes, from 0 to 1.
    pub push: Peak,
}

pub struct OpenSpringReverb {
    params: Arc<SpringParams>,
    editor_state: Arc<EguiEditorState>,
    shared: Arc<Shared>,
    engine: Option<Spring>,
}

impl Default for OpenSpringReverb {
    fn default() -> Self {
        Self {
            params: Arc::new(SpringParams::default()),
            editor_state: editor::default_state(),
            shared: Arc::new(Shared::default()),
            engine: None,
        }
    }
}

impl Plugin for OpenSpringReverb {
    const NAME: &'static str = "Open Spring Reverb";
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

    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type Editor = editor::Editor;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        editor::create(self.editor_state.clone(), self.params.clone(), self.shared.clone())
    }

    fn activate(
        &mut self,
        audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        // The dry signal is never delayed and the springs sit in the wet path only, so there is
        // no latency to report (ADR 0001).
        context.set_latency_samples(0);
        self.shared.sample_rate.store(buffer_config.sample_rate, Ordering::Relaxed);
        self.shared.levels.set_channels(audio_io_layout.main_output_channels.map_or(2, |c| c.get() as usize));
        // Every buffer is allocated here, never in `process`.
        self.engine = Some(Spring::new(buffer_config.sample_rate));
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
        let (mut input, mut output) = ([0.0f32; MAX_CHANNELS], [0.0f32; MAX_CHANNELS]);
        for mut channels in buffer.iter_samples() {
            let settings = Settings {
                mix: params.mix.smoothed.next(),
                decay_s: params.decay.smoothed.next(),
                tension: params.tension.smoothed.next(),
                drip: params.drip.smoothed.next(),
                low_cut_hz: params.low_cut.smoothed.next(),
                high_cut_hz: params.high_cut.smoothed.next(),
                output_gain: util::db_to_gain(params.output.smoothed.next()),
            };
            let count = channels.len().min(MAX_CHANNELS);
            let mut frame = [0.0; MAX_CHANNELS];
            for (x, sample) in frame.iter_mut().zip(channels.iter_mut()) {
                *x = *sample;
            }
            input = std::array::from_fn(|c| input[c].max(frame[c].abs()));
            engine.process(&settings, &mut frame[..count]);
            output = std::array::from_fn(|c| output[c].max(frame[c].abs()));
            for (x, sample) in frame.iter().zip(channels) {
                *sample = *x;
            }
        }
        let (wet, push) = engine.take_peaks();
        if self.editor_state.is_open() {
            self.shared.levels.store(input, output);
            self.shared.dry.store(input[0].max(input[1]));
            self.shared.wet.store(wet);
            self.shared.push.store(push);
        }
        // A tail goes on after the input stops, so never report silence.
        ProcessStatus::KeepAlive
    }
}

impl ClapPlugin for OpenSpringReverb {
    const CLAP_ID: &'static str = "com.hamelatoire.spring-reverb";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("A spring reverb: a spring tank's chirp and drip, with the low end kept dry");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::AudioEffect, ClapFeature::Reverb, ClapFeature::Stereo];
}

impl Vst3Plugin for OpenSpringReverb {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireSprng";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Reverb];
}

nice_export_clap!(OpenSpringReverb);
nice_export_vst3!(OpenSpringReverb);

#[cfg(test)]
conformance::conforms!(OpenSpringReverb);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parameters_start_where_the_engine_does() {
        let params = SpringParams::default();
        assert_eq!(params.settings(), Settings::default());
    }

    #[test]
    fn the_saved_ids_never_change() {
        let ids: Vec<String> = SpringParams::default().param_map().into_iter().map(|(id, _, _)| id).collect();
        assert_eq!(ids, ["mix", "decay", "tension", "drip", "low_cut", "high_cut", "output"]);
    }
}
