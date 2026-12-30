//! What the harmonics from the whole low end do to a signal, measured (ADR 0003).

use crate::engine::{Engine, Settings};
use crate::tests::{added, amp, db, plucks, run, run_at, sine, HALF, N, SR};
use crate::whole::{harmonic_levels, original_db, WholeSettings, LOW_DB};
use pedal_blocks::{Biquad, Coeffs};
use std::f32::consts::TAU;

fn whole(whole: WholeSettings) -> Settings {
    Settings { harmonics: true, from_whole: true, whole, ..Settings::default() }
}

/// Only the harmonics of `x`: the difference their polarity makes, so whatever else the settings
/// do to the low end is left out.
fn harmonics(s: &Settings, x: &[f32]) -> Vec<f32> {
    let flipped = Settings { whole: WholeSettings { invert: !s.whole.invert, ..s.whole }, ..*s };
    run(s, x, x).0.iter().zip(run(&flipped, x, x).0).map(|(a, b)| 0.5 * (a - b)).collect()
}

fn mix(parts: &[&[f32]]) -> Vec<f32> {
    (0..parts[0].len()).map(|i| parts.iter().map(|p| p[i]).sum()).collect()
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |p, v| p.max(v.abs()))
}

/// The level around a moment, over 24 ms.
fn level_at(x: &[f32], seconds: f32) -> f32 {
    let (at, half) = ((seconds * SR) as usize, (0.012 * SR) as usize);
    rms(&x[at.saturating_sub(half)..at + half])
}

/// The power that isn't within 2 Hz of a harmonic of one of the notes, beside all of it, in dB.
fn mud(y: &[f32], notes: &[f32]) -> f32 {
    let (mut right, mut wrong) = (0.0, 0.0);
    for hz in 21..700u32 {
        let power = amp(y, hz as f32, SR).powi(2);
        let near = |note: u32| hz % note <= 2 || hz % note >= note - 2;
        *(if notes.iter().any(|&n| near(n as u32)) { &mut right } else { &mut wrong }) += power;
    }
    10.0 * (wrong / (right + wrong)).log10()
}

/// Fast notes, 125 ms each: 16ths at 120 BPM.
const FAST: [f32; 4] = [41.2, 49.0, 55.0, 61.7];
const FAST_STEP: usize = 6_000;

fn fast_notes() -> Vec<f32> {
    (0..N)
        .map(|i| {
            let t = (i % FAST_STEP) as f32 / SR;
            0.2 * (-t / 0.3).exp() * (1.0 - (-t / 0.002).exp()) * (TAU * FAST[(i / FAST_STEP) % 4] * t).sin()
        })
        .collect()
}

/// A kick that falls from 150 to 45 Hz.
fn kick(level: f32) -> Vec<f32> {
    let mut phase = 0.0f64;
    (0..N)
        .map(|i| {
            let t = (i % HALF) as f32 / SR;
            phase = if i % HALF == 0 { 0.0 } else { (phase + (45.0 + 105.0 * (-t / 0.03).exp()) as f64 / SR as f64) % 1.0 };
            level * (-t / 0.2).exp() * (TAU * phase as f32).sin()
        })
        .collect()
}

/// A kick, a bass, a chord and a noisy top: a mix, more or less.
fn full_mix() -> Vec<f32> {
    let mut seed = 1u32;
    let noise: Vec<f32> = (0..N)
        .map(|i| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            0.05 * (-((i % 12_000) as f32) / 2_000.0).exp() * (seed as f32 / u32::MAX as f32 * 2.0 - 1.0)
        })
        .collect();
    let bass: Vec<f32> = plucks(&[41.2], 1.0).iter().map(|x| 1.2 * x).collect();
    mix(&[&kick(0.5), &bass, &sine(330.0, 0.04), &sine(415.3, 0.04), &sine(493.9, 0.04), &noise])
}

/// The Full Mix preset.
fn for_a_mix() -> Settings {
    let w = WholeSettings { limit_db: -15.0, low_db: -3.0, tone: 0.7, cut_hz: 120.0, final_cut_hz: 40.0, ..Default::default() };
    Settings { harmonics_db: 3.0, ..whole(w) }
}

