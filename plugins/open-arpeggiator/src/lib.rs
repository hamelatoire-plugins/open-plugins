//! A MIDI arpeggiator: the parameters, the keys coming in, and what is sent out. The timing is in
//! `arp`, and the held keys and their order in `order` (ADR 0001).

use nice_plug::midi::{control_change, Channel, Key, VoiceID};
use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;

pub mod arp;
pub mod order;

use arp::{Arp, Event, Rate, Settings, Timeline};
use order::{Direction, Held, Note, MAX_OCTAVES};

#[derive(Params)]
pub struct ArpeggiatorParams {
    /// The length of a step.
    #[id = "rate"]
    pub rate: EnumParam<Rate>,
    /// How the held notes are walked through.
    #[id = "direction"]
    pub direction: EnumParam<Direction>,
    /// How many octaves the arpeggio spans above the held notes, from 1 to 4.
    #[id = "octaves"]
    pub octaves: IntParam,
    /// The note length as a share of the step, from 5% to 100%.
    #[id = "gate"]
    pub gate: FloatParam,
    /// Which random order the Random direction plays.
    #[id = "seed"]
    pub seed: IntParam,
    #[id = "bypass"]
    pub bypass: BoolParam,
}

impl Default for ArpeggiatorParams {
    fn default() -> Self {
        Self {
            rate: EnumParam::new("Rate", Rate::Sixteenth),
            direction: EnumParam::new("Direction", Direction::Up),
            octaves: IntParam::new("Octaves", 1, IntRange::Linear { min: 1, max: MAX_OCTAVES as i32 }),
            gate: FloatParam::new("Gate", 0.5, FloatRange::Linear { min: 0.05, max: 1.0 })
                .with_step_size(0.01)
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
            seed: IntParam::new("Seed", 1, IntRange::Linear { min: 0, max: 9999 }),
            bypass: BoolParam::new("Bypass", false).make_bypass(),
        }
    }
}

pub struct Arpeggiator {
    params: Arc<ArpeggiatorParams>,
    /// Followed in bypass too, so the arpeggio picks up the keys still down when it ends.
    held: Held,
    arp: Arp,
    /// The notes a bypass passed on that haven't ended, one bit per key for each channel.
    passed: [u128; 16],
    /// `reset()` can't send events, so the next block ends what was sounding.
    release_on_next_block: bool,
}

impl Default for Arpeggiator {
    fn default() -> Self {
        Self {
            params: Arc::new(ArpeggiatorParams::default()),
            held: Held::default(),
            arp: Arp::default(),
            passed: [0; 16],
            release_on_next_block: false,
        }
    }
}

/// What an incoming event does to the held keys. `None` stands for every key or channel.
enum KeyChange {
    Press(Note),
    Release { key: Option<u8>, channel: Option<u8> },
}

fn key_change(event: &NoteEvent<()>) -> Option<KeyChange> {
    match *event {
        NoteEvent::NoteOn { channel, key: Key::Number(key), velocity, .. } if key < 128 => {
            let channel = channel.number().unwrap_or(0).min(15);
            Some(if velocity > 0.0 {
                KeyChange::Press(Note { key, channel, velocity })
            } else {
                KeyChange::Release { key: Some(key), channel: Some(channel) }
            })
        }
        NoteEvent::NoteOff { channel, key, .. } | NoteEvent::Choke { channel, key, .. } => {
            Some(KeyChange::Release { key: key.number(), channel: channel.number() })
        }
        // The two messages a host or a keyboard clears stuck notes with.
        NoteEvent::MidiCC { channel, cc: control_change::ALL_NOTES_OFF | control_change::ALL_SOUND_OFF, .. } => {
            Some(KeyChange::Release { key: None, channel: Some(channel) })
        }
        _ => None,
    }
}

/// Whether an event is about one note. The arpeggio replaces the notes, so these stop here, while
/// the wheels, the pedals and the other controllers go on to the synth.
fn is_about_a_note(event: &NoteEvent<()>) -> bool {
    !matches!(
        event,
        NoteEvent::MidiChannelPressure { .. }
            | NoteEvent::MidiPitchBend { .. }
            | NoteEvent::MidiCC { .. }
            | NoteEvent::MidiProgramChange { .. }
    )
}

fn note_off(timing: u32, channel: u8, key: u8) -> NoteEvent<()> {
    NoteEvent::NoteOff { timing, voice_id: VoiceID::Wildcard, channel: Channel::Number(channel), key: Key::Number(key), velocity: 0.0 }
}

fn send(context: &mut impl ProcessContext<Arpeggiator>, event: Event) {
    let _ = context.try_send_event(match event {
        Event::On { timing, note } => NoteEvent::NoteOn {
            timing,
            voice_id: VoiceID::Wildcard,
            channel: Channel::Number(note.channel),
            key: Key::Number(note.key),
            velocity: note.velocity,
        },
        Event::Off { timing, note } => note_off(timing, note.channel, note.key),
    });
}

