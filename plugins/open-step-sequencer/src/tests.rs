//! The whole plugin on a simulated host: what it sends with and without rows.

use super::*;
use crate::pattern::{Lane, MAX_STEPS};
use crate::rows::RowLane;
use nice_plug::context::process::{SendEventError, Transport};
use nice_plug::context::PluginApi;
use nice_plug::params::InternalParamMut;
use std::collections::BTreeSet;

const BLOCK: usize = 512;
/// The block in which something happens, such as a stop. A step starts every 6000 samples, so all
/// the notes are sounding.
const THEN: usize = 47;

struct Host {
    transport: Transport,
    input: Vec<NoteEvent<()>>,
    sent: Vec<NoteEvent<()>>,
}

impl ProcessContext<StepSequencer> for Host {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Clap
    }
    fn execute_background(&self, _: ()) {}
    fn execute_gui(&self, _: ()) {}
    fn transport(&self) -> &Transport {
        &self.transport
    }
    fn next_event(&mut self) -> Option<NoteEvent<()>> {
        self.input.pop()
    }
    fn try_send_event(&mut self, event: NoteEvent<()>) -> Result<(), (NoteEvent<()>, SendEventError)> {
        self.sent.push(event);
        Ok(())
    }
    fn set_latency_samples(&self, _: u32) {}
    fn request_restart(&self) {}
    fn set_current_voice_capacity(&self, _: u32) {}
}

/// Every step of the note line on, in two patterns.
fn plugin() -> StepSequencer {
    let plugin = StepSequencer::default();
    let mut pattern = PatternData::default();
    for step in 0..MAX_STEPS {
        pattern.set(Lane::On, step, 1);
        pattern.set(Lane::Ratchet, step, 1 + step as u8 % 3);
        pattern.set(Lane::Probability, step, 80);
        pattern.set(Lane::Pitch, step, pattern::pitch_to_raw(step as i32 % 12));
    }
    for index in 0..2 {
        plugin.params.bank.store(index, &pattern);
    }
    plugin
}

/// Three rows with every step on, in both patterns.
fn add_rows(plugin: &StepSequencer) {
    for _ in 0..3 {
        let row = plugin.params.rows.add().unwrap();
        for step in 0..MAX_STEPS {
            for index in 0..2 {
                plugin.params.rows.set_step(index, row, RowLane::On, step, 1);
            }
        }
    }
}

/// Plays blocks at 120 BPM and returns every event with its sample. `each` runs before each block.
fn play(
    plugin: &mut StepSequencer,
    blocks: usize,
    mut each: impl FnMut(usize, &mut StepSequencer, &mut Host),
) -> Vec<(usize, NoteEvent<()>)> {
    let mut transport = Transport::new(48_000.0);
    transport.playing = true;
    transport.tempo = Some(120.0);
    let mut host = Host { transport, input: Vec::with_capacity(8), sent: Vec::with_capacity(8192) };
    let mut events = Vec::new();
    for block in 0..blocks {
        host.transport.pos_beats = Some((block * BLOCK) as f64 / 24_000.0);
        each(block, plugin, &mut host);
        let (mut left, mut right) = ([1.0; BLOCK], [1.0; BLOCK]);
        let mut buffer = Buffer::default();
        // SAFETY: both slices have `BLOCK` samples and outlive the buffer.
        unsafe {
            buffer.set_slices(BLOCK, |slices| {
                slices.push(&mut left);
                slices.push(&mut right);
            })
        };
        let mut aux = AuxiliaryBuffers { inputs: &mut [], outputs: &mut [] };
        nice_assert_no_alloc::assert_no_alloc(|| {
            plugin.process(&mut buffer, &mut aux, &mut host);
        });
        assert!(left.iter().chain(&right).all(|x| *x == 0.0), "the output isn't silent");
        assert!(host.sent.windows(2).all(|w| w[0].timing() <= w[1].timing()), "events out of order in block {block}");
        events.extend(host.sent.drain(..).map(|event| (block * BLOCK + event.timing() as usize, event)));
    }
    events
}

