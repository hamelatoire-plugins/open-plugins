//! The whole plugin on a simulated host: the exact sample of every event it sends.

use super::*;
use nice_plug::context::PluginApi;
use nice_plug::midi::VoiceID;
use nice_plug::params::InternalParamMut;

const SR: f64 = 48_000.0;
/// 120 BPM.
const SAMPLES_PER_BEAT: usize = 24_000;
/// The parameters' maxima, in samples.
const MOST_LATE: usize = 2_400;
const MOST_LONGER: usize = 4_800;

struct Context {
    transport: Transport,
    input: std::vec::IntoIter<Midi>,
    sent: Vec<Midi>,
    /// How many more events the host takes.
    room: usize,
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
    fn next_event(&mut self) -> Option<Midi> {
        self.input.next()
    }
    fn try_send_event(&mut self, event: Midi) -> Result<(), (Midi, SendEventError)> {
        if self.room == 0 {
            return Err((event, SendEventError::HostBufferFull));
        }
        self.room -= 1;
        self.sent.push(event);
        Ok(())
    }
    fn set_latency_samples(&self, _: u32) {}
    fn request_restart(&self) {}
    fn set_current_voice_capacity(&self, _: u32) {}
}

/// Plays a plugin and keeps every event it sends, with its sample.
struct Host {
    plugin: MidiHumanizer,
    block: usize,
    playing: bool,
    /// The song position, in samples, at the next sample played.
    song: usize,
    /// The loop, in samples of the song, and whether the plugin is told of it.
    looping: Option<(usize, usize)>,
    tells_loop: bool,
    /// The sample to send each event on, and the event with any timing.
    input: Vec<(usize, Midi)>,
    now: usize,
    sent: Vec<(usize, Midi)>,
    room: usize,
    status: ProcessStatus,
}

impl Host {
    /// A host with every amount at its most, so anything that can go wrong does.
    fn new(block: usize) -> Self {
        let host = Self {
            plugin: MidiHumanizer::default(),
            block,
            playing: true,
            song: 0,
            looping: None,
            tells_loop: true,
            input: Vec::new(),
            now: 0,
            sent: Vec::new(),
            room: usize::MAX,
            status: ProcessStatus::Normal,
        };
        host.amounts(MAX_TIMING_MS, MAX_LENGTH_MS);
        host
    }

    fn amounts(&self, timing: f32, length: f32) {
        set(&self.plugin.params.timing, timing);
        set(&self.plugin.params.length, length);
    }

    fn at(&mut self, sample: usize, event: Midi) {
        self.input.push((sample, event));
        self.input.sort_by_key(|(at, _)| *at);
    }

    fn note(&mut self, key: u8, from: usize, to: usize) {
        self.at(from, on(key));
        self.at(to, off(key));
    }

    /// Plays up to the sample `end`. The loop goes round inside a block, as some hosts do it.
    fn play_to(&mut self, end: usize) {
        while self.now < end {
            let len = self.block.min(end - self.now);
            let due = self.input.iter().take_while(|(at, _)| *at < self.now + len).count();
            let input: Vec<_> = self.input.drain(..due).map(|(at, event)| retimed(event, (at - self.now) as u32)).collect();
            let beats = |samples: usize| samples as f64 / SAMPLES_PER_BEAT as f64;
            let mut transport = Transport::new(SR as f32);
            transport.playing = self.playing;
            transport.tempo = Some(120.0);
            transport.pos_beats = Some(beats(self.song));
            transport.loop_range_beats = self.looping.filter(|_| self.tells_loop).map(|(a, b)| (beats(a), beats(b)));
            let mut context = Context { transport, input: input.into_iter(), sent: Vec::with_capacity(4_096), room: self.room };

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
                self.song += len;
                if let Some((start, end)) = self.looping.filter(|(_, end)| self.song >= *end) {
                    self.song = start + (self.song - end) % (end - start);
                }
            }
        }
    }

    /// Each note of `key` sent: when it starts, when it ends and its velocity. Every note has to have
    /// ended, and none can start twice or end without having started.
    fn notes(&self, key: u8) -> Vec<(usize, usize, f32)> {
        let (mut notes, mut started) = (Vec::new(), None);
        for (at, event) in &self.sent {
            match *event {
                Midi::NoteOn { key: Key::Number(k), velocity, .. } if k == key => {
                    assert!(started.replace((*at, velocity)).is_none(), "key {key} started twice at {at}");
                }
                Midi::NoteOff { key: Key::Number(k), .. } if k == key => {
                    let (from, velocity) = started.take().unwrap_or_else(|| panic!("key {key} ended twice at {at}"));
                    notes.push((from, *at, velocity));
                }
                _ => {}
            }
        }
        assert_eq!(started, None, "key {key} hangs");
        notes
    }
}

