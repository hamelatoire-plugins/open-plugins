//! A MIDI humanizer: the parameters, the song position, and what each incoming event becomes. The
//! random amounts are in `humanize`, and the notes waiting to be sent in `queue` (ADR 0003).

use nice_plug::context::process::{SendEventError, Transport};
use nice_plug::midi::{control_change, Channel, Key};
use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;

pub mod humanize;
pub mod queue;

use humanize::{amount, offset, PURPOSE_LENGTH, PURPOSE_TIMING, PURPOSE_VELOCITY};
use queue::{Midi, Queue, Shift, Slot};

/// The largest velocity change either way, in MIDI steps (of 127).
const MAX_VELOCITY_STEPS: f32 = 40.0;
/// The latest a note can be, in milliseconds.
const MAX_TIMING_MS: f32 = 50.0;
/// The most a note can be lengthened, in milliseconds.
const MAX_LENGTH_MS: f32 = 100.0;
/// How far behind where the last block ended, in beats, the song position has to be to count as going
/// back. A tempo that ramps inside a long block lands a little off, and is not a jump.
const JUMP_BEATS: f64 = 1.0 / 32.0;

#[derive(Params)]
pub struct MidiHumanizerParams {
    /// How far each note's velocity can move either way, in MIDI steps.
    #[id = "velocity"]
    pub velocity: FloatParam,
    /// The latest a note can be, in milliseconds. Each one is late by a random part of it.
    #[id = "timing"]
    pub timing: FloatParam,
    /// The most a note can be lengthened, in milliseconds.
    #[id = "length"]
    pub length: FloatParam,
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
            timing: FloatParam::new("Timing", 10.0, FloatRange::Linear { min: 0.0, max: MAX_TIMING_MS })
                .with_step_size(0.5)
                .with_unit(" ms"),
            length: FloatParam::new("Length", 20.0, FloatRange::Linear { min: 0.0, max: MAX_LENGTH_MS })
                .with_step_size(0.5)
                .with_unit(" ms"),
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
    /// Where the last block ended in the song, in beats.
    expected: Option<f64>,
    /// How many samples have been played, which is what the queue counts in.
    now: u64,
    queue: Queue,
    /// `reset()` can't send events, so the next block ends what was waiting.
    release_on_next_block: bool,
}

impl Default for MidiHumanizer {
    fn default() -> Self {
        Self {
            params: Arc::new(MidiHumanizerParams::default()),
            note_count: 0,
            playing: false,
            expected: None,
            now: 0,
            queue: Queue::new(),
            release_on_next_block: false,
        }
    }
}

/// What an incoming event does to the notes.
enum Kind {
    Press(Slot, u8),
    Release(Slot),
    /// About one note without ending it at its own time, such as its pressure or a choke.
    About(Slot),
    /// Ends every note that matches. `None` stands for every channel or key.
    ReleaseAll {
        channel: Option<u8>,
        key: Option<u8>,
    },
    /// Not about a note.
    Other,
}

fn kind(event: &Midi) -> Kind {
    let slot = |channel: &Channel, key: &Key| Slot::new(channel.number()?, key.number()?);
    match event {
        NoteEvent::NoteOn { channel, key, velocity, .. } => match (slot(channel, key), key.number()) {
            // Some hosts send a release this way, and raising its velocity would leave the note on.
            (Some(slot), _) if *velocity <= 0.0 => Kind::Release(slot),
            (Some(slot), Some(note)) => Kind::Press(slot, note),
            _ => Kind::Other,
        },
        NoteEvent::NoteOff { channel, key, .. } | NoteEvent::Choke { channel, key, .. } if channel.is_wildcard() || key.is_wildcard() => {
            Kind::ReleaseAll { channel: channel.number(), key: key.number() }
        }
        NoteEvent::NoteOff { channel, key, .. } => slot(channel, key).map_or(Kind::Other, Kind::Release),
        NoteEvent::Choke { channel, key, .. }
        | NoteEvent::PolyPressure { channel, key, .. }
        | NoteEvent::PolyVolume { channel, key, .. }
        | NoteEvent::PolyPan { channel, key, .. }
        | NoteEvent::PolyTuning { channel, key, .. }
        | NoteEvent::PolyVibrato { channel, key, .. }
        | NoteEvent::PolyExpression { channel, key, .. }
        | NoteEvent::PolyBrightness { channel, key, .. } => slot(channel, key).map_or(Kind::Other, Kind::About),
        // The two messages a host or a keyboard clears stuck notes with.
        NoteEvent::MidiCC { channel, cc: control_change::ALL_NOTES_OFF | control_change::ALL_SOUND_OFF, .. } => {
            Kind::ReleaseAll { channel: Some(*channel), key: None }
        }
        _ => Kind::Other,
    }
}

/// The sample of this block on which the host's loop goes back to its start. A block can cross it.
fn loop_sample(transport: &Transport, position: f64, beats_per_sample: f64, block_len: u32) -> Option<(u32, f64)> {
    let (start, end) = transport.loop_range_beats().filter(|(start, end)| end > start)?;
    if position >= end {
        return None;
    }
    let sample = ((end - position) / beats_per_sample - 1e-3).ceil().max(0.0);
    (sample < block_len as f64).then_some((sample as u32, start))
}

