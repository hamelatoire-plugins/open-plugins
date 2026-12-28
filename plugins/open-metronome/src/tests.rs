//! Plays the whole plugin as a host does, and measures what comes out.

use super::*;
use nice_assert_no_alloc::assert_no_alloc;
use nice_plug::context::process::{SendEventError, Transport};
use nice_plug::context::PluginApi;

const RATE: f32 = 48_000.0;
/// Samples in a beat at the host's 120 BPM.
const BEAT: usize = 24_000;

struct Context(Transport);

impl ActivateContext<Metronome> for Context {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Clap
    }
    fn execute(&self, _: ()) {}
    fn set_latency_samples(&self, _: u32) {}
    fn set_current_voice_capacity(&self, _: u32) {}
}

impl ProcessContext<Metronome> for Context {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Clap
    }
    fn execute_background(&self, _: ()) {}
    fn execute_gui(&self, _: ()) {}
    fn transport(&self) -> &Transport {
        &self.0
    }
    fn next_event(&mut self) -> Option<PluginNoteEvent<Metronome>> {
        None
    }
    fn try_send_event(&mut self, event: PluginNoteEvent<Metronome>) -> Result<(), (PluginNoteEvent<Metronome>, SendEventError)> {
        Err((event, SendEventError::HostBufferFull))
    }
    fn set_latency_samples(&self, _: u32) {}
    fn request_restart(&self) {}
    fn set_current_voice_capacity(&self, _: u32) {}
}

fn set<P: Param>(param: &P, value: P::Plain) {
    // SAFETY: `param` outlives the pointer, and nothing else uses it meanwhile.
    unsafe { param.as_ptr()._internal_set_normalized_value(param.preview_normalized(value)) };
}

/// Activates the plugin with its parameters as they are now.
fn start(plugin: &mut Metronome) {
    for (_, param, _) in plugin.params.param_map() {
        // SAFETY: the plugin keeps its parameters alive.
        unsafe { param._internal_update_smoother(RATE, true) };
    }
    let config = BufferConfig { sample_rate: RATE, min_buffer_size: None, max_buffer_size: 512, process_mode: ProcessMode::Realtime };
    assert!(plugin.activate(&Metronome::AUDIO_IO_LAYOUTS[0], &config, &mut Context(Transport::new(RATE))));
    plugin.reset();
}

/// Plays `input` on both channels in blocks of 512, in 4/4 at 120 BPM from beat one.
fn play(plugin: &mut Metronome, playing: bool, input: &[f32]) -> [Vec<f32>; 2] {
    let mut out = [input.to_vec(), input.to_vec()];
    for start in (0..input.len()).step_by(512) {
        let n = 512.min(input.len() - start);
        let mut transport = Transport::new(RATE);
        transport.playing = playing;
        transport.tempo = Some(120.0);
        transport.time_sig_numerator = Some(4);
        transport.time_sig_denominator = Some(4);
        transport.pos_beats = Some(if playing { start as f64 / BEAT as f64 } else { 0.0 });
        let mut buffer = Buffer::default();
        // SAFETY: both slices have `n` samples and outlive the buffer.
        unsafe { buffer.set_slices(n, |slices| slices.extend(out.iter_mut().map(|c| &mut c[start..start + n]))) };
        let (mut context, mut aux) = (Context(transport), AuxiliaryBuffers { inputs: &mut [], outputs: &mut [] });
        let status = assert_no_alloc(|| plugin.process(&mut buffer, &mut aux, &mut context));
        assert_eq!(status, ProcessStatus::KeepAlive, "a host may put it to sleep");
    }
    out
}

fn peak_db(samples: &[f32]) -> f32 {
    20.0 * samples.iter().fold(0.0_f32, |peak, x| peak.max(x.abs())).log10()
}

/// The first sample of each sound after at least 1,000 of silence.
fn onsets(samples: &[f32]) -> Vec<usize> {
    let mut last = None;
    let mut found = Vec::new();
    for (i, x) in samples.iter().enumerate() {
        if *x != 0.0 {
            if last.is_none_or(|last| i - last > 1_000) {
                found.push(i);
            }
            last = Some(i);
        }
    }
    found
}

#[test]
fn the_sound_of_every_click_starts_on_the_beats_exact_sample() {
    for sound in [SoundChoice::Click, SoundChoice::Beep, SoundChoice::Wood, SoundChoice::Noise] {
        let mut plugin = Metronome::default();
        set(&plugin.params.sound, sound);
        set(&plugin.params.subdivision, Subdivision::Two);
        start(&mut plugin);
        let [left, right] = play(&mut plugin, true, &vec![0.0; 4 * BEAT]);
        let expected: Vec<usize> = (0..8).map(|i| i * BEAT / 2).collect();
        assert_eq!(onsets(&left), expected, "{sound:?}");
        assert_eq!(left, right);
    }
}

