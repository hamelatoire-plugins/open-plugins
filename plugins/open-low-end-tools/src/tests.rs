//! What the four tools do to a signal, measured, and the parameters and presets.

use super::*;
use crate::presets::{KEPT, PRESETS};
use crate::rumble::response_db;
use std::f32::consts::TAU;
use user_presets::current;

pub(crate) const SR: f32 = 48_000.0;
/// Two seconds: the first settles, the second is measured.
pub(crate) const N: usize = 96_000;
pub(crate) const HALF: usize = 48_000;

pub(crate) fn sine(hz: f32, amp: f32) -> Vec<f32> {
    (0..N).map(|i| amp * (TAU * ((hz as f64 * i as f64 / SR as f64) % 1.0) as f32).sin()).collect()
}

/// Plucked notes with five harmonics that decay together.
pub(crate) fn plucks(notes: &[f32], decay_s: f32) -> Vec<f32> {
    (0..N)
        .map(|i| {
            let t = i as f32 / SR;
            let harmonics = [(1.0, 1.0), (2.0, 0.5), (3.0, 0.33), (4.0, 0.25), (5.0, 0.2)];
            let note = |hz: f32| harmonics.iter().map(|(n, a)| a * (TAU * n * hz * t).sin()).sum::<f32>();
            0.2 * (-t / decay_s).exp() * notes.iter().map(|&hz| note(hz)).sum::<f32>()
        })
        .collect()
}

/// The amplitude of one tone in `x`. Over a second, a tone on a whole number of hertz is exact.
pub(crate) fn amp(x: &[f32], hz: f32, sample_rate: f32) -> f32 {
    let (mut re, mut im) = (0.0f64, 0.0f64);
    let w = std::f64::consts::TAU * hz as f64 / sample_rate as f64;
    for (i, v) in x.iter().enumerate() {
        re += *v as f64 * (w * i as f64).cos();
        im += *v as f64 * (w * i as f64).sin();
    }
    (2.0 * (re * re + im * im).sqrt() / x.len() as f64) as f32
}

pub(crate) fn db(gain: f32) -> f32 {
    20.0 * gain.max(1e-9).log10()
}

pub(crate) fn run_at(sample_rate: f32, s: &Settings, l: &[f32], r: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let mut engine = Engine::new(sample_rate, s);
    l.iter()
        .zip(r)
        .map(|(&l, &r)| {
            let mut frame = [l, r];
            engine.process(s, &mut frame);
            (frame[0], frame[1])
        })
        .unzip()
}

pub(crate) fn run(s: &Settings, l: &[f32], r: &[f32]) -> (Vec<f32>, Vec<f32>) {
    run_at(SR, s, l, r)
}

/// What a tool adds to a mono signal.
pub(crate) fn added(s: &Settings, x: &[f32]) -> Vec<f32> {
    run(s, x, x).0.iter().zip(x).map(|(y, x)| y - x).collect()
}

fn sub(sub_db: f32) -> Settings {
    Settings { sub: true, sub_db, ..Settings::default() }
}

fn rumble(rumble_hz: f32, rumble_steep: bool) -> Settings {
    Settings { rumble: true, rumble_hz, rumble_steep, ..Settings::default() }
}

fn mono(mono_hz: f32) -> Settings {
    Settings { mono: true, mono_hz, ..Settings::default() }
}

/// The frequency of each cycle of `x` in the given seconds, from its upward crossings.
fn cycles(x: &[f32], from_s: f32, to_s: f32) -> Vec<f32> {
    let rises: Vec<f32> = ((from_s * SR) as usize..(to_s * SR) as usize)
        .filter(|&i| x[i - 1] <= 0.0 && x[i] > 0.0)
        .map(|i| i as f32 - x[i] / (x[i] - x[i - 1]))
        .collect();
    rises.windows(2).map(|w| SR / (w[1] - w[0])).collect()
}

fn cents(hz: f32, target: f32) -> f32 {
    1200.0 * (hz / target).log2()
}