/// What a small speaker plays: nothing below 150 Hz.
fn small_speaker(x: &[f32]) -> Vec<f32> {
    let mut speaker = [0.541, 1.307].map(|q| Biquad::new(Coeffs::highpass(SR, 150.0, q)));
    x.iter().map(|&x| speaker.iter_mut().fold(x, |x, f| f.process(x))).collect()
}

#[test]
fn both_kinds_are_as_loud_at_the_same_level() {
    let x = sine(42.0, 0.4);
    let tracked = rms(&added(&Settings { harmonics: true, ..Settings::default() }, &x)[HALF..]);
    for tone in [0.0, 0.5, 1.0] {
        let y = harmonics(&whole(WholeSettings { tone, ..Default::default() }), &x);
        let more = db(rms(&y[HALF..]) / tracked);
        assert!(more.abs() < 1.5, "{more} dB louder at tone {tone}");
    }
}

#[test]
fn every_note_gets_the_same_level_of_each_harmonic() {
    let levels = harmonic_levels(0.5);
    let mut most = 0.0f32;
    for hz in [31.0, 35.0, 39.0, 41.0, 44.0, 49.0, 55.0, 58.0, 65.0, 73.0] {
        let y = harmonics(&whole(WholeSettings { below_hz: 300.0, ..Default::default() }), &sine(hz, 0.4));
        for (n, level) in levels.iter().enumerate().take(3) {
            most = most.max(db(amp(&y[HALF..], (n + 2) as f32 * hz, SR) / 0.4 / level).abs());
        }
    }
    println!("harmonics 2 to 4 are within {most:.2} dB of their levels");
    assert!(most < 1.6, "{most} dB off");
}

#[test]
fn the_tone_goes_from_tight_to_rich() {
    let share = |tone| {
        let y = harmonics(&whole(WholeSettings { tone, ..Default::default() }), &sine(41.0, 0.4));
        db(amp(&y[HALF..], 8.0 * 41.0, SR) / amp(&y[HALF..], 2.0 * 41.0, SR))
    };
    let (tight, rich) = (share(0.0), share(1.0));
    println!("harmonic 8 beside harmonic 2: {tight:.1} dB tight, {rich:.1} dB rich");
    assert!(tight < -45.0 && rich > -12.0, "{tight} and {rich} dB");
}

/// Aliasing would be at frequencies that aren't harmonics.
#[test]
fn a_note_gets_its_harmonics_and_nothing_else_at_every_sample_rate() {
    for sample_rate in [44_100.0f32, 48_000.0, 96_000.0, 192_000.0] {
        let n = sample_rate as usize;
        let s = whole(WholeSettings { tone: 1.0, below_hz: 300.0, ..Default::default() });
        let hz = 98.0;
        let x: Vec<f32> = (0..n).map(|i| 0.5 * (TAU * ((hz as f64 * i as f64 / sample_rate as f64) % 1.0) as f32).sin()).collect();
        let flipped = Settings { whole: WholeSettings { invert: true, ..s.whole }, ..s };
        let y: Vec<f32> =
            run_at(sample_rate, &s, &x, &x).0.iter().zip(run_at(sample_rate, &flipped, &x, &x).0).map(|(a, b)| 0.5 * (a - b)).collect();
        let mut rest = y[n / 2..].to_vec();
        // Past the eighth, what little there is comes from the tone's mirror image in each band.
        for k in 1..=14 {
            let w = std::f64::consts::TAU * (k as f32 * hz) as f64 / sample_rate as f64;
            let (mut re, mut im) = (0.0f64, 0.0f64);
            for (i, v) in rest.iter().enumerate() {
                re += *v as f64 * (w * i as f64).cos();
                im += *v as f64 * (w * i as f64).sin();
            }
            let scale = 2.0 / rest.len() as f64;
            for (i, v) in rest.iter_mut().enumerate() {
                *v -= (scale * (re * (w * i as f64).cos() + im * (w * i as f64).sin())) as f32;
            }
        }
        let left = db(rms(&rest) / rms(&y[n / 2..]));
        println!("{sample_rate} Hz: {left:.1} dB isn't a harmonic; the harmonics are at {:.2} dB", db(rms(&y[n / 2..]) / 0.5));
        assert!(left < -60.0, "{left} dB at {sample_rate}");
    }
}

