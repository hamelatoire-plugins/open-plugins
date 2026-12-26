use nice_plug::midi::{Channel, Key};
use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;

pub mod order;

use order::{Direction, MAX_NOTES};

#[derive(Params)]
pub struct ArpeggiatorParams {
    /// How the held notes are walked through.
    #[id = "direction"]
    pub direction: EnumParam<Direction>,
    /// How many octaves the arpeggio spans above the held notes, from 1 to 4.
    #[id = "octaves"]
    pub octaves: IntParam,
    /// The note length as a share of the step, from 5% to 100%.
    #[id = "gate"]
    pub gate: FloatParam,
    #[id = "bypass"]
    pub bypass: BoolParam,
}

impl Default for ArpeggiatorParams {
    fn default() -> Self {
        Self {
            direction: EnumParam::new("Direction", Direction::Up),
            octaves: IntParam::new("Octaves", 1, IntRange::Linear { min: 1, max: 4 }),
            gate: FloatParam::new("Gate", 0.5, FloatRange::Linear { min: 0.05, max: 1.0 })
                .with_step_size(0.01)
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
            bypass: BoolParam::new("Bypass", false).make_bypass(),
        }
    }
}

pub struct Arpeggiator {
    params: Arc<ArpeggiatorParams>,
    /// The keys held, in the order they were pressed. Fixed size: nothing allocates on
    /// the audio thread.
    held: [u8; MAX_NOTES],
    held_len: usize,
}

impl Default for Arpeggiator {
    fn default() -> Self {
        Self {
            params: Arc::new(ArpeggiatorParams::default()),
            held: [0; MAX_NOTES],
            held_len: 0,
        }
    }
}

impl Arpeggiator {
    fn press(&mut self, key: u8) {
        self.release(key);
        if self.held_len == MAX_NOTES {
            // Full: the oldest key makes room, as a keyboard's last-pressed notes do.
            self.held.copy_within(1..MAX_NOTES, 0);
            self.held_len -= 1;
        }
        self.held[self.held_len] = key;
        self.held_len += 1;
    }

    fn release(&mut self, key: u8) {
        if let Some(i) = self.held[..self.held_len].iter().position(|&k| k == key) {
            self.held.copy_within(i + 1..self.held_len, i);
            self.held_len -= 1;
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

    fn reset(&mut self) {
        self.held_len = 0;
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
        // Skeleton: track the held keys. The arpeggio's own note-ons and note-offs come next.
        while let Some(event) = context.next_event() {
            match event {
                NoteEvent::NoteOn {
                    channel: Channel::Number(_),
                    key: Key::Number(n),
                    velocity,
                    ..
                } if velocity > 0.0 && n < 128 => self.press(n),
                NoteEvent::NoteOff {
                    key: Key::Number(n),
                    ..
                } if n < 128 => self.release(n),
                _ => {}
            }
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for Arpeggiator {
    const CLAP_ID: &'static str = "com.hamelatoire.open-arpeggiator";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A free MIDI arpeggiator synced to the host");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::NoteEffect,
        ClapFeature::Utility,
    ];
}

impl Vst3Plugin for Arpeggiator {
    const VST3_CLASS_ID: [u8; 16] = *b"OpenArpeggiator1";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Instrument, Vst3SubCategory::Tools];
}

nice_export_clap!(Arpeggiator);
nice_export_vst3!(Arpeggiator);

#[cfg(test)]
conformance::conforms!(Arpeggiator);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_held_keys_keep_their_press_order_and_drop_on_release() {
        let mut a = Arpeggiator::default();
        a.press(60);
        a.press(64);
        a.press(67);
        a.release(64);
        assert_eq!(&a.held[..a.held_len], &[60, 67]);
        // Pressing a key already held moves it to the end, as a keyboard does.
        a.press(60);
        assert_eq!(&a.held[..a.held_len], &[67, 60]);
    }

    #[test]
    fn a_full_hold_drops_the_oldest_key() {
        let mut a = Arpeggiator::default();
        for k in 0..(MAX_NOTES as u8 + 2) {
            a.press(40 + k);
        }
        assert_eq!(a.held_len, MAX_NOTES);
        assert_eq!(a.held[0], 42);
    }
}