#[test]
fn every_tool_off_is_a_bit_exact_bypass() {
    // Whatever the knobs are at.
    let off = Settings { rumble_hz: 40.0, rumble_steep: true, sub_db: 6.0, harmonics_db: 6.0, mono_hz: 300.0, ..Settings::default() };
    let l = plucks(&[41.2], 0.5);
    let r: Vec<f32> = l.iter().enumerate().map(|(i, x)| -0.7 * x + if i % 997 == 0 { 0.9 } else { 0.0 }).collect();
    let (out_l, out_r) = run(&off, &l, &r);
    assert!(out_l.iter().zip(&l).chain(out_r.iter().zip(&r)).all(|(a, b)| a.to_bits() == b.to_bits()));

    // Again after every tool has been on and switched off, with both kinds of harmonics.
    let whole = WholeSettings { final_cut_hz: 60.0, low_db: -12.0, ..off.whole };
    for off in [off, Settings { from_whole: true, whole, ..off }] {
        let mut engine = Engine::new(SR, &off);
        let on = Settings { rumble: true, sub: true, harmonics: true, mono: true, ..off };
        for i in 0..N {
            let mut frame = [l[i], r[i]];
            engine.process(if i < HALF { &on } else { &off }, &mut frame);
            if i >= HALF + (0.02 * SR) as usize {
                assert_eq!((frame[0].to_bits(), frame[1].to_bits()), (l[i].to_bits(), r[i].to_bits()), "changed at {i}");
            }
        }
    }
}

#[test]
fn one_channel_gets_every_tool_but_the_mono_sum() {
    let x = sine(55.0, 0.3);
    let s = Settings { mono: false, rumble: true, sub: true, harmonics: true, ..Settings::default() };
    let stereo = run(&s, &x, &x).0;
    for s in [s, Settings { mono: true, ..s }] {
        let mut engine = Engine::new(SR, &s);
        for (i, &x) in x.iter().enumerate() {
            let mut frame = [x];
            engine.process(&s, &mut frame);
            assert_eq!(frame[0], stereo[i], "at {i}");
        }
    }
}

// ------------------------------------------------------------------ the rumble filter

#[test]
fn the_rumble_filter_falls_12_or_24_db_an_octave() {
    let quiet = |s: &Settings, hz: f32| {
        let x = sine(hz, 0.5);
        db(amp(&run(s, &x, &x).0[HALF..], hz, SR) / 0.5)
    };
    for (steep, slope) in [(false, 12.0), (true, 24.0)] {
        let s = rumble(40.0, steep);
        // From two octaves under the cutoff, where the slope has settled to within 0.1 dB.
        let fall = quiet(&s, 10.0) - quiet(&s, 5.0);
        assert!((fall - slope).abs() < 0.3, "{fall} dB an octave, not {slope}");
        assert!((quiet(&s, 40.0) + 3.01).abs() < 0.05, "{} dB at the cutoff", quiet(&s, 40.0));
        assert!(quiet(&s, 400.0).abs() < 0.01);
    }
    // The default leaves a five-string bass's low B alone.
    assert!(quiet(&rumble(20.0, false), 31.0) > -0.8);
}

#[test]
fn the_rumble_filter_is_what_the_graph_draws_at_every_sample_rate() {
    for sample_rate in [44_100.0f32, 96_000.0, 192_000.0] {
        for (hz, steep) in [(15.0, false), (20.0, true), (40.0, true)] {
            for freq in [10.0, 20.0, 31.0, 100.0] {
                let n = 3 * sample_rate as usize;
                let x: Vec<f32> =
                    (0..n).map(|i| 0.5 * (TAU * ((freq as f64 * i as f64 / sample_rate as f64) % 1.0) as f32).sin()).collect();
                let y = run_at(sample_rate, &rumble(hz, steep), &x, &x).0;
                let measured = db(amp(&y[2 * n / 3..], freq, sample_rate) / 0.5);
                let drawn = response_db(hz, steep, freq, sample_rate);
                assert!((measured - drawn).abs() < 0.05, "{hz} Hz at {sample_rate}: {measured} dB at {freq} Hz, drawn at {drawn}");
            }
        }
    }
}

// ------------------------------------------------------------------ the sub

#[test]
fn the_sub_is_an_octave_below_the_note() {
    for note in [30.87f32, 41.2, 55.0, 82.41, 110.0, 146.83] {
        let y = added(&sub(0.0), &plucks(&[note], 1.0));
        let hz = cycles(&y, 0.3, 1.6);
        let mean = hz.iter().sum::<f32>() / hz.len() as f32;
        assert!(cents(mean, note / 2.0).abs() < 3.0, "{note} Hz gave {mean} Hz");
        assert!(hz.iter().all(|&hz| cents(hz, note / 2.0).abs() < 20.0), "{note} Hz gave {hz:?}");
    }
}

