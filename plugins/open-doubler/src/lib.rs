use look::InOutPeaks;
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::num::NonZeroU32;
use std::sync::atomic::Ordering;
use std::sync::{Arc, RwLock};

mod drift;
mod editor;
pub mod engine;
mod line;
mod presets;
#[cfg(test)]
mod tests;
mod voice;

use engine::{
    Doubler, Playing, Settings, VoiceSettings, DRY_OFF_DB, MAX_DELAY_MS, MAX_DETUNE_CENTS, MAX_PITCH_DRIFT_CENTS, MAX_TIMING_DRIFT_MS,
    MIN_DELAY_MS, VOICES,
};

/// The quietest and the loudest a voice's own level goes, in dB.
pub const LEVEL_DB: (f32, f32) = (-30.0, 6.0);

/// One voice's controls. The saved ids are permanent (ADR 0003).
#[derive(Params)]
pub struct VoiceParams {
    #[id = "on"]
    pub on: BoolParam,
    #[id = "delay"]
    pub delay: FloatParam,
    #[id = "detune"]
    pub detune: FloatParam,
    #[id = "level"]
    pub level: FloatParam,
    #[id = "pan"]
    pub pan: FloatParam,
}

#[derive(Params)]
pub struct DoublerParams {
    /// The name of the user preset the editor last loaded or saved, or empty for none. Saved with
    /// the session, not a parameter.
    #[persist = "user-preset"]
    pub user_preset: Arc<RwLock<String>>,
    #[nested(id_prefix = "v1", group = "Voice 1")]
    pub voice_1: VoiceParams,
    #[nested(id_prefix = "v2", group = "Voice 2")]
    pub voice_2: VoiceParams,
    #[nested(id_prefix = "v3", group = "Voice 3")]
    pub voice_3: VoiceParams,
    #[nested(id_prefix = "v4", group = "Voice 4")]
    pub voice_4: VoiceParams,
    /// How far each voice's timing drifts, either way.
    #[id = "timing_drift"]
    pub timing_drift: FloatParam,
    /// How far each voice's pitch drifts, either way.
    #[id = "pitch_drift"]
    pub pitch_drift: FloatParam,
    #[id = "low_cut"]
    pub low_cut: FloatParam,
    #[id = "high_cut"]
    pub high_cut: FloatParam,
    /// The take itself. At its lowest it's off.
    #[id = "dry"]
    pub dry: FloatParam,
    /// All the voices together.
    #[id = "voices"]
    pub voices: FloatParam,
}

/// A knob in even steps of a tenth. None needs a smoother: the engine glides the levels, and a
/// voice jumps to a new delay in a crossfade.
fn knob(name: impl Into<String>, default: f32, min: f32, max: f32, unit: &'static str) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min, max })
        .with_step_size(0.1)
        .with_unit(unit)
        .with_value_to_string(formatters::v2s_f32_rounded(1))
}

fn cut(name: &str, default: f32, min: f32, max: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Skewed { min, max, factor: FloatRange::skew_factor(-1.5) })
        .with_value_to_string(formatters::v2s_f32_hz_then_khz(1))
        .with_string_to_value(formatters::s2v_f32_hz_then_khz())
}

impl VoiceParams {
    fn new(number: usize, start: &VoiceSettings) -> Self {
        let name = |what: &str| format!("Voice {number} {what}");
        Self {
            on: BoolParam::new(name("on"), start.on),
            delay: knob(name("delay"), start.delay_ms, MIN_DELAY_MS, MAX_DELAY_MS, " ms"),
            detune: knob(name("detune"), start.detune_cents, -MAX_DETUNE_CENTS, MAX_DETUNE_CENTS, " ct")
                // Adding 0.0 turns -0.0 into 0.0, so nothing shows as "-0.0".
                .with_value_to_string(Arc::new(|v| format!("{:+.1}", (v * 10.0).round() / 10.0 + 0.0))),
            level: knob(name("level"), start.level_db, LEVEL_DB.0, LEVEL_DB.1, " dB"),
            pan: FloatParam::new(name("pan"), start.pan, FloatRange::Linear { min: -1.0, max: 1.0 })
                .with_step_size(0.01)
                .with_value_to_string(formatters::v2s_f32_panning())
                .with_string_to_value(formatters::s2v_f32_panning()),
        }
    }