impl MidiHumanizer {
    /// Follows the song through a block. Counts from 0 again when playback starts or goes back, so a
    /// replay and each time round a loop get the same offsets (ADR 0002). Returns the sample on which
    /// a loop inside the block starts the count again.
    fn follow(&mut self, transport: &Transport, block_len: u32) -> Option<u32> {
        let position = transport.pos_beats().filter(|beat| beat.is_finite());
        let went_back = matches!((position, self.expected), (Some(now), Some(expected)) if now < expected - JUMP_BEATS);
        if transport.playing && (!self.playing || went_back) {
            self.note_count = 0;
        }
        self.playing = transport.playing;
        self.expected = position;
        let position = position.filter(|_| transport.playing)?;
        let tempo = transport.tempo.filter(|tempo| tempo.is_finite() && *tempo > 0.0)?;
        let beats_per_sample = tempo / (60.0 * transport.sample_rate as f64);
        let looped = loop_sample(transport, position, beats_per_sample, block_len);
        self.expected = Some(match looped {
            Some((sample, start)) => start + (block_len - sample) as f64 * beats_per_sample,
            None => position + block_len as f64 * beats_per_sample,
        });
        // A host can round the loop's first note to the sample before.
        looped.map(|(sample, _)| sample.saturating_sub(1))
    }
}

/// Sends events to the host at the sample the queue gives, counted from `now`. False if the host has
/// no room, when the queue keeps the event for later. An event it can't take at all is gone.
fn sender<'a>(now: u64, context: &'a mut impl ProcessContext<MidiHumanizer>) -> impl FnMut(u64, Midi) -> bool + 'a {
    move |at, event| {
        let event = queue::with_timing(event, at.saturating_sub(now) as u32);
        !matches!(context.try_send_event(event), Err((_, SendEventError::HostBufferFull)))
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
        self.release_on_next_block = true;
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        let block_len = buffer.samples() as u32;
        for channel in buffer.as_slice() {
            channel.fill(0.0);
        }
        let was_playing = self.playing;
        let mut looped = self.follow(context.transport(), block_len);
        let stopped = was_playing && !self.playing;
        let samples_per_ms = context.transport().sample_rate / 1_000.0;
        let bypass = self.params.bypass.value();
        let seed = self.params.seed.value() as u32;
        let velocity_amount = self.params.velocity.value() / 127.0;
        let latest = self.params.timing.value() * samples_per_ms;
        let longest = self.params.length.value() * samples_per_ms;

        let now = self.now;
        if self.release_on_next_block {
            self.queue.drop_note_ons();
        }
        if self.release_on_next_block || stopped || bypass {
            // Notes held now also end when they are released: the host may stop calling (ADR 0003).
            self.queue.send_matching(now, None, None, &mut sender(now, context));
        }
        self.release_on_next_block = false;

        while let Some(event) = context.next_event() {
            let timing = event.timing().min(block_len.saturating_sub(1));
            let at = now + timing as u64;
            if looped.is_some_and(|sample| timing >= sample) {
                self.note_count = 0;
                looped = None;
            }
            if bypass {
                let _ = context.try_send_event(event);
                continue;
            }
            let queue = &mut self.queue;
            queue.send_due(at, &mut sender(now, context));
            match kind(&event) {
                Kind::Press(slot, note) => {
                    let count = self.note_count;
                    self.note_count = self.note_count.wrapping_add(1);
                    let samples = |purpose, most: f32| (amount(seed, note, count, purpose) * most).round() as u64;
                    let shift = Shift { delay: samples(PURPOSE_TIMING, latest), extra: samples(PURPOSE_LENGTH, longest) };
                    let change = offset(seed, note, count, PURPOSE_VELOCITY) * velocity_amount;
                    queue.press(at, slot, shift, harder(event, change), &mut sender(now, context));
                }
                Kind::Release(slot) => queue.release(at, slot, event, &mut sender(now, context)),
                Kind::About(slot) => queue.follow_note(at, slot, event, &mut sender(now, context)),
                Kind::ReleaseAll { channel, key } => {
                    queue.send_matching(at, channel, key, &mut sender(now, context));
                    let _ = context.try_send_event(event);
                }
                Kind::Other => {
                    let _ = context.try_send_event(event);
                }
            }
            // What isn't delayed goes out in its place among the other events of its sample.
            queue.send_due(at, &mut sender(now, context));
        }
        if looped.is_some() {
            self.note_count = 0;
        }
        self.now += block_len as u64;
        if self.now > now {
            self.queue.send_due(self.now - 1, &mut sender(now, context));
        }

        if self.queue.is_empty() {
            ProcessStatus::Normal
        } else {
            // The output is silent, but the host mustn't suspend the plugin: a note is due.
            ProcessStatus::KeepAlive
        }
    }
}

/// A note-on with its velocity changed, but never to 0, which would silence it.
fn harder(mut event: Midi, change: f32) -> Midi {
    if let NoteEvent::NoteOn { velocity, .. } = &mut event {
        *velocity = (*velocity + change).clamp(1.0 / 127.0, 1.0);
    }
    event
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
mod tests;
