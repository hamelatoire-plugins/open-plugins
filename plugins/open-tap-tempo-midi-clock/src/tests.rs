//! The whole plugin on a simulated host: the exact sample of every message it sends.

use super::*;
use nice_plug::context::process::{SendEventError, Transport};
use nice_plug::midi::{Channel, Key, MidiResult, VoiceID};
use nice_plug::params::InternalParamMut;
use Message::{Continue, Position, Start, Stop, Tick};

/// A tick at 120 BPM and 48 kHz, in samples.
const TICK: usize = 1_000;

struct Context {
    api: PluginApi,
    transport: Transport,
    input: std::vec::IntoIter<Midi>,
    sent: Vec<Midi>,
}

impl ProcessContext<TapTempoClock> for Context {
    fn plugin_api(&self) -> PluginApi {
        self.api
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

struct Host {
    plugin: TapTempoClock,
    api: PluginApi,
    block: usize,
    playing: bool,
    tempo: f64,
    beat: f64,
    /// The samples at which a pad is hit.
    taps: Vec<usize>,
    now: usize,
    sent: Vec<(usize, Midi)>,
}

impl Host {
    fn new(block: usize) -> Self {
        Self {
            plugin: TapTempoClock::default(),
            api: PluginApi::Standalone,
            block,
            playing: true,
            tempo: 120.0,
            beat: 0.0,
            taps: Vec::new(),
            now: 0,
            sent: Vec::new(),
        }
    }

    fn set<P: InternalParamMut>(&self, param: impl Fn(&TapTempoClockParams) -> &P, value: P::Plain) {
        // SAFETY: nothing else uses the parameters while a test sets one.
        unsafe { param(&self.plugin.params)._internal_set_plain_value(value) };
    }

    fn play_to(&mut self, end: usize) {
        while self.now < end {
            let len = self.block.min(end - self.now);
            let input: Vec<_> = self
                .taps
                .iter()
                .filter(|at| (self.now..self.now + len).contains(at))
                .map(|at| Midi::NoteOn {
                    timing: (at - self.now) as u32,
                    voice_id: VoiceID::Wildcard,
                    channel: Channel::Number(9),
                    key: Key::Number(36),
                    velocity: 0.8,
                })
                .collect();
            let mut transport = Transport::new(48_000.0);
            transport.playing = self.playing;
            transport.tempo = Some(self.tempo);
            transport.pos_beats = Some(self.beat);
            let mut context = Context { api: self.api, transport, input: input.into_iter(), sent: Vec::with_capacity(4096) };
            let (mut left, mut right) = (vec![0.25; len], vec![-0.5; len]);
            let mut buffer = Buffer::default();
            // SAFETY: both slices have `len` samples and outlive the buffer.
            unsafe { buffer.set_slices(len, |slices| slices.extend([&mut left[..], &mut right[..]])) };
            let mut aux = AuxiliaryBuffers { inputs: &mut [], outputs: &mut [] };
            let status = nice_assert_no_alloc::assert_no_alloc(|| self.plugin.process(&mut buffer, &mut aux, &mut context));
            assert_eq!(status, ProcessStatus::KeepAlive);
            assert!(left.iter().all(|x| *x == 0.25) && right.iter().all(|x| *x == -0.5), "the sound changed");
            assert!(context.sent.iter().all(|e| (e.timing() as usize) < len), "an event outside its block");
            assert!(context.sent.windows(2).all(|w| w[0].timing() <= w[1].timing()), "events out of order");
            self.sent.extend(context.sent.into_iter().map(|e| (self.now + e.timing() as usize, e)));
            self.now += len;
            if self.playing {
                self.beat += len as f64 * self.tempo / (48_000.0 * 60.0);
            }
        }
    }

    fn messages(&self) -> Vec<(usize, Message)> {
        self.sent
            .iter()
            .map(|(at, event)| match event {
                Midi::MidiSysEx { message, .. } => (*at, *message),
                other => panic!("{other:?}"),
            })
            .collect()
    }

    fn ticks(&self) -> Vec<usize> {
        self.messages().iter().filter(|(_, m)| *m == Tick).map(|(at, _)| *at).collect()
    }
}

#[test]
fn it_starts_ticks_evenly_and_stops_with_the_host() {
    for source in [Source::Tap, Source::Host] {
        for block in [1, 100, 512, 4_096] {
            let mut host = Host::new(block);
            host.set(|p| &p.source, source);
            host.playing = false;
            host.play_to(500);
            assert!(host.sent.is_empty(), "a clock while stopped");
            host.playing = true;
            host.play_to(500 + 24 * TICK);
            host.playing = false;
            host.play_to(500 + 30 * TICK);
            let mut expected = vec![(500, Start)];
            expected.extend((0..24).map(|n| (500 + n * TICK, Tick)));
            expected.push((500 + 24 * TICK, Stop));
            assert_eq!(host.messages(), expected, "{source:?}, blocks of {block}");
        }
    }
}

#[test]
fn taps_change_the_tempo_on_the_last_taps_sample() {
    for block in [1, 480, 4_096] {
        let mut host = Host::new(block);
        // 0.4 s apart is 150 BPM: a tick every 800 samples.
        host.taps = vec![500, 19_700, 38_900];
        host.play_to(96_000);
        let ticks = host.ticks();
        // The first tempo comes with the second tap, 0.7 of a tick past tick 19.
        assert_eq!(ticks[..20], (0..20).map(|n| n * TICK).collect::<Vec<_>>(), "blocks of {block}");
        let tapped: Vec<_> = (0..).map(|n| 19_700 + 240 + n * 800).take_while(|at| *at < 96_000).collect();
        assert_eq!(ticks[20..], tapped, "blocks of {block}");
        assert_eq!(host.messages().iter().filter(|(_, m)| *m != Tick).count(), 1, "the tempo change stopped the clock");
    }
}

#[test]
fn the_tap_control_taps_each_time_it_turns_on() {
    let mut host = Host::new(480);
    for n in 0..3 {
        host.play_to(n * 28_800);
        host.set(|p| &p.tap, true);
        host.play_to(n * 28_800 + 4_800);
        host.set(|p| &p.tap, false);
    }
    host.play_to(90_000);
    assert!((host.plugin.params.bpm() - 100.0).abs() < 1e-4, "{}", host.plugin.params.bpm());
}

#[test]
fn the_tempo_control_replaces_the_taps_and_a_saved_project_keeps_them() {
    let mut host = Host::new(480);
    host.taps = vec![0, 19_200];
    host.play_to(24_000);
    assert_eq!(host.plugin.params.bpm(), 150.0);
    let params: Arc<dyn Params> = host.plugin.params();
    let saved = params.serialize_fields();
    let loaded = TapTempoClockParams::default();
    loaded.deserialize_fields(&saved);
    assert_eq!(loaded.bpm(), 150.0);
    host.set(|p| &p.tempo, 90.0);
    assert_eq!(host.plugin.params.bpm(), 90.0);
}

#[test]
fn following_the_host_it_keeps_to_the_songs_position_through_a_loop() {
    for block in [64, 512, 4_096] {
        let mut host = Host::new(block);
        host.set(|p| &p.source, Source::Host);
        // Taps don't change the host's tempo.
        host.taps = vec![100, 9_700];
        host.beat = 4.0;
        host.play_to(24 * TICK);
        host.beat = 4.0;
        host.play_to(26 * TICK);
        let mut expected = vec![(0, Position(16)), (0, Continue)];
        expected.extend((0..24).map(|n| (n * TICK, Tick)));
        expected.extend([Stop, Position(16), Continue, Tick].map(|m| (24 * TICK, m)));
        expected.push((25 * TICK, Tick));
        assert_eq!(host.messages(), expected, "blocks of {block}");
    }
}

#[test]
fn tapped_the_clock_runs_through_a_loop() {
    let mut host = Host::new(512);
    host.play_to(24 * TICK + 300);
    host.beat = 0.0;
    host.play_to(48 * TICK);
    assert_eq!(host.ticks(), (0..48).map(|n| n * TICK).collect::<Vec<_>>());
    assert_eq!(host.messages().len(), 49);
}

#[test]
fn a_bypass_a_reset_and_a_new_source_stop_the_devices_once() {
    type Change = fn(&mut Host);
    let changes: [(&str, Change, Option<Message>); 3] = [
        ("a bypass", |host| host.set(|p| &p.bypass, true), None),
        ("a reset", |host| host.plugin.reset(), Some(Start)),
        ("a new source", |host| host.set(|p| &p.source, Source::Host), Some(Position(6))),
    ];
    for (name, change, then) in changes {
        let mut host = Host::new(512);
        host.play_to(30 * TICK + 500);
        change(&mut host);
        host.play_to(40 * TICK);
        let messages = host.messages();
        let stops: Vec<_> = messages.iter().enumerate().filter(|(_, (_, m))| *m == Stop).collect();
        assert_eq!(stops.len(), 1, "{name}");
        let (index, (at, _)) = stops[0];
        assert_eq!(*at, 30 * TICK + 500, "{name}");
        assert_eq!(messages.get(index + 1).map(|(_, m)| *m), then, "after {name}");
    }
}

#[test]
fn clap_events_hold_the_clocks_own_bytes() {
    let positions = (0..1 << 14).step_by(97).map(Position);
    for message in [Tick, Start, Continue, Stop].into_iter().chain(positions) {
        let event = clock_event(PluginApi::Clap, 3, message).unwrap();
        assert!(!matches!(event, Midi::MidiSysEx { .. }));
        assert_eq!(event.timing(), 3);
        let Some(MidiResult::Basic(bytes)) = event.as_midi() else { panic!("{message:?} isn't raw MIDI") };
        assert_eq!(bytes, message.bytes().0, "{message:?}");
    }
}

#[test]
fn the_standalone_sends_only_the_bytes_that_count() {
    for message in [Tick, Position(300)] {
        let event = clock_event(PluginApi::Standalone, 0, message).unwrap();
        let Some(MidiResult::SysEx(bytes, len)) = event.as_midi() else { panic!("{message:?}") };
        assert_eq!((bytes, len), message.bytes());
    }
}

#[test]
fn vst3_sends_nothing_because_it_has_no_clock_message() {
    let mut host = Host::new(512);
    host.api = PluginApi::Vst3;
    host.play_to(48_000);
    assert!(host.sent.is_empty());
}
