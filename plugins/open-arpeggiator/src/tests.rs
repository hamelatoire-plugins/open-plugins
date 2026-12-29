//! The whole plugin on a simulated host: the exact sample of every event it sends.

use super::*;
use nice_plug::context::process::{SendEventError, Transport};
use nice_plug::context::PluginApi;
use nice_plug::params::InternalParamMut;
use std::collections::BTreeSet;

type Midi = NoteEvent<()>;

/// A sixteenth at 120 BPM and 48 kHz, in samples.
const STEP: usize = 6_000;

struct Context {
    transport: Transport,
    input: std::vec::IntoIter<Midi>,
    sent: Vec<Midi>,
}

impl ActivateContext<Arpeggiator> for Context {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Clap
    }
    fn execute(&self, _: ()) {}
    fn set_latency_samples(&self, _: u32) {}
    fn set_current_voice_capacity(&self, _: u32) {}
}

impl ProcessContext<Arpeggiator> for Context {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Clap
    }
    fn execute_background(&self, _: ()) {}
    fn execute_gui(&self, _: ()) {}
    fn transport(&self) -> &Transport {
        &self.transport
    }
    fn next_event(&mut self) -> Option<Midi> {
        self.input.next()
    }
    fn try_send_event(&mut self, event: Midi) -> Result<(), (Midi, SendEventError)> {
        self.sent.push(event);
        Ok(())
    }
    fn set_latency_samples(&self, _: u32) {}
    fn request_restart(&self) {}
    fn set_current_voice_capacity(&self, _: u32) {}
}

/// Plays a plugin and keeps every event it sends, with its sample.
struct Host {
    plugin: Arpeggiator,
    sample_rate: f32,
    tempo: f64,
    block: usize,
    playing: bool,
    /// The song position, in beats, at the next sample played.
    beat: f64,
    /// What to press and release: the sample, and the event with any timing.
    input: Vec<(usize, Midi)>,
    /// How many samples have been played.
    now: usize,
    sent: Vec<(usize, Midi)>,
    status: ProcessStatus,
}

impl Host {
    fn new() -> Self {
        Self {
            plugin: Arpeggiator::default(),
            sample_rate: 48_000.0,
            tempo: 120.0,
            block: 512,
            playing: true,
            beat: 0.0,
            input: Vec::new(),
            now: 0,
            sent: Vec::new(),
            status: ProcessStatus::Normal,
        }
    }

    fn blocks(mut self, block: usize) -> Self {
        self.block = block;
        self
    }

    fn set(&self, change: impl FnOnce(&ArpeggiatorParams)) {
        change(&self.plugin.params);
    }

    fn at(&mut self, sample: usize, event: Midi) {
        self.input.push((sample, event));
        self.input.sort_by_key(|(at, _)| *at);
    }

    /// Presses `keys` at `from` and releases them at `to`.
    fn hold(&mut self, keys: &[u8], from: usize, to: usize) {
        for &key in keys {
            self.at(from, on(key));
        }
        for &key in keys {
            self.at(to, note_off(0, 0, key));
        }
    }

    fn beats_per_sample(&self) -> f64 {
        self.tempo / (self.sample_rate as f64 * 60.0)
    }

    /// Plays up to the sample `end`.
    fn play_to(&mut self, end: usize) {
        while self.now < end {
            let len = self.block.min(end - self.now);
            let due = self.input.iter().take_while(|(at, _)| *at < self.now + len).count();
            let input: Vec<_> = self.input.drain(..due).map(|(at, event)| retimed(event, (at - self.now) as u32)).collect();
            let mut transport = Transport::new(self.sample_rate);
            transport.playing = self.playing;
            transport.tempo = Some(self.tempo);
            transport.pos_beats = Some(self.beat);
            let mut context = Context { transport, input: input.into_iter(), sent: Vec::with_capacity(4096) };

            // Not zeros, so that a block the plugin doesn't fill shows.
            let (mut left, mut right) = (vec![1.0; len], vec![1.0; len]);
            let mut buffer = Buffer::default();
            // SAFETY: both slices have `len` samples and outlive the buffer.
            unsafe { buffer.set_slices(len, |slices| slices.extend([&mut left[..], &mut right[..]])) };
            let mut aux = AuxiliaryBuffers { inputs: &mut [], outputs: &mut [] };
            self.status = nice_assert_no_alloc::assert_no_alloc(|| self.plugin.process(&mut buffer, &mut aux, &mut context));
            assert!(left.iter().chain(&right).all(|x| *x == 0.0), "the output isn't silent");

            assert!(context.sent.iter().all(|e| (e.timing() as usize) < len), "an event outside its block");
            assert!(context.sent.windows(2).all(|w| w[0].timing() <= w[1].timing()), "events out of order at {}", self.now);
            self.sent.extend(context.sent.into_iter().map(|e| (self.now + e.timing() as usize, retimed(e, 0))));
            self.now += len;
            if self.playing {
                self.beat += len as f64 * self.beats_per_sample();
            }
        }
    }

