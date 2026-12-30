//! The plugin as a host plays it, and the picture its window makes of it.

use super::*;
use nice_assert_no_alloc::assert_no_alloc;
use nice_plug::context::process::Transport;
use std::f64::consts::TAU;
use view::{Held, Picture, View, BEFORE};

/// Plays signals through the plugin while its window looks on.
struct Rig {
    plugin: Oscilloscope,
    view: View,
    transport: Transport,
    blocks: &'static [usize],
    played: usize,
    since_frame: usize,
}

const BLOCKS: [&[usize]; 3] = [&[512], &[64], &[37, 1, 1024, 100]];

impl Rig {
    fn new(sample_rate: f32, blocks: &'static [usize]) -> Self {
        let plugin = Oscilloscope::default();
        plugin.shared.sample_rate.store(sample_rate, Ordering::Relaxed);
        let mut transport = Transport::new(sample_rate);
        transport.tempo = Some(120.0);
        Self { plugin, view: View::default(), transport, blocks, played: 0, since_frame: 0 }
    }

    /// Plays both signals, functions of the time in seconds, and returns what came out. The window
    /// takes them 60 times a second.
    fn play(&mut self, settings: &Settings, seconds: f64, track: impl Fn(f64) -> f32, sidechain: impl Fn(f64) -> f32) -> Vec<f32> {
        let sample_rate = self.transport.sample_rate as f64;
        let end = self.played + (seconds * sample_rate) as usize;
        let mut heard = Vec::new();
        for size in self.blocks.iter().cycle() {
            let size = (*size).min(end - self.played);
            if size == 0 {
                break;
            }
            let fill = |sound: &dyn Fn(f64) -> f32| (0..size).map(|i| sound((self.played + i) as f64 / sample_rate)).collect::<Vec<_>>();
            let (mut left, mut key) = (fill(&track), fill(&sidechain));
            let (mut right, mut key_right) = (left.clone(), key.clone());
            let (mut main, mut port) = (Buffer::default(), Buffer::default());
            // SAFETY: the slices are `size` samples long and outlive the buffers.
            unsafe {
                main.set_slices(size, |slices| slices.extend([&mut left[..], &mut right[..]]));
                port.set_slices(size, |slices| slices.extend([&mut key[..], &mut key_right[..]]));
            }
            let mut inputs = [port];
            let aux = AuxiliaryBuffers { inputs: &mut inputs, outputs: &mut [] };
            assert_no_alloc(|| self.plugin.play(&mut main, &aux, &self.transport, true));
            heard.extend_from_slice(main.as_slice()[1]);
            self.played += size;
            if let Some(beats) = &mut self.transport.pos_beats {
                *beats += size as f64 * 2.0 / sample_rate;
            }
            self.since_frame += size;
            if self.since_frame as f64 >= sample_rate / 60.0 {
                self.since_frame = 0;
                self.picture(settings);
            }
        }
        heard
    }

    fn picture(&mut self, settings: &Settings) -> Picture {
        self.view.listen(&self.plugin.shared, settings);
        self.view.picture(&self.plugin.shared, settings, 1_000)
    }
}

fn settings(hold: Hold) -> Settings {
    Settings { hold, ..OscilloscopeParams::default().settings() }
}

fn silence(_: f64) -> f32 {
    0.0
}

/// A signal's value at a place in the picture.
fn value_at(picture: &Picture, signal: usize, x: f32) -> f32 {
    let line = &picture.lines[signal];
    let after = line.iter().position(|p| p.is_some_and(|p| p.0 >= x)).expect("the line goes on past it");
    let b = line[after].unwrap();
    let Some(a) = after.checked_sub(1).and_then(|i| line[i]) else { return b.1 };
    a.1 + (b.1 - a.1) * ((x - a.0) / (b.0 - a.0).max(1e-9))
}

/// How far apart two pictures of a signal are at their worst place.
fn moved(a: &Picture, b: &Picture, signal: usize) -> f32 {
    (0..=200).map(|i| i as f32 / 201.0).map(|x| (value_at(a, signal, x) - value_at(b, signal, x)).abs()).fold(0.0, f32::max)
}

#[test]
fn the_sound_passes_bit_for_bit_however_it_is_set() {
    let odd = [0.0, -0.0, 1e-42, -3.7, f32::MAX, f32::MIN_POSITIVE, 0.1];
    for hold in [Hold::Pitch, Hold::Level, Hold::Tempo] {
        for blocks in BLOCKS {
            let mut rig = Rig::new(48_000.0, blocks);
            let track = |t: f64| odd[(t * 48_000.0).round() as usize % odd.len()];
            let heard = rig.play(&settings(hold), 0.1, track, |t| (t * 900.0).sin() as f32);
            assert_eq!(heard.len(), 4_800);
            assert!(heard.iter().enumerate().all(|(i, x)| x.to_bits() == odd[i % odd.len()].to_bits()));
        }
    }
}

