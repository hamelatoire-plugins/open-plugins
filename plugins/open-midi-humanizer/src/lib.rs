use nice_plug::midi::Key;
use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;

pub mod humanize;

use humanize::{offset, PURPOSE_VELOCITY};

/// The largest velocity change either way, in MIDI steps (of 127).
const MAX_VELOCITY_STEPS: f32 = 40.0;

#[derive(Params)]
pub struct MidiHumanizerParams {
    /// How far each note's velocity can move either way, in MIDI steps.
    #[id = "velocity"]
    pub velocity: FloatParam,
    /// Chooses the random offsets. The same seed plays the same way every time.
    #[id = "seed"]
    pub seed: IntParam,
    #[id = "bypass"]
    pub bypass: BoolParam,
}

impl Default for MidiHumanizerParams {
    fn default() -> Self {
        Self {
            velocity: FloatParam::new(
                "Velocity",
                8.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: MAX_VELOCITY_STEPS,
                },
            )
            .with_step_size(0.5)
            .with_unit(" steps"),
            seed: IntParam::new("Seed", 1, IntRange::Linear { min: 0, max: 9999 }),
            bypass: BoolParam::new("Bypass", false).make_bypass(),
        }
    }
}

pub struct MidiHumanizer {
    params: Arc<MidiHumanizerParams>,
    /// How many note-ons have passed, so each one gets its own offsets.
    note_count: u32,
}

impl Default for MidiHumanizer {
    fn default() -> Self {
        Self {
            params: Arc::new(MidiHumanizerParams::default()),
            note_count: 0,
        }
    }
}

impl Plugin for MidiHumanizer {
    const NAME: &'static str = "Open MIDI Humanizer";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    // A MIDI effect with no audio, like the step sequencer (ADR 0001).
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: None,
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout::const_default(),
    ];

    const MIDI_INPUT: MidiConfig = MidiConfig::MidiCCs;
    const MIDI_OUTPUT: MidiConfig = MidiConfig::MidiCCs;
    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type Editor = ();
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        for channel in buffer.as_slice() {
            channel.fill(0.0);
        }
        let bypass = self.params.bypass.value();
        let seed = self.params.seed.value() as u32;
        let amount = self.params.velocity.value() / 127.0;

        while let Some(event) = context.next_event() {
            let event = match event {
                NoteEvent::NoteOn {
                    timing,
                    voice_id,
                    channel,
                    key: Key::Number(note),
                    velocity,
                } if !bypass => {
                    let count = self.note_count;
                    self.note_count = self.note_count.wrapping_add(1);
                    let shift = offset(seed, note, count, PURPOSE_VELOCITY) * amount;
                    NoteEvent::NoteOn {
                        timing,
                        voice_id,
                        channel,
                        key: Key::Number(note),
                        velocity: (velocity + shift).clamp(1.0 / 127.0, 1.0),
                    }
                }
                other => other,
            };
            let _ = context.try_send_event(event);
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for MidiHumanizer {
    const CLAP_ID: &'static str = "com.hamelatoire.open-midi-humanizer";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A MIDI humanizer: seeded velocity, timing and length jitter");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::NoteEffect, ClapFeature::Utility];
}

impl Vst3Plugin for MidiHumanizer {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireMidHu";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Instrument, Vst3SubCategory::Tools];
}

nice_export_clap!(MidiHumanizer);
nice_export_vst3!(MidiHumanizer);

#[cfg(test)]
conformance::conforms!(MidiHumanizer);
