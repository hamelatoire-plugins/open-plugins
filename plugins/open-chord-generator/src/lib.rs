use nice_plug::midi::{Channel, Key, VoiceID};
use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;

pub mod chord;

use chord::{voicing, Quality, Voicing};

#[derive(Params)]
pub struct ChordGeneratorParams {
    /// The chord shape built on the lowest note held.
    #[id = "quality"]
    pub quality: EnumParam<Quality>,
    /// How many of the lowest notes move up an octave: 0 is root position.
    #[id = "inversion"]
    pub inversion: IntParam,
    /// The chord's octave, relative to the note held.
    #[id = "octave"]
    pub octave: IntParam,
    /// The MIDI channel the chord goes out on.
    #[id = "channel"]
    pub channel: IntParam,
    /// Incoming MIDI goes out too.
    #[id = "thru"]
    pub thru: BoolParam,
    #[id = "bypass"]
    pub bypass: BoolParam,
}

impl Default for ChordGeneratorParams {
    fn default() -> Self {
        Self {
            quality: EnumParam::new("Quality", Quality::Major),
            inversion: IntParam::new("Inversion", 0, IntRange::Linear { min: 0, max: 2 }),
            octave: IntParam::new("Octave", 0, IntRange::Linear { min: -2, max: 2 }),
            channel: IntParam::new("MIDI channel", 1, IntRange::Linear { min: 1, max: 16 }),
            thru: BoolParam::new("MIDI thru", false),
            bypass: BoolParam::new("Bypass", false).make_bypass(),
        }
    }
}

/// The chord that is sounding, kept so it can be released exactly as it was started.
#[derive(Debug, Clone, Copy)]
struct Sounding {
    root: u8,
    quality: Quality,
    inversion: u8,
    octave: i32,
    channel: u8,
    voicing: Voicing,
}

pub struct ChordGenerator {
    params: Arc<ChordGeneratorParams>,
    /// The keys held, one bit per MIDI note, across all channels.
    held: u128,
    /// The velocity each held key came in at, so the chord follows the bass note's touch.
    velocity: [f32; 128],
    sounding: Option<Sounding>,
    /// Set by `reset()`: release the chord at the start of the next block.
    release_on_next_block: bool,
}

impl Default for ChordGenerator {
    fn default() -> Self {
        Self {
            params: Arc::new(ChordGeneratorParams::default()),
            held: 0,
            velocity: [0.0; 128],
            sounding: None,
            release_on_next_block: false,
        }
    }
}

impl ChordGenerator {
    /// The lowest key held and its velocity, or nothing while no key is held or bypassed.
    fn target(&self) -> Option<(u8, f32)> {
        if self.params.bypass.value() || self.held == 0 {
            return None;
        }
        let root = self.held.trailing_zeros() as u8;
        Some((root, self.velocity[root as usize]))
    }

    /// Sends a note-off for every note of the sounding chord.
    fn silence(&mut self, context: &mut impl ProcessContext<Self>, timing: u32) {
        if let Some(sounding) = self.sounding.take() {
            for &note in sounding.voicing.notes() {
                let _ = context.try_send_event(NoteEvent::NoteOff {
                    timing,
                    voice_id: VoiceID::Wildcard,
                    channel: Channel::Number(sounding.channel),
                    key: Key::Number(note),
                    velocity: 0.0,
                });
            }
        }
    }

    /// Makes the sounding chord match the keys held and the settings. A change to any of them
    /// releases the old chord and starts the new one at `timing`.
    fn sync(&mut self, context: &mut impl ProcessContext<Self>, timing: u32) {
        let quality = self.params.quality.value();
        let inversion = self.params.inversion.value().clamp(0, 2) as u8;
        let octave = self.params.octave.value().clamp(-2, 2);
        let channel = (self.params.channel.value() - 1).clamp(0, 15) as u8;
        let target = self.target();

        let up_to_date = match (self.sounding, target) {
            (None, None) => true,
            (Some(s), Some((root, _))) => {
                s.root == root
                    && s.quality == quality
                    && s.inversion == inversion
                    && s.octave == octave
                    && s.channel == channel
            }
            _ => false,
        };
        if up_to_date {
            return;
        }

        self.silence(context, timing);
        if let Some((root, velocity)) = target {
            let voicing = voicing(root, quality, inversion, octave);
            for &note in voicing.notes() {
                let _ = context.try_send_event(NoteEvent::NoteOn {
                    timing,
                    voice_id: VoiceID::Wildcard,
                    channel: Channel::Number(channel),
                    key: Key::Number(note),
                    velocity,
                });
            }
            self.sounding = Some(Sounding {
                root,
                quality,
                inversion,
                octave,
                channel,
                voicing,
            });
        }
    }
}

impl Plugin for ChordGenerator {
    const NAME: &'static str = "Open Chord Generator";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    // A MIDI effect with a silent stereo output first, since many hosts only load a VST3
    // instrument that has one, then no audio at all for hosts that allow it.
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

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        None
    }

    fn reset(&mut self) {
        // `reset()` can't send events, so the next block releases the chord.
        self.release_on_next_block = true;
        self.held = 0;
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
        let block_len = buffer.samples() as u32;
        let pass = self.params.thru.value() || self.params.bypass.value();

        if std::mem::take(&mut self.release_on_next_block) {
            self.silence(context, 0);
        }
        self.sync(context, 0);

        while let Some(event) = context.next_event() {
            let timing = event.timing().min(block_len);
            match event {
                NoteEvent::NoteOn {
                    key: Key::Number(note),
                    velocity,
                    ..
                } if note < 128 => {
                    self.held |= 1u128 << note;
                    self.velocity[note as usize] = velocity;
                }
                NoteEvent::NoteOff {
                    key: Key::Number(note),
                    ..
                } if note < 128 => {
                    self.held &= !(1u128 << note);
                }
                _ => {}
            }
            if pass {
                let _ = context.try_send_event(event);
            }
            self.sync(context, timing);
        }

        ProcessStatus::Normal
    }
}

impl ClapPlugin for ChordGenerator {
    const CLAP_ID: &'static str = "com.hamelatoire.chord-generator";
    const CLAP_DESCRIPTION: Option<&'static str> = Some(
        "A MIDI chord generator: the lowest key held becomes a chord in the chosen shape",
    );
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::NoteEffect, ClapFeature::Utility];
}

impl Vst3Plugin for ChordGenerator {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireChGen";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Instrument, Vst3SubCategory::Tools];
}

nice_export_clap!(ChordGenerator);
nice_export_vst3!(ChordGenerator);

#[cfg(test)]
conformance::conforms!(ChordGenerator);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lowest_held_key_is_the_root() {
        let mut p = ChordGenerator::default();
        p.held = (1u128 << 60) | (1u128 << 43) | (1u128 << 67);
        assert_eq!(p.target().map(|(root, _)| root), Some(43));
    }

    #[test]
    fn nothing_is_targeted_while_no_key_is_held() {
        let mut p = ChordGenerator::default();
        assert_eq!(p.target(), None);
        p.held = 1u128 << 40;
        assert!(p.target().is_some());
    }

    #[test]
    fn the_chord_follows_the_bass_notes_velocity() {
        let mut p = ChordGenerator::default();
        p.held = 1u128 << 40;
        p.velocity[40] = 0.5;
        assert_eq!(p.target(), Some((40, 0.5)));
    }
}