fn on(key: u8) -> Midi {
    Midi::NoteOn { timing: 0, voice_id: VoiceID::Wildcard, channel: Channel::Number(0), key: Key::Number(key), velocity: 0.6 }
}

fn off(key: u8) -> Midi {
    Midi::NoteOff { timing: 0, voice_id: VoiceID::Wildcard, channel: Channel::Number(0), key: Key::Number(key), velocity: 0.0 }
}

fn cc(cc: u8) -> Midi {
    Midi::MidiCC { timing: 0, channel: 0, cc, value: 0.0 }
}

fn retimed(mut event: Midi, to: u32) -> Midi {
    match &mut event {
        Midi::MidiCC { timing, .. } => *timing = to,
        other => *other = queue::with_timing(*other, to),
    }
    event
}

fn set<P: InternalParamMut>(param: &P, value: P::Plain) {
    // SAFETY: nothing else uses the parameters while a test sets one.
    unsafe { param._internal_set_plain_value(value) };
}

/// A busy part: chords, repeated keys that touch, and notes far shorter than the delays.
fn busy_part(host: &mut Host) -> usize {
    let mut random = 7u32;
    let mut at = 0;
    for _ in 0..300 {
        random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let length = 1 + (random >> 8) as usize % 3_000;
        for key in [40, 47, 52 + (random >> 28) as u8 % 3] {
            host.note(key, at, at + length);
        }
        // A third of them touch the next one.
        at += length + if random.is_multiple_of(3) { 0 } else { (random >> 12) as usize % 2_000 };
    }
    at + MOST_LATE + MOST_LONGER + 1
}

#[test]
fn every_note_is_late_and_longer_by_what_its_hash_says() {
    let mut host = Host::new(512);
    let (step, length) = (12_000, 3_000);
    for n in 0..16 {
        host.note(40, n * step, n * step + length);
    }
    host.play_to(17 * step);
    let notes = host.notes(40);
    assert_eq!(notes.len(), 16);
    for (n, (from, to, _)) in notes.iter().enumerate() {
        let samples = |purpose, most: usize| (amount(1, 40, n as u32, purpose) * most as f32).round() as usize;
        let late = samples(PURPOSE_TIMING, MOST_LATE);
        assert_eq!(*from, n * step + late, "note {n}'s start");
        assert_eq!(*to, n * step + length + late + samples(PURPOSE_LENGTH, MOST_LONGER), "note {n}'s end");
    }
}

#[test]
fn the_block_size_changes_nothing() {
    let sent = [1, 37, 512, 4_096].map(|block| {
        let mut host = Host::new(block);
        let end = busy_part(&mut host);
        // Through a loop that doesn't fall on a block's edge, and a controller among the notes.
        host.looping = Some((10_000, 100_001));
        host.at(5_000, cc(1));
        host.play_to(end);
        host.sent
    });
    for other in &sent[1..] {
        assert!(other == &sent[0], "another block size sends other events");
    }
}

#[test]
fn no_note_is_lost_hangs_or_ends_before_it_starts() {
    let mut host = Host::new(256);
    let end = busy_part(&mut host);
    let played = host.input.clone();
    host.play_to(end);
    for key in [40, 47, 52, 53, 54] {
        let pressed: Vec<_> = played.iter().filter(|(_, e)| *e == on(key)).map(|(at, _)| *at).collect();
        let released: Vec<_> = played.iter().filter(|(_, e)| *e == off(key)).map(|(at, _)| *at).collect();
        let notes = host.notes(key);
        assert_eq!(notes.len(), pressed.len(), "key {key}");
        for ((from, to, _), (press, release)) in notes.iter().zip(pressed.iter().zip(&released)) {
            assert!((*press..=press + MOST_LATE).contains(from), "a note played at {press} starts at {from}");
            assert!(to - from >= release - press, "a note of {} samples lasts {}", release - press, to - from);
            assert!(*to <= release + MOST_LATE + MOST_LONGER, "a note released at {release} ends at {to}");
        }
    }
    assert_eq!(host.status, ProcessStatus::Normal, "the host can't suspend the plugin");
}

#[test]
fn a_lengthened_note_ends_where_the_next_one_on_its_key_starts() {
    let mut host = Host::new(64);
    host.amounts(0.0, MAX_LENGTH_MS);
    for n in 0..20 {
        host.note(40, n * 1_000, (n + 1) * 1_000 - 1);
    }
    host.play_to(40_000);
    let notes = host.notes(40);
    assert_eq!(notes.len(), 20);
    let cut = notes.windows(2).filter(|pair| pair[0].1 == pair[1].0).count();
    assert!(notes.windows(2).all(|pair| pair[0].1 <= pair[1].0));
    assert!(cut > 10, "only {cut} notes reached the next one");
}

