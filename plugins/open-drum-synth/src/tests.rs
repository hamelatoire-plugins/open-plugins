//! The whole plugin on a simulated host: the notes, the timing and the mix.

use super::*;
use nice_plug::context::process::{SendEventError, Transport};
use nice_plug::context::PluginApi;
use nice_plug::midi::{Channel, VoiceID};
use nice_plug::params::InternalParamMut;

const SR: f32 = 48_000.0;

struct Context {
    transport: Transport,
    input: std::vec::IntoIter<NoteEvent<()>>,
}

impl ProcessContext<DrumSynth> for Context {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Clap
    }
    fn execute_background(&self, _: ()) {}
    fn execute_gui(&self, _: ()) {}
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

/// Plays `notes`, as a sample, a note and a velocity each, and returns the two sides.
fn play(plugin: &mut DrumSynth, notes: &[(usize, u8, f32)], samples: usize, block: usize) -> [Vec<f32>; 2] {
    plugin.reset();
    run(plugin, notes, samples, block)
}

/// As [`play`], from where the plugin is.
fn run(plugin: &mut DrumSynth, notes: &[(usize, u8, f32)], samples: usize, block: usize) -> [Vec<f32>; 2] {
    let mut out = [Vec::new(), Vec::new()];
    for from in (0..samples).step_by(block) {
        let len = block.min(samples - from);
        let input: Vec<_> = notes
            .iter()
            .filter(|(at, ..)| (from..from + len).contains(at))
            .map(|&(at, note, velocity)| NoteEvent::NoteOn {
                timing: (at - from) as u32,
                voice_id: VoiceID::Wildcard,
                channel: Channel::Number(9),
                key: Key::Number(note),
                velocity,
            })
            .collect();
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

fn set<P: InternalParamMut>(param: &P, value: P::Plain) {
    // SAFETY: nothing else uses the parameters while a test sets one.
    unsafe { param._internal_set_plain_value(value) };
}

fn peak(sound: &[f32]) -> f32 {
    sound.iter().fold(0.0, |peak, x| peak.max(x.abs()))
}

#[test]
fn each_drum_plays_from_its_own_note_and_no_other_note_sounds() {
    let mut plugin = DrumSynth::default();
    let mut sounds = Vec::new();
    for note in 0..128 {
        let [left, right] = play(&mut plugin, &[(0, note, 1.0)], 2_400, 512);
        assert_eq!(left, right, "note {note} isn't in the middle");
        if peak(&left) > 0.0 {
            sounds.push((note, left));
        }
    }
    assert_eq!(sounds.iter().map(|(note, _)| *note).collect::<Vec<_>>(), [36, 38, 39, 42, 45, 46]);
    for (i, (note, sound)) in sounds.iter().enumerate() {
        assert!(sounds[..i].iter().all(|(_, other)| other != sound), "note {note} sounds like another");
    }
}

#[test]
fn a_hit_starts_on_its_sample_whatever_the_block_size() {
    let notes: Vec<_> = Drum::ALL.iter().enumerate().map(|(i, drum)| (1_000 + i * 1_777, drum.note(), 0.9)).collect();
    let whole = play(&mut DrumSynth::default(), &notes, 24_000, 24_000);
    assert!(whole[0][..1_000].iter().all(|x| *x == 0.0));
    assert!(peak(&whole[0][1_000..1_003]) > 0.0, "the kick is late");
    for block in [1, 37, 512, 4_096] {
        assert!(play(&mut DrumSynth::default(), &notes, 24_000, block) == whole, "blocks of {block} differ");
    }
}

#[test]
fn the_closed_hat_cuts_the_open_one_and_nothing_else_does() {
    let after = |note| {
        let sound = |notes: &[_]| play(&mut DrumSynth::default(), notes, 9_600, 512)[0].clone();
        let (both, alone) = (sound(&[(0, 46, 1.0), (4_800, note, 1.0)]), sound(&[(4_800, note, 1.0)]));
        // What is left of the open hat, 40 ms after the other drum.
        both[6_720..].iter().zip(&alone[6_720..]).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
    };
    assert_eq!(after(42), 0.0);
    for note in [36, 38, 39, 45] {
        assert!(after(note) > 0.05, "note {note} cut the open hat");
    }
}

#[test]
fn a_click_on_a_pad_plays_its_drum_once_and_shows_its_level() {
    for drum in Drum::ALL {
        let from_a_note = play(&mut DrumSynth::default(), &[(0, drum.note(), 0.7)], 9_600, 512);
        let mut plugin = DrumSynth::default();
        // `play` resets first, which forgets a click made while the plugin wasn't running.
        plugin.shared.clicks[drum as usize].store(0.7, Ordering::Relaxed);
        assert_eq!(peak(&play(&mut plugin, &[], 512, 512)[0]), 0.0);
        plugin.shared.clicks[drum as usize].store(0.7, Ordering::Relaxed);
        assert!(run(&mut plugin, &[], 9_600, 512) == from_a_note, "{drum:?} differs from its note");
        for other in Drum::ALL {
            let shown = plugin.shared.drum_peaks[other as usize].load(Ordering::Relaxed);
            assert_eq!(shown > 0.0, other == drum, "{other:?} shows {shown} after {drum:?}");
        }
        assert_eq!(plugin.shared.output_peaks[0].load(Ordering::Relaxed), peak(&from_a_note[0]));
    }
}

#[test]
fn the_controls_reach_only_their_own_drum() {
    let hits: Vec<_> = Drum::ALL.map(|drum| play(&mut DrumSynth::default(), &[(0, drum.note(), 1.0)], 9_600, 512)).into();
    for drum in Drum::ALL {
        for control in 0..4 {
            let mut plugin = DrumSynth::default();
            let params = plugin.params.clone();
            let params = params.drum(drum);
            match control {
                0 => set(&params.tune, 5.0),
                1 => set(&params.decay, 2.0),
                2 => set(&params.level, util::db_to_gain(-6.0)),
                _ => set(&params.pan, -1.0),
            }
            for other in Drum::ALL {
                let now = play(&mut plugin, &[(0, other.note(), 1.0)], 9_600, 512);
                assert_eq!(now != hits[other as usize], other == drum, "control {control} of {drum:?} on {other:?}");
                if other == drum && control == 3 {
                    assert!(now[0] == hits[other as usize][0] && peak(&now[1]) == 0.0, "{drum:?} isn't on the left");
                }
            }
        }
    }
}

#[test]
fn the_ids_hosts_save_are_these() {
    let ids: Vec<_> = DrumSynthParams::default().param_map().into_iter().map(|(id, ..)| id).collect();
    let mut expected = vec!["volume".to_string()];
    for drum in ["kick", "snare", "clap", "closed-hat", "open-hat", "tom"] {
        expected.extend(["tune", "decay", "level", "pan"].map(|control| format!("{drum}_{control}")));
    }
    assert_eq!(ids, expected);
}

/// Saves short examples as WAV files in the folder `DRUM_EXAMPLES` names, for a listening check.
/// Without it, it does nothing.
#[test]
fn listening_examples() {
    let Ok(folder) = std::env::var("DRUM_EXAMPLES") else { return };
    let save = |name: &str, plugin: &mut DrumSynth, notes: &[(usize, u8, f32)], seconds: f32| {
        let sound = play(plugin, notes, (SR * seconds) as usize, 512);
        let data: Vec<u8> = (0..sound[0].len())
            .flat_map(|i| [sound[0][i], sound[1][i]])
            .flat_map(|x| ((x.clamp(-1.0, 1.0) * 32_767.0) as i16).to_le_bytes())
            .collect();
        let mut file = b"RIFF".to_vec();
        file.extend((36 + data.len() as u32).to_le_bytes());
        file.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
        file.extend((SR as u32).to_le_bytes());
        file.extend((SR as u32 * 4).to_le_bytes());
        file.extend(b"\x04\0\x10\0data");
        file.extend((data.len() as u32).to_le_bytes());
        file.extend(data);
        std::fs::write(std::path::Path::new(&folder).join(name), file).unwrap();
        println!("{name}: peak {:.1} dB", 20.0 * peak(&sound[0]).max(peak(&sound[1])).log10());
    };
    for (n, drum) in Drum::ALL.into_iter().enumerate() {
        // Loud, soft, loud and quick, then tuned down and up.
        let note = drum.note();
        let hits = [(0, note, 1.0), (36_000, note, 0.4), (72_000, note, 1.0), (78_000, note, 0.7), (84_000, note, 1.0)];
        save(&format!("{}-{drum:?}.wav", n + 1).to_lowercase(), &mut DrumSynth::default(), &hits, 3.0);
    }
    // Two bars at 110 BPM, twice, with a fill on the toms. A sixteenth is 6545 samples.
    let mut notes = Vec::new();
    let rows: [(u8, &str); 6] = [
        (36, "X.....x.X.......X.....x.X..x...."),
        (38, "....X.......X.......X.......X.xX"),
        (39, "............x...............x..."),
        (42, "X.x.X.x.X.x.X...X.x.X.x.X.x.X..."),
        (46, "..............x...............x."),
        (45, "..........................x.xx.."),
    ];
    for bar in 0..2 {
        for (note, steps) in rows {
            for (step, hit) in steps.chars().enumerate().filter(|(_, hit)| *hit != '.') {
                notes.push(((bar * 32 + step) * 6_545, note, if hit == 'X' { 0.95 } else { 0.6 }));
            }
        }
    }
    notes.sort_by_key(|(at, ..)| *at);
    let mut kit = DrumSynth::default();
    set(&kit.params.volume, util::db_to_gain(-5.0));
    save("7-beat.wav", &mut kit, &notes, 9.6);
    // The same beat with every drum moved.
    for (drum, tune, decay, pan) in [
        (Drum::Kick, -3.0, 2.0, 0.0),
        (Drum::Snare, 4.0, 0.6, 0.0),
        (Drum::Clap, 3.0, 1.8, -0.3),
        (Drum::ClosedHat, 5.0, 0.6, 0.4),
        (Drum::OpenHat, 5.0, 1.5, 0.4),
        (Drum::Tom, -5.0, 1.5, -0.4),
    ] {
        let params = kit.params.drum(drum);
        set(&params.tune, tune);
        set(&params.decay, decay);
        set(&params.pan, pan);
    }
    save("8-beat-retuned.wav", &mut kit, &notes, 9.6);
}
