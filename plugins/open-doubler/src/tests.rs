//! The engine, measured on made-up signals, and the plugin's defaults, presets and identities.

use crate::engine::*;
use crate::presets::{KEPT, PRESETS};
use crate::voice::HARD_MS;
use crate::{play_frame, DoublerParams, OpenDoubler};
use nice_plug::prelude::*;
use reverb_blocks::measure::{noise, peak_hz, sine};
use std::f32::consts::TAU;

const RATES: [f32; 4] = [44_100.0, 48_000.0, 96_000.0, 192_000.0];

/// One voice, hard left at 0 dB, with no dry sound, drift or cuts.
fn alone(delay_ms: f32, detune_cents: f32) -> Settings {
    let mut settings = Settings {
        timing_drift_ms: 0.0,
        pitch_drift_cents: 0.0,
        low_cut_hz: 20.0,
        high_cut_hz: 20_000.0,
        dry_db: DRY_OFF_DB,
        ..Settings::default()
    };
    settings.voices.iter_mut().for_each(|voice| voice.on = false);
    settings.voices[0] = VoiceSettings { on: true, delay_ms, detune_cents, level_db: 0.0, pan: -1.0 };
    settings
}

fn engine(settings: &Settings, sample_rate: f32) -> Doubler {
    let mut engine = Doubler::new(sample_rate);
    engine.set(settings);
    engine.reset();
    engine
}

/// Plays a mono take and returns both sides.
fn play(engine: &mut Doubler, take: &[f32]) -> [Vec<f32>; 2] {
    let (left, right) = take.iter().map(|&x| engine.process([x, x])).map(|[l, r]| (l, r)).unzip();
    [left, right]
}

fn db(gain: f32) -> f32 {
    20.0 * gain.log10()
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|x| x * x).sum::<f32>() / x.len() as f32).sqrt()
}

/// Strings of a chord held together, each with its harmonics.
fn chord(samples: usize, sample_rate: f32) -> Vec<f32> {
    let string =
        |hz: f32, i: usize| (1..=10).map(|h| (TAU * (hz * h as f32 * i as f32 / sample_rate).fract()).sin() / h as f32).sum::<f32>();
    (0..samples).map(|i| [82.4, 123.5, 164.8, 207.65].iter().map(|&hz| 0.05 * string(hz, i)).sum()).collect()
}

#[test]
fn a_voice_is_as_late_as_its_delay_at_every_sample_rate() {
    for rate in RATES {
        for delay_ms in [10.0, 33.3, 100.0] {
            let mut take = vec![0.0; (0.2 * rate) as usize];
            take[0] = 1.0;
            let [out, _] = play(&mut engine(&alone(delay_ms, 0.0), rate), &take);
            let peak = (0..out.len()).max_by(|&a, &b| out[a].abs().total_cmp(&out[b].abs())).unwrap();
            // The high cut at 20 kHz has a delay of its own, 0.01 ms.
            assert!((peak as f32 / rate * 1000.0 - delay_ms).abs() < 0.03, "{delay_ms} ms came after {peak} samples at {rate}");
        }
    }
}

#[test]
fn a_voice_is_out_of_tune_by_its_detune_at_every_sample_rate() {
    for (rate, detunes) in [(48_000.0, &[-100.0, -9.0, 0.0, 25.0, 100.0f32][..]), (44_100.0, &[-9.0]), (192_000.0, &[100.0])] {
        for &cents in detunes {
            // The pitch is read to a quarter of a hertz, 0.2 cents here.
            let [out, _] = play(&mut engine(&alone(30.0, cents), rate), &sine(2_000.0, 0.5, rate, 0.7));
            let out = &out[(0.2 * rate) as usize..];
            let hz = peak_hz(out, rate, 2_000.0 * (cents / 1200.0).exp2());
            let measured = 1200.0 * (hz / 2_000.0).log2();
            assert!((measured - cents).abs() < 0.5, "{cents} cents came out as {measured} at {rate}");
        }
    }
}