    fn ons(&self) -> Vec<(usize, u8)> {
        self.sent.iter().filter(|(_, e)| matches!(e, Midi::NoteOn { .. })).map(|(at, e)| (*at, key_of(e))).collect()
    }

    fn offs(&self) -> Vec<(usize, u8)> {
        self.sent.iter().filter(|(_, e)| matches!(e, Midi::NoteOff { .. })).map(|(at, e)| (*at, key_of(e))).collect()
    }

    /// The channels and keys left sounding. No note may start twice, or end without sounding.
    fn sounding(&self) -> BTreeSet<(u8, u8)> {
        let mut sounding = BTreeSet::new();
        for (at, event) in &self.sent {
            let note = |e: &Midi| (e.channel().and_then(|c| c.number()).unwrap(), key_of(e));
            match event {
                Midi::NoteOn { .. } => assert!(sounding.insert(note(event)), "{event:?} started twice at {at}"),
                Midi::NoteOff { .. } => assert!(sounding.remove(&note(event)), "{event:?} was silent at {at}"),
                _ => {}
            }
        }
        sounding
    }
}

fn key_of(event: &Midi) -> u8 {
    match event {
        Midi::NoteOn { key, .. } | Midi::NoteOff { key, .. } => key.number().unwrap(),
        other => panic!("{other:?}"),
    }
}

fn on(key: u8) -> Midi {
    Midi::NoteOn { timing: 0, voice_id: VoiceID::Wildcard, channel: Channel::Number(0), key: Key::Number(key), velocity: 0.8 }
}

fn retimed(mut event: Midi, to: u32) -> Midi {
    match &mut event {
        Midi::NoteOn { timing, .. }
        | Midi::NoteOff { timing, .. }
        | Midi::PolyPressure { timing, .. }
        | Midi::MidiCC { timing, .. }
        | Midi::MidiPitchBend { timing, .. } => *timing = to,
        other => panic!("{other:?}"),
    }
    event
}

fn set<P: InternalParamMut>(param: &P, value: P::Plain) {
    // SAFETY: nothing else uses the parameters while a test sets one.
    unsafe { param._internal_set_plain_value(value) };
}

#[test]
fn notes_land_on_the_exact_sample_at_any_tempo_rate_and_block_size() {
    for sample_rate in [44_100.0, 48_000.0, 96_000.0] {
        for (tempo, rate) in
            [(60.0, Rate::Sixteenth), (97.3, Rate::EighthTriplet), (120.0, Rate::SixteenthDotted), (174.0, Rate::ThirtySecondTriplet)]
        {
            let mut before: Option<Vec<(usize, Midi)>> = None;
            for block in [1, 37, 512, 4096] {
                let mut host = Host::new().blocks(block);
                (host.sample_rate, host.tempo) = (sample_rate, tempo);
                host.set(|p| set(&p.rate, rate));
                let total = sample_rate as usize * 2;
                host.hold(&[60, 64, 67], 0, total - 1);
                host.play_to(total);

                let samples_per_step = rate.beats() * sample_rate as f64 * 60.0 / tempo;
                let at = |step: f64| (step * samples_per_step - 1e-6).ceil() as usize;
                let expected: Vec<_> =
                    (0..).map(|n| (at(n as f64), [60, 64, 67][n % 3])).take_while(|(sample, _)| *sample < total - 1).collect();
                let name = format!("{sample_rate} Hz, {tempo} BPM, {rate:?}, blocks of {block}");
                assert_eq!(host.ons(), expected, "{name}");
                // The gate is half a step. The last note may be cut short by the release.
                let ends: Vec<_> = expected.iter().enumerate().map(|(n, (_, key))| (at(n as f64 + 0.5).min(total - 1), *key)).collect();
                assert_eq!(host.offs(), ends, "{name}");
                assert!(host.sounding().is_empty(), "{name}");
                if let Some(before) = &before {
                    assert_eq!(&host.sent, before, "{name} differs from another block size");
                }
                before = Some(host.sent);
            }
        }
    }
}

#[test]
fn a_full_gate_ends_each_note_on_the_sample_the_next_one_starts() {
    let mut host = Host::new();
    host.set(|p| set(&p.gate, 1.0));
    // One key, so the same note comes back every step.
    host.hold(&[60], 0, 4 * STEP);
    host.play_to(5 * STEP);
    assert_eq!(host.ons(), [0, 1, 2, 3].map(|n| (n * STEP, 60)));
    assert_eq!(host.offs(), [1, 2, 3, 4].map(|n| (n * STEP, 60)));
    assert!(host.sounding().is_empty());
}

