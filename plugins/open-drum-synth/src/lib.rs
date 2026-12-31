//! A drum synth played from MIDI: the controls, the notes and the mix. The drums are in `voice` and
//! a file each (ADR 0003, ADR 0004).

use nice_plug::midi::Key;
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::num::NonZeroU32;
use std::sync::Arc;

mod editor;
pub mod hand_clap;
pub mod hat;
pub mod snare;
pub mod swept;
pub mod voice;

use voice::{Drum, Hit, Voice};

/// One drum's controls. Tune and Decay count from its next hit.
#[derive(Params)]
pub struct DrumParams {
    /// Semitones from the drum's own pitch.
    #[id = "tune"]
    pub tune: FloatParam,
    /// How long it rings, as a multiple of its own decay.
    #[id = "decay"]
    pub decay: FloatParam,
    #[id = "level"]
    pub level: FloatParam,
    /// -1 (left) to 1 (right).
    #[id = "pan"]
    pub pan: FloatParam,
}

impl DrumParams {
    fn new(drum: &str) -> Self {
        Self {
            tune: FloatParam::new(format!("{drum} Tune"), 0.0, FloatRange::Linear { min: -12.0, max: 12.0 })
                .with_unit(" st")
                .with_step_size(0.1)
                // Adding 0 turns "-0.0" into "0.0".
                .with_value_to_string(Arc::new(|tune| format!("{:.1}", (tune * 10.0).round() / 10.0 + 0.0))),
            decay: FloatParam::new(format!("{drum} Decay"), 1.0, FloatRange::Skewed { min: 0.25, max: 4.0, factor: 0.5 })
                .with_step_size(0.01)
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
            level: gain_param(format!("{drum} Level")),
            pan: FloatParam::new(format!("{drum} Pan"), 0.0, FloatRange::Linear { min: -1.0, max: 1.0 })
                .with_step_size(0.01)
                .with_smoother(SmoothingStyle::Linear(20.0))
                .with_value_to_string(formatters::v2s_f32_panning())
                .with_string_to_value(formatters::s2v_f32_panning()),
        }
    }

    fn hit(&self, velocity: f32) -> Hit {
        Hit { velocity: velocity.clamp(0.0, 1.0), tune: 2f32.powf(self.tune.value() / 12.0), decay: self.decay.value() }
    }

    /// The gain of each side now. In the middle both are the level, and a side only gets quieter.
    fn next_gains(&self) -> [f32; 2] {
        let (level, pan) = (self.level.smoothed.next(), self.pan.smoothed.next());
        [level * (1.0 - pan).min(1.0), level * (1.0 + pan).min(1.0)]
    }
}

#[derive(Params)]
pub struct DrumSynthParams {
    /// The level of the output.
    #[id = "volume"]
    pub volume: FloatParam,
    #[nested(id_prefix = "kick", group = "Kick")]
    pub kick: DrumParams,
    #[nested(id_prefix = "snare", group = "Snare")]
    pub snare: DrumParams,
    #[nested(id_prefix = "clap", group = "Clap")]
    pub clap: DrumParams,
    #[nested(id_prefix = "closed-hat", group = "Closed hat")]
    pub closed_hat: DrumParams,
    #[nested(id_prefix = "open-hat", group = "Open hat")]
    pub open_hat: DrumParams,
    #[nested(id_prefix = "tom", group = "Tom")]
    pub tom: DrumParams,
}

impl DrumSynthParams {
    pub fn drum(&self, drum: Drum) -> &DrumParams {
        match drum {
            Drum::Kick => &self.kick,
            Drum::Snare => &self.snare,
            Drum::Clap => &self.clap,
            Drum::ClosedHat => &self.closed_hat,
            Drum::OpenHat => &self.open_hat,
            Drum::Tom => &self.tom,
        }
    }
}

/// A level from -60 to +6 dB, kept as a gain.
fn gain_param(name: impl Into<String>) -> FloatParam {
    FloatParam::new(
        name,
        util::db_to_gain(0.0),
        FloatRange::Skewed { min: util::db_to_gain(-60.0), max: util::db_to_gain(6.0), factor: FloatRange::gain_skew_factor(-60.0, 6.0) },
    )
    .with_smoother(SmoothingStyle::Logarithmic(20.0))
    .with_unit(" dB")
    .with_value_to_string(formatters::v2s_f32_gain_to_db(1))
    .with_string_to_value(formatters::s2v_f32_gain_to_db())
}

