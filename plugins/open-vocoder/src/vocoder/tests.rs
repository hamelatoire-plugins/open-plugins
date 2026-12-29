use super::bank::{HIGHEST_HZ, LOWEST_HZ};
use super::*;
use reverb_blocks::measure::{level_at, noise, rms_db, sine};
use std::f32::consts::{PI, TAU};

const SR: f32 = 48_000.0;
const WAVES: [Wave; 3] = [Wave::Saw, Wave::Noise, Wave::SawAndNoise];

/// Plays `input` on both channels from a fresh start, and returns the left one.
fn play_at(sample_rate: f32, s: &Settings, input: &[f32]) -> Vec<f32> {
    let mut engine = Vocoder::new(sample_rate);
    play(&mut engine, s, input)
}

fn play(engine: &mut Vocoder, s: &Settings, input: &[f32]) -> Vec<f32> {
    let one = |&x: &f32| {
        let mut frame = [x; 2];
        engine.process(s, &mut frame);
        assert_eq!(frame[0], frame[1]);
        frame[0]
    };
    input.iter().map(one).collect()
}

/// `input` above the crossover at `hz`, which is what the vocoder replaces.
fn above(input: &[f32], hz: f32) -> Vec<f32> {
    let mut split = TwoWay::<1>::new(SR, hz);
    input.iter().map(|&x| split.split(0, x)[1]).collect()
}

/// A sung vowel at 120 Hz: pulses through a resonance at each of its two formants, in Hz.
fn vowel(formants: [f32; 2]) -> Vec<f32> {
    let mut out = vec![0.0; 48_000];
    for formant in formants {
        let (r, w) = ((-PI * 90.0 / SR).exp(), TAU * formant / SR);
        let (mut y1, mut y2) = (0.0, 0.0);
        for (i, out) in out.iter_mut().enumerate() {
            let pulse = if i % 400 == 0 { 0.4 * w.sin() } else { 0.0 };
            let y = pulse + 2.0 * r * w.cos() * y1 - r * r * y2;
            (y2, y1) = (y1, y);
            *out += y;
        }
    }
    out
}

#[test]
fn a_voice_shapes_the_carrier() {
    // The two vowels' formants, and the carrier's harmonics nearest to them.
    let s = Settings { pitch_hz: 200.0, ..Settings::default() };
    let harmonics = |formants| {
        let out = play_at(SR, &s, &vowel(formants));
        [600.0, 1_000.0, 2_400.0].map(|hz| 20.0 * level_at(&out[24_000..], SR, hz).log10())
    };
    let ah = harmonics([700.0, 1_100.0]);
    let ee = harmonics([270.0, 2_300.0]);
    assert!(ah[0] > ee[0] + 9.0 && ah[1] > ee[1] + 9.0, "ah {ah:?}, ee {ee:?} dB");
    assert!(ee[2] > ah[2] + 9.0, "ah {ah:?}, ee {ee:?} dB");
}

#[test]
fn the_output_has_the_carriers_pitch_and_not_the_inputs() {
    // 1,000 Hz is no harmonic of 110 Hz. The nearest are 990 and 1,100.
    let out = play_at(SR, &Settings::default(), &sine(1_050.0, 0.5, SR, 1.0));
    let out = &out[24_000..];
    let [below, input, above] = [990.0, 1_050.0, 1_100.0].map(|hz| level_at(out, SR, hz));
    assert!(below > 30.0 * input && above > 30.0 * input, "{below} {input} {above}");
}

#[test]
fn the_lows_are_the_inputs_own() {
    // Two octaves under the crossover, so its slope takes less than 0.1 dB.
    for hz in [25.0, 40.0] {
        for wave in WAVES {
            let out = play_at(SR, &Settings { wave, ..Settings::default() }, &sine(hz, 0.5, SR, 2.0));
            let level = 20.0 * (level_at(&out[48_000..], SR, hz) / 0.5).log10();
            assert!(level.abs() < 0.2, "{hz} Hz, {wave:?}: {level} dB");
        }
    }
}

#[test]
fn the_lows_stay_full_at_every_mix() {
    for hz in [40.0, 80.0, 100.0] {
        let input = sine(hz, 0.5, SR, 2.0);
        for mix in [0.01, 0.25, 0.5, 0.67, 0.9] {
            let out = play_at(SR, &Settings { mix, ..Settings::default() }, &input);
            let level = 20.0 * (level_at(&out[48_000..], SR, hz) / 0.5).log10();
            // The crossover's own slope takes 1.6 dB at 100 Hz, once the input above it is gone.
            assert!((-2.0..1.0).contains(&level), "{hz} Hz at a mix of {mix}: {level} dB");
        }
    }
}