#[test]
fn a_voice_has_its_level_and_its_place() {
    let take = sine(1_000.0, 0.5, 48_000.0, 1.0);
    for (level_db, pan, left, right) in
        [(0.0, -1.0, 0.0, -100.0), (-6.0, 1.0, -100.0, -6.0), (6.0, 0.0, 2.99, 2.99), (0.0, 0.5, -8.34, -0.69)]
    {
        for cents in [0.0, 40.0] {
            let mut settings = alone(20.0, cents);
            (settings.voices[0].level_db, settings.voices[0].pan) = (level_db, pan);
            let out = play(&mut engine(&settings, 48_000.0), &take);
            for (out, expected) in out.iter().zip([left, right]) {
                let level = db(rms(&out[24_000..]) / rms(&take)).max(-100.0);
                assert!((level - expected).abs() < 0.1, "{level_db} dB at {pan}, {cents} cents: {level} dB for {expected}");
            }
        }
    }
}

#[test]
fn the_cuts_sound_as_the_window_draws_them() {
    let settings = Settings { low_cut_hz: 300.0, high_cut_hz: 4_000.0, ..alone(20.0, 0.0) };
    for hz in [100.0, 300.0, 1_000.0, 4_000.0, 9_000.0] {
        let take = sine(hz, 0.5, 48_000.0, 0.5);
        let [out, _] = play(&mut engine(&settings, 48_000.0), &take);
        let drawn: f32 = cuts(48_000.0, settings.cut_hz()).iter().map(|cut| cut.magnitude_db(48_000.0, hz)).sum();
        let heard = db(rms(&out[9_600..]) / rms(&take[9_600..]));
        assert!((heard - drawn).abs() < 0.1, "{hz} Hz is {heard} dB and drawn at {drawn}");
    }
}

#[test]
fn the_take_passes_bit_for_bit_with_the_voices_off() {
    let mut settings = Settings::default();
    settings.voices.iter_mut().for_each(|voice| voice.on = false);
    let mut engine = engine(&settings, 48_000.0);
    for (l, r) in noise(48_000, 1).into_iter().zip(noise(48_000, 2)) {
        assert_eq!(engine.process([l, r]), [l, r]);
    }
}

#[test]
fn the_take_comes_out_at_once_and_untouched_with_the_voices_on() {
    // The copies are all late, so until the first one arrives there's only the take.
    let mut engine = engine(&Settings::default(), 48_000.0);
    for (l, r) in noise(400, 1).into_iter().zip(noise(400, 2)) {
        assert_eq!(engine.process([l, r]), [l, r]);
    }
}

#[test]
fn a_voice_stays_near_its_delay_however_far_it_is_detuned() {
    for take in [chord(240_000, 48_000.0), noise(240_000, 4), vec![0.0; 240_000]] {
        for cents in [-100.0, -30.0, 8.0, 100.0] {
            let mut engine = engine(&alone(40.0, cents), 48_000.0);
            for &x in &take {
                engine.process([x, x]);
                let slipped = engine.playing()[0].delay_ms - 40.0;
                // The last jump may still be fading while it slips on.
                assert!(slipped.abs() <= HARD_MS as f32 + 0.1, "{cents} cents slipped {slipped} ms");
            }
        }
    }
}

#[test]
fn the_drift_stays_in_its_range() {
    let mut settings = Settings { timing_drift_ms: 6.0, pitch_drift_cents: 12.0, ..Settings::default() };
    settings.voices.iter_mut().for_each(|voice| voice.on = true);
    let mut engine = engine(&settings, 48_000.0);
    let mut reached = [[f32::MAX, f32::MIN]; VOICES];
    for x in noise(960_000, 3) {
        engine.process([x, x]);
        for (i, (now, voice)) in engine.playing().iter().zip(&settings.voices).enumerate() {
            let cents = now.cents - voice.detune_cents;
            assert!(cents.abs() <= 12.001, "voice {} is {cents} cents out", i + 1);
            let late = now.delay_ms - voice.delay_ms;
            assert!(late.abs() <= 6.0 + HARD_MS as f32 + 0.1, "voice {} is {late} ms out", i + 1);
            reached[i] = [reached[i][0].min(cents), reached[i][1].max(cents)];
        }
    }
    for [low, high] in reached {
        assert!(low < -8.0 && high > 8.0, "the pitch only drifted from {low} to {high}");
    }
}

