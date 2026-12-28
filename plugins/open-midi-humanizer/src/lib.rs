use nice_plug::context::process::Transport;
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
            velocity: FloatParam::new("Velocity", 8.0, FloatRange::Linear { min: 0.0, max: MAX_VELOCITY_STEPS })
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
    /// Whether the host was playing in the last block.
    playing: bool,
    /// The song position of the last block, in beats.
    position: Option<f64>,
}

impl Default for MidiHumanizer {
    fn default() -> Self {
        Self { params: Arc::new(MidiHumanizerParams::default()), note_count: 0, playing: false, position: None }
    }
}

impl MidiHumanizer {
    /// Counts from 0 again when playback starts or jumps back, so a replay and each time round a
    /// loop get the same offsets (ADR 0002).
    fn follow(&mut self, transport: &Transport) {
        let position = transport.pos_beats();
        let went_back = matches!((position, self.position), (Some(now), Some(before)) if now < before);
        if transport.playing && (!self.playing || went_back) {
            self.note_count = 0;
        }
        self.playing = transport.playing;
        self.position = position;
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
        AudioIOLayout { main_input_channels: None, main_output_channels: NonZeroU32::new(2), ..AudioIOLayout::const_default() },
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

    fn reset(&mut self) {
        self.note_count = 0;
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        self.follow(context.transport());
        for channel in buffer.as_slice() {
            channel.fill(0.0);
        }
        let bypass = self.params.bypass.value();
        let seed = self.params.seed.value() as u32;
        let amount = self.params.velocity.value() / 127.0;

        while let Some(event) = context.next_event() {
            let event = match event {
                NoteEvent::NoteOn { timing, voice_id, channel, key: Key::Number(note), velocity } if !bypass => {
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
    const CLAP_DESCRIPTION: Option<&'static str> = Some("A MIDI humanizer: seeded velocity, timing and length jitter");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::NoteEffect, ClapFeature::Utility];
}

impl Vst3Plugin for MidiHumanizer {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireMidHu";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Instrument, Vst3SubCategory::Tools];
}

nice_export_clap!(MidiHumanizer);
nice_export_vst3!(MidiHumanizer);

#[cfg(test)]
conformance::conforms!(MidiHumanizer);

#[cfg(test)]
mod tests {
    use super::*;
    use nice_plug::context::process::SendEventError;
    use nice_plug::context::PluginApi;
    use nice_plug::midi::{Channel, VoiceID};
    use std::collections::VecDeque;

    const SR: f32 = 48_000.0;

    /// The host's side of `process`: a transport, the events waiting and the events sent.
    struct Context {
        transport: Transport,
        events: VecDeque<NoteEvent<()>>,
        sent: Vec<NoteEvent<()>>,
    }

    impl Context {
        fn new() -> Self {
            Self { transport: Transport::new(SR), events: VecDeque::new(), sent: Vec::new() }
        }
    }

    impl ActivateContext<MidiHumanizer> for Context {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Clap
        }
        fn execute(&self, _: ()) {}
        fn set_latency_samples(&self, _: u32) {}
        fn set_current_voice_capacity(&self, _: u32) {}
    }

    impl ProcessContext<MidiHumanizer> for Context {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Clap
        }
        fn execute_background(&self, _: ()) {}
        fn execute_gui(&self, _: ()) {}
        fn transport(&self) -> &Transport {
            &self.transport
        }
        fn next_event(&mut self) -> Option<NoteEvent<()>> {
            self.events.pop_front()
        }
        fn try_send_event(&mut self, event: NoteEvent<()>) -> Result<(), (NoteEvent<()>, SendEventError)> {
            self.sent.push(event);
            Ok(())
        }
        fn set_latency_samples(&self, _: u32) {}
        fn request_restart(&self) {}
        fn set_current_voice_capacity(&self, _: u32) {}
    }

    /// The velocities that eight notes, one a block, come out at from `beat` on.
    fn velocities(plugin: &mut MidiHumanizer, context: &mut Context, beat: f64) -> Vec<f32> {
        context.sent.clear();
        for i in 0..8 {
            context.transport.playing = true;
            context.transport.pos_beats = Some(beat + i as f64 * 0.5);
            let (channel, key) = (Channel::Number(0), Key::Number(40));
            context.events.push_back(NoteEvent::NoteOn { timing: 0, voice_id: VoiceID::ID(0), channel, key, velocity: 0.6 });
            plugin.process(&mut Buffer::default(), &mut AuxiliaryBuffers { inputs: &mut [], outputs: &mut [] }, context);
        }
        let velocity = |event: &NoteEvent<()>| match event {
            NoteEvent::NoteOn { velocity, .. } => *velocity,
            other => panic!("{other:?} isn't a note-on"),
        };
        context.sent.iter().map(velocity).collect()
    }

    #[test]
    fn a_second_playback_gives_the_same_velocities() {
        let (mut plugin, mut context) = (MidiHumanizer::default(), Context::new());
        let first = velocities(&mut plugin, &mut context, 0.0);
        context.transport.playing = false;
        plugin.process(&mut Buffer::default(), &mut AuxiliaryBuffers { inputs: &mut [], outputs: &mut [] }, &mut context);
        assert_eq!(velocities(&mut plugin, &mut context, 0.0), first);
        assert!(first.windows(2).any(|v| v[0] != v[1]), "nothing was humanized: {first:?}");
    }

    #[test]
    fn a_loop_plays_the_same_velocities_each_time_round() {
        let (mut plugin, mut context) = (MidiHumanizer::default(), Context::new());
        let first = velocities(&mut plugin, &mut context, 4.0);
        assert_eq!(velocities(&mut plugin, &mut context, 4.0), first);
        // Going on into the next bars is not a loop: the notes there get their own offsets.
        assert_ne!(velocities(&mut plugin, &mut context, 8.0), first);
    }
}