#[test]
fn the_vocoded_sound_is_as_loud_as_what_it_replaces() {
    // At both ends of the pitch, with each wave, for a steady noise and for a voice.
    let inputs = [noise(96_000, 5).iter().map(|x| 0.3 * x).collect::<Vec<_>>(), vowel([700.0, 1_100.0])];
    for (i, input) in inputs.iter().enumerate() {
        // The bands stop just above 8 kHz.
        let mut top = TwoWay::<1>::new(SR, 9_000.0);
        let input: Vec<f32> = input.iter().map(|&x| top.split(0, x)[0]).collect();
        let replaced = rms_db(&above(&input, 150.0)[24_000..]);
        for wave in WAVES {
            for pitch_hz in [40.0, 110.0, 400.0] {
                let out = play_at(SR, &Settings { wave, pitch_hz, ..Settings::default() }, &input);
                let change = rms_db(&above(&out, 150.0)[24_000..]) - replaced;
                assert!(change.abs() < 4.0, "input {i}, {wave:?} at {pitch_hz} Hz: {change} dB");
            }
        }
    }
}

#[test]
fn every_part_of_the_range_comes_through_at_a_similar_level() {
    // Noise through noise, so no harmonic falls in or out of a band.
    let s = Settings { wave: Wave::Noise, release_ms: 200.0, ..Settings::default() };
    let mut hz = 2.0 * LOWEST_HZ as f32;
    while hz < HIGHEST_HZ as f32 {
        let out = play_at(SR, &s, &sine(hz, 0.5, SR, 1.0));
        let change = rms_db(&out[24_000..]) - rms_db(&sine(hz, 0.5, SR, 1.0));
        assert!(change.abs() < 4.0, "{hz} Hz: {change} dB");
        hz *= 1.15;
    }
}

#[test]
fn mix_zero_is_bit_transparent() {
    let input = noise(4_800, 1);
    let s = Settings { mix: 0.0, wave: Wave::SawAndNoise, ..Settings::default() };
    let mut engine = Vocoder::new(SR);
    assert_eq!(play(&mut engine, &s, &input), input);
    // And again once a mix has faded back to it.
    play(&mut engine, &Settings { mix: 1.0, ..s }, &input);
    play(&mut engine, &s, &input);
    assert_eq!(play(&mut engine, &s, &input), input);
}

#[test]
fn a_click_comes_out_at_once() {
    let mut input = vec![0.0; 100];
    input[10] = 1.0;
    let out = play_at(SR, &Settings::default(), &input);
    assert!(out[..10].iter().all(|&y| y == 0.0));
    assert!(out[10] != 0.0);
}

#[test]
fn with_no_input_the_carrier_is_silent() {
    for wave in WAVES {
        let out = play_at(SR, &Settings { wave, ..Settings::default() }, &[0.0; 4_800]);
        assert!(out.iter().all(|&y| y == 0.0));
    }
}

#[test]
fn a_note_ends_in_exact_silence() {
    let mut engine = Vocoder::new(SR);
    let s = Settings { wave: Wave::SawAndNoise, ..Settings::default() };
    play(&mut engine, &s, &noise(4_800, 3));
    let tail = play(&mut engine, &s, &[0.0; 96_000]);
    assert!(tail.iter().all(|y| !y.is_subnormal()));
    assert!(tail[95_000..].iter().all(|&y| y == 0.0));
}

#[test]
fn attack_and_release_set_how_fast_the_bands_move() {
    // A burst at 1 kHz: how long the level takes to come within 12 dB of the held note, and to fall 12 dB from it.
    let mut input = sine(1_000.0, 0.5, SR, 1.0);
    input.extend([0.0; 48_000]);
    let times = |attack_ms, release_ms| {
        let s = Settings { pitch_hz: 400.0, attack_ms, release_ms, ..Settings::default() };
        let out = play_at(SR, &s, &input);
        let levels: Vec<f32> = out.chunks(120).map(rms_db).collect();
        // One cycle of the saw at a time, so its level is steady.
        let held = rms_db(&out[24_000..48_000]) - 12.0;
        let up = levels.iter().position(|&l| l > held).unwrap();
        let down = levels[400..].iter().position(|&l| l < held).unwrap();
        (up as f32 * 2.5, down as f32 * 2.5)
    };
    let (fast_up, fast_down) = times(1.0, 5.0);
    let (slow_up, slow_down) = times(50.0, 500.0);
    assert!(fast_up <= 4.0 && (8.0..40.0).contains(&slow_up), "{fast_up} ms, {slow_up} ms");
    // 12 dB is 1.4 time constants: 7 ms and 700 ms.
    assert!(fast_down < 25.0 && (400.0..800.0).contains(&slow_down), "{fast_down} ms, {slow_down} ms");
}

