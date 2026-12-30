//! Open Looper: records whole bars of the input, plays them round and overdubs, in time with the
//! host (ADR 0001), and undoes the last overdub (ADR 0002). The engine is `looper.rs`; this is the
//! parameters and the plugin.

use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

mod editor;
pub mod looper;
mod view;

use looper::{Controls, Gains, Looper, Song};
use view::{Shared, Watch};

/// The most bars a new loop records.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum LengthParam {
    #[id = "1"]
    #[name = "1 bar"]
    One,
    #[id = "2"]
    #[name = "2 bars"]
    Two,
    #[id = "4"]
    #[name = "4 bars"]
    Four,
    #[id = "8"]
    #[name = "8 bars"]
    Eight,
}

impl LengthParam {
    pub fn bars(self) -> u32 {
        match self {
            Self::One => 1,
            Self::Two => 2,
            Self::Four => 4,
            Self::Eight => 8,
        }
    }
}

#[derive(Params)]
pub struct LooperParams {
    /// Records the loop, then overdubs it for as long as it stays on.
    #[id = "record"]
    pub record: BoolParam,

    /// Off stops the loop and keeps it.
    #[id = "play"]
    pub play: BoolParam,

    /// Throws the loop away each time it's turned on.
    #[id = "clear"]
    pub clear: BoolParam,

    /// Takes the last overdub out each time it's turned on.
    #[id = "undo"]
    pub undo: BoolParam,

    /// Puts it back each time it's turned on.
    #[id = "redo"]
    pub redo: BoolParam,

    #[id = "length"]
    pub length: EnumParam<LengthParam>,

    /// The tempo when the host gives none.
    #[id = "bpm"]
    pub bpm: FloatParam,

    /// What an overdub keeps of the loop on each pass.
    #[id = "feedback"]
    pub feedback: FloatParam,

    /// The loop against the input. Both are at full level at 50%.
    #[id = "mix"]
    pub mix: FloatParam,

    #[id = "gain"]
    pub gain: FloatParam,
}

/// Long enough not to click, in milliseconds.
const SMOOTHING_MS: f32 = 20.0;

