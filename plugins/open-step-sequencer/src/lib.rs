use nice_plug::midi::{Channel, Key, VoiceID};
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::iter::Peekable;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicU32, Ordering};
use std::sync::Arc;

mod editor;
pub mod pattern;
pub mod row_player;
pub mod row_sampler;
pub mod rows;
pub mod scale;
pub mod sequencer;

use pattern::{PatternBank, PatternData, LANES, PATTERNS};
use row_player::RowPlayer;
use row_sampler::RowSampler;
use rows::{Rows, ROWS};
use scale::Scale;
use sequencer::{Direction, Event, Rate, Sequencer, Settings, Timeline};

/// How many MIDI keys can be held at once for transposing. The last one pressed counts.
const HELD_NOTES: usize = 16;
/// The most incoming events passed through in one block.
const MAX_THRU: usize = 1024;

/// [`Shared::step`] while stopped.
pub const STOPPED: i64 = i64::MIN;

/// What the audio thread and the editor hand to each other.
pub struct Shared {
    pub playing: AtomicBool,
    /// The step each lane is on, or -1 while stopped.
    pub playheads: [AtomicI32; LANES],
    /// The song's step, which the rows' playheads come from, or [`STOPPED`].
    pub step: AtomicI64,
    /// Whether the host gave the plugin an audio output. Without one the rows only send MIDI.
    pub audible: AtomicBool,
    /// The rows whose samples the editor asks to hear once, one bit each.
    pub audition: AtomicU32,
    /// The semitones the MIDI keyboard transposes by.
    pub transpose: AtomicI32,
}

impl Default for Shared {
    fn default() -> Self {
        Self {
            playing: AtomicBool::new(false),
            playheads: std::array::from_fn(|_| AtomicI32::new(-1)),
            step: AtomicI64::new(STOPPED),
            audible: AtomicBool::new(true),
            audition: AtomicU32::new(0),
            transpose: AtomicI32::new(0),
        }
    }
}

#[derive(Params)]
pub struct StepSequencerParams {
    /// The steps of every pattern, saved with the session.
    #[persist = "patterns"]
    pub bank: PatternBank,
    /// The rows of steps and their samples, with the files embedded (ADR 0016).
    #[persist = "rows"]
    pub rows: Rows,

    /// The pattern that plays, from 1 to 8. Automate it to switch patterns.
    #[id = "pattern"]
    pub pattern: IntParam,
    #[id = "rate"]
    pub rate: EnumParam<Rate>,
    /// Where every second step starts, from 50% (straight) to 75%.
    #[id = "swing"]
    pub swing: FloatParam,
    #[id = "direction"]
    pub direction: EnumParam<Direction>,
    /// The note a step with a pitch of 0 plays, and the key of the scale.
    #[id = "root"]
    pub root: IntParam,
    #[id = "scale"]
    pub scale: EnumParam<Scale>,
    /// The MIDI channel notes go out on.
    #[id = "channel"]
    pub channel: IntParam,
    /// Incoming MIDI notes transpose the pattern by their distance from the root.
    #[id = "transpose"]
    pub transpose: BoolParam,
    /// Incoming MIDI goes out too.
    #[id = "thru"]
    pub thru: BoolParam,
    /// Chooses which steps a chance below 100% plays, and the random direction's order.
    #[id = "seed"]
    pub seed: IntParam,
    #[id = "bypass"]
    pub bypass: BoolParam,
}

impl Default for StepSequencerParams {
    fn default() -> Self {
        Self {
            bank: PatternBank::default(),
            rows: Rows::default(),
            pattern: IntParam::new("Pattern", 1, IntRange::Linear { min: 1, max: PATTERNS as i32 }),
            rate: EnumParam::new("Rate", Rate::Sixteenth),
            swing: FloatParam::new("Swing", 0.5, FloatRange::Linear { min: 0.5, max: 0.75 })
                .with_step_size(0.01)
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
            direction: EnumParam::new("Direction", Direction::Forward),
            root: IntParam::new("Root", 60, IntRange::Linear { min: 0, max: 127 })
                .with_value_to_string(Arc::new(notes::note_name))
                .with_string_to_value(Arc::new(notes::parse_note)),
            scale: EnumParam::new("Scale", Scale::Chromatic),
            channel: IntParam::new("MIDI channel", 1, IntRange::Linear { min: 1, max: 16 }),
            transpose: BoolParam::new("MIDI transpose", false),
            thru: BoolParam::new("MIDI thru", true),
            seed: IntParam::new("Seed", 1, IntRange::Linear { min: 0, max: 9999 }),
            bypass: BoolParam::new("Bypass", false).make_bypass(),
        }
    }
}