impl Arpeggiator {
    fn settings(&self) -> Settings {
        Settings {
            rate: self.params.rate.value(),
            direction: self.params.direction.value(),
            octaves: self.params.octaves.value().max(1) as usize,
            gate: self.params.gate.value() as f64,
            seed: self.params.seed.value() as u32,
        }
    }

    /// Follows the held keys. The last key's release ends the note at once.
    fn change_keys(&mut self, timing: u32, change: KeyChange, context: &mut impl ProcessContext<Self>) {
        match change {
            KeyChange::Press(note) => {
                if self.held.is_empty() {
                    self.arp.restart_pattern();
                }
                self.held.press(note);
            }
            KeyChange::Release { key, channel } => {
                self.held.release(key, channel);
                if self.held.is_empty() {
                    self.arp.release(timing, |event| send(context, event));
                }
            }
        }
    }

    /// Passes a bypassed event on, and remembers which notes that leaves sounding.
    fn pass(&mut self, event: NoteEvent<()>, context: &mut impl ProcessContext<Self>) {
        match key_change(&event) {
            Some(KeyChange::Press(note)) => self.passed[note.channel as usize] |= 1 << note.key,
            Some(KeyChange::Release { key: Some(key), channel: Some(channel) }) if key < 128 && channel < 16 => {
                let passed = &mut self.passed[channel as usize];
                if *passed & 1 << key == 0 {
                    // Pressed before the bypass, so the synth never heard it.
                    return;
                }
                *passed &= !(1 << key);
            }
            Some(KeyChange::Release { key, channel }) => {
                let keys = key.map_or(u128::MAX, |k| 1u128.checked_shl(k as u32).unwrap_or(0));
                for (c, passed) in self.passed.iter_mut().enumerate() {
                    if channel.is_none_or(|channel| channel as usize == c) {
                        *passed &= !keys;
                    }
                }
            }
            None => {}
        }
        let _ = context.try_send_event(event);
    }

    /// Ends the notes a bypass passed on.
    fn release_passed(&mut self, context: &mut impl ProcessContext<Self>) {
        for (channel, passed) in self.passed.iter_mut().enumerate() {
            while *passed != 0 {
                let key = passed.trailing_zeros() as u8;
                *passed &= *passed - 1;
                let _ = context.try_send_event(note_off(0, channel as u8, key));
            }
        }
    }
}

impl Plugin for Arpeggiator {
    const NAME: &'static str = "Open Arpeggiator";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    // A MIDI effect, as in Open Step Sequencer (its ADR 0006): a silent stereo output first,
    // then no audio at all for hosts that allow it.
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
        self.held.clear();
        self.release_on_next_block = true;
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        let block_len = buffer.samples() as u32;
        for channel in buffer.as_slice() {
            channel.fill(0.0);
        }
        let bypass = self.params.bypass.value();
        if self.release_on_next_block || bypass {
            self.arp.stop(0, |event| send(context, event));
        }
        if self.release_on_next_block || !bypass {
            self.release_passed(context);
        }
        self.release_on_next_block = false;

        let settings = self.settings();
        let transport = context.transport();
        let tempo = transport.tempo.filter(|t| t.is_finite() && *t > 0.0).unwrap_or(120.0);
        let sample_rate = transport.sample_rate;
        let beats_per_sample = tempo / (sample_rate as f64 * 60.0);
        let pos_beats = transport.pos_beats().filter(|beat| beat.is_finite());
        let playing = transport.playing;
        let at = |offset: u32| Timeline {
            playing,
            tempo,
            pos_beats: pos_beats.map(|beat| beat + offset as f64 * beats_per_sample),
            sample_rate,
        };

        // Split the block at each key, so a step plays the keys held on its own sample.
        let mut from = 0;
        while let Some(event) = context.next_event() {
            let timing = event.timing().min(block_len);
            let change = key_change(&event);
            if bypass {
                self.pass(event, context);
            } else {
                if timing > from {
                    self.arp.run(&at(from), from, timing - from, &settings, &self.held, |event| send(context, event));
                    from = timing;
                }
                if !is_about_a_note(&event) {
                    let _ = context.try_send_event(event);
                }
            }
            if let Some(change) = change {
                self.change_keys(timing, change, context);
            }
        }
        if !bypass && block_len > from {
            self.arp.run(&at(from), from, block_len - from, &settings, &self.held, |event| send(context, event));
        }

        if !self.held.is_empty() || self.arp.is_sounding() {
            // The output is silent, but the host mustn't suspend the plugin: a note may be due.
            ProcessStatus::KeepAlive
        } else {
            ProcessStatus::Normal
        }
    }
}

impl ClapPlugin for Arpeggiator {
    const CLAP_ID: &'static str = "com.hamelatoire.open-arpeggiator";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("A free MIDI arpeggiator synced to the host");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::NoteEffect, ClapFeature::Utility];
}

impl Vst3Plugin for Arpeggiator {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireArpeg";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Instrument, Vst3SubCategory::Tools];
}

nice_export_clap!(Arpeggiator);
nice_export_vst3!(Arpeggiator);

#[cfg(test)]
conformance::conforms!(Arpeggiator);

#[cfg(test)]
mod tests;