/// The conformance test plays with the window closed, so it can't see this.
#[test]
fn handing_the_sound_to_an_open_window_never_allocates() {
    // `Rig::play` runs the plugin inside `assert_no_alloc`.
    let mut rig = Rig::new(48_000.0, BLOCKS[2]);
    rig.play(&settings(Hold::Tempo), 0.1, conformance::sound::noise, conformance::sound::noise);
    assert_eq!(rig.plugin.shared.ring.written(), 4_800);
}

#[test]
fn what_is_not_a_number_is_silence() {
    let mut rig = Rig::new(48_000.0, BLOCKS[0]);
    let broken = |t: f64| [f32::NAN, f32::INFINITY, f32::NEG_INFINITY][(t * 48_000.0).round() as usize % 3];
    for hold in [Hold::Pitch, Hold::Level, Hold::Tempo] {
        let heard = rig.play(&settings(hold), 0.2, broken, broken);
        assert!(heard.iter().all(|x| *x == 0.0));
        let picture = rig.picture(&settings(hold));
        assert!(!picture.sounds(0) && !picture.sounds(1));
    }
}

#[test]
fn a_held_note_stands_still_at_every_rate_and_block_size() {
    for sample_rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
        for blocks in BLOCKS {
            for hold in [Hold::Pitch, Hold::Level] {
                let settings = settings(hold);
                let mut rig = Rig::new(sample_rate, blocks);
                let note = |t: f64| 0.5 * (TAU * 98.3 * t).sin() as f32 + 0.2 * (TAU * 196.6 * t + 1.0).sin() as f32;
                rig.play(&settings, 0.4, note, silence);
                let first = rig.picture(&settings);
                for _ in 0..7 {
                    // No whole number of periods.
                    rig.play(&settings, 0.0437, note, silence);
                    let picture = rig.picture(&settings);
                    match (hold, picture.held) {
                        (Hold::Pitch, Held::Pitch(hz)) => assert!((hz - 98.3).abs() < 0.3, "{hz} Hz"),
                        (Hold::Level, Held::Crossing) => {}
                        (hold, held) => panic!("{hold:?} was held by {held:?}"),
                    }
                    let moved = moved(&first, &picture, 0);
                    assert!(moved < 0.02, "{hold:?} at {sample_rate} Hz in {blocks:?}: moved by {moved}");
                }
            }
        }
    }
}

#[test]
fn the_sidechain_is_drawn_in_time_with_the_track() {
    // The same note 1 ms late: a delay the eye can measure.
    let note = |t: f64| (TAU * 110.0 * t).sin() as f32 * 0.5;
    for hold in [Hold::Pitch, Hold::Level, Hold::Tempo] {
        for from in [0, 1] {
            for (sample_rate, blocks) in [(44_100.0, BLOCKS[2]), (192_000.0, BLOCKS[0])] {
                let settings = Settings { from, beats: 0.25, ..settings(hold) };
                let mut rig = Rig::new(sample_rate, blocks);
                rig.play(&settings, 0.5, note, |t| note(t - 0.001));
                let picture = rig.picture(&settings);
                // A quarter beat at 120 BPM is 125 ms.
                let late = 1.0 / if hold == Hold::Tempo { 125.0 } else { 20.0 };
                // Away from the edges, and from where Tempo draws.
                for x in [0.1, 0.2, 0.3, 0.4, 0.6, 0.8].into_iter().filter(|x| picture.playhead.is_none_or(|p| (p - x).abs() > 0.05)) {
                    let (track, sidechain) = (value_at(&picture, 0, x), value_at(&picture, 1, x + late));
                    assert!((track - sidechain).abs() < 0.03, "{hold:?} from {from} at {x}: {track} and {sidechain}");
                }
            }
        }
    }
}

#[test]
fn the_sidechain_can_hold_the_picture() {
    let settings = Settings { from: 1, ..settings(Hold::Pitch) };
    let mut rig = Rig::new(48_000.0, BLOCKS[0]);
    rig.play(&settings, 0.4, conformance::sound::noise, |t| (TAU * 220.0 * t).sin() as f32);
    assert!(matches!(rig.picture(&settings).held, Held::Pitch(hz) if (hz - 220.0).abs() < 0.5));
}