#[test]
fn every_chord_starts_the_pattern_on_the_next_step() {
    for block in [64, 512, 4096] {
        let mut host = Host::new().blocks(block);
        // The first chord is played a little after a step, and waits for the next one.
        host.hold(&[60, 64, 67], 100, 5 * STEP);
        // The second starts exactly on a step, on the sample the first one ends.
        host.hold(&[62, 65, 69], 5 * STEP, 8 * STEP);
        host.play_to(9 * STEP);
        let expected = [(1, 60), (2, 64), (3, 67), (4, 60), (5, 62), (6, 65), (7, 69)];
        assert_eq!(host.ons(), expected.map(|(n, key)| (n * STEP, key)), "blocks of {block}");
        assert!(host.sounding().is_empty());
    }
}

#[test]
fn releasing_the_last_key_ends_the_note_on_that_sample() {
    let mut host = Host::new();
    host.hold(&[60, 64], 0, 1_234);
    host.play_to(STEP);
    assert_eq!(host.ons(), [(0, 60)]);
    assert_eq!(host.offs(), [(1_234, 60)]);
    assert_eq!(host.status, ProcessStatus::Normal);
}

#[test]
fn the_host_may_not_sleep_while_a_key_is_held() {
    let mut host = Host::new();
    host.hold(&[60], 0, STEP);
    host.play_to(STEP / 2 + 1_000);
    assert_eq!(host.status, ProcessStatus::KeepAlive, "between two notes");
}

#[test]
fn a_loop_ends_the_note_and_plays_every_pass_the_same() {
    for block in [100, 512, 1_024] {
        let mut host = Host::new().blocks(block);
        host.set(|p| set(&p.gate, 1.0));
        host.hold(&[60, 64, 67], 0, usize::MAX);
        // One beat, from 4 to 5: four steps, which isn't a whole number of times round three keys.
        for pass in 1..=3 {
            host.beat = 4.0;
            host.play_to(pass * 4 * STEP);
        }
        let expected: Vec<_> = (0..12).map(|n| (n * STEP, [60, 64, 67, 60][n % 4])).collect();
        assert_eq!(host.ons(), expected, "blocks of {block}");
        assert_eq!(host.offs(), expected[..11].iter().map(|(at, key)| (at + STEP, *key)).collect::<Vec<_>>());
        assert_eq!(host.sounding().len(), 1);
    }
}

#[test]
fn a_loop_that_ends_inside_a_note_cuts_it_there() {
    let mut host = Host::new();
    host.set(|p| set(&p.gate, 1.0));
    host.hold(&[60, 64], 0, usize::MAX);
    host.play_to(STEP + 500);
    host.beat = 0.1;
    host.play_to(3 * STEP);
    // Beat 0.1 is 2400 samples in, so the next step is 3600 samples later.
    assert_eq!(host.ons(), [(0, 60), (STEP, 64), (STEP + 4_100, 60), (2 * STEP + 4_100, 64)]);
    assert_eq!(host.offs()[..2], [(STEP, 60), (STEP + 500, 64)]);
}

#[test]
fn a_tempo_change_moves_the_steps_without_restarting_the_pattern() {
    let mut host = Host::new();
    host.hold(&[60, 64, 67], 0, usize::MAX);
    host.play_to(STEP + 1_024);
    // The host was already speeding up inside the last block, so it's a little ahead.
    host.tempo = 150.0;
    host.beat += 0.004;
    host.play_to(4 * STEP);
    let keys: Vec<_> = host.ons().iter().map(|(_, key)| *key).collect();
    assert_eq!(keys, [60, 64, 67, 60, 64]);
    let steps: Vec<_> = host.ons()[2..].windows(2).map(|w| w[1].0 - w[0].0).collect();
    assert_eq!(steps, [4_800; 2], "a sixteenth at 150 BPM");
    host.sounding();
}

