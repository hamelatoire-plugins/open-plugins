//! The whole plugin on a simulated host, with a bank loaded: its MIDI, timing, level and reset.

use super::*;
use nice_plug::context::process::{SendEventError, Transport};
use nice_plug::context::PluginApi;
use nice_plug::midi::VoiceID;
use nice_plug::params::InternalParamMut;
use std::sync::atomic::AtomicUsize;

const SR: f32 = 48_000.0;
/// Where the first note of [`SONG`] is: inside a block at every size the tests use but 1.
const FIRST_NOTE: usize = 1_000;
const LENGTH: usize = 19_200;
/// The test bank's "High", an octave above its first instrument.
const HIGH: u32 = 5;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Midi {
    On(u8),
    Off(u8),
    Control(u8, f32),
    Bend(f32),
    Program(u8),
}

/// Every kind of message the plugin passes on, each at a sample of its own.
const SONG: [(usize, Midi); 9] = [
    (FIRST_NOTE, Midi::On(60)),
    (3_333, Midi::Control(1, 1.0)),
    (5_001, Midi::Bend(0.75)),
    (6_000, Midi::Control(64, 1.0)),
    (7_777, Midi::Off(60)),
    (10_007, Midi::Control(64, 0.0)),
    (12_000, Midi::Program(0)),
    (12_345, Midi::On(64)),
    (15_555, Midi::Off(64)),
];

impl Midi {
    fn event(self, timing: u32) -> NoteEvent<()> {
        let (voice_id, channel) = (VoiceID::Wildcard, Channel::Number(0));
        match self {
            Midi::On(key) => NoteEvent::NoteOn { timing, voice_id, channel, key: Key::Number(key), velocity: 0.8 },
            Midi::Off(key) => NoteEvent::NoteOff { timing, voice_id, channel, key: Key::Number(key), velocity: 0.0 },
            Midi::Control(cc, value) => NoteEvent::MidiCC { timing, channel: 0, cc, value },
            Midi::Bend(value) => NoteEvent::MidiPitchBend { timing, channel: 0, value },
            Midi::Program(program) => NoteEvent::MidiProgramChange { timing, channel: 0, program },
        }
    }
}

struct Context {
    transport: Transport,
    input: std::vec::IntoIter<NoteEvent<()>>,
}

impl ProcessContext<SoundFontPlayer> for Context {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Clap
    }
    fn execute_background(&self, _: Task) {}
    fn execute_gui(&self, _: Task) {}
    fn transport(&self) -> &Transport {
        &self.transport
    }
    fn next_event(&mut self) -> Option<NoteEvent<()>> {
        self.input.next()
    }
    fn try_send_event(&mut self, _: NoteEvent<()>) -> Result<(), (NoteEvent<()>, SendEventError)> {
        Ok(())
    }
    fn set_latency_samples(&self, _: u32) {}
    fn request_restart(&self) {}
    fn set_current_voice_capacity(&self, _: u32) {}
}

/// The plugin with the test bank loaded and `preset` selected. `process` takes the bank from the
/// loader, as it does when one is chosen in the window.
fn with_the_test_bank(preset: u32) -> SoundFontPlayer {
    let plugin = SoundFontPlayer::default();
    // As nice-plug does before `activate`: until then the level's smoother gives 0, which is silence.
    for (_, param, _) in plugin.params.param_map() {
        // SAFETY: the plugin keeps its parameters alive.
        unsafe { param._internal_update_smoother(SR, true) };
    }
    plugin.params.preset.store(preset, Ordering::Relaxed);
    load_the_test_bank(&plugin);
    plugin
}

fn load_the_test_bank(plugin: &SoundFontPlayer) {
    // A file for each, as the tests run at the same time.
    static FILES: AtomicUsize = AtomicUsize::new(0);
    let number = FILES.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("soundfont-player-{}-{number}.sf2", std::process::id()));
    std::fs::write(&path, test_bank::bytes()).unwrap();
    plugin.loader.request(path.to_str().unwrap().to_owned());
    plugin.loader.run();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(plugin.loader.status.lock().unwrap().error, None);
}

/// Plays `song` through `process`, `block` samples at a time, and returns the two sides. Aborts if
/// `process` allocates.
fn play(plugin: &mut SoundFontPlayer, song: &[(usize, Midi)], block: usize) -> [Vec<f32>; 2] {
    let mut out = [Vec::new(), Vec::new()];
    for from in (0..LENGTH).step_by(block) {
        let len = block.min(LENGTH - from);
        let input: Vec<_> =
            song.iter().filter(|(at, _)| (from..from + len).contains(at)).map(|&(at, midi)| midi.event((at - from) as u32)).collect();
        let mut context = Context { transport: Transport::new(SR), input: input.into_iter() };
        let (mut left, mut right) = (vec![1.0; len], vec![1.0; len]);
        let mut buffer = Buffer::default();
        // SAFETY: both slices have `len` samples and outlive the buffer.
        unsafe { buffer.set_slices(len, |slices| slices.extend([&mut left[..], &mut right[..]])) };
        let mut aux = AuxiliaryBuffers { inputs: &mut [], outputs: &mut [] };
        nice_assert_no_alloc::assert_no_alloc(|| plugin.process(&mut buffer, &mut aux, &mut context));
        out[0].extend(left);
        out[1].extend(right);
    }
    out
}