fn channel(event: &NoteEvent<()>) -> u8 {
    match event {
        NoteEvent::NoteOn { channel, .. } | NoteEvent::NoteOff { channel, .. } => channel.number().unwrap(),
        other => panic!("{other:?}"),
    }
}

fn on_channel(events: &[(usize, NoteEvent<()>)], wanted: u8) -> Vec<(usize, NoteEvent<()>)> {
    events.iter().copied().filter(|(_, event)| channel(event) == wanted).collect()
}

/// The channels and keys still sounding after `events`.
fn sounding(events: &[(usize, NoteEvent<()>)]) -> BTreeSet<(u8, u8)> {
    let mut sounding = BTreeSet::new();
    for (sample, event) in events {
        match event {
            NoteEvent::NoteOn { key, .. } => {
                assert!(sounding.insert((channel(event), key.number().unwrap())), "{event:?} started twice at {sample}");
            }
            NoteEvent::NoteOff { key, .. } => {
                assert!(sounding.remove(&(channel(event), key.number().unwrap())), "{event:?} was silent at {sample}");
            }
            _ => {}
        }
    }
    sounding
}

#[test]
fn the_note_line_sends_the_same_midi_with_and_without_rows() {
    let run = |with_rows: bool| {
        let mut plugin = plugin();
        if with_rows {
            add_rows(&plugin);
        }
        // SAFETY: nothing else uses the parameters here, or below.
        unsafe { plugin.params.transpose._internal_set_plain_value(true) };
        play(&mut plugin, 1000, |block, _, host| {
            // A key that splits the block and transposes the note line, and a loop.
            if block == 100 {
                host.input.push(NoteEvent::NoteOn {
                    timing: 200,
                    voice_id: VoiceID::Wildcard,
                    channel: Channel::Number(2),
                    key: Key::Number(64),
                    velocity: 0.5,
                });
            }
            if block >= 500 {
                host.transport.pos_beats = host.transport.pos_beats.map(|beat| beat - 10.0);
            }
        })
    };
    let (without, with) = (run(false), run(true));
    assert!(on_channel(&without, 9).is_empty(), "MIDI from rows that don't exist");
    assert!(on_channel(&with, 9).len() > 300);
    let others: Vec<_> = with.into_iter().filter(|(_, event)| channel(event) != 9).collect();
    assert_eq!(others, without);
}

#[test]
fn nothing_hangs_after_a_stop_a_bypass_a_reset_or_a_new_pattern() {
    type Change = fn(&mut StepSequencer, &mut Host);
    let changes: [(&str, Change); 4] = [
        ("a stop", |_, host| host.transport.playing = false),
        ("a bypass", |plugin, _| unsafe {
            plugin.params.bypass._internal_set_plain_value(true);
        }),
        ("a reset", |plugin, _| plugin.reset()),
        ("a new pattern", |plugin, _| unsafe {
            plugin.params.pattern._internal_set_plain_value(2);
        }),
    ];
    for (name, change) in changes {
        let mut plugin = plugin();
        add_rows(&plugin);
        let events = play(&mut plugin, THEN + 1, |block, plugin, host| {
            if block == THEN {
                change(plugin, host);
            }
        });
        let before: Vec<_> = events.iter().copied().filter(|(sample, _)| *sample < THEN * BLOCK).collect();
        assert!(sounding(&before).iter().filter(|(channel, _)| *channel == 9).count() == 3, "no rows sounding before {name}");
        assert!(sounding(&events).is_empty(), "hanging after {name}: {:?}", sounding(&events));
        let released = events.iter().filter(|(sample, e)| *sample == THEN * BLOCK && matches!(e, NoteEvent::NoteOff { .. }));
        assert!(released.count() >= 3, "not released at once by {name}");
    }
}
