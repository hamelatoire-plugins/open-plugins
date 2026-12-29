use nice_plug::midi::Key;
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::atomic::{AtomicI32, AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};

mod editor;
pub mod engine;
#[cfg(test)]
mod pitch;
pub mod presets;
pub mod shifter;

use engine::Engine;
use shifter::{Settings, MAX_CHANNELS, MAX_GRAIN_MS, MAX_SEMITONES, MIN_GRAIN_MS};

/// No MIDI note held, in [`Shared::midi_note`].
pub const NO_NOTE: i32 = -1;
/// How many points the history graph keeps: one every 10 ms, so about 5 seconds.
pub const GRAPH_LENGTH: usize = 512;
/// How many MIDI notes can be held at once. The last one pressed sets the shift.
const HELD_NOTES: usize = 16;

/// What the audio thread hands to the editor.
pub struct Shared {
    /// The shift being applied, in semitones.
    pub shift: AtomicF32,
    /// The MIDI note shifting the sound, or [`NO_NOTE`].
    pub midi_note: AtomicI32,
    /// The latency being reported to the host, in seconds.
    pub latency_seconds: AtomicF32,
    /// The input's peak and the shift for each 10 ms, in a ring that `graph_head` points one
    /// past the end of.
    pub graph_level: Box<[AtomicF32]>,
    pub graph_shift: Box<[AtomicF32]>,
    pub graph_head: AtomicUsize,
}

impl Default for Shared {
    fn default() -> Self {
        let ring = || (0..GRAPH_LENGTH).map(|_| AtomicF32::new(0.0)).collect();
        Self {
            shift: AtomicF32::new(0.0),
            midi_note: AtomicI32::new(NO_NOTE),
            latency_seconds: AtomicF32::new(0.0),
            graph_level: ring(),
            graph_shift: ring(),
            graph_head: AtomicUsize::new(0),
        }
    }
}

#[derive(Params)]
pub struct PitchShifterParams {
    /// The shift in whole semitones.
    #[id = "pitch"]
    pub pitch: FloatParam,
    /// Added to the pitch, in cents.
    #[id = "fine"]
    pub fine: FloatParam,
    /// The length of each grain. Longer is smoother on sustained sounds, shorter keeps attacks.
    #[id = "grain"]
    pub grain: FloatParam,
    /// How far grains move at random when Correlate is off.
    #[id = "jitter"]
    pub jitter: FloatParam,
    /// Line each grain up with the one before it.
    #[id = "correlate"]
    pub correlate: BoolParam,
    /// Follow the note instead of cutting grains, for one note at a time (ADR 0015). Off, as it was
    /// before this existed, so old sessions sound the same.
    #[id = "follow"]
    pub follow: BoolParam,
    /// The shifted sound over the dry one.
    #[id = "mix"]
    pub mix: FloatParam,
    /// Held MIDI notes add their distance from the root to the shift.
    #[id = "midi"]
    pub midi: BoolParam,
    /// The MIDI note that shifts by nothing.
    #[id = "root"]
    pub root: IntParam,

    /// The user preset last loaded or saved, so the menu still shows it after the editor or
    /// the project is reopened (ADR 0016).
    #[persist = "user-preset"]
    pub user_preset: Arc<RwLock<String>>,
}

/// A whole number with its sign. Adding 0.0 turns -0.0 into 0.0, so zero always reads "+0".
fn signed(v: f32) -> String {
    format!("{:+.0}", v.round() + 0.0)
}