#[test]
fn nothing_clicks_when_a_voice_or_a_setting_changes() {
    let base = Settings::default();
    let voice = |change: fn(&mut VoiceSettings)| {
        let mut settings = base;
        change(&mut settings.voices[0]);
        settings
    };
    let mut everything = base;
    everything.voices = base.voices.map(|v| VoiceSettings { on: !v.on, delay_ms: 95.0, detune_cents: 90.0, level_db: 6.0, pan: -v.pan });
    let changes = [
        ("off", voice(|v| v.on = false)),
        ("delay", voice(|v| v.delay_ms = 90.0)),
        ("detune", voice(|v| v.detune_cents = 100.0)),
        ("level", voice(|v| v.level_db = 6.0)),
        ("pan", voice(|v| v.pan = 1.0)),
        ("timing drift", Settings { timing_drift_ms: 20.0, ..base }),
        ("pitch drift", Settings { pitch_drift_cents: 30.0, ..base }),
        ("dry", Settings { dry_db: DRY_OFF_DB, ..base }),
        ("voices", Settings { voices_db: 12.0, ..base }),
        ("low cut", Settings { low_cut_hz: 1_000.0, ..base }),
        ("high cut", Settings { high_cut_hz: 1_000.0, ..base }),
        ("everything", everything),
    ];
    // A click has a wide spectrum, so it shows as sound far above a low sine.
    let take = sine(220.0, 0.3, 48_000.0, 1.0);
    let above = |settings: [&Settings; 3]| {
        let mut engine = engine(settings[0], 48_000.0);
        let mut out = Vec::new();
        for (i, &x) in take.iter().enumerate() {
            if i % 16_000 == 0 {
                engine.set(settings[i / 16_000]);
            }
            out.push(engine.process([x, x])[0]);
        }
        let mut high = [pedal_blocks::Biquad::new(pedal_blocks::Coeffs::highpass(48_000.0, 6_000.0, 0.707)); 3];
        out.iter().map(|&x| high.iter_mut().fold(x, |x, cut| cut.process(x)).abs()).skip(2_000).fold(0.0, f32::max)
    };
    for (name, change) in changes {
        let click = above([&base, &change, &base]);
        // Setting a gain to nothing at once makes 0.02.
        assert!(click < 0.001, "changing {name} clicks at {click}");
    }
}

#[test]
fn a_jump_keeps_the_level() {
    // Noise is alike nowhere, so its jumps are the hardest.
    let take = noise(480_000, 9);
    let [out, _] = play(&mut engine(&alone(30.0, 100.0), 48_000.0), &take);
    // A fade as long as this one is all in one or two of these.
    for (i, (a, b)) in take.chunks(1_440).zip(out[1_440..].chunks(1_440)).enumerate().skip(4).take(300) {
        let change = db(rms(b) / rms(a));
        assert!(change.abs() < 1.5, "{change} dB at {i}");
    }
}

