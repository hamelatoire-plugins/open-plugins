use nice_plug::midi::Key;
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::atomic::{AtomicI32, AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};

mod editor;
pub mod engine;
pub mod presets;
pub mod psola;
pub mod scale;

use engine::{Engine, Harmony, Settings, HARMONIES, MAX_CROSSOVER_HZ, MAX_FORMANT, MAX_SEMITONES, MIN_CROSSOVER_HZ};
use psola::VOICES;
use scale::Scale;

/// No MIDI note held, in [`Shared::midi_note`].
pub const NO_NOTE: i32 = -1;
/// How many points the history graph keeps: one every 10 ms, so about 5 seconds.
pub const GRAPH_LENGTH: usize = 512;
/// How many MIDI notes can be held at once. The last one pressed sets the shift.
const HELD_NOTES: usize = 16;

/// A voice that's off, in [`Shared::shifts`]: far below any shift.
pub const OFF: f32 = -1_000.0;

/// What the audio thread hands to the editor.
pub struct Shared {
    /// The shift of the lead and of each harmony voice, in semitones, or [`OFF`].
    pub shifts: [AtomicF32; VOICES],
    /// The pitch being tracked, in Hz, or 0 while there's no clear one.
    pub freq: AtomicF32,
    /// The MIDI note shifting the sound, or [`NO_NOTE`].
    pub midi_note: AtomicI32,
    /// The latency, in seconds.
    pub latency_seconds: AtomicF32,
    /// The input's peak and the shifts for each 10 ms, in rings that `graph_head` points one
    /// past the end of.
    pub graph_level: Box<[AtomicF32]>,
    pub graph_shifts: [Box<[AtomicF32]>; VOICES],
    pub graph_head: AtomicUsize,
}

impl Default for Shared {
    fn default() -> Self {
        let ring = |value: f32| (0..GRAPH_LENGTH).map(|_| AtomicF32::new(value)).collect();
        let start = |voice| if voice == 0 { 0.0 } else { OFF };
        Self {
            shifts: std::array::from_fn(|v| AtomicF32::new(start(v))),
            freq: AtomicF32::new(0.0),
            midi_note: AtomicI32::new(NO_NOTE),
            latency_seconds: AtomicF32::new(0.0),
            graph_level: ring(0.0),
            graph_shifts: std::array::from_fn(|v| ring(start(v))),
            graph_head: AtomicUsize::new(0),
        }
    }
}

/// One harmony voice's controls.
#[derive(Params)]
pub struct VoiceParams {
    #[id = "on"]
    pub on: BoolParam,
    /// The interval from the lead, in semitones.
    #[id = "interval"]
    pub interval: IntParam,
    /// Added to the interval, in cents.
    #[id = "cents"]
    pub cents: FloatParam,
    #[id = "level"]
    pub level: FloatParam,
    /// -1 is left, 1 is right.
    #[id = "pan"]
    pub pan: FloatParam,
}

#[derive(Params)]
pub struct FormantShifterParams {
    /// The shift in whole semitones.
    #[id = "pitch"]
    pub pitch: FloatParam,
    /// Added to the pitch, in cents.
    #[id = "fine"]
    pub fine: FloatParam,
    /// How far the formants move, in percent.
    #[id = "formant"]
    pub formant: FloatParam,
    /// Keep the sound below the crossover dry.
    #[id = "keep_low"]
    pub keep_low: BoolParam,
    #[id = "crossover"]
    pub crossover: FloatParam,
    /// The shifted sound and its voices over the dry one.
    #[id = "mix"]
    pub mix: FloatParam,
    #[nested(id_prefix = "v1", group = "Voice 1")]
    pub voice_1: VoiceParams,
    #[nested(id_prefix = "v2", group = "Voice 2")]
    pub voice_2: VoiceParams,
    /// Move each voice to the nearest note of the scale.
    #[id = "snap"]
    pub snap: BoolParam,
    /// The scale's key, from 0 (C) to 11 (B).
    #[id = "key"]
    pub key: IntParam,
    #[id = "scale"]
    pub scale: EnumParam<Scale>,
    /// Held MIDI notes add their distance from the root to the shift.
    #[id = "midi"]
    pub midi: BoolParam,
    /// The MIDI note that shifts by nothing.
    #[id = "root"]
    pub root: IntParam,

    /// The user preset last loaded or saved, so the menu still shows it after the editor or
    /// the project is reopened (ADR 0013).
    #[persist = "user-preset"]
    pub user_preset: Arc<RwLock<String>>,
}

