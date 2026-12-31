//! Open Granular Delay: the parameters and the plugin. The engine is in `grains.rs` (ADR 0002),
//! and the window in `editor.rs`.

use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::Arc;

mod editor;
pub mod grains;
mod view;

use grains::{GranularDelay, Settings, MAX_CHANNELS};
use view::{History, Shared};

#[derive(Params)]
pub struct GranularParams {
    /// Dry/wet. At 0 the output is the input, bit for bit.
    #[id = "mix"]
    pub mix: FloatParam,
    /// The length of each grain, in ms.
    #[id = "grain"]
    pub grain: FloatParam,
    /// How many grains start each second.
    #[id = "density"]
    pub density: FloatParam,
    /// The grains' pitch, in semitones.
    #[id = "pitch"]
    pub pitch: FloatParam,
    /// How far back from the delay the grains scatter, and how wide they are panned.
    #[id = "spread"]
    pub spread: FloatParam,
    /// How much of the wet signal goes back into the buffer.
    #[id = "feedback"]
    pub feedback: FloatParam,
    /// The low cut in the feedback, in Hz.
    #[id = "tone"]
    pub tone: FloatParam,
    /// How far behind the input the grains read, in seconds, and never less than one grain.
    #[id = "delay"]
    pub delay: FloatParam,
}

fn percent(name: &'static str, default: f32, max: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max })
        .with_smoother(SmoothingStyle::Linear(30.0))
        .with_unit(" %")
        .with_value_to_string(formatters::v2s_f32_percentage(0))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

impl Default for GranularParams {
    fn default() -> Self {
        // Grain, Density, Pitch, Spread and Delay have no smoother: a grain takes them when it
        // starts, and the grains' own fades hide the change.
        Self {
            mix: percent("Mix", 0.0, 1.0),
            grain: FloatParam::new("Grain", 150.0, FloatRange::Linear { min: 80.0, max: 400.0 })
                .with_unit(" ms")
                .with_value_to_string(formatters::v2s_f32_rounded(0)),
            density: FloatParam::new("Density", 8.0, FloatRange::Skewed { min: 1.0, max: 40.0, factor: FloatRange::skew_factor(-1.0) })
                .with_unit(" grains/s")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
            pitch: FloatParam::new("Pitch", 0.0, FloatRange::Linear { min: -12.0, max: 12.0 })
                .with_unit(" st")
                .with_value_to_string(formatters::v2s_f32_rounded(2)),
            spread: percent("Spread", 0.2, 1.0),
            feedback: percent("Feedback", 0.0, 0.9),
            tone: FloatParam::new("Tone", 80.0, FloatRange::Skewed { min: 40.0, max: 400.0, factor: FloatRange::skew_factor(-1.0) })
                .with_smoother(SmoothingStyle::Logarithmic(30.0))
                .with_unit(" Hz")
                .with_value_to_string(formatters::v2s_f32_rounded(0)),
            delay: FloatParam::new("Delay", 0.25, FloatRange::Skewed { min: 0.0, max: 2.0, factor: FloatRange::skew_factor(-1.0) })
                .with_unit(" s")
                .with_value_to_string(formatters::v2s_f32_rounded(3)),
        }
    }
}

pub struct OpenGranularDelay {
    params: Arc<GranularParams>,
    editor_state: Arc<EguiEditorState>,
    shared: Arc<Shared>,
    /// What's on its way to the window's picture of the buffer.
    history: History,
    engine: Option<GranularDelay>,
}

impl Default for OpenGranularDelay {
    fn default() -> Self {
        Self {
            params: Arc::new(GranularParams::default()),
            editor_state: editor::default_state(),
            shared: Arc::new(Shared::default()),
            history: History::default(),
            engine: None,
        }
    }
}

/// The main input and output, stereo or mono.
const fn layout(channels: u32) -> AudioIOLayout {
    AudioIOLayout {
        main_input_channels: NonZeroU32::new(channels),
        main_output_channels: NonZeroU32::new(channels),
        names: PortNames { layout: None, main_input: Some("Input"), main_output: Some("Output"), aux_inputs: &[], aux_outputs: &[] },
        ..AudioIOLayout::const_default()
    }
}

impl Plugin for OpenGranularDelay {
    const NAME: &'static str = "Open Granular Delay";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[layout(2), layout(1)];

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
        // Only the wet signal is delayed.
        context.set_latency_samples(0);
        self.shared.set_channels(audio_io_layout.main_input_channels.map_or(2, |c| c.get() as usize));
        self.history = History::new(buffer_config.sample_rate);
        self.shared.clear();
        // Every buffer is allocated here, never in `process`.
        self.engine = Some(GranularDelay::new(buffer_config.sample_rate));
        true
    }

    fn reset(&mut self) {
        if let Some(engine) = self.engine.as_mut() {
            engine.reset();
            self.shared.clear();
        }
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, _context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        let Some(engine) = self.engine.as_mut() else {
            return ProcessStatus::Normal;
        };
        let params = &*self.params;
        let mut settings = Settings {
            grain_ms: params.grain.value(),
            density_hz: params.density.value(),
            pitch_st: params.pitch.value(),
            spread: params.spread.value(),
            delay_s: params.delay.value(),
            ..Settings::default()
        };
        let (mut input, mut output) = ([0.0f32; MAX_CHANNELS], [0.0f32; MAX_CHANNELS]);
        for mut channels in buffer.iter_samples() {
            settings.mix = params.mix.smoothed.next();
            settings.feedback = params.feedback.smoothed.next();
            settings.low_cut_hz = params.tone.smoothed.next();
            let count = channels.len().min(MAX_CHANNELS);
            let mut frame = [0.0; MAX_CHANNELS];
            for (x, sample) in frame.iter_mut().zip(channels.iter_mut()) {
                *x = *sample;
            }
            input = std::array::from_fn(|c| input[c].max(frame[c].abs()));
            engine.process(&settings, &mut frame[..count]);
            output = std::array::from_fn(|c| output[c].max(frame[c].abs()));
            self.history.push(&self.shared, engine.written());
            for (x, sample) in frame.iter().zip(channels) {
                *sample = *x;
            }
        }
        self.shared.levels.store(input, output);
        self.shared.tell(engine);
        // The grains go on after the input stops, so never report silence.
        ProcessStatus::KeepAlive
    }
}