#[test]
fn a_chord_keeps_its_notes_apart() {
    for (notes, most) in [
        (&[41.0f32, 62.0][..], -14.0),
        (&[55.0, 82.0], -14.0),
        (&[41.0, 103.0], -18.0),
        (&[41.0, 62.0, 83.0], -12.0),
        (&[69.0, 87.0], -6.0),
    ] {
        let tones: Vec<Vec<f32>> = notes.iter().map(|&hz| sine(hz, 0.2)).collect();
        let x = mix(&tones.iter().map(|t| &t[..]).collect::<Vec<_>>());
        let s = whole(WholeSettings { below_hz: 120.0, ..Default::default() });
        let limited = Settings { whole: WholeSettings { limit_db: -14.0, ..s.whole }, ..s };
        let (free, held) = (mud(&harmonics(&s, &x)[HALF..], notes), mud(&harmonics(&limited, &x)[HALF..], notes));
        let tracked = mud(&added(&Settings { from_whole: false, ..s }, &x)[HALF..], notes);
        println!("{notes:?}: {free:.1} dB is neither note's, {held:.1} with 6 dB limited, {tracked:.1} from the tracked note");
        assert!(free < most && held < most + 3.0, "{notes:?}: {free} and {held} dB");
    }
}

#[test]
fn a_note_gets_its_harmonics_as_it_starts() {
    let x = sine(41.0, 0.3);
    let half = |y: &[f32]| (0..500).find(|&ms| level_at(y, ms as f32 / 1000.0) > 0.5 * level_at(y, 1.5)).unwrap_or(500);
    let tracked = half(&added(&Settings { harmonics: true, ..Settings::default() }, &x));
    let y = half(&harmonics(&whole(WholeSettings::default()), &x));
    println!("half the level after {y} ms, {tracked} ms from the tracked note");
    assert!(y < 15 && tracked > 40, "{y} and {tracked} ms");
}

#[test]
fn fast_notes_get_their_own_harmonics() {
    let x = fast_notes();
    let measure = |y: &[f32]| {
        let (mut right, mut last) = (0.0, 0.0);
        for k in 4..16 {
            let note: Vec<f32> = y[k * FAST_STEP..][..FAST_STEP]
                .iter()
                .enumerate()
                .map(|(i, v)| v * (1.0 - (TAU * i as f32 / FAST_STEP as f32).cos()))
                .collect();
            right += amp(&note, 2.0 * FAST[k % 4], SR);
            last += amp(&note, 2.0 * FAST[(k + 3) % 4], SR);
        }
        db(right / last)
    };
    let y = measure(&harmonics(&whole(WholeSettings::default()), &x));
    let tracked = measure(&added(&Settings { harmonics: true, ..Settings::default() }, &x));
    println!("the note over the last one: {y:.1} dB, {tracked:.1} dB from the tracked note");
    assert!(y > 8.5, "only {y} dB");
}

#[test]
fn a_kick_gets_harmonics_all_the_way_down() {
    let x = kick(0.5);
    let y = harmonics(&whole(WholeSettings::default()), &x);
    let tracked = added(&Settings { harmonics: true, ..Settings::default() }, &x);
    let (mut least, mut line) = (0.0f32, String::new());
    for ms in [30, 60, 100, 150, 200] {
        let t = 1.0 + ms as f32 / 1000.0;
        // At 0 dB the harmonics together are 3.7 dB under the note.
        let expected = 0.65 * 0.5 * 0.5f32.sqrt() * (-(t - 1.0) / 0.2).exp();
        let (a, b) = (db(level_at(&y, t) / expected), db(level_at(&tracked, t) / expected));
        least = least.min(a);
        line += &format!(" {ms} ms {a:.1} ({b:.1})");
    }
    println!("beside the kick, and from the tracked note:{line}");
    assert!(least > -4.0, "{least} dB:{line}");
}