    fn settings(&self) -> VoiceSettings {
        VoiceSettings {
            on: self.on.value(),
            delay_ms: self.delay.value(),
            detune_cents: self.detune.value(),
            level_db: self.level.value(),
            pan: self.pan.value(),
        }
    }
}

impl Default for DoublerParams {
    fn default() -> Self {
        let start = Settings::default();
        let voice = |i: usize| VoiceParams::new(i + 1, &start.voices[i]);
        Self {
            user_preset: Arc::default(),
            voice_1: voice(0),
            voice_2: voice(1),
            voice_3: voice(2),
            voice_4: voice(3),
            timing_drift: knob("Timing drift", start.timing_drift_ms, 0.0, MAX_TIMING_DRIFT_MS, " ms"),
            pitch_drift: knob("Pitch drift", start.pitch_drift_cents, 0.0, MAX_PITCH_DRIFT_CENTS, " ct"),
            low_cut: cut("Low cut", start.low_cut_hz, 20.0, 1_000.0),
            high_cut: cut("High cut", start.high_cut_hz, 1_000.0, 20_000.0),
            dry: knob("Dry", start.dry_db, DRY_OFF_DB, 6.0, " dB")
                .with_unit("")
                .with_value_to_string(Arc::new(|v| {
                    if v <= DRY_OFF_DB {
                        "Off".to_owned()
                    } else {
                        format!("{:.1} dB", (v * 10.0).round() / 10.0 + 0.0)
                    }
                }))
                .with_string_to_value(Arc::new(|text| {
                    let text = text.trim().to_lowercase();
                    if text == "off" {
                        return Some(DRY_OFF_DB);
                    }
                    text.trim_end_matches("db").trim().parse().ok()
                })),
            voices: knob("Voices", start.voices_db, -24.0, 12.0, " dB"),
        }
    }
}

impl DoublerParams {
    pub fn each_voice(&self) -> [&VoiceParams; VOICES] {
        [&self.voice_1, &self.voice_2, &self.voice_3, &self.voice_4]
    }

    pub fn settings(&self) -> Settings {
        Settings {
            voices: self.each_voice().map(VoiceParams::settings),
            timing_drift_ms: self.timing_drift.value(),
            pitch_drift_cents: self.pitch_drift.value(),
            low_cut_hz: self.low_cut.value(),
            high_cut_hz: self.high_cut.value(),
            dry_db: self.dry.value(),
            voices_db: self.voices.value(),
        }
    }
}

/// What the audio thread hands to the window.
pub struct Shared {
    pub levels: InOutPeaks,
    /// Where each voice is and its pitch, drift included, at the end of the last block.
    delay_ms: [AtomicF32; VOICES],
    cents: [AtomicF32; VOICES],
    pub sample_rate: AtomicF32,
}

impl Default for Shared {
    fn default() -> Self {
        let start = Settings::default().voices;
        Self {
            levels: InOutPeaks::default(),
            delay_ms: start.map(|voice| AtomicF32::new(voice.delay_ms)),
            cents: start.map(|voice| AtomicF32::new(voice.detune_cents)),
            sample_rate: AtomicF32::new(48_000.0),
        }
    }
}

impl Shared {
    fn show(&self, playing: [Playing; VOICES]) {
        for (i, voice) in playing.iter().enumerate() {
            self.delay_ms[i].store(voice.delay_ms, Ordering::Relaxed);
            self.cents[i].store(voice.cents, Ordering::Relaxed);
        }
    }

    pub fn playing(&self) -> [Playing; VOICES] {
        std::array::from_fn(|i| Playing {
            delay_ms: self.delay_ms[i].load(Ordering::Relaxed),
            cents: self.cents[i].load(Ordering::Relaxed),
        })
    }
}