#[test]
fn with_no_pitch_a_crossing_holds_and_silence_runs_free() {
    let pitch = settings(Hold::Pitch);
    let mut rig = Rig::new(48_000.0, BLOCKS[0]);
    rig.play(&pitch, 0.5, conformance::sound::noise, silence);
    let picture = rig.picture(&pitch);
    assert_eq!(picture.held, Held::Crossing);
    assert!(value_at(&picture, 0, 0.0).abs() < 1e-3, "it starts at zero");
    rig.play(&pitch, 0.5, silence, silence);
    let picture = rig.picture(&pitch);
    assert_eq!(picture.held, Held::Nothing);
    assert!(!picture.sounds(0));
}

#[test]
fn a_level_holds_a_hit_until_the_next_and_then_lets_go() {
    let level = Settings { level: 0.5, time_ms: 100.0, ..settings(Hold::Level) };
    let hit = |t: f64| if t < 0.1 { 0.0 } else { ((t - 0.1) * 500.0).sin() as f32 * (-(t - 0.1) * 30.0).exp() as f32 };
    let mut rig = Rig::new(48_000.0, BLOCKS[1]);
    rig.play(&level, 0.4, hit, silence);
    let first = rig.picture(&level);
    assert_eq!(first.held, Held::Crossing);
    assert!((value_at(&first, 0, BEFORE as f32) - 0.5).abs() < 0.02, "the crossing is a tenth of the way in");
    assert!(value_at(&first, 0, 0.05).abs() < 1e-6, "silence is before it");
    rig.play(&level, 1.5, silence, silence);
    let later = rig.picture(&level);
    assert_eq!(later.held, Held::Crossing);
    assert_eq!(moved(&first, &later, 0), 0.0);
    rig.play(&level, 0.5, silence, silence);
    assert_eq!(rig.picture(&level).held, Held::Nothing);
}

#[test]
fn tempo_follows_the_song_through_a_stop_and_a_jump() {
    let tempo = settings(Hold::Tempo);
    let mut rig = Rig::new(48_000.0, BLOCKS[2]);
    (rig.transport.playing, rig.transport.pos_beats) = (true, Some(16.0));
    rig.play(&tempo, 0.25, |_| 0.5, silence);
    let picture = rig.picture(&tempo);
    assert_eq!(picture.held, Held::Song);
    assert!((picture.playhead.unwrap() - 0.5).abs() < 0.01, "half a beat in");
    // The host stops: the beats go on from there.
    rig.transport.playing = false;
    rig.play(&tempo, 0.125, |_| 0.2, silence);
    let picture = rig.picture(&tempo);
    assert_eq!(picture.held, Held::OwnBeats);
    assert!((picture.playhead.unwrap() - 0.75).abs() < 0.01);
    assert!((value_at(&picture, 0, 0.6) - 0.2).abs() < 1e-6 && (value_at(&picture, 0, 0.3) - 0.5).abs() < 1e-6);
    // It starts again somewhere else.
    (rig.transport.playing, rig.transport.pos_beats) = (true, Some(3.1));
    rig.play(&tempo, 0.05, |_| -0.4, silence);
    let picture = rig.picture(&tempo);
    assert_eq!(picture.held, Held::Song);
    assert!((picture.playhead.unwrap() - 0.2).abs() < 0.01);
    assert!((value_at(&picture, 0, 0.15) + 0.4).abs() < 1e-6 && (value_at(&picture, 0, 0.05) - 0.5).abs() < 1e-6);
}

#[test]
fn a_window_that_fell_behind_never_joins_sounds_that_were_apart() {
    let level = Settings { time_ms: 1_000.0, ..settings(Hold::Level) };
    let mut rig = Rig::new(48_000.0, BLOCKS[0]);
    rig.play(&level, 1.0, |_| 0.9, silence);
    // Two seconds the window didn't take.
    for _ in 0..96_000 {
        rig.plugin.shared.ring.push(Frame { signals: [0.1, 0.0], beat: 0.0 });
    }
    let picture = rig.picture(&level);
    assert!(picture.lines[0].iter().flatten().all(|p| p.1 == 0.1));
    assert!(picture.lines[0].iter().any(|p| p.is_none()), "what was missed is a gap");
}

#[test]
fn every_channel_is_the_part_it_names_and_mono_is_itself() {
    let (left, right) = ([0.6_f32], [0.2_f32]);
    let stereo: [&[f32]; 2] = [&left, &right];
    let close = |channel: Channel, expected: f32| assert!((channel.pick(&stereo, 0) - expected).abs() < 1e-6, "{channel:?}");
    close(Channel::Mid, 0.4);
    close(Channel::Left, 0.6);
    close(Channel::Right, 0.2);
    close(Channel::Side, 0.2);
    for channel in [Channel::Mid, Channel::Left, Channel::Right, Channel::Side] {
        assert_eq!(channel.pick(&stereo[..1], 0), 0.6);
        assert_eq!(channel.pick(&[], 0), 0.0, "a sidechain that isn't connected");
    }
}