fn percent(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_smoother(SmoothingStyle::Linear(SMOOTHING_MS))
        .with_unit("%")
        .with_value_to_string(formatters::v2s_f32_percentage(0))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

impl Default for LooperParams {
    fn default() -> Self {
        Self {
            record: BoolParam::new("Record", false),
            play: BoolParam::new("Play", true),
            clear: BoolParam::new("Clear", false),
            undo: BoolParam::new("Undo", false),
            redo: BoolParam::new("Redo", false),
            length: EnumParam::new("Length", LengthParam::Four),
            bpm: FloatParam::new("Tempo without a host", 120.0, FloatRange::Linear { min: 40.0, max: 240.0 })
                .with_unit(" BPM")
                .with_step_size(0.1)
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
            feedback: percent("Feedback", 1.0),
            mix: percent("Mix", 0.5),
            gain: FloatParam::new("Gain", 0.0, FloatRange::Linear { min: -24.0, max: 6.0 })
                .with_smoother(SmoothingStyle::Linear(SMOOTHING_MS))
                .with_unit(" dB")
                .with_step_size(0.1)
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
        }
    }
}

impl LooperParams {
    /// The switches, on the host's tempo and time signature if it gives them, else at the Tempo
    /// parameter in 4/4.
    pub fn controls(&self, tempo: Option<f64>, time_signature: Option<(i32, i32)>) -> Controls {
        let (beats, unit) = time_signature.filter(|(beats, unit)| *beats > 0 && *unit > 0).unwrap_or((4, 4));
        Controls {
            record: self.record.value(),
            play: self.play.value(),
            clear: self.clear.value(),
            undo: self.undo.value(),
            redo: self.redo.value(),
            bars: self.length.value().bars(),
            tempo_bpm: usable_tempo(tempo).unwrap_or(self.bpm.value() as f64),
            beats_per_bar: beats as f64 * 4.0 / unit as f64,
        }
    }
}

fn usable_tempo(tempo: Option<f64>) -> Option<f64> {
    tempo.filter(|t| t.is_finite() && *t > 0.0)
}

/// The parameters as the host has them, which notice a loaded state. nice-plug's CLAP and VST3 wrappers don't
/// activate the plugin after loading one, so without this Record would look as if it had just been pressed.
struct HostParams {
    params: Arc<LooperParams>,
    /// A state was loaded with Record on, and the engine doesn't know yet.
    record_loaded: AtomicBool,
}

// SAFETY: the pointers are those of `params`, which lives as long as this.
unsafe impl Params for HostParams {
    fn param_map(&self) -> Vec<(String, ParamPtr, String)> {
        self.params.param_map()
    }

    fn serialize_fields(&self) -> BTreeMap<String, String> {
        self.params.serialize_fields()
    }

    /// The last step of loading any state, once the parameters are set.
    fn deserialize_fields(&self, serialized: &BTreeMap<String, String>) {
        self.params.deserialize_fields(serialized);
        self.record_loaded.store(self.params.record.value(), Ordering::Release);
    }
}

pub struct OpenLooper {
    params: Arc<LooperParams>,
    host_params: Arc<HostParams>,
    editor_state: Arc<EguiEditorState>,
    shared: Arc<Shared>,
    /// What the window has been told.
    watch: Watch,
    engine: Option<Looper>,
}

impl Default for OpenLooper {
    fn default() -> Self {
        let params = Arc::new(LooperParams::default());
        let host_params = Arc::new(HostParams { params: params.clone(), record_loaded: AtomicBool::new(false) });
        Self {
            params,
            host_params,
            editor_state: editor::default_state(),
            shared: Arc::new(Shared::default()),
            watch: Watch::default(),
            engine: None,
        }
    }
}

impl Plugin for OpenLooper {
    const NAME: &'static str = "Open Looper";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: NonZeroU32::new(2),
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];

    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type Editor = editor::Editor;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.host_params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        editor::create(self.editor_state.clone(), self.params.clone(), self.shared.clone())
    }

    fn activate(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        // The engine is given the switches as they stand here, loaded or not.
        self.host_params.record_loaded.store(false, Ordering::Relaxed);
        let controls = self.params.controls(None, None);
        match self.engine.as_mut().filter(|e| e.sample_rate() == buffer_config.sample_rate) {
            // The loop isn't saved anywhere else, so a host that only changes its block size mustn't lose it.
            Some(engine) => engine.resume(controls),
            None => self.engine = Some(Looper::new(buffer_config.sample_rate, controls)),
        }
        true
    }

    // There is no `reset`: hosts call it when playback starts or the plugin is bypassed, and that
    // mustn't lose the loop either. Clear is what throws it away.

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        let Some(engine) = self.engine.as_mut() else {
            return ProcessStatus::Normal;
        };
        let transport = context.transport();
        let tempo = usable_tempo(transport.tempo);
        let time_signature = transport.time_sig_numerator.zip(transport.time_sig_denominator);
        let song =
            tempo.zip(transport.pos_beats()).filter(|(_, beats)| transport.playing && beats.is_finite()).map(|(tempo, beats)| Song {
                beats,
                beats_per_sample: tempo / 60.0 / engine.sample_rate() as f64,
                bar_start: transport.bar_start_pos_beats().filter(|b| b.is_finite()).unwrap_or(0.0),
            });
        if self.host_params.record_loaded.swap(false, Ordering::Acquire) {
            engine.hold_record();
        }
        let controls = self.params.controls(tempo, time_signature);
        engine.begin_block(controls, song);

        let frames = buffer.samples();
        let (mut input, mut output) = ([0.0f32; 2], [0.0f32; 2]);
        for mut samples in buffer.iter_samples() {
            let mut frame = [0.0f32; 2];
            for (value, sample) in frame.iter_mut().zip(samples.iter_mut()) {
                // Non-finite input is silence.
                *value = if sample.is_finite() { *sample } else { 0.0 };
            }
            input = std::array::from_fn(|c| input[c].max(frame[c].abs()));
            let mix = self.params.mix.smoothed.next();
            let gains =
                Gains { dry: (2.0 - 2.0 * mix).min(1.0), wet: (2.0 * mix).min(1.0), feedback: self.params.feedback.smoothed.next() };
            let gain = util::db_to_gain_fast(self.params.gain.smoothed.next());
            for ((sample, value), peak) in samples.iter_mut().zip(engine.process_frame(frame, &gains)).zip(&mut output) {
                *sample = value * gain;
                *peak = peak.max(sample.abs());
            }
        }
        self.shared.levels.store(input, output);
        self.shared.tell_controls(&controls, tempo.is_some());
        self.watch.tell(&self.shared, engine, frames);
        ProcessStatus::Normal
    }
}

impl ClapPlugin for OpenLooper {
    const CLAP_ID: &'static str = "com.hamelatoire.looper";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A tempo-synced looper: record, overdub and loop a phrase that locks to the host's bars");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::AudioEffect, ClapFeature::Stereo];
}

impl Vst3Plugin for OpenLooper {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireLoop_";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx];
}

nice_export_clap!(OpenLooper);
nice_export_vst3!(OpenLooper);

#[cfg(test)]
conformance::conforms!(OpenLooper);

#[cfg(test)]
mod tests;