impl Default for DrumSynthParams {
    fn default() -> Self {
        Self {
            volume: gain_param("Volume"),
            kick: DrumParams::new("Kick"),
            snare: DrumParams::new("Snare"),
            clap: DrumParams::new("Clap"),
            closed_hat: DrumParams::new("Closed Hat"),
            open_hat: DrumParams::new("Open Hat"),
            tom: DrumParams::new("Tom"),
        }
    }
}

pub struct DrumSynth {
    params: Arc<DrumSynthParams>,
    editor_state: Arc<EguiEditorState>,
    /// In the order of [`Drum::ALL`].
    voices: [Voice; 6],
}

fn voices(sample_rate: f32) -> [Voice; 6] {
    Drum::ALL.map(|drum| Voice::new(drum, sample_rate))
}

impl Default for DrumSynth {
    fn default() -> Self {
        Self { params: Arc::new(DrumSynthParams::default()), editor_state: editor::default_state(), voices: voices(48_000.0) }
    }
}

impl DrumSynth {
    /// Writes the drums into the output from `from` to `to`.
    fn render(&mut self, buffer: &mut Buffer, from: usize, to: usize) {
        let channels = buffer.as_slice();
        for i in from..to {
            let mut mix = [0.0; 2];
            for (drum, voice) in Drum::ALL.into_iter().zip(&mut self.voices) {
                let sample = voice.next_sample();
                let [left, right] = self.params.drum(drum).next_gains();
                mix[0] += sample * left;
                mix[1] += sample * right;
            }
            let volume = self.params.volume.smoothed.next();
            for (channel, sample) in channels.iter_mut().zip(mix) {
                channel[i] = sample * volume;
            }
        }
    }

    /// Plays the drum on `note`, if there is one.
    fn hit(&mut self, note: u8, velocity: f32) {
        let Some(drum) = Drum::from_note(note) else { return };
        self.voices[drum as usize].trigger(&self.params.drum(drum).hit(velocity));
        if let Some(other) = drum.chokes() {
            self.voices[other as usize].choke();
        }
    }
}

impl Plugin for DrumSynth {
    const NAME: &'static str = "Open Drum Synth";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "https://github.com/hamelatoire-plugins/open-drum-synth";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: None,
        main_output_channels: NonZeroU32::new(2),
        aux_input_ports: &[],
        aux_output_ports: &[],
        names: PortNames { layout: Some("Stereo"), main_input: None, main_output: Some("Main"), aux_inputs: &[], aux_outputs: &[] },
    }];

    const MIDI_INPUT: MidiConfig = MidiConfig::Basic;
    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type Editor = editor::Editor;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        editor::create(self.editor_state.clone(), self.params.clone())
    }

    fn activate(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.voices = voices(buffer_config.sample_rate);
        true
    }

    fn reset(&mut self) {
        for voice in &mut self.voices {
            voice.reset();
        }
        self.params.volume.smoothed.reset(self.params.volume.value());
        for drum in Drum::ALL {
            let params = self.params.drum(drum);
            params.level.smoothed.reset(params.level.value());
            params.pan.smoothed.reset(params.pan.value());
        }
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        let block_len = buffer.samples();

        // Split the block at each event so a note lands on its exact sample.
        let mut from = 0;
        while let Some(event) = context.next_event() {
            let timing = (event.timing() as usize).min(block_len);
            if timing > from {
                self.render(buffer, from, timing);
                from = timing;
            }
            if let NoteEvent::NoteOn { key: Key::Number(note), velocity, .. } = event {
                if velocity > 0.0 {
                    self.hit(note, velocity);
                }
            }
        }
        if block_len > from {
            self.render(buffer, from, block_len);
        }

        if self.voices.iter().any(Voice::is_sounding) {
            ProcessStatus::KeepAlive
        } else {
            ProcessStatus::Normal
        }
    }
}

impl ClapPlugin for DrumSynth {
    const CLAP_ID: &'static str = "com.hamelatoire.drum-synth";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("A drum synth with synthesised drum voices played from MIDI");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::Instrument, ClapFeature::DrumMachine, ClapFeature::Stereo];
}

impl Vst3Plugin for DrumSynth {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireDrms_";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Instrument, Vst3SubCategory::Drum];
}

nice_export_clap!(DrumSynth);
nice_export_vst3!(DrumSynth);

#[cfg(test)]
conformance::conforms!(DrumSynth);

#[cfg(test)]
mod tests;