/// A whole number with its sign. Adding 0.0 turns -0.0 into 0.0, so zero always reads "+0".
fn signed(v: f32) -> String {
    format!("{:+.0}", v.round() + 0.0)
}

/// A pan position as "C", "30L" or "30R".
fn pan_text(pan: f32) -> String {
    match (pan * 100.0).round() as i32 {
        0 => "C".to_owned(),
        p if p < 0 => format!("{}L", -p),
        p => format!("{p}R"),
    }
}

fn parse_pan(text: &str) -> Option<f32> {
    let text = text.trim().to_ascii_uppercase();
    if text == "C" {
        return Some(0.0);
    }
    let (number, sign) = match (text.strip_suffix('L'), text.strip_suffix('R')) {
        (Some(number), _) => (number, -1.0),
        (_, Some(number)) => (number, 1.0),
        _ => (text.as_str(), 1.0),
    };
    number.trim().parse::<f32>().ok().map(|n| (sign * n / 100.0).clamp(-1.0, 1.0))
}

fn parse_key(text: &str) -> Option<i32> {
    // The key is a note with no octave, so any octave reads it.
    notes::parse_note(&format!("{}4", text.trim())).map(|note| note % 12)
}

impl VoiceParams {
    fn new(number: usize, defaults: &Harmony) -> Self {
        let name = |control: &str| format!("Voice {number} {control}");
        let widest = MAX_SEMITONES as i32;
        Self {
            on: BoolParam::new(name("On"), defaults.on),
            interval: IntParam::new(name("Interval"), defaults.interval, IntRange::Linear { min: -widest, max: widest })
                .with_unit(" st")
                .with_value_to_string(Arc::new(|v| format!("{v:+}"))),
            cents: FloatParam::new(name("Cents"), defaults.cents, FloatRange::Linear { min: -100.0, max: 100.0 })
                .with_step_size(1.0)
                .with_unit(" cents")
                .with_value_to_string(Arc::new(signed)),
            level: FloatParam::new(name("Level"), defaults.level_db, FloatRange::Linear { min: -36.0, max: 6.0 })
                .with_step_size(0.5)
                .with_unit(" dB")
                .with_value_to_string(Arc::new(|v| format!("{:.1}", v + 0.0))),
            pan: FloatParam::new(name("Pan"), defaults.pan, FloatRange::Linear { min: -1.0, max: 1.0 })
                .with_step_size(0.01)
                .with_value_to_string(Arc::new(pan_text))
                .with_string_to_value(Arc::new(parse_pan)),
        }
    }

    fn settings(&self) -> Harmony {
        Harmony {
            on: self.on.value(),
            interval: self.interval.value(),
            cents: self.cents.value(),
            level_db: self.level.value(),
            pan: self.pan.value(),
        }
    }
}

impl Default for FormantShifterParams {
    fn default() -> Self {
        let defaults = Settings::default();
        let [first, second] = &defaults.harmonies;
        Self {
            pitch: FloatParam::new("Pitch", defaults.shift, FloatRange::Linear { min: -MAX_SEMITONES, max: MAX_SEMITONES })
                .with_step_size(1.0)
                .with_unit(" st")
                .with_value_to_string(Arc::new(signed)),
            fine: FloatParam::new("Fine", 0.0, FloatRange::Linear { min: -100.0, max: 100.0 })
                .with_step_size(1.0)
                .with_unit(" cents")
                .with_value_to_string(Arc::new(signed)),
            formant: FloatParam::new("Formant", defaults.formant, FloatRange::Linear { min: -MAX_FORMANT, max: MAX_FORMANT })
                .with_step_size(1.0)
                .with_unit("%")
                .with_value_to_string(Arc::new(signed)),
            keep_low: BoolParam::new("Keep low end dry", defaults.keep_low),
            crossover: FloatParam::new(
                "Crossover",
                defaults.crossover_hz,
                FloatRange::Linear { min: MIN_CROSSOVER_HZ, max: MAX_CROSSOVER_HZ },
            )
            .with_step_size(1.0)
            .with_unit(" Hz"),
            mix: FloatParam::new("Mix", defaults.mix, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
            voice_1: VoiceParams::new(1, first),
            voice_2: VoiceParams::new(2, second),
            snap: BoolParam::new("Snap to scale", false),
            key: IntParam::new("Key", 0, IntRange::Linear { min: 0, max: 11 })
                .with_value_to_string(Arc::new(|key| notes::note_letter(key).to_owned()))
                .with_string_to_value(Arc::new(parse_key)),
            scale: EnumParam::new("Scale", Scale::Major),
            midi: BoolParam::new("MIDI control", false),
            root: IntParam::new("Root note", 60, IntRange::Linear { min: 0, max: 127 })
                .with_value_to_string(Arc::new(notes::note_name))
                .with_string_to_value(Arc::new(notes::parse_note)),
            user_preset: Arc::new(RwLock::new(String::new())),
        }
    }
}

impl FormantShifterParams {
    /// The shift set by the knobs, in semitones.
    pub fn knob_shift(&self) -> f32 {
        self.pitch.value() + self.fine.value() / 100.0
    }