#[test]
fn the_sub_is_as_loud_as_its_level_says() {
    for note in [42.0, 80.0, 110.0] {
        for level in [0.0, -12.0] {
            let y = added(&sub(level), &sine(note, 0.4));
            let measured = db(amp(&y[HALF..], note / 2.0, SR) / 0.4);
            assert!((measured - level).abs() < 0.5, "{measured} dB for {level} dB under {note} Hz");
        }
    }
}

/// Open Bass Pedalboard's prototype set the sine's phase at every other cycle, which left a third
/// harmonic of 16 to 23% and steps 4 to 30 times a sine's (its ADR 0064).
#[test]
fn the_sub_is_a_clean_sine_with_no_clicks() {
    for note in [31.0f32, 41.0, 62.0] {
        let y = added(&sub(0.0), &plucks(&[note], 1.0));
        // A Hann window, since the note decays.
        let part: Vec<f32> =
            y[HALF / 2..][..HALF].iter().enumerate().map(|(i, v)| v * (1.0 - (TAU * i as f32 / HALF as f32).cos())).collect();
        let fundamental = amp(&part, note / 2.0, SR);
        for n in [2.0, 3.0] {
            let share = amp(&part, n * note / 2.0, SR) / fundamental;
            assert!(share < 0.02, "harmonic {n} of the sub under {note} Hz is {share}");
        }
        let peak = y.iter().fold(0.0f32, |p, v| p.max(v.abs()));
        let step = y.windows(2).fold(0.0f32, |s, w| s.max((w[1] - w[0]).abs()));
        let ratio = step / (peak * TAU * note / 2.0 / SR);
        assert!(ratio < 1.6, "the largest step under {note} Hz is {ratio} times a sine's");
    }
}

#[test]
fn the_sub_follows_the_lowest_note_of_a_chord() {
    let y = added(&sub(0.0), &plucks(&[41.2, 61.7], 1.0));
    let hz = cycles(&y, 0.3, 1.6);
    let right = hz.iter().filter(|&&hz| cents(hz, 20.6).abs() < 50.0).count();
    assert!(right as f32 > 0.9 * hz.len() as f32, "{right} of {} cycles: {hz:?}", hz.len());
}

#[test]
fn the_sub_moves_to_a_new_note_within_three_of_its_cycles() {
    for (first, second) in [(41.2f32, 55.0f32), (55.0, 41.2), (41.2, 98.0), (98.0, 41.2), (82.4, 87.3), (30.87, 146.83), (146.83, 30.87)] {
        let mut x = plucks(&[first], 1.0);
        x[HALF..].copy_from_slice(&plucks(&[second], 1.0)[..HALF]);
        let y = added(&sub(0.0), &x);
        let from = 1.0 + 3.0 * 2.0 / second.min(first);
        let hz = cycles(&y, from, 1.9);
        assert!(hz.iter().all(|&hz| cents(hz, second / 2.0).abs() < 50.0), "{first} to {second} Hz: {hz:?}");
    }
}

#[test]
fn the_sub_stops_with_the_note() {
    let mut x = sine(55.0, 0.4);
    x[HALF..].fill(0.0);
    let y = added(&sub(6.0), &x);
    let after = HALF + (0.2 * SR) as usize;
    assert!(y[after..].iter().all(|v| v.abs() < 1e-4));
}

#[test]
fn rumble_under_a_note_does_not_move_the_sub_once_filtered() {
    // Rumble at 8 Hz, twice as loud as the note.
    let x: Vec<f32> = plucks(&[55.0], 1.0).iter().zip(sine(8.0, 0.4)).map(|(a, b)| a + b).collect();
    let without = Settings { rumble_hz: 30.0, rumble_steep: true, ..sub(0.0) };
    let with = Settings { rumble: true, ..without };
    let filtered = run(&rumble(30.0, true), &x, &x).0;
    let y: Vec<f32> = run(&with, &x, &x).0.iter().zip(&filtered).map(|(y, x)| y - x).collect();
    let hz = cycles(&y, 0.5, 1.4);
    assert!(hz.iter().all(|&hz| cents(hz, 27.5).abs() < 50.0), "{hz:?}");
}

// ------------------------------------------------------------------ the harmonics