#[test]
fn an_attack_is_not_played_twice() {
    // Clicks over a held chord, which a jump in the wrong place would double. ADR 0001 has the
    // same count for the grains.
    let mut take = chord(30 * 48_000, 48_000.0);
    let hits: Vec<usize> = (1..85).map(|i| i * 16_000 + (i * i * 911) % 7_000).collect();
    hits.iter().for_each(|&at| take[at] += 1.0);
    let [out, _] = play(&mut engine(&alone(30.0, 10.0), 48_000.0), &take);
    let mut quick = [pedal_blocks::Biquad::new(pedal_blocks::Coeffs::highpass(48_000.0, 6_000.0, 0.707)); 2];
    let out: Vec<f32> = out.iter().map(|&x| quick.iter_mut().fold(x, |x, cut| cut.process(x)).abs()).collect();
    for at in hits {
        let (mut heard, mut i) = (0, at);
        while i < at + 2_400 {
            if out[i] > 0.1 {
                heard += 1;
                i += 48;
            }
            i += 1;
        }
        assert_eq!(heard, 1, "the attack at {at} is heard {heard} times");
    }
}

#[test]
fn folded_to_mono_the_starting_sound_stays_even() {
    let take = noise(20 * 48_000, 5);
    let [left, right] = play(&mut engine(&Settings::default(), 48_000.0), &take);
    let mono: Vec<f32> = left.iter().zip(&right).map(|(l, r)| 0.5 * (l + r)).collect();
    let change = db(rms(&mono) / rms(&take));
    assert!((0.0..1.0).contains(&change), "mono is {change} dB from the take");
    // Averaged over time, no part of the range is hollowed out: the voices move, so their notches do.
    for hz in [100.0, 200.0, 400.0, 800.0, 1_600.0, 3_200.0, 6_400.0] {
        let band = |x: &[f32]| {
            let mut cuts =
                [pedal_blocks::Coeffs::highpass(48_000.0, hz / 1.1, 2.0), pedal_blocks::Coeffs::lowpass(48_000.0, hz * 1.1, 2.0)]
                    .map(pedal_blocks::Biquad::new);
            rms(&x.iter().map(|&x| cuts.iter_mut().fold(x, |x, cut| cut.process(x))).collect::<Vec<_>>())
        };
        let change = db(band(&mono) / band(&take));
        assert!((-0.7..1.5).contains(&change), "{hz} Hz is {change} dB from the take");
    }
}

#[test]
fn the_song_sounds_the_same_each_time_it_plays_from_the_same_place() {
    let mut settings = Settings::default();
    settings.voices.iter_mut().for_each(|voice| voice.on = true);
    let take = chord(96_000, 48_000.0);
    let start = 1_234_567;
    let mut fresh = engine(&settings, 48_000.0);
    fresh.locate(start);
    let first = play(&mut fresh, &take);
    // The same engine, back from further on, after a gap.
    play(&mut fresh, &vec![0.0; 24_000]);
    fresh.locate(start);
    let again = play(&mut fresh, &take);
    let mut elsewhere = engine(&settings, 48_000.0);
    elsewhere.locate(0);
    let other = play(&mut elsewhere, &take);
    let apart = |a: &[Vec<f32>; 2], b: &[Vec<f32>; 2]| a[0].iter().zip(&b[0]).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
    assert!(apart(&first, &again) < 1e-5, "{} apart", apart(&first, &again));
    assert!(apart(&first, &other) > 0.01);
}

#[test]
fn nothing_clicks_when_the_song_moves_even_in_the_middle_of_a_jump() {
    let settings = alone(30.0, 100.0);
    let high = |moves: bool| {
        let mut engine = engine(&settings, 48_000.0);
        let mut cuts = [pedal_blocks::Biquad::new(pedal_blocks::Coeffs::highpass(48_000.0, 6_000.0, 0.707)); 3];
        let mut most = 0.0f32;
        for (i, x) in sine(220.0, 0.3, 48_000.0, 4.0).into_iter().enumerate() {
            // The second move comes in the middle of the 15 ms fade of the first.
            if moves && [0, 300].contains(&(i % 4_001)) {
                engine.locate(i as i64 * 7);
            }
            let out = cuts.iter_mut().fold(engine.process([x, x])[0], |x, cut| cut.process(x));
            most = if i > 2_000 { most.max(out.abs()) } else { 0.0 };
        }
        most
    };
    assert!(high(true) < 0.001, "it clicks at {}, and at {} without the moves", high(true), high(false));
}