#[test]
fn a_stop_sends_what_is_waiting_and_delays_no_release() {
    for block in [64, 512] {
        let mut host = Host::new(block);
        // One note waiting to start, one held, and one waiting to end.
        host.note(60, 0, 9_000);
        host.at(3_000, on(62));
        host.at(9_215, on(64));
        host.play_to(9_216);
        host.playing = false;
        // The host ends the notes it was holding.
        host.at(9_216, off(62));
        host.at(9_216, off(64));
        host.play_to(9_217);
        for key in [60, 62, 64] {
            let notes = host.notes(key);
            assert_eq!(notes.len(), 1, "key {key}");
            assert!(notes[0].1 <= 9_216, "key {key} ends after the stop");
        }
        assert_eq!(host.status, ProcessStatus::Normal);
    }
}

#[test]
fn a_bypass_sends_what_is_waiting_and_then_changes_nothing() {
    let mut host = Host::new(128);
    host.note(60, 0, 20_000);
    host.at(9_999, on(64));
    host.play_to(10_000);
    set(&host.plugin.params.bypass, true);
    host.at(11_000, off(64));
    host.note(67, 12_000, 13_000);
    host.play_to(15_000);
    assert_eq!(host.notes(64), [(10_000, 11_000, host.notes(64)[0].2)]);
    assert_eq!(host.notes(67), [(12_000, 13_000, 0.6)]);
    // A note held right through the bypass ends when it's released.
    set(&host.plugin.params.bypass, false);
    host.play_to(30_000);
    assert_eq!(host.notes(60)[0].1, 20_000);
}

#[test]
fn a_loop_loses_no_note_and_plays_the_same_each_time_round() {
    // The loop's end is inside a block of either size.
    let (start, end) = (24_000, 72_001);
    let length = end - start;
    for (block, tells_loop) in [(480, true), (4_096, true), (1, false)] {
        let mut host = Host::new(block);
        (host.looping, host.tells_loop, host.song) = (Some((start, end)), tells_loop, start);
        for round in 0..4 {
            for step in 0..8 {
                // The last note is held up to the loop's end.
                let to = if step == 7 { length } else { step * 6_000 + 3_000 };
                host.note(40, round * length + step * 6_000, round * length + to);
            }
        }
        host.play_to(4 * length + MOST_LATE + MOST_LONGER);
        let notes = host.notes(40);
        assert_eq!(notes.len(), 32, "blocks of {block}");
        for round in 1..4 {
            for step in 0..8 {
                let ((from, _, velocity), first) = (notes[round * 8 + step], notes[step]);
                // The first note can wait for the end of the last one, from the round before.
                let late_start = step == 0 && from >= first.0 + round * length;
                assert!(from == first.0 + round * length || late_start, "blocks of {block}, round {round}, note {step}");
                assert_eq!(velocity, first.2, "blocks of {block}, round {round}, note {step}");
            }
        }
    }
}

#[test]
fn a_second_playback_gives_the_same_notes() {
    let mut host = Host::new(512);
    for (round, song) in [(0, 0), (1, 0), (2, 96_000)] {
        let base = round * 102_400;
        (host.playing, host.song) = (true, song);
        for n in 0..8 {
            host.note(40, base + n * 12_000, base + n * 12_000 + 3_000);
        }
        host.play_to(base + 101_888);
        host.playing = false;
        host.play_to(base + 102_400);
    }
    let notes = host.notes(40);
    let round = |r: usize| notes[r * 8..][..8].iter().map(|(a, b, v)| (a - r * 102_400, b - r * 102_400, *v)).collect::<Vec<_>>();
    assert_eq!(round(0), round(1));
    let (first, _, velocity) = round(0)[0];
    assert!(round(0)[1..].iter().any(|n| n.2 != velocity && n.0 % 12_000 != first % 12_000), "nothing was humanized");
}

#[test]
fn going_on_into_the_next_bars_is_not_a_loop() {
    let mut host = Host::new(512);
    for n in 0..16 {
        host.note(40, n * 12_000, n * 12_000 + 3_000);
    }
    host.play_to(200_000);
    let velocities: Vec<_> = host.notes(40).iter().map(|n| n.2).collect();
    assert_ne!(velocities[..8], velocities[8..]);
}

#[test]
fn a_reset_ends_the_waiting_notes_and_starts_none() {
    let mut host = Host::new(64);
    host.note(60, 0, 6_399);
    host.at(6_399, on(64));
    host.play_to(6_400);
    host.plugin.reset();
    host.play_to(20_000);
    assert_eq!(host.notes(60)[0].1, 6_400);
    assert_eq!(host.notes(64), []);
}