impl StepSequencerParams {
    /// The current pattern's slot, from 0.
    pub fn pattern_index(&self) -> usize {
        (self.pattern.value() - 1).clamp(0, PATTERNS as i32 - 1) as usize
    }
}

pub struct StepSequencer {
    params: Arc<StepSequencerParams>,
    editor_state: Arc<EguiEditorState>,
    shared: Arc<Shared>,
    sequencer: Sequencer,
    /// Plays the rows, on the sequencer's steps.
    row_player: RowPlayer,
    /// Makes the rows' hits heard.
    row_sampler: RowSampler,
    /// The current pattern, copied from the bank each block.
    pattern: PatternData,
    /// The pattern slot that played last block, to release its notes when it changes.
    last_pattern: usize,
    /// Set by `reset()`: release everything at the start of the next block.
    release_on_next_block: bool,
    /// The MIDI keys held, oldest first, and the last one pressed (kept after release).
    held: [u8; HELD_NOTES],
    held_len: usize,
    last_key: Option<u8>,
    /// Incoming events to pass through this block, and the notes passed through and still
    /// held, one bit per key for each channel.
    thru: Vec<NoteEvent<()>>,
    thru_held: [u128; 16],
}

impl Default for StepSequencer {
    fn default() -> Self {
        Self {
            params: Arc::new(StepSequencerParams::default()),
            editor_state: editor::default_state(),
            shared: Arc::new(Shared::default()),
            sequencer: Sequencer::default(),
            row_player: RowPlayer::default(),
            row_sampler: RowSampler::default(),
            pattern: PatternData::default(),
            last_pattern: 0,
            release_on_next_block: false,
            held: [0; HELD_NOTES],
            held_len: 0,
            last_key: None,
            thru: Vec::with_capacity(MAX_THRU),
            thru_held: [0; 16],
        }
    }
}

impl StepSequencer {
    fn release_key(&mut self, note: u8) {
        if let Some(i) = self.held[..self.held_len].iter().position(|&n| n == note) {
            self.held.copy_within(i + 1..self.held_len, i);
            self.held_len -= 1;
        }
    }

    fn press_key(&mut self, note: u8) {
        self.release_key(note);
        if self.held_len == HELD_NOTES {
            self.held.copy_within(1.., 0);
            self.held_len -= 1;
        }
        self.held[self.held_len] = note;
        self.held_len += 1;
        self.last_key = Some(note);
    }

    /// The transpose from the keyboard: the last key pressed, which stays after it's let go.
    fn transpose(&self) -> i32 {
        match self.last_key {
            Some(key) if self.params.transpose.value() => key as i32 - self.params.root.value(),
            _ => 0,
        }
    }

    /// Note-offs for every note passed through and still held, so turning MIDI thru off
    /// doesn't leave them hanging.
    fn release_thru(&mut self, timing: u32) {
        for channel in 0..16u8 {
            let mut held = std::mem::take(&mut self.thru_held[channel as usize]);
            while held != 0 {
                let note = held.trailing_zeros() as u8;
                held &= held - 1;
                self.push_thru(NoteEvent::NoteOff {
                    timing,
                    voice_id: VoiceID::Wildcard,
                    channel: Channel::Number(channel),
                    key: Key::Number(note),
                    velocity: 0.0,
                });
            }
        }
    }

    fn push_thru(&mut self, event: NoteEvent<()>) {
        if self.thru.len() < self.thru.capacity() {
            self.thru.push(event);
        }
    }

    /// Passes an incoming event through, keeping track of held notes.
    fn pass(&mut self, event: NoteEvent<()>) {
        match event {
            NoteEvent::NoteOn { channel: Channel::Number(c), key: Key::Number(n), .. } if c < 16 && n < 128 => {
                self.thru_held[c as usize] |= 1 << n;
            }
            NoteEvent::NoteOff { channel: Channel::Number(c), key: Key::Number(n), .. } if c < 16 && n < 128 => {
                self.thru_held[c as usize] &= !(1 << n);
            }
            _ => {}
        }
        self.push_thru(event);
    }