fn peak(sound: &[f32]) -> f32 {
    sound.iter().fold(0.0, |peak, x| peak.max(x.abs()))
}

#[test]
fn the_effects_start_at_the_synths_own_sends() {
    assert_eq!(SoundFontParams::default().sends(), DEFAULT_SENDS);
}

#[test]
fn a_bank_plays_the_same_at_any_block_size_and_never_allocates() {
    let whole = play(&mut with_the_test_bank(HIGH), &SONG, LENGTH);
    for side in &whole {
        assert!(peak(&side[..FIRST_NOTE]) < 1e-6, "a sound before the first note");
        // The synth works in steps of 64 samples, so a note can start up to 63 late.
        assert!(peak(&side[FIRST_NOTE..FIRST_NOTE + 300]) > 0.001, "the first note is late");
    }
    for block in [1, 37, 64, 512, 4_096] {
        assert!(play(&mut with_the_test_bank(HIGH), &SONG, block) == whole, "blocks of {block} differ");
    }
}

#[test]
fn every_message_reaches_the_synth() {
    let whole = play(&mut with_the_test_bank(HIGH), &SONG, 512);
    for (i, (at, left_out)) in SONG.into_iter().enumerate() {
        let song: Vec<_> = SONG.into_iter().enumerate().filter(|(j, _)| *j != i).map(|(_, message)| message).collect();
        let without = play(&mut with_the_test_bank(HIGH), &song, 512);
        assert!(without[0][..at] == whole[0][..at], "{left_out:?} acts before its sample");
        assert!(without[0][at..] != whole[0][at..], "{left_out:?} does nothing");
    }
}

#[test]
fn level_scales_the_output() {
    let at = |gain: f32| {
        let mut plugin = with_the_test_bank(HIGH);
        // SAFETY: nothing else uses the parameters while the test sets one.
        unsafe { plugin.params.volume._internal_set_plain_value(gain) };
        // Without the smoother's glide from the default.
        plugin.reset();
        play(&mut plugin, &SONG, 512)
    };
    let (full, half) = (at(1.0), at(0.5));
    assert!(peak(&full[0]) > 0.01, "the bank is silent");
    for (full, half) in full.iter().flatten().zip(half.iter().flatten()) {
        assert!((full * 0.5 - half).abs() < 1e-5, "{half} isn't half of {full}");
    }
}

#[test]
fn a_reset_keeps_the_selected_instrument() {
    let note = [(FIRST_NOTE, Midi::On(60))];
    let mut plugin = with_the_test_bank(HIGH);
    let before = play(&mut plugin, &note, 512);
    nice_assert_no_alloc::assert_no_alloc(|| plugin.reset());
    assert!(play(&mut plugin, &note, 512) == before, "the reset changed the instrument");
    assert!(play(&mut with_the_test_bank(0), &note, 512) != before, "both instruments sound the same");
}

#[test]
fn another_bank_fades_the_old_one_out_instead_of_cutting_it() {
    let step = |sound: &[f32]| sound.windows(2).map(|pair| (pair[1] - pair[0]).abs()).fold(0.0, f32::max);
    let unload = |plugin: &SoundFontPlayer| {
        plugin.loader.request(String::new());
        plugin.loader.run();
    };
    for (change, name) in [(load_the_test_bank as fn(&SoundFontPlayer), "loading"), (unload, "unloading")] {
        let after = |block| {
            let mut plugin = with_the_test_bank(HIGH);
            let held = play(&mut plugin, &[(0, Midi::On(60))], block);
            change(&plugin);
            let after = play(&mut plugin, &[], block);
            assert!(plugin.fading.is_none(), "{name} keeps the old bank");
            (held, after)
        };
        let (held, faded) = after(512);
        for (held, faded) in held.iter().zip(&faded) {
            assert!(peak(&faded[..100]) > 0.5 * peak(&held[LENGTH - 1_000..]), "{name} cuts the note");
            // Across the change too. The fade itself adds a little to the note's own steps.
            let joined = [&held[LENGTH - 1..], &faded[..]].concat();
            assert!(step(&joined) < 1.1 * step(&held[LENGTH - 1_000..]), "{name} clicks");
            // The fade takes 10 ms.
            assert!(peak(&faded[600..]) < 1e-6, "{name} leaves the note on");
        }
        assert!(after(37).1 == faded, "{name} depends on the block size");
    }
}