impl ClapPlugin for OpenGranularDelay {
    const CLAP_ID: &'static str = "com.hamelatoire.granular-delay";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("A granular delay and texture plugin for bass");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::AudioEffect, ClapFeature::Delay, ClapFeature::Stereo];
}

impl Vst3Plugin for OpenGranularDelay {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireGrnD_";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Delay];
}

nice_export_clap!(OpenGranularDelay);
nice_export_vst3!(OpenGranularDelay);

#[cfg(test)]
conformance::conforms!(OpenGranularDelay);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parameters_start_where_the_engine_does() {
        let params = GranularParams::default();
        let from_params = Settings {
            mix: params.mix.value(),
            grain_ms: params.grain.value(),
            density_hz: params.density.value(),
            pitch_st: params.pitch.value(),
            spread: params.spread.value(),
            feedback: params.feedback.value(),
            low_cut_hz: params.tone.value(),
            delay_s: params.delay.value(),
        };
        assert_eq!(from_params, Settings::default());
    }

    #[test]
    fn mix_starts_at_zero_so_the_plugin_is_a_bit_exact_bypass() {
        assert_eq!(GranularParams::default().mix.value(), 0.0);
    }

    #[test]
    fn the_saved_ids_never_change() {
        let ids: Vec<String> = GranularParams::default().param_map().into_iter().map(|(id, _, _)| id).collect();
        assert_eq!(ids, ["mix", "grain", "density", "pitch", "spread", "feedback", "tone", "delay"]);
    }
}