    /// Plays the note line and the rows for `len` samples from `offset` in the block.
    fn play(&mut self, timeline: &Timeline, offset: u32, len: u32, settings: &Settings, output: &mut [&mut [f32]]) {
        let sampler = &mut self.row_sampler;
        // In the layout without audio, the rows only send MIDI.
        let audible = output.len() >= 2;
        let mut rendered = offset as usize;
        match self.sequencer.run(timeline, offset, len, settings, &self.pattern) {
            Some(stretch) => self.row_player.run(&stretch, settings, self.last_pattern, &self.params.rows, |hit| {
                if audible {
                    sampler.render(output, rendered..hit.timing as usize);
                    rendered = hit.timing as usize;
                    sampler.hit(&hit);
                }
            }),
            None => {
                self.row_player.all_notes_off(offset);
                sampler.fade_out_steps();
            }
        }
        sampler.render(output, rendered..(offset + len) as usize);
    }

    fn settings(&self) -> Settings {
        let params = &*self.params;
        Settings {
            rate: params.rate.value(),
            swing: params.swing.value() as f64,
            direction: params.direction.value(),
            seed: params.seed.value() as u32,
            root: params.root.value(),
            scale: params.scale.value(),
            transpose: self.transpose(),
            channel: (params.channel.value() - 1).clamp(0, 15) as u8,
        }
    }
}

fn to_note_event(event: Event) -> NoteEvent<()> {
    match event {
        Event::NoteOn { timing, note, velocity, channel } => NoteEvent::NoteOn {
            timing,
            voice_id: VoiceID::Wildcard,
            channel: Channel::Number(channel),
            key: Key::Number(note),
            velocity: velocity as f32 / 127.0,
        },
        Event::NoteOff { timing, note, channel } => NoteEvent::NoteOff {
            timing,
            voice_id: VoiceID::Wildcard,
            channel: Channel::Number(channel),
            key: Key::Number(note),
            velocity: 0.0,
        },
    }
}

/// Sends, in time order, the incoming events up to and including `timing`, and the rows' before it.
fn send_until(
    context: &mut impl ProcessContext<StepSequencer>,
    thru: &mut Peekable<impl Iterator<Item = NoteEvent<()>>>,
    rows: &mut Peekable<impl Iterator<Item = NoteEvent<()>>>,
    timing: u32,
) {
    while let Some(event) = {
        let next_row = rows.peek().map_or(u32::MAX, |e| e.timing());
        thru.next_if(|e| e.timing() <= timing.min(next_row)).or_else(|| rows.next_if(|e| e.timing() < timing))
    } {
        let _ = context.try_send_event(event);
    }
}