#[test]
fn the_harmonics_are_the_notes_second_third_and_fourth() {
    let s = Settings { harmonics: true, harmonics_db: 0.0, ..Settings::default() };
    let y = added(&s, &sine(42.0, 0.4));
    for (n, level) in voice::HARMONICS {
        let measured = amp(&y[HALF..], n * 42.0, SR) / 0.4;
        assert!(db(measured / level).abs() < 0.5, "harmonic {n} is {measured} of the note, not {level}");
    }
    // Nothing is added at the note itself, or below it.
    for hz in [21.0, 42.0] {
        assert!(db(amp(&y[HALF..], hz, SR) / 0.4) < -40.0);
    }
}

/// A small speaker, as Open Bass Pedalboard's ADR 0064 has it: nothing below 150 Hz.
#[test]
fn the_harmonics_raise_a_low_note_on_a_small_speaker() {
    let small = |x: &[f32]| {
        let mut speaker = pedal_blocks::Biquad::new(pedal_blocks::Coeffs::highpass(SR, 150.0, 0.707));
        let y: Vec<f32> = x.iter().map(|&x| speaker.process(x)).collect();
        db((y[HALF..].iter().map(|v| v * v).sum::<f32>() / HALF as f32).sqrt())
    };
    let x = sine(41.0, 0.4);
    let s = Settings { harmonics: true, harmonics_db: 0.0, ..Settings::default() };
    let gain = small(&run(&s, &x, &x).0) - small(&x);
    assert!(gain > 12.0, "only {gain} dB more");
}

// ------------------------------------------------------------------ the mono low end

#[test]
fn the_crossover_sums_flat() {
    for crossover in [40.0, 120.0, 300.0] {
        for hz in [20.0, 60.0, 120.0, 240.0, 1_000.0, 10_000.0] {
            let x = sine(hz, 0.4);
            let gain = db(amp(&run(&mono(crossover), &x, &x).0[HALF..], hz, SR) / 0.4);
            assert!(gain.abs() < 0.02, "{gain} dB at {hz} Hz, split at {crossover} Hz");
        }
    }
}

#[test]
fn the_low_end_is_mono_and_the_stereo_above_stays() {
    // Low and high tones, each at different levels in the two channels.
    let (low, high) = (sine(40.0, 0.3), sine(2_000.0, 0.3));
    let l: Vec<f32> = low.iter().zip(&high).map(|(a, b)| a + b).collect();
    let r: Vec<f32> = low.iter().zip(&high).map(|(a, b)| 0.2 * a - 0.5 * b).collect();
    let (out_l, out_r) = run(&mono(120.0), &l, &r);
    let (out_l, out_r) = (&out_l[HALF..], &out_r[HALF..]);
    let mean = 0.3 * (1.0 + 0.2) / 2.0;
    for out in [out_l, out_r] {
        assert!(db(amp(out, 40.0, SR) / mean).abs() < 0.2, "{} dB from the mean", db(amp(out, 40.0, SR) / mean));
    }
    let side: Vec<f32> = out_l.iter().zip(out_r).map(|(l, r)| 0.5 * (l - r)).collect();
    // What's left of the side at 40 Hz is the crossover's high band, 38 dB down.
    assert!(db(amp(&side, 40.0, SR) / 0.12) < -37.0);
    // The highs keep their levels and their opposite signs.
    assert!(db(amp(out_l, 2_000.0, SR) / 0.3).abs() < 0.02);
    assert!(db(amp(out_r, 2_000.0, SR) / 0.15).abs() < 0.02);
    assert!(db(amp(&side, 2_000.0, SR) / 0.225).abs() < 0.02);
}

#[test]
fn the_window_is_told_how_much_of_the_low_end_cancels() {
    let x = sine(50.0, 0.4);
    for (right, loss) in [(1.0, 0.0), (0.0, -3.01), (-0.8, -19.1), (-1.0, engine::LOSS_FLOOR_DB)] {
        let s = mono(120.0);
        let mut engine = Engine::new(SR, &s);
        for &x in &x {
            engine.process(&s, &mut [x, right * x]);
        }
        assert!((engine.mono_loss_db() - loss).abs() < 0.2, "{} dB with the right at {right}", engine.mono_loss_db());
    }
}

// ------------------------------------------------------------------ the family's rules