#[test]
fn a_host_that_is_a_few_samples_off_does_not_move_the_voices() {
    let take = chord(48_000, 48_000.0);
    let play = |wobble: i64| {
        let mut engine = engine(&Settings::default(), 48_000.0);
        engine.locate(48_000);
        let mut out = Vec::new();
        for (n, block) in take.chunks(480).enumerate() {
            engine.locate(48_000 + n as i64 * 480 + (n as i64 % 3 - 1) * wobble);
            out.extend(block.iter().map(|&x| engine.process([x, x])[0]));
        }
        out
    };
    assert_eq!(play(0), play(2));
}

#[test]
fn a_mono_take_is_spread_on_a_stereo_track_and_folded_down_on_a_mono_one() {
    let settings = Settings::default();
    let (mut mono, mut stereo) = (engine(&settings, 48_000.0), engine(&settings, 48_000.0));
    let mut spread = 0.0f32;
    for x in chord(48_000, 48_000.0) {
        let mut only = x;
        play_frame(&mut mono, true, &mut only, None);
        // A stereo track with a mono input has silence, or anything, in its second channel.
        let (mut left, mut right) = (x, f32::NAN);
        play_frame(&mut stereo, true, &mut left, Some(&mut right));
        assert_eq!(only, 0.5 * (left + right));
        spread = spread.max((left - right).abs());
    }
    assert!(spread > 0.01, "the voices aren't spread out");
}

#[test]
fn every_preset_is_about_as_loud_as_the_take() {
    let take = chord(4 * 48_000, 48_000.0);
    for preset in &PRESETS {
        let params = DoublerParams::default();
        preset.apply(&params, &look::headless::Headless::new(1.0, 1.0).gui(), &KEPT);
        assert!(preset.matches(&params, &KEPT), "{} has a value its parameter can't hold", preset.name);
        let [left, right] = play(&mut engine(&params.settings(), 48_000.0), &take);
        let level = db(((rms(&left).powi(2) + rms(&right).powi(2)) / 2.0).sqrt() / rms(&take));
        assert!((0.0..4.0).contains(&level), "{} is {level} dB from the take", preset.name);
    }
}

#[test]
fn a_preset_names_only_parameters_there_are_and_the_first_is_the_starting_sound() {
    let ids: Vec<String> = DoublerParams::default().param_map().into_iter().map(|(id, _, _)| id).collect();
    for preset in &PRESETS {
        assert!(preset.values.iter().all(|(id, _)| ids.iter().any(|i| i == id) && !KEPT.contains(id)), "{}", preset.name);
        assert_eq!(preset.values.len(), ids.len() - KEPT.len(), "{}", preset.name);
    }
    assert!(PRESETS[0].matches(&DoublerParams::default(), &KEPT));
}

#[test]
fn defaults_match_the_engine_defaults() {
    assert_eq!(DoublerParams::default().settings(), Settings::default());
}

#[test]
fn saved_identities_are_the_ones_the_adr_lists() {
    // ADR 0003.
    let mut ids: Vec<String> = DoublerParams::default().param_map().into_iter().map(|(id, _, _)| id).collect();
    let mut listed: Vec<String> =
        (1..=4).flat_map(|v| ["on", "delay", "detune", "level", "pan"].map(|what| format!("v{v}_{what}"))).collect();
    listed.extend(["timing_drift", "pitch_drift", "low_cut", "high_cut", "dry", "voices"].map(str::to_owned));
    ids.sort();
    listed.sort();
    assert_eq!(ids, listed);
    assert_eq!(OpenDoubler::CLAP_ID, "com.hamelatoire.doubler");
    assert_eq!(&OpenDoubler::VST3_CLASS_ID, b"HamelatoireDoubl");
    assert_eq!(OpenDoubler::NAME, "Open Doubler");
}