pub struct OpenDoubler {
    params: Arc<DoublerParams>,
    editor_state: Arc<EguiEditorState>,
    shared: Arc<Shared>,
    /// Created in `activate()`, once the sample rate is known.
    engine: Option<Doubler>,
    /// Whether only the first channel of a stereo output has the input in it.
    mono_input: bool,
}

impl Default for OpenDoubler {
    fn default() -> Self {
        Self { params: Arc::default(), editor_state: editor::default_state(), shared: Arc::default(), engine: None, mono_input: false }
    }
}

const fn layout(input: u32, output: u32) -> AudioIOLayout {
    AudioIOLayout {
        main_input_channels: NonZeroU32::new(input),
        main_output_channels: NonZeroU32::new(output),
        names: PortNames { layout: None, main_input: Some("Input"), main_output: Some("Output"), aux_inputs: &[], aux_outputs: &[] },
        ..AudioIOLayout::const_default()
    }
}

/// Non-finite input is silence.
fn finite(x: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

/// Plays one frame in place, on a mono or a stereo track, and returns what went in and came out.
fn play_frame(engine: &mut Doubler, mono_input: bool, left: &mut f32, right: Option<&mut f32>) -> ([f32; 2], [f32; 2]) {
    let first = finite(*left);
    let Some(right) = right else {
        let [l, r] = engine.process([first; 2]);
        // What a stereo track folded down would play.
        *left = 0.5 * (l + r);
        return ([first; 2], [*left; 2]);
    };
    let input = [first, if mono_input { first } else { finite(*right) }];
    let output = engine.process(input);
    [*left, *right] = output;
    (input, output)
}

impl Plugin for OpenDoubler {
    const NAME: &'static str = "Open Doubler";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    // The second is for a mono take on a track of its own, spread out in stereo.
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[layout(2, 2), layout(1, 2), layout(1, 1)];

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
        // The dry sound isn't delayed, and the copies are meant to be late (ADR 0001).
        context.set_latency_samples(0);
        let channels = |n: Option<NonZeroU32>| n.map_or(2, |n| n.get() as usize);
        self.mono_input = channels(audio_io_layout.main_input_channels) == 1;
        self.shared.levels.set_channels(channels(audio_io_layout.main_output_channels));
        self.shared.sample_rate.store(buffer_config.sample_rate, Ordering::Relaxed);
        let mut engine = Doubler::new(buffer_config.sample_rate);
        engine.set(&self.params.settings());
        engine.reset();
        self.engine = Some(engine);
        true
    }

    fn reset(&mut self) {
        if let Some(engine) = self.engine.as_mut() {
            engine.reset();
        }
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        let Some(engine) = self.engine.as_mut() else {
            return ProcessStatus::Normal;
        };
        engine.set(&self.params.settings());
        let transport = context.transport();
        if let (true, Some(position)) = (transport.playing, transport.pos_samples()) {
            engine.locate(position);
        }

        let mut peaks = [[0.0f32; 2]; 2];
        let mut keep = |which: usize, frame: [f32; 2]| {
            for (peak, x) in peaks[which].iter_mut().zip(frame) {
                *peak = peak.max(x.abs());
            }
        };
        for samples in buffer.iter_samples() {
            let mut channels = samples.into_iter();
            if let Some(left) = channels.next() {
                let (input, output) = play_frame(engine, self.mono_input, left, channels.next());
                keep(0, input);
                keep(1, output);
            }
        }
        self.shared.levels.store(peaks[0], peaks[1]);
        self.shared.show(engine.playing());
        // The voices are still to come when the input stops.
        ProcessStatus::Tail(engine.tail())
    }
}

impl ClapPlugin for OpenDoubler {
    const CLAP_ID: &'static str = "com.hamelatoire.doubler";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Up to four late, detuned and panned copies, so one take sounds like several");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::Chorus, ClapFeature::Delay, ClapFeature::Mono, ClapFeature::Stereo];
}

impl Vst3Plugin for OpenDoubler {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireDoubl";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Modulation];
}

nice_export_clap!(OpenDoubler);
nice_export_vst3!(OpenDoubler);

#[cfg(test)]
conformance::conforms!(OpenDoubler);