#[test]
fn switching_a_tool_fades_instead_of_clicking() {
    // High tones, one a side: no tool changes their levels, so a jump can only be the switch.
    let (l, r) = (sine(300.0, 0.3), sine(330.0, 0.3));
    let steepest = 0.3 * TAU * 330.0 / SR;
    let harmonics = Settings { harmonics: true, ..Settings::default() };
    let whole = Settings { from_whole: true, ..harmonics };
    for on in [rumble(40.0, false), rumble(40.0, true), mono(120.0), sub(0.0), harmonics, whole] {
        // The knobs stay, since it's the plugin that smooths them.
        let off = Settings { rumble: false, sub: false, harmonics: false, mono: false, ..on };
        let mut engine = Engine::new(SR, &off);
        let mut last = [0.0; 2];
        for i in 0..N {
            let mut frame = [l[i], r[i]];
            engine.process(if (i / 6_000) % 2 == 1 { &on } else { &off }, &mut frame);
            for c in 0..2 {
                let step = (frame[c] - last[c]).abs();
                assert!(step < 3.0 * steepest, "{on:?} stepped by {step} at {i}");
            }
            last = frame;
        }
    }
}

#[test]
fn processing_never_allocates() {
    let on = Settings { rumble: true, sub: true, harmonics: true, mono: true, ..Settings::default() };
    let mut engine = Engine::new(SR, &on);
    let x = plucks(&[41.2], 0.5);
    nice_assert_no_alloc::assert_no_alloc(|| {
        for (i, &x) in x.iter().enumerate() {
            let whole = WholeSettings { tone: 0.9, expand: 0.5, below_hz: 200.0, final_cut_hz: 60.0, ..on.whole };
            let s = if i % 5_000 < 2_500 {
                on
            } else {
                Settings { mono_hz: 200.0, rumble_steep: true, sub: false, from_whole: true, whole, ..on }
            };
            engine.process(&s, &mut [x, -x]);
        }
        engine.reset(&on);
    });
}

#[test]
fn nothing_non_finite_comes_out_at_the_extremes() {
    let s = Settings {
        rumble: true,
        rumble_hz: RUMBLE_HZ.1,
        rumble_steep: true,
        sub: true,
        sub_db: LEVEL_DB.1,
        harmonics: true,
        harmonics_db: LEVEL_DB.1,
        from_whole: false,
        whole: WholeSettings {
            below_hz: BELOW_HZ.1,
            tone: 1.0,
            cut_hz: CUT_HZ.1,
            expand: 1.0,
            invert: true,
            low_db: LOW_DB.0,
            limit_db: LIMIT_DB.0,
            final_cut_hz: FINAL_CUT_HZ.1,
        },
        mono: true,
        mono_hz: MONO_HZ.1,
    };
    let mut x: Vec<f32> = plucks(&[30.0], 1.0).iter().map(|x| 100.0 * x).collect();
    x[100] = f32::NAN;
    x[5_000] = f32::INFINITY;
    x[9_000] = f32::NEG_INFINITY;
    for s in [s, Settings { from_whole: true, ..s }] {
        let (l, r) = run(&s, &x, &x);
        assert!(l.iter().chain(&r).all(|v| v.is_finite()));
    }
}

#[test]
fn param_defaults_match_the_engine_defaults() {
    assert_eq!(LowEndParams::default().settings(), Settings::default());
}

fn load(params: &LowEndParams, values: &[(ParamPtr, f32)]) {
    let _ = params;
    for (ptr, value) in values {
        // SAFETY: `params`, which the pointers are into, outlives the call.
        unsafe { ptr._internal_set_normalized_value(*value) };
    }
}

#[test]
fn presets_name_real_parameters_and_are_recognised() {
    let params = LowEndParams::default();
    let map = params.param_map();
    assert_eq!(current(&PRESETS, &params, &KEPT).map(|p| p.name), Some("Init"));
    for preset in &PRESETS {
        for (id, plain) in preset.values {
            let (_, ptr, _) = map.iter().find(|(i, _, _)| i == id).unwrap_or_else(|| panic!("{}: no parameter {id}", preset.name));
            // SAFETY: `params` outlives the call.
            let back = unsafe { ptr.preview_plain(ptr.preview_normalized(*plain)) };
            assert!((back - plain).abs() < 0.01, "{}: {id} = {plain} comes back as {back}", preset.name);
        }
        load(&params, &preset.targets(&params, &KEPT));
        assert_eq!(current(&PRESETS, &params, &KEPT).map(|p| p.name), Some(preset.name));
    }
}