#[test]
fn each_channel_has_its_own_envelopes() {
    let mut engine = Vocoder::new(SR);
    for x in noise(4_800, 2) {
        let mut frame = [x, 0.0];
        engine.process(&Settings::default(), &mut frame);
        assert_eq!(frame[1], 0.0);
    }
}

#[test]
fn it_sounds_the_same_at_every_sample_rate() {
    for wave in [Wave::Saw, Wave::Noise] {
        let at = |sr: f32| {
            let out = play_at(sr, &Settings { wave, ..Settings::default() }, &sine(1_000.0, 0.5, sr, 1.0));
            rms_db(&out[out.len() / 2..])
        };
        let at_48 = at(SR);
        for sr in [44_100.0, 96_000.0, 192_000.0] {
            let here = at(sr);
            assert!((here - at_48).abs() < 1.0, "{wave:?} at {sr} Hz: {here} dB, against {at_48} dB");
        }
    }
}

#[test]
fn moving_every_control_never_clicks() {
    // A 60 Hz note, which the bands barely hear, so a click has nothing to hide behind.
    let mut engine = Vocoder::new(SR);
    let (mut top, mut peak) = (TwoWay::<1>::new(SR, 12_000.0), 0.0f32);
    for (i, x) in sine(60.0, 0.5, SR, 3.0).into_iter().enumerate() {
        let sweep = 0.5 - 0.5 * (TAU * i as f32 / 12_000.0).cos();
        let s = Settings {
            mix: (2.0 * sweep - 1.0).max(0.0),
            output_gain: 1.0,
            wave: WAVES[i / 7_000 % 3],
            pitch_hz: 40.0 * 10f32.powf(sweep),
            attack_ms: 1.0 + 49.0 * sweep,
            release_ms: 5.0 + 495.0 * sweep,
            clean_lows_hz: 80.0 + 170.0 * sweep,
        };
        let mut frame = [x; 2];
        engine.process(&s, &mut frame);
        let high = top.split(0, frame[0])[1];
        if i > 4_800 {
            peak = peak.max(high.abs());
        }
    }
    assert!(peak < 0.003, "{peak}");
}

#[test]
fn no_nans_or_subnormals_at_extreme_settings_or_sample_rates() {
    for sr in [8_000.0, 44_100.0, 192_000.0] {
        for (pitch_hz, ms, clean_lows_hz) in [(40.0, 1.0, 80.0), (400.0, 500.0, 250.0)] {
            for wave in WAVES {
                let s = Settings { wave, pitch_hz, attack_ms: ms, release_ms: ms, clean_lows_hz, output_gain: 4.0, mix: 1.0 };
                let mut engine = Vocoder::new(sr);
                for (i, x) in noise(12_000, 4).into_iter().enumerate() {
                    let x = if i % 1_000 == 0 { [f32::NAN, f32::INFINITY, f32::MAX][i / 1_000 % 3] } else { x };
                    let mut frame = [x, -x];
                    engine.process(&s, &mut frame);
                    assert!(frame.iter().all(|y| y.is_finite() && !y.is_subnormal()), "{sr} {s:?} {frame:?}");
                }
            }
        }
    }
}

#[test]
fn reset_starts_from_silence() {
    let s = Settings { wave: Wave::SawAndNoise, ..Settings::default() };
    let mut engine = Vocoder::new(SR);
    let first = play(&mut engine, &s, &noise(12_000, 6));
    engine.reset();
    assert_eq!(play(&mut engine, &s, &noise(12_000, 6)), first);
}

#[test]
fn processing_never_allocates() {
    let mut engine = Vocoder::new(SR);
    nice_assert_no_alloc::assert_no_alloc(|| {
        for i in 0..10_000 {
            let s = Settings { wave: WAVES[i / 100 % 3], pitch_hz: 40.0 + (i % 300) as f32, ..Settings::default() };
            engine.process(&s, &mut [(i as f32 * 0.05).sin(); 2]);
        }
        engine.reset();
    });
}