#[test]
fn the_original_low_end_goes_down_to_nothing_and_the_rest_stays() {
    for low_db in [0.0, -12.0, LOW_DB.0] {
        let s = whole(WholeSettings { low_db, ..Default::default() });
        for hz in [30.0, 60.0, 119.0, 240.0, 2_000.0] {
            let x = sine(hz, 0.3);
            // The two polarities' mean has no harmonics in it.
            let flipped = Settings { whole: WholeSettings { invert: true, ..s.whole }, ..s };
            let y: Vec<f32> = run(&s, &x, &x).0.iter().zip(run(&flipped, &x, &x).0).map(|(a, b)| 0.5 * (a + b)).collect();
            let (measured, drawn) = (db(amp(&y[HALF..], hz, SR) / 0.3), original_db(&s.whole, hz));
            assert!((measured - drawn).abs() < 0.1, "{hz} Hz at {low_db} dB: {measured} dB, drawn at {drawn}");
        }
    }
    assert!(original_db(&WholeSettings { low_db: LOW_DB.0, ..Default::default() }, 41.0) < -36.0);
}

#[test]
fn the_limiter_holds_the_low_end_and_does_not_bend_it() {
    let s = whole(WholeSettings { limit_db: -12.0, ..Default::default() });
    for hz in [31.0, 41.0, 82.0] {
        let x = sine(hz, 0.8);
        let flipped = Settings { whole: WholeSettings { invert: true, ..s.whole }, ..s };
        let low: Vec<f32> = run(&s, &x, &x).0.iter().zip(run(&flipped, &x, &x).0).map(|(a, b)| 0.5 * (a + b)).collect();
        // What passes the split above it isn't limited: 1.3% at 41 Hz.
        let over = db(peak(&low[HALF..]) / 0.251);
        let third = db(amp(&low[HALF..], 3.0 * hz, SR) / amp(&low[HALF..], hz, SR));
        println!("{hz} Hz: {over:.2} dB over the limit, third harmonic at {third:.1} dB");
        assert!(third < -50.0, "{hz} Hz: third harmonic at {third} dB");
        assert!(hz > 50.0 || over < 0.5, "{hz} Hz: {over} dB over");
    }
}

#[test]
fn a_mix_keeps_its_bass_on_a_small_speaker_with_more_headroom() {
    let x = full_mix();
    let s = for_a_mix();
    let y = run(&s, &x, &x).0;
    let peaks = db(peak(&y) / peak(&x));
    let small = db(rms(&small_speaker(&y)) / rms(&small_speaker(&x)));
    println!("peaks {peaks:.1} dB, on a small speaker {small:+.1} dB");
    assert!(peaks < -2.0 && small > 1.0, "peaks {peaks} dB, small speaker {small} dB");
}

#[test]
fn the_expander_keeps_the_attack_and_leaves_a_steady_note_alone() {
    let gain = |x: &[f32], seconds: f32| {
        let level = |expand| level_at(&harmonics(&whole(WholeSettings { expand, ..Default::default() }), x), seconds);
        db(level(1.0) / level(0.0))
    };
    let note: Vec<f32> = sine(41.0, 0.4).iter().enumerate().map(|(i, x)| x * (-(i as f32) / SR / 0.4).exp()).collect();
    let (attack, tail, steady) = (gain(&note, 0.02), gain(&note, 0.4), gain(&sine(41.0, 0.4), 1.5));
    println!("attack {attack:.1} dB, 0.4 s later {tail:.1} dB, steady {steady:.1} dB");
    assert!(attack > -1.0 && tail < -6.0 && steady.abs() < 0.3, "{attack}, {tail} and {steady} dB");
}

#[test]
fn the_low_cuts_take_the_harmonics_and_then_everything() {
    let x = sine(42.0, 0.4);
    let open = harmonics(&whole(WholeSettings::default()), &x);
    let cut = harmonics(&whole(WholeSettings { cut_hz: 168.0, ..Default::default() }), &x);
    let loss = |n: f32| db(amp(&cut[HALF..], n * 42.0, SR) / amp(&open[HALF..], n * 42.0, SR));
    assert!((loss(2.0) + 24.0).abs() < 0.6 && loss(8.0).abs() < 0.2, "{} and {} dB", loss(2.0), loss(8.0));

    // The sub, which is added before it, is cut too.
    let with = |final_cut_hz| Settings { sub: true, sub_db: 0.0, ..whole(WholeSettings { final_cut_hz, ..Default::default() }) };
    let (open, cut) = (run(&with(20.0), &x, &x).0, run(&with(80.0), &x, &x).0);
    let loss = |hz: f32| db(amp(&cut[HALF..], hz, SR) / amp(&open[HALF..], hz, SR));
    assert!((loss(21.0) + 23.3).abs() < 0.5 && (loss(42.0) + 11.5).abs() < 0.5 && loss(336.0).abs() < 0.2, "{} dB", loss(21.0));
}