#[test]
fn each_beat_plays_at_its_own_level() {
    let mut plugin = Metronome::default();
    let params = plugin.params.clone();
    set(&params.sound, SoundChoice::Beep);
    set(&params.level, -6.0);
    for (beat, play) in params.bar.iter().zip([Beat::Normal, Beat::Accent, Beat::Off, Beat::Quiet]) {
        set(&beat.play, play);
    }
    set(&params.subdivision, Subdivision::Two);
    set(&params.sub_level, -20.0);
    start(&mut plugin);
    let [left, _] = play(&mut plugin, true, &vec![0.0; 4 * BEAT]);
    // Level is an accent's peak; a beep peaks within a tenth of a dB of full scale.
    let expected = [-10.0, -26.0, -6.0, -26.0, f32::NEG_INFINITY, -26.0, -20.0, -26.0];
    for (i, expected) in expected.into_iter().enumerate() {
        let db = peak_db(&left[i * BEAT / 2..(i + 1) * BEAT / 2]);
        assert!(db == expected || (db - expected).abs() < 0.2, "half beat {i} peaks at {db:.2} dB, not {expected}");
    }
}

#[test]
fn pan_turns_the_other_side_down_and_leaves_the_input_alone() {
    for (pan, left_gain, right_gain) in [(0.0, 1.0, 1.0), (-1.0, 1.0, 0.0), (1.0, 0.0, 1.0), (0.5, 0.5, 1.0)] {
        let mut plugin = Metronome::default();
        set(&plugin.params.pan, pan);
        start(&mut plugin);
        let [left, right] = play(&mut plugin, true, &[0.0; 2_000]);
        let mut centred = Metronome::default();
        start(&mut centred);
        let [centre, _] = play(&mut centred, true, &[0.0; 2_000]);
        for i in 0..centre.len() {
            assert!((left[i] - left_gain * centre[i]).abs() < 1e-6 && (right[i] - right_gain * centre[i]).abs() < 1e-6, "pan {pan}");
        }
        let input = vec![0.25; 2_000];
        set(&plugin.params.on, false);
        start(&mut plugin);
        assert_eq!(play(&mut plugin, true, &input), [input.clone(), input]);
    }
}

#[test]
fn between_clicks_the_input_passes_bit_for_bit() {
    let input: Vec<f32> = (0..2 * BEAT).map(|i| (i as f32 * 0.03).sin() * 0.7).collect();
    let mut plugin = Metronome::default();
    start(&mut plugin);
    let [left, _] = play(&mut plugin, true, &input);
    let after_the_click = (Sound::Click.seconds() * RATE) as usize;
    assert_eq!(left[after_the_click..BEAT], input[after_the_click..BEAT]);
    assert_ne!(left[..after_the_click], input[..after_the_click]);
    // With the host stopped nothing clicks, so all of it passes.
    assert_eq!(play(&mut plugin, false, &input)[0], input);
}

#[test]
fn click_only_leaves_no_input_and_switching_to_it_fades() {
    let input = vec![0.5; BEAT];
    let mut plugin = Metronome::default();
    set(&plugin.params.output, Output::ClickOnly);
    start(&mut plugin);
    assert!(play(&mut plugin, false, &input)[0].iter().all(|x| *x == 0.0));

    set(&plugin.params.output, Output::Mix);
    let [left, _] = play(&mut plugin, false, &input);
    // 0.5 over 10 ms is about 0.001 a sample.
    assert!(left.windows(2).all(|w| (w[1] - w[0]).abs() < 0.0011));
    assert_eq!(left[481..], input[481..], "all of it is back after 10 ms");
}

#[test]
fn a_bar_longer_than_16_beats_plays_the_rest_as_normal_beats() {
    let params = MetronomeParams::default();
    assert_eq!(params.click(0, 0), Some((Stress::Accent, 0.0)));
    assert_eq!(params.click(20, 0), Some((Stress::Normal, Stress::Normal.db())));
}

#[test]
fn defaults_match_the_clock_defaults() {
    assert_eq!(MetronomeParams::default().clock(), ClockSettings::default());
}

#[test]
fn the_saved_ids_stay_as_they_are() {
    // ADR 0004: hosts save these. Add to the list, and never change what's on it.
    let mut expected: Vec<String> =
        ["on", "follow", "tempo", "beats", "subdivision", "sub_level", "sound", "level", "pan", "output"].map(String::from).into();
    expected.extend((1..=16).map(|i| format!("beat_{i}")));
    let ids: Vec<String> = MetronomeParams::default().param_map().into_iter().map(|(id, _, _)| id).collect();
    assert_eq!(ids, expected);
    assert_eq!(Follow::ids(), Some(&["host", "host-then-own", "own"][..]));
    assert_eq!(Subdivision::ids(), Some(&["1", "2", "3", "4"][..]));
    assert_eq!(Beat::ids(), Some(&["accent", "normal", "quiet", "off"][..]));
    assert_eq!(SoundChoice::ids(), Some(&["click", "beep", "wood", "noise"][..]));
    assert_eq!(Output::ids(), Some(&["mix", "click"][..]));
    assert_eq!(Metronome::CLAP_ID, "com.hamelatoire.metronome");
    assert_eq!(&Metronome::VST3_CLASS_ID, b"HamelatoireMetro");
}

#[test]
fn the_window_is_told_the_beat_and_the_time_signature() {
    let mut plugin = Metronome::default();
    start(&mut plugin);
    play(&mut plugin, true, &vec![0.0; 2 * BEAT + 100]);
    assert_eq!(plugin.shared.beat.load(Ordering::Relaxed), 2);
    assert_eq!(plugin.shared.beats.load(Ordering::Relaxed), 4);
    assert_eq!(plugin.shared.tempo.load(Ordering::Relaxed), 120.0);
    play(&mut plugin, false, &[0.0; 512]);
    assert_eq!(plugin.shared.beat.load(Ordering::Relaxed), NO_BEAT);
}