    /// Both harmony voices, in order.
    pub fn voices(&self) -> [&VoiceParams; HARMONIES] {
        [&self.voice_1, &self.voice_2]
    }

    /// What the knobs ask of the engine, with no MIDI note held.
    pub fn settings(&self) -> Settings {
        Settings {
            shift: self.knob_shift(),
            formant: self.formant.value(),
            harmonies: self.voices().map(VoiceParams::settings),
            snap: self.snap.value().then(|| (self.scale.value(), self.key.value())),
            keep_low: self.keep_low.value(),
            crossover_hz: self.crossover.value(),
            mix: self.mix.value(),
        }
    }
}

pub struct FormantShifter {
    params: Arc<FormantShifterParams>,
    editor_state: Arc<EguiEditorState>,
    shared: Arc<Shared>,
    /// Created in `activate`, once the sample rate is known.
    engine: Option<Engine>,
    sample_rate: f32,
    /// The MIDI notes held, oldest first.
    held: [u8; HELD_NOTES],
    held_len: usize,
    /// The input's peak since the last graph point, and how many samples it covers.
    graph_peak: f32,
    graph_count: usize,
}

impl Default for FormantShifter {
    fn default() -> Self {
        Self {
            params: Arc::new(FormantShifterParams::default()),
            editor_state: editor::default_state(),
            shared: Arc::new(Shared::default()),
            engine: None,
            sample_rate: 48_000.0,
            held: [0; HELD_NOTES],
            held_len: 0,
            graph_peak: 0.0,
            graph_count: 0,
        }
    }
}

impl FormantShifter {
    fn release(&mut self, note: u8) {
        if let Some(i) = self.held[..self.held_len].iter().position(|&n| n == note) {
            self.held.copy_within(i + 1..self.held_len, i);
            self.held_len -= 1;
        }
    }

    fn press(&mut self, note: u8) {
        self.release(note);
        if self.held_len == HELD_NOTES {
            self.held.copy_within(1.., 0);
            self.held_len -= 1;
        }
        self.held[self.held_len] = note;
        self.held_len += 1;
    }

    fn handle(&mut self, event: NoteEvent<()>) {
        match event {
            NoteEvent::NoteOn { key, .. } => {
                if let Some(note) = key.number() {
                    self.press(note);
                }
            }
            // A note off for any key, which some hosts send to stop everything.
            NoteEvent::NoteOff { key: Key::Wildcard, .. } => self.held_len = 0,
            NoteEvent::NoteOff { key: Key::Number(note), .. } => self.release(note),
            _ => {}
        }
    }

    /// The last note pressed and still held.
    fn current_note(&self) -> Option<u8> {
        self.held[..self.held_len].last().copied()
    }
}

impl Plugin for FormantShifter {
    const NAME: &'static str = "Open Formant Shifter";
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

    const MIDI_INPUT: MidiConfig = MidiConfig::Basic;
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
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.sample_rate = buffer_config.sample_rate;
        let engine = Engine::new(self.sample_rate);
        context.set_latency_samples(engine.latency() as u32);
        self.shared.latency_seconds.store(engine.latency() as f32 / self.sample_rate, Ordering::Relaxed);
        self.engine = Some(engine);
        true
    }