#[test]
fn silence_stays_silent_and_the_harmonics_stop_with_the_note() {
    let s = whole(WholeSettings { tone: 1.0, expand: 0.5, final_cut_hz: 40.0, ..Default::default() });
    assert!(run(&s, &[0.0; 4_800], &[0.0; 4_800]).0.iter().all(|&y| y == 0.0));

    let mut x = sine(41.0, 0.4);
    x[HALF..].fill(0.0);
    x.extend(vec![0.0; 10 * HALF]);
    let y = harmonics(&s, &x);
    let left = db(level_at(&y, 1.15) / level_at(&y, 0.9));
    println!("150 ms after a note, its harmonics are at {left:.1} dB");
    assert!(left < -30.0, "{left} dB after 150 ms");
    assert!(run(&s, &x, &x).0[x.len() - 100..].iter().all(|&y| y == 0.0), "it never quite stops");
}

#[test]
fn the_tracked_harmonics_ignore_the_other_kinds_knobs() {
    let x = plucks(&[41.2], 0.5);
    let s = Settings { harmonics: true, sub: true, ..Settings::default() };
    let knobs = WholeSettings { below_hz: 300.0, low_db: -48.0, limit_db: -24.0, final_cut_hz: 200.0, invert: true, ..Default::default() };
    assert_eq!(run(&s, &x, &x), run(&Settings { whole: knobs, ..s }, &x, &x));
}

/// Writes the listening check's files into the folder `LISTEN` names: `LISTEN=<folder> cargo test
/// -p low_end_tools --lib -- --ignored listening`.
#[test]
#[ignore = "writes files for the owner to listen to"]
fn listening_files() {
    let Some(folder) = std::env::var_os("LISTEN") else { return };
    let chord: Vec<f32> = plucks(&[41.2, 61.7], 1.0);
    let held: Vec<f32> = plucks(&[41.2], 1.0);
    let tracked = Settings { harmonics: true, ..Settings::default() };
    let low_end = whole(WholeSettings::default());
    let no_weight = whole(WholeSettings { low_db: LOW_DB.0, cut_hz: 60.0, ..Default::default() });
    let on_mix = for_a_mix();
    for (name, x) in [("bass-note", held), ("bass-16ths", fast_notes()), ("bass-fifth", chord), ("kick", kick(0.5)), ("mix", full_mix())] {
        // Four times over, so there's time to listen.
        let x: Vec<f32> = x.iter().copied().cycle().take(4 * N).collect();
        let versions = [
            ("1-dry", Settings::default()),
            ("2-note", tracked),
            ("3-low-end", low_end),
            ("4-no-weight", no_weight),
            ("5-for-a-mix", on_mix),
        ];
        for (version, s) in versions {
            let mut engine = Engine::new(SR, &s);
            let mut out = Vec::with_capacity(44 + 4 * x.len());
            let bytes = 4 * x.len() as u32;
            out.extend(b"RIFF");
            out.extend((36 + bytes).to_le_bytes());
            out.extend(b"WAVEfmt ");
            out.extend(16u32.to_le_bytes());
            // Floats, one channel.
            out.extend([3u16, 1].map(u16::to_le_bytes).concat());
            out.extend([SR as u32, 4 * SR as u32].map(u32::to_le_bytes).concat());
            out.extend([4u16, 32].map(u16::to_le_bytes).concat());
            out.extend(b"data");
            out.extend(bytes.to_le_bytes());
            for &x in &x {
                let mut frame = [x];
                engine.process(&s, &mut frame);
                out.extend(frame[0].to_le_bytes());
            }
            std::fs::write(std::path::Path::new(&folder).join(format!("{name}-{version}.wav")), out).expect("writing the file");
        }
    }
}