impl Plugin for StepSequencer {
    const NAME: &'static str = "Open Step Sequencer";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    // A MIDI effect (ADR 0006): a stereo output first, which only the rows' samples use, since many
    // hosts only load a VST3 instrument that has one, then no audio at all for hosts that allow it.
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout { main_input_channels: None, main_output_channels: NonZeroU32::new(2), ..AudioIOLayout::const_default() },
        AudioIOLayout::const_default(),
    ];

    const MIDI_INPUT: MidiConfig = MidiConfig::MidiCCs;
    const MIDI_OUTPUT: MidiConfig = MidiConfig::MidiCCs;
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

    fn filter_state(state: &mut PluginState) {
        // Only the keys a state has are restored, so one saved before there were rows would leave
        // the rows already here. Every saved field has a default, so this restores none.
        state.fields.entry(rows::PERSIST_KEY.to_owned()).or_insert_with(|| "{}".to_owned());
    }

    fn activate(&mut self, layout: &AudioIOLayout, buffer_config: &BufferConfig, _context: &mut impl ActivateContext<Self>) -> bool {
        self.params.rows.prepare();
        self.shared.audible.store(layout.main_output_channels.is_some(), Ordering::Relaxed);
        // One asked for while nothing processed would sound long after the click.
        self.shared.audition.store(0, Ordering::Relaxed);
        self.row_sampler.prepare(buffer_config.sample_rate);
        true
    }

    fn reset(&mut self) {
        // `reset()` can't send events, so the next block releases what was sounding, and fades out
        // the samples.
        self.release_on_next_block = true;
        self.held_len = 0;
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        let block_len = buffer.samples() as u32;
        let output = buffer.as_slice();
        for channel in output.iter_mut() {
            channel.fill(0.0);
        }
        let params = self.params.clone();
        let pattern_index = params.pattern_index();
        params.bank.load_into(pattern_index, &mut self.pattern);
        let bypass = params.bypass.value();
        let thru = params.thru.value() || bypass;

        self.sequencer.begin_block();
        self.row_player.begin_block();
        self.row_sampler.begin_block(&params.rows);
        self.thru.clear();
        if self.release_on_next_block {
            self.release_on_next_block = false;
            self.sequencer.stop(0);
            self.row_player.all_notes_off(0);
            self.row_sampler.fade_out_all();
            self.release_thru(0);
        }
        if pattern_index != self.last_pattern {
            self.last_pattern = pattern_index;
            // The samples ring on, so a cymbal isn't cut.
            self.sequencer.all_notes_off(0);
            self.row_player.all_notes_off(0);
        }
        if !thru {
            self.release_thru(0);
        }
        let auditions = self.shared.audition.swap(0, Ordering::Relaxed);
        if bypass {
            self.row_sampler.fade_out_all();
        } else if output.len() >= 2 {
            (0..ROWS).filter(|row| auditions >> row & 1 != 0).for_each(|row| self.row_sampler.audition(row));
        }

        let transport = context.transport();
        let tempo = transport.tempo;
        let samples_per_beat = transport.sample_rate as f64 * 60.0 / tempo.filter(|t| *t > 0.0).unwrap_or(120.0);
        let start =
            Timeline { playing: transport.playing && !bypass, tempo, pos_beats: transport.pos_beats(), sample_rate: transport.sample_rate };
        let at = |offset: u32| Timeline { pos_beats: start.pos_beats.map(|p| p + offset as f64 / samples_per_beat), ..start };

        // Split the block wherever a key changes the transpose, so each note starts with the
        // transpose of the moment it plays.
        let mut settings = self.settings();
        let mut from = 0;
        while let Some(event) = context.next_event() {
            let timing = event.timing().min(block_len);
            if thru {
                self.pass(event);
            }
            let key = match event {
                NoteEvent::NoteOn { key: Key::Number(note), .. } => Some((note, true)),
                NoteEvent::NoteOff { key: Key::Number(note), .. } => Some((note, false)),
                _ => None,
            };
            if let Some((note, on)) = key {
                if timing > from {
                    self.play(&at(from), from, timing - from, &settings, output);
                    from = timing;
                }
                if on {
                    self.press_key(note);
                } else {
                    self.release_key(note);
                }
                settings.transpose = self.transpose();
            }
        }
        if block_len > from || from == 0 {
            self.play(&at(from), from, block_len - from, &settings, output);
        }

        // All three lists are in time order: merge them. On the same sample, what came in goes first,
        // then the note line, then the rows.
        let mut thru_events = self.thru.iter().copied().peekable();
        let mut row_events = self.row_player.events().map(to_note_event).peekable();
        for event in self.sequencer.events().map(to_note_event) {
            let timing = event.timing();
            send_until(context, &mut thru_events, &mut row_events, timing);
            let _ = context.try_send_event(event);
        }
        send_until(context, &mut thru_events, &mut row_events, u32::MAX);

        let shared = &*self.shared;
        shared.playing.store(start.playing, Ordering::Relaxed);
        shared.transpose.store(settings.transpose, Ordering::Relaxed);
        let playheads = self.sequencer.playheads();
        shared.step.store(playheads.map_or(STOPPED, |(n, _)| n), Ordering::Relaxed);
        for (lane, head) in shared.playheads.iter().enumerate() {
            head.store(playheads.map_or(-1, |(_, heads)| heads[lane] as i32), Ordering::Relaxed);
        }
        if self.row_sampler.ringing() {
            // The host mustn't suspend the plugin in the middle of a sample.
            ProcessStatus::KeepAlive
        } else {
            ProcessStatus::Normal
        }
    }
}

impl ClapPlugin for StepSequencer {
    const CLAP_ID: &'static str = "com.hamelatoire.step-sequencer";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A MIDI step sequencer synced to the host, with per-lane lengths, chance and ratchets");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::NoteEffect, ClapFeature::Utility];
}

impl Vst3Plugin for StepSequencer {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireStSeq";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Instrument, Vst3SubCategory::Tools];
}

nice_export_clap!(StepSequencer);
nice_export_vst3!(StepSequencer);

#[cfg(test)]
mod tests;

#[cfg(test)]
conformance::conforms!(StepSequencer);