#[test]
fn all_notes_off_leaves_nothing_waiting() {
    let mut host = Host::new(64);
    host.at(0, on(60));
    host.at(9_000, on(64));
    host.at(9_001, cc(control_change::ALL_NOTES_OFF));
    host.play_to(20_000);
    let last = host.sent.last().map(|(at, event)| (*at, *event));
    assert_eq!(last, Some((9_001, cc(control_change::ALL_NOTES_OFF))), "a note came after it");
    assert_eq!(host.sent.len(), 3);
}

#[test]
fn a_note_on_at_velocity_0_is_a_release() {
    let mut host = Host::new(64);
    let release = Midi::NoteOn { timing: 0, voice_id: VoiceID::Wildcard, channel: Channel::Number(0), key: Key::Number(60), velocity: 0.0 };
    host.at(0, on(60));
    host.at(6_000, release);
    host.play_to(20_000);
    assert_eq!(host.sent.len(), 2);
    assert_eq!(host.sent[1].1, release, "it was changed");
}

#[test]
fn a_notes_pressure_is_as_late_as_the_note() {
    let pressure =
        Midi::PolyPressure { timing: 0, voice_id: VoiceID::Wildcard, channel: Channel::Number(0), key: Key::Number(60), pressure: 0.5 };
    let mut host = Host::new(64);
    host.note(60, 0, 6_000);
    host.at(100, pressure);
    host.play_to(20_000);
    let start = host.notes(60)[0].0;
    assert!(start > 0);
    assert!(host.sent.contains(&(start + 100, pressure)));
}

#[test]
fn with_every_amount_at_0_nothing_changes() {
    let mut host = Host::new(100);
    host.amounts(0.0, 0.0);
    set(&host.plugin.params.velocity, 0.0);
    let end = busy_part(&mut host);
    host.at(5_000, cc(1));
    let played = host.input.clone();
    host.play_to(end);
    assert!(host.sent == played);
}

#[test]
fn a_full_queue_sends_early_and_loses_nothing() {
    let mut host = Host::new(4_096);
    // Every key of every channel at once, twice as many notes as the queue holds.
    let channels = |event: Midi, channel: u8| match event {
        Midi::NoteOn { timing, voice_id, key, velocity, .. } => {
            Midi::NoteOn { timing, voice_id, channel: Channel::Number(channel), key, velocity }
        }
        Midi::NoteOff { timing, voice_id, key, velocity, .. } => {
            Midi::NoteOff { timing, voice_id, channel: Channel::Number(channel), key, velocity }
        }
        other => other,
    };
    const { assert!(16 * 128 > queue::CAPACITY) };
    for channel in 0..16 {
        for key in 0..128 {
            host.at(0, channels(on(key), channel));
            host.at(1, channels(off(key), channel));
        }
    }
    host.play_to(20_000);
    assert_eq!(host.sent.len(), 2 * 16 * 128);
    let mut sounding = std::collections::BTreeSet::new();
    for (_, event) in &host.sent {
        let note = |channel: &Channel, key: &Key| (channel.number(), key.number());
        match event {
            Midi::NoteOn { channel, key, .. } => assert!(sounding.insert(note(channel, key))),
            Midi::NoteOff { channel, key, .. } => assert!(sounding.remove(&note(channel, key))),
            _ => {}
        }
    }
    assert!(sounding.is_empty());
}

#[test]
fn an_event_the_host_has_no_room_for_is_sent_later() {
    let mut host = Host::new(64);
    host.note(60, 0, 100);
    host.note(64, 0, 100);
    // One event a block.
    host.room = 1;
    host.play_to(20_000);
    assert_eq!((host.notes(60).len(), host.notes(64).len()), (1, 1));
}

#[test]
fn a_host_without_a_position_or_a_tempo_still_gets_its_notes() {
    let mut context = Context { transport: Transport::new(SR as f32), input: vec![on(60), off(60)].into_iter(), sent: Vec::new(), room: 9 };
    context.transport.playing = true;
    let mut plugin = MidiHumanizer::default();
    let mut samples = vec![0.0; 9_600];
    let mut buffer = Buffer::default();
    // SAFETY: the slice has 9,600 samples and outlives the buffer.
    unsafe { buffer.set_slices(9_600, |slices| slices.push(&mut samples[..])) };
    plugin.process(&mut buffer, &mut AuxiliaryBuffers { inputs: &mut [], outputs: &mut [] }, &mut context);
    assert_eq!(context.sent.len(), 2);
}

#[test]
fn the_defaults_and_ids() {
    let params = MidiHumanizerParams::default();
    assert_eq!(params.velocity.default_plain_value(), 8.0);
    assert_eq!(params.timing.default_plain_value(), 10.0);
    assert_eq!(params.length.default_plain_value(), 20.0);
    let ids: Vec<_> = params.param_map().into_iter().map(|(id, _, _)| id).collect();
    assert_eq!(ids, ["velocity", "timing", "length", "seed", "bypass"]);
}