    fn reset(&mut self) {
        if let Some(engine) = self.engine.as_mut() {
            engine.reset();
        }
        self.held_len = 0;
        self.graph_peak = 0.0;
        self.graph_count = 0;
        self.shared.midi_note.store(NO_NOTE, Ordering::Relaxed);
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        let Some(mut engine) = self.engine.take() else {
            return ProcessStatus::Normal;
        };
        let params = self.params.clone();
        let midi = params.midi.value();
        let root = params.root.value();
        let mut settings = params.settings();
        if buffer.channels() < 2 {
            // Nowhere to pan to.
            settings.harmonies.iter_mut().for_each(|harmony| harmony.pan = 0.0);
        }
        let knob_shift = settings.shift;
        let graph_block = (self.sample_rate / 100.0) as usize;

        let mut next_event = context.next_event();
        for (i, mut samples) in buffer.iter_samples().enumerate() {
            while let Some(event) = next_event {
                if event.timing() > i as u32 {
                    break;
                }
                self.handle(event);
                next_event = context.next_event();
            }
            let note = self.current_note().filter(|_| midi);
            settings.shift = knob_shift + note.map_or(0.0, |n| (n as i32 - root) as f32);

            // Non-finite input is silence. Mono plays on both sides of the engine.
            let mut read = |channel: usize| samples.get_mut(channel).map(|x| if x.is_finite() { *x } else { 0.0 });
            let left = read(0).unwrap_or(0.0);
            let right = read(1).unwrap_or(left);
            self.graph_peak = self.graph_peak.max(left.abs()).max(right.abs());
            let out = engine.process([left, right], &settings);
            for (sample, y) in samples.iter_mut().zip(out) {
                *sample = y;
            }

            self.graph_count += 1;
            if self.graph_count >= graph_block {
                let shared = &*self.shared;
                let head = shared.graph_head.load(Ordering::Relaxed);
                shared.graph_level[head].store(self.graph_peak, Ordering::Relaxed);
                for (ring, shift) in shared.graph_shifts.iter().zip(engine.shifts()) {
                    ring[head].store(shift.unwrap_or(OFF), Ordering::Relaxed);
                }
                shared.graph_head.store((head + 1) % GRAPH_LENGTH, Ordering::Relaxed);
                self.graph_peak = 0.0;
                self.graph_count = 0;
            }
        }
        // Events after the last sample.
        while let Some(event) = next_event {
            self.handle(event);
            next_event = context.next_event();
        }
        engine.flush();

        for (shared, shift) in self.shared.shifts.iter().zip(engine.shifts()) {
            shared.store(shift.unwrap_or(OFF), Ordering::Relaxed);
        }
        self.shared.freq.store(engine.freq().unwrap_or(0.0), Ordering::Relaxed);
        let note = self.current_note().filter(|_| midi).map_or(NO_NOTE, i32::from);
        self.shared.midi_note.store(note, Ordering::Relaxed);
        self.engine = Some(engine);
        ProcessStatus::Normal
    }
}

impl ClapPlugin for FormantShifter {
    const CLAP_ID: &'static str = "com.hamelatoire.formant-shifter";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Moves the pitch and the formants of a bass or any single note apart, with two harmony voices");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::PitchShifter, ClapFeature::Mono, ClapFeature::Stereo];
}

impl Vst3Plugin for FormantShifter {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireFShft";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::PitchShift];
}

nice_export_clap!(FormantShifter);
nice_export_vst3!(FormantShifter);

#[cfg(test)]
conformance::conforms!(FormantShifter);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn param_defaults_match_the_engine_defaults() {
        assert_eq!(FormantShifterParams::default().settings(), Settings::default());
    }

    /// The first release makes these permanent.
    #[test]
    fn the_parameter_ids_are_the_ones_the_docs_list() {
        let params = FormantShifterParams::default();
        let ids: Vec<String> = params.param_map().into_iter().map(|(id, _, _)| id).collect();
        let voice = |v: &str| ["on", "interval", "cents", "level", "pan"].map(|c| format!("{v}_{c}"));
        let mut expected: Vec<String> = ["pitch", "fine", "formant", "keep_low", "crossover", "mix"].map(String::from).to_vec();
        expected.extend(voice("v1"));
        expected.extend(voice("v2"));
        expected.extend(["snap", "key", "scale", "midi", "root"].map(String::from));
        let sorted = |mut ids: Vec<String>| {
            ids.sort();
            ids
        };
        assert_eq!(sorted(ids), sorted(expected));
    }

    #[test]
    fn pans_and_keys_read_back() {
        assert_eq!([pan_text(0.0), pan_text(-0.3), pan_text(1.0)], ["C", "30L", "100R"]);
        assert_eq!(["c", "30L", "100r", "200R"].map(parse_pan), [Some(0.0), Some(-0.3), Some(1.0), Some(1.0)]);
        assert_eq!(["F#", "bb", "x"].map(parse_key), [Some(6), Some(10), None]);
    }
}