#[test]
fn nothing_hangs_after_a_stop_a_bypass_a_reset_or_new_settings() {
    type Change = fn(&mut Host);
    let at_once: [(&str, Change); 3] = [
        ("a stop", |host| host.playing = false),
        ("a bypass", |host| host.set(|p| set(&p.bypass, true))),
        ("a reset", |host| host.plugin.reset()),
    ];
    let later: [(&str, Change); 7] = [
        ("a slower rate", |host| host.set(|p| set(&p.rate, Rate::QuarterDotted))),
        ("a faster rate", |host| host.set(|p| set(&p.rate, Rate::ThirtySecondTriplet))),
        ("another direction", |host| host.set(|p| set(&p.direction, Direction::Random))),
        ("more octaves", |host| host.set(|p| set(&p.octaves, 4))),
        ("a shorter gate", |host| host.set(|p| set(&p.gate, 0.05))),
        ("another seed", |host| host.set(|p| set(&p.seed, 9))),
        ("a jump", |host| host.beat = 100.3),
    ];
    for (n, (name, change)) in at_once.into_iter().chain(later).enumerate() {
        let mut host = Host::new();
        host.set(|p| set(&p.gate, 1.0));
        host.hold(&[60, 64, 67], 0, 100 * STEP);
        host.play_to(10 * STEP + 1_000);
        assert_eq!(host.sounding().len(), 1, "nothing was sounding before {name}");
        change(&mut host);
        host.play_to(20 * STEP);
        if n < 3 {
            assert_eq!(host.offs().last().unwrap().0, 10 * STEP + 1_000, "{name} didn't end the note at once");
            assert_eq!(host.ons().len(), 11, "{name} didn't stop the notes");
        } else {
            assert!(host.ons().len() > 11, "{name} stopped the notes");
        }
        // One note at a time, whatever changed.
        assert!(host.sounding().len() <= 1, "after {name}");
        host.play_to(101 * STEP);
        assert!(host.sounding().is_empty(), "hanging after {name}: {:?}", host.sounding());
    }
}

#[test]
fn a_change_of_rate_moves_to_the_new_grid() {
    let mut host = Host::new();
    host.hold(&[60, 64, 67], 0, usize::MAX);
    host.play_to(STEP + 1_024);
    host.set(|p| set(&p.rate, Rate::Eighth));
    host.play_to(6 * STEP + 1);
    assert_eq!(host.ons(), [(0, 60), (STEP, 64), (2 * STEP, 67), (4 * STEP, 60), (6 * STEP, 64)]);
}

#[test]
fn it_is_silent_while_the_host_is_stopped() {
    let mut host = Host::new();
    host.playing = false;
    host.hold(&[60, 64], 0, usize::MAX);
    host.play_to(4 * STEP);
    assert!(host.sent.is_empty());
    // Playing with the keys down starts the pattern.
    host.playing = true;
    host.play_to(6 * STEP);
    assert_eq!(host.ons(), [(4 * STEP, 60), (5 * STEP, 64)]);
}

#[test]
fn a_bypass_passes_the_keys_on_and_the_arpeggio_takes_over_after_it() {
    let mut host = Host::new();
    host.set(|p| set(&p.bypass, true));
    host.hold(&[60, 64], 1_000, 4 * STEP);
    host.play_to(STEP);
    assert_eq!(host.ons(), [(1_000, 60), (1_000, 64)]);
    assert!(host.offs().is_empty());
    host.set(|p| set(&p.bypass, false));
    host.play_to(5 * STEP);
    // The passed notes end where the bypass does.
    assert_eq!(host.offs()[..2], [(STEP, 60), (STEP, 64)]);
    assert_eq!(host.ons()[2..], [(STEP, 60), (2 * STEP, 64), (3 * STEP, 60)]);
    assert!(host.sounding().is_empty());
}

#[test]
fn controllers_go_through_and_the_held_keys_do_not() {
    let mut host = Host::new();
    let bend = Midi::MidiPitchBend { timing: 0, channel: 0, value: 0.75 };
    let pedal = Midi::MidiCC { timing: 0, channel: 0, cc: 1, value: 0.5 };
    let pressure =
        Midi::PolyPressure { timing: 0, voice_id: VoiceID::Wildcard, channel: Channel::Number(0), key: Key::Number(60), pressure: 0.5 };
    host.hold(&[60], 10, 5_000);
    for (sample, event) in [(20, bend), (700, pedal), (800, pressure)] {
        host.at(sample, event);
    }
    host.play_to(STEP);
    assert_eq!(host.sent, [(20, bend), (700, pedal)]);
}

#[test]
fn all_notes_off_releases_every_key() {
    let mut host = Host::new();
    host.hold(&[60, 64], 0, usize::MAX);
    host.at(2 * STEP + 10, Midi::MidiCC { timing: 0, channel: 0, cc: control_change::ALL_NOTES_OFF, value: 0.0 });
    host.play_to(6 * STEP);
    assert_eq!(host.ons().len(), 3);
    assert!(host.sounding().is_empty());
}

#[test]
fn notes_keep_their_key_velocity_and_channel() {
    let mut host = Host::new();
    let (channel, key) = (Channel::Number(4), Key::Number(50));
    let pressed = Midi::NoteOn { timing: 0, voice_id: VoiceID::ID(7), channel, key, velocity: 0.3 };
    host.at(0, pressed);
    host.play_to(10);
    assert_eq!(host.sent, [(0, Midi::NoteOn { timing: 0, voice_id: VoiceID::Wildcard, channel, key, velocity: 0.3 })]);
}