fn percent(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_smoother(SmoothingStyle::Linear(30.0))
        .with_unit("%")
        .with_value_to_string(formatters::v2s_f32_percentage(0))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

impl Default for PitchShifterParams {
    fn default() -> Self {
        Self {
            pitch: FloatParam::new("Pitch", 0.0, FloatRange::Linear { min: -MAX_SEMITONES, max: MAX_SEMITONES })
                .with_step_size(1.0)
                .with_unit(" st")
                .with_value_to_string(Arc::new(signed)),
            fine: FloatParam::new("Fine", 0.0, FloatRange::Linear { min: -100.0, max: 100.0 })
                .with_step_size(1.0)
                .with_unit(" cents")
                .with_value_to_string(Arc::new(signed)),
            grain: FloatParam::new(
                "Grain size",
                60.0,
                FloatRange::Skewed { min: MIN_GRAIN_MS, max: MAX_GRAIN_MS, factor: FloatRange::skew_factor(-1.0) },
            )
            .with_step_size(1.0)
            .with_unit(" ms"),
            jitter: percent("Jitter", 0.0),
            correlate: BoolParam::new("Correlate", true),
            follow: BoolParam::new("Follow note", false),
            mix: percent("Mix", 1.0),
            midi: BoolParam::new("MIDI control", false),
            root: IntParam::new("Root note", 60, IntRange::Linear { min: 0, max: 127 })
                .with_value_to_string(Arc::new(notes::note_name))
                .with_string_to_value(Arc::new(notes::parse_note)),
            user_preset: Arc::new(RwLock::new(String::new())),
        }
    }
}

impl PitchShifterParams {
    /// The shift set by the knobs, in semitones.
    pub fn knob_shift(&self) -> f32 {
        self.pitch.value() + self.fine.value() / 100.0
    }
}

pub struct PitchShifter {
    params: Arc<PitchShifterParams>,
    editor_state: Arc<EguiEditorState>,
    shared: Arc<Shared>,
    /// Created in `activate()`, once the sample rate is known.
    engine: Option<Engine>,
    sample_rate: f32,
    /// The latency last reported, in samples.
    latency: usize,
    /// The MIDI notes held, oldest first.
    held: [u8; HELD_NOTES],
    held_len: usize,
    /// The input's peak since the last graph point, and how many samples it covers.
    graph_peak: f32,
    graph_count: usize,
}

impl Default for PitchShifter {
    fn default() -> Self {
        Self {
            params: Arc::new(PitchShifterParams::default()),
            editor_state: editor::default_state(),
            shared: Arc::new(Shared::default()),
            engine: None,
            sample_rate: 48_000.0,
            latency: 0,
            held: [0; HELD_NOTES],
            held_len: 0,
            graph_peak: 0.0,
            graph_count: 0,
        }
    }
}

impl PitchShifter {
    fn publish_latency(&mut self, samples: usize) {
        self.latency = samples;
        self.shared.latency_seconds.store(samples as f32 / self.sample_rate, Ordering::Relaxed);
    }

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

/// Tells the host that the latency changed while processing. CLAP only lets a plugin report that
/// from `activate`, so there it asks for a restart, and `activate` reports the new latency.
fn latency_changed<P: Plugin>(context: &impl ProcessContext<P>, samples: u32) {
    match context.plugin_api() {
        PluginApi::Clap => context.request_restart(),
        _ => context.set_latency_samples(samples),
    }
}

impl Plugin for PitchShifter {
    const NAME: &'static str = "Open Pitch Shifter";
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
        let engine = Engine::new(self.sample_rate, self.params.grain.value(), self.params.follow.value());
        context.set_latency_samples(engine.latency() as u32);
        self.publish_latency(engine.latency());
        self.engine = Some(engine);
        true
    }

    fn reset(&mut self) {
        if let Some(engine) = self.engine.as_mut() {
            engine.reset();
        }
        self.held_len = 0;
        self.shared.midi_note.store(NO_NOTE, Ordering::Relaxed);
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        let Some(mut engine) = self.engine.take() else {
            return ProcessStatus::Normal;
        };
        let params = self.params.clone();
        engine.set_grain_ms(params.grain.value());
        engine.set_follow(params.follow.value());
        if engine.latency() != self.latency {
            latency_changed(context, engine.latency() as u32);
            self.publish_latency(engine.latency());
        }
        let midi = params.midi.value();
        let root = params.root.value();
        let knob_shift = params.knob_shift();
        let graph_block = (self.sample_rate / 100.0) as usize;

        let mut input = [0.0; MAX_CHANNELS];
        let (mut wet, mut dry) = ([0.0; MAX_CHANNELS], [0.0; MAX_CHANNELS]);
        let mut next_event = context.next_event();
        let mut shift = knob_shift;
        for (i, mut samples) in buffer.iter_samples().enumerate() {
            while let Some(event) = next_event {
                if event.timing() > i as u32 {
                    break;
                }
                self.handle(event);
                next_event = context.next_event();
            }
            let note = self.current_note().filter(|_| midi);
            shift = knob_shift + note.map_or(0.0, |n| (n as i32 - root) as f32);
            shift = shift.clamp(-MAX_SEMITONES, MAX_SEMITONES);
            let settings = Settings { ratio: shifter::ratio_of(shift), jitter: params.jitter.value(), correlate: params.correlate.value() };

            let channels = samples.len().min(MAX_CHANNELS);
            for (c, x) in input[..channels].iter_mut().enumerate() {
                // Non-finite input is silence.
                *x = samples.get_mut(c).copied().filter(|x| x.is_finite()).unwrap_or(0.0);
                self.graph_peak = self.graph_peak.max(x.abs());
            }
            let mix = params.mix.smoothed.next();
            engine.process(&input[..channels], &settings, &mut wet, &mut dry);
            for c in 0..channels {
                if let Some(sample) = samples.get_mut(c) {
                    *sample = dry[c] + (wet[c] - dry[c]) * mix;
                }
            }

            self.graph_count += 1;
            if self.graph_count >= graph_block {
                let shared = &*self.shared;
                let head = shared.graph_head.load(Ordering::Relaxed);
                shared.graph_level[head].store(self.graph_peak, Ordering::Relaxed);
                shared.graph_shift[head].store(shift, Ordering::Relaxed);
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

        self.shared.shift.store(shift, Ordering::Relaxed);
        let note = self.current_note().filter(|_| midi).map_or(NO_NOTE, i32::from);
        self.shared.midi_note.store(note, Ordering::Relaxed);
        self.engine = Some(engine);
        ProcessStatus::Normal
    }
}

impl ClapPlugin for PitchShifter {
    const CLAP_ID: &'static str = "com.hamelatoire.pitch-shifter";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Shifts the pitch of any sound up or down two octaves, by knob or by MIDI note");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::PitchShifter, ClapFeature::Mono, ClapFeature::Stereo];
}

impl Vst3Plugin for PitchShifter {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoirePShft";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::PitchShift];
}

nice_export_clap!(PitchShifter);
nice_export_vst3!(PitchShifter);

#[cfg(test)]
conformance::conforms!(PitchShifter);

#[cfg(test)]
mod tests {
    use super::*;

    /// Sets a parameter the way a host does.
    fn set_plain<P: Param>(param: &P, value: P::Plain) {
        // SAFETY: the parameter outlives the call, and nothing else reads it meanwhile.
        unsafe { param.as_ptr()._internal_set_normalized_value(param.preview_normalized(value)) };
    }

    /// What the plugin asks of the host.
    struct Host {
        api: PluginApi,
        transport: Transport,
        latency: std::cell::Cell<Option<u32>>,
        restarts: std::cell::Cell<u32>,
    }

    impl ActivateContext<PitchShifter> for Host {
        fn plugin_api(&self) -> PluginApi {
            self.api
        }
        fn execute(&self, _task: ()) {}
        fn set_latency_samples(&self, samples: u32) {
            self.latency.set(Some(samples));
        }
        fn set_current_voice_capacity(&self, _capacity: u32) {}
    }

    impl ProcessContext<PitchShifter> for Host {
        fn plugin_api(&self) -> PluginApi {
            self.api
        }
        fn execute_background(&self, _task: ()) {}
        fn execute_gui(&self, _task: ()) {}
        fn transport(&self) -> &Transport {
            &self.transport
        }
        fn next_event(&mut self) -> Option<PluginNoteEvent<PitchShifter>> {
            None
        }
        fn try_send_event(
            &mut self,
            event: PluginNoteEvent<PitchShifter>,
        ) -> Result<(), (PluginNoteEvent<PitchShifter>, nice_plug::context::process::SendEventError)> {
            Err((event, nice_plug::context::process::SendEventError::NoOutputBuffer))
        }
        fn set_latency_samples(&self, samples: u32) {
            self.latency.set(Some(samples));
        }
        fn request_restart(&self) {
            self.restarts.set(self.restarts.get() + 1);
        }
        fn set_current_voice_capacity(&self, _capacity: u32) {}
    }

    /// CLAP lets a plugin report a latency change only from `activate`.
    #[test]
    fn a_latency_change_while_processing_restarts_a_clap_host() {
        let longer_grains = |params: &PitchShifterParams| set_plain(&params.grain, 120.0);
        let follow = |params: &PitchShifterParams| set_plain(&params.follow, true);
        let changes: [&dyn Fn(&PitchShifterParams); 2] = [&longer_grains, &follow];
        for (api, change) in [PluginApi::Clap, PluginApi::Vst3].into_iter().flat_map(|api| changes.map(|change| (api, change))) {
            let mut host = Host { api, transport: Transport::new(48_000.0), latency: Default::default(), restarts: Default::default() };
            let mut plugin = PitchShifter::default();
            let layout = PitchShifter::AUDIO_IO_LAYOUTS[0];
            let config =
                BufferConfig { sample_rate: 48_000.0, min_buffer_size: None, max_buffer_size: 64, process_mode: ProcessMode::Realtime };
            assert!(plugin.activate(&layout, &config, &mut host));
            let before = host.latency.take().expect("activate reports the latency");

            let run = |plugin: &mut PitchShifter, host: &mut Host| {
                let mut aux = AuxiliaryBuffers { inputs: &mut [], outputs: &mut [] };
                plugin.process(&mut Buffer::default(), &mut aux, host);
            };
            run(&mut plugin, &mut host);
            assert_eq!((host.latency.get(), host.restarts.get()), (None, 0), "nothing changed");

            change(&plugin.params);
            run(&mut plugin, &mut host);
            run(&mut plugin, &mut host);
            if api == PluginApi::Clap {
                assert_eq!((host.latency.get(), host.restarts.get()), (None, 1), "one restart, and no report from process");
                assert!(plugin.activate(&layout, &config, &mut host));
            } else {
                assert_eq!(host.restarts.get(), 0);
            }
            assert!(host.latency.get().is_some_and(|after| after != before), "the new latency is reported");
        }
    }
}
