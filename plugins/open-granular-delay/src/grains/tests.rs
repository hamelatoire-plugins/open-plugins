//! What the engine does, measured (ADR 0002).

use super::*;
use reverb_blocks::measure::{level_at, noise, peak_hz, rms_db, sine};
use reverb_blocks::SteepCut;

const SR: f32 = 48_000.0;

/// Only the grains, with no spread.
fn wet() -> Settings {
    Settings { mix: 1.0, spread: 0.0, ..Settings::default() }
}

fn play(engine: &mut GranularDelay, settings: &Settings, input: &[f32]) -> Vec<[f32; 2]> {
    input
        .iter()
        .map(|&x| {
            let mut frame = [x, x];
            engine.process(settings, &mut frame);
            frame
        })
        .collect()
}

fn left(settings: &Settings, input: &[f32]) -> Vec<f32> {
    play(&mut GranularDelay::new(SR), settings, input).iter().map(|f| f[0]).collect()
}

/// Every mix of the controls' two ends, with the grains alone in the output.
fn extremes() -> impl Iterator<Item = Settings> {
    (0..64).map(|n| {
        let pick = |bit: u32, low: f32, high: f32| if n >> bit & 1 == 0 { low } else { high };
        Settings {
            mix: 1.0,
            grain_ms: pick(0, 80.0, 400.0),
            density_hz: pick(1, 1.0, 40.0),
            pitch_st: pick(2, -12.0, 12.0),
            spread: pick(3, 0.0, 1.0),
            low_cut_hz: pick(4, 40.0, 400.0),
            delay_s: pick(5, 0.0, 2.0),
            feedback: MAX_FEEDBACK,
        }
    })
}

/// Those with the lowest cut, for what the cut doesn't change or only makes easier.
fn extremes_uncut() -> impl Iterator<Item = Settings> {
    extremes().filter(|s| s.low_cut_hz == 40.0)
}

/// For the long tests: they run unoptimised in CI.
const HALF_SR: f32 = 0.5 * SR;

/// The quietest and loudest 50 ms, in dB.
fn quietest_and_loudest(x: &[f32]) -> (f32, f32) {
    x.chunks((0.05 * SR) as usize).map(rms_db).fold((f32::MAX, f32::MIN), |(low, high), db| (low.min(db), high.max(db)))
}

/// A 110 Hz sine that fades in: one that starts at once has a corner, which the grains repeat.
fn soft_sine(seconds: f32) -> Vec<f32> {
    let mut x = sine(110.0, 0.5, SR, seconds);
    x.iter_mut().take(4_800).enumerate().for_each(|(i, x)| *x *= 0.5 - 0.5 * (PI * i as f32 / 4_800.0).cos());
    x
}

/// The loudest sound above 2 kHz. For a low sine that is all clicks: the filter takes 220 Hz down by 76 dB.
fn loudest_click(x: &[f32]) -> f32 {
    let mut cut = SteepCut::<2>::default();
    cut.set(2_000.0, SR);
    x.iter().map(|x| cut.high_pass(*x).abs()).fold(0.0, f32::max)
}

/// 60 dB below the input.
const NO_CLICK: f32 = 0.000_5;

#[test]
fn mix_zero_is_bit_transparent() {
    for settings in extremes() {
        let settings = Settings { mix: 0.0, ..settings };
        let mut engine = GranularDelay::new(SR);
        let mut input = noise(4_000, 1);
        input[7] = -0.0;
        for (x, y) in input.iter().zip(play(&mut engine, &settings, &input)) {
            assert_eq!([x.to_bits(); 2], y.map(f32::to_bits));
        }
    }
}

#[test]
fn without_spread_or_pitch_overlapping_grains_are_a_clean_delay() {
    let input = noise(96_000, 2);
    for (grain_ms, density_hz) in [(150.0, 8.0), (400.0, 40.0), (333.0, 7.3), (80.0, 40.0)] {
        let output = left(&Settings { grain_ms, density_hz, delay_s: 0.5, ..wet() }, &input);
        let mut dc_cut = Cut::default();
        dc_cut.set(DC_CUT_HZ, FRAC_1_SQRT_2, SR);
        for (i, y) in output.iter().enumerate() {
            let expected = dc_cut.high_pass(if i < 24_000 { 0.0 } else { input[i - 24_000] });
            assert!((y - expected).abs() < 1e-3, "{grain_ms} ms, {density_hz}/s: sample {i} is {y}, not {expected}");
        }
    }
}

#[test]
fn the_delay_is_never_shorter_than_a_grain() {
    for (delay_s, expected) in [(0.0, 9_600), (0.1, 9_600), (0.3, 14_400), (2.0, 96_000)] {
        // Enough grains to have one playing whenever the click comes back.
        let mut input = vec![0.0; 110_000];
        input[5_000] = 1.0;
        let output = left(&Settings { grain_ms: 200.0, density_hz: 20.0, delay_s, ..wet() }, &input);
        let loudest = (0..output.len()).max_by(|&a, &b| output[a].abs().total_cmp(&output[b].abs())).unwrap();
        assert_eq!(loudest, 5_000 + expected, "at {delay_s} s");
    }
}

#[test]
fn a_moved_delay_gets_where_it_is_going() {
    // On noise a grain that carries on the last one is by far the most alike.
    let input = noise(480_000, 3);
    let mut engine = GranularDelay::new(SR);
    play(&mut engine, &wet(), &input[..48_000]);
    play(&mut engine, &Settings { delay_s: 0.26, ..wet() }, &input[48_000..]);
    assert_eq!(engine.grains[engine.playing - 1].delay, 0.26 * 48_000.0);
}

#[test]
fn a_low_note_keeps_its_level() {
    for hz in [31.0, 41.2, 55.0, 98.0] {
        for pitch_st in [0.0, 7.0, 12.0] {
            for (spread, density_hz) in [(0.2, 8.0), (1.0, 8.0), (1.0, 40.0), (0.2, 20.0)] {
                let settings = Settings { spread, pitch_st, density_hz, ..wet() };
                let out = play(&mut GranularDelay::new(HALF_SR), &settings, &sine(hz, 0.5, HALF_SR, 4.0));
                // The two channels' sum: panning moves the rest from side to side.
                let mono: Vec<f32> = out[36_000..].iter().map(|f| 0.5 * (f[0] + f[1])).collect();
                let played = hz * (pitch_st / 12.0).exp2();
                let heard = 20.0 * (level_at(&mono, HALF_SR, played) / 0.5).log10();
                // What the 25 Hz high-pass takes.
                let cut = -10.0 * (1.0 + (DC_CUT_HZ / played).powi(4)).log10();
                assert!((heard - cut).abs() < 1.0, "{hz} Hz, {settings:?}: {heard} dB, not {cut}");
            }
        }
    }
}

#[test]
fn a_40_hz_sine_never_drops_out() {
    let settings = Settings { mix: 1.0, ..Settings::default() };
    let out = play(&mut GranularDelay::new(SR), &settings, &sine(40.0, 0.5, SR, 8.0));
    let mono: Vec<f32> = out[96_000..].iter().map(|f| 0.5 * (f[0] + f[1])).collect();
    let (low, high) = quietest_and_loudest(&mono);
    let input = rms_db(&sine(40.0, 0.5, SR, 1.0));
    assert!(low > input - 1.0 && high < input + 1.0, "{low} to {high} dB, from {input}");
}

#[test]
fn pitch_moves_the_note_by_its_semitones() {
    for pitch_st in [-12.0, -5.0, 0.0, 0.5, 7.0, 12.0] {
        let out = left(&Settings { pitch_st, ..wet() }, &sine(110.0, 0.5, SR, 4.0));
        let expected = 110.0 * (pitch_st / 12.0).exp2();
        let cents = 1200.0 * (peak_hz(&out[48_000..], SR, expected) / expected).log2();
        // The peak is found to a quarter of a hertz, 8 cents at 55 Hz.
        assert!(cents.abs() < 15.0, "{pitch_st} st: {cents} cents off");
    }
}

#[test]
fn density_is_the_grains_each_second_and_sparse_grains_leave_gaps() {
    for (density_hz, grain_ms) in [(1.0, 80.0), (2.0, 150.0), (5.0, 100.0)] {
        let out = left(&Settings { density_hz, grain_ms, ..wet() }, &sine(440.0, 0.5, SR, 11.0));
        let sounding: Vec<bool> = out[48_000..].chunks(480).map(|x| rms_db(x) > -40.0).collect();
        let starts = sounding.windows(2).filter(|w| !w[0] && w[1]).count();
        assert!((starts as f32 - 10.0 * density_hz).abs() <= 1.0, "{density_hz}/s: {starts} grains in 10 s");
        let on = sounding.iter().filter(|on| **on).count() as f32 / sounding.len() as f32;
        let expected = density_hz * grain_ms * 0.001;
        assert!((on - expected).abs() < 0.2 * expected, "{density_hz}/s of {grain_ms} ms sound {on} of the time");
    }
}

#[test]
fn a_denser_texture_is_as_loud() {
    let input = noise(480_000, 4);
    let level = |density_hz, grain_ms| {
        let out = left(&Settings { density_hz, grain_ms, spread: 0.5, ..wet() }, &input);
        rms_db(&out[144_000..])
    };
    let sparse = level(8.0, 150.0);
    for (density_hz, grain_ms) in [(20.0, 150.0), (40.0, 150.0), (40.0, 400.0)] {
        let dense = level(density_hz, grain_ms);
        assert!((dense - sparse).abs() < 1.5, "{density_hz}/s of {grain_ms} ms: {dense} dB, not {sparse}");
    }
}

#[test]
fn a_note_that_starts_in_a_dense_texture_does_not_jump_out() {
    // Grains that started before the note had nothing to line up with, so they cancel at first.
    for (pitch_st, delay_s) in [(12.0, 0.0), (12.0, 2.0), (-12.0, 0.25), (7.0, 0.25)] {
        let out = left(&Settings { grain_ms: 400.0, density_hz: 40.0, pitch_st, delay_s, ..wet() }, &soft_sine(6.0));
        let steady = rms_db(&out[240_000..]);
        let (_, loudest) = quietest_and_loudest(&out);
        assert!(loudest < steady + 3.0, "{pitch_st} st, {delay_s} s: {loudest} dB, over {steady}");
    }
}

#[test]
fn spread_scatters_a_click_over_half_a_second_and_no_further() {
    for spread in [0.0, 0.2, 1.0] {
        let settings = Settings { spread, density_hz: 40.0, grain_ms: 100.0, ..wet() };
        let mut heard = Vec::new();
        for seed in 0..6 {
            // Each click at another moment meets other grains.
            let at = 48_000 + seed * 1_700;
            let mut input = vec![0.0; 110_000];
            input[at] = 1.0;
            let out = left(&settings, &input);
            heard.extend((0..out.len()).filter(|&i| out[i].abs() > 0.05).map(|i| (i - at) as f32 / SR));
        }
        let (first, last) = heard.iter().fold((f32::MAX, 0.0f32), |(a, b), &t| (a.min(t), b.max(t)));
        let end = 0.25 + spread * SPREAD_S;
        assert!(first > 0.25 - REACH_S - 0.001 && last < end + REACH_S + 0.001, "{spread}: {first} to {last} s");
        assert!(last > end - 0.35 * spread * SPREAD_S - 0.001, "{spread}: only as far as {last} s");
    }
}

#[test]
fn spread_widens_the_sound_but_not_the_low_end_and_the_mono_sum_never_changes() {
    let settings = Settings { spread: 1.0, ..wet() };
    let side = |hz| {
        let out = play(&mut GranularDelay::new(SR), &settings, &sine(hz, 0.5, SR, 5.0));
        let part = |sign: f32| rms_db(&out[72_000..].iter().map(|f| 0.5 * (f[0] + sign * f[1])).collect::<Vec<_>>());
        part(-1.0) - part(1.0)
    };
    assert!(side(41.2) < -20.0, "{} dB", side(41.2));
    assert!(side(1_000.0) > -10.0, "{} dB", side(1_000.0));

    // Mono in, mono out: the same as the stereo channels' sum.
    let input = noise(48_000, 5);
    let stereo = play(&mut GranularDelay::new(SR), &settings, &input);
    let mut mono = GranularDelay::new(SR);
    for (x, y) in input.iter().zip(stereo) {
        let mut frame = [*x];
        mono.process(&settings, &mut frame);
        assert!((frame[0] - 0.5 * (y[0] + y[1])).abs() < 1e-4);
    }
}

#[test]
fn without_spread_a_stereo_input_keeps_its_sides() {
    let mut engine = GranularDelay::new(SR);
    for (i, x) in noise(48_000, 6).into_iter().enumerate() {
        let mut frame = [x, 0.0];
        engine.process(&wet(), &mut frame);
        assert_eq!(frame[1], 0.0, "sample {i}");
    }
}

#[test]
fn feedback_repeats_the_sound_at_its_level() {
    // One burst of 1 kHz, well above the low cut.
    let mut input = vec![0.0; 144_000];
    input[4_800..9_600].copy_from_slice(&sine(1_000.0, 0.5, SR, 0.1));
    for feedback in [0.3, 0.6, 0.9] {
        let out = left(&Settings { feedback, density_hz: 20.0, delay_s: 0.5, ..wet() }, &input);
        let repeat = |n: usize| rms_db(&out[n * 24_000 + 5_500..n * 24_000 + 9_000]);
        for n in 1..5 {
            let step = repeat(n + 1) - repeat(n);
            let expected = 20.0 * f32::log10(feedback);
            assert!((step - expected).abs() < 0.5, "{feedback}: repeat {n} falls {step} dB, not {expected}");
        }
    }
}

#[test]
fn tone_thins_out_the_repeats_but_not_the_first() {
    let mut input = vec![0.0; 96_000];
    input[4_800..14_400].copy_from_slice(&sine(100.0, 0.5, SR, 0.2));
    let repeats = |low_cut_hz| {
        let out = left(&Settings { feedback: 0.8, low_cut_hz, density_hz: 20.0, delay_s: 0.5, ..wet() }, &input);
        [1, 2].map(|n| rms_db(&out[n * 24_000 + 7_200..n * 24_000 + 12_000]))
    };
    let ([first, second], [first_cut, second_cut]) = (repeats(40.0), repeats(400.0));
    assert!((first - first_cut).abs() < 0.1);
    // 100 Hz is two octaves below 400: 24 dB less.
    assert!((second - second_cut - 24.0).abs() < 1.5, "{second} and {second_cut} dB");
}

#[test]
fn feedback_dies_away_at_every_setting() {
    // At a quarter of the usual rate, as it is long. A trip is as long as the furthest a grain reads.
    let rate = 0.25 * SR;
    for settings in extremes_uncut() {
        let trip = ((settings.delay_s + settings.grain_ms * 0.001 + settings.spread * SPREAD_S) * rate) as usize;
        let mut engine = GranularDelay::new(rate);
        play(&mut engine, &settings, &noise(2 * trip, 7));
        let mut level =
            |trips: usize| rms_db(&play(&mut engine, &settings, &vec![0.0; trips * trip]).iter().map(|f| f[0]).collect::<Vec<_>>());
        let first = level(2);
        level(6);
        let last = level(2);
        // Eight trips at 0.9 are 7.3 dB, and a grain is as long as many a trip.
        assert!(last < first - 5.0 || last < -100.0, "{settings:?}: {first} dB, then {last}");
    }
}

#[test]
fn a_loud_input_never_runs_away() {
    for settings in extremes_uncut() {
        // A held note, which the loop adds up the most.
        for (input, peak) in [(sine(200.0, 1.0, HALF_SR, 5.0), 1.0), (noise(120_000, 8), 1.0)] {
            let out = play(&mut GranularDelay::new(HALF_SR), &settings, &input);
            let loudest = out.iter().flatten().fold(0.0f32, |a, x| a.max(x.abs()));
            // The input, the feedback at most at 2, a pan of up to 2 and the make-up.
            assert!(loudest < 2.0 * MAX_MAKE_UP * (peak + 2.0), "{settings:?}: {loudest}");
        }
    }
}

#[test]
fn a_small_click_would_be_heard() {
    let mut x = soft_sine(1.0);
    assert!(loudest_click(&x) < 0.5 * NO_CLICK);
    x[24_000..].iter_mut().for_each(|x| *x += 0.002);
    assert!(loudest_click(&x) > NO_CLICK);
}

#[test]
fn grains_never_click() {
    let input = soft_sine(4.0);
    for settings in extremes_uncut() {
        let settings = Settings { feedback: 0.0, ..settings };
        let out = left(&settings, &input);
        assert!(loudest_click(&out) < NO_CLICK, "{settings:?}: {}", loudest_click(&out));
    }
}

#[test]
fn moving_the_controls_never_clicks() {
    let input = soft_sine(16.0);
    let mut engine = GranularDelay::new(SR);
    let settings: Vec<Settings> = extremes().map(|s| Settings { feedback: 0.0, low_cut_hz: 80.0, ..s }).collect();
    let mut out = Vec::new();
    for (i, input) in input.chunks(12_000).enumerate() {
        out.extend(play(&mut engine, &settings[i * 29 % 64], input).iter().map(|f| f[0]));
    }
    assert!(loudest_click(&out) < NO_CLICK, "{}", loudest_click(&out));
}

#[test]
fn extreme_settings_and_broken_input_stay_finite() {
    for sample_rate in [44_100.0, 192_000.0] {
        for settings in extremes() {
            let mut engine = GranularDelay::new(sample_rate);
            for (i, x) in noise(40_000, 9).into_iter().enumerate() {
                let x = match i % 5_000 {
                    0 => f32::NAN,
                    1 => f32::INFINITY,
                    2 => f32::MAX,
                    _ => x,
                };
                let mut frame = [x, -x];
                engine.process(&settings, &mut frame);
                assert!(frame.iter().all(|y| y.is_finite()), "{settings:?} at sample {i}");
            }
        }
    }
}

#[test]
fn the_tail_ends_in_exact_silence() {
    let settings = Settings { feedback: 0.5, spread: 1.0, density_hz: 20.0, ..wet() };
    let mut engine = GranularDelay::new(SR);
    play(&mut engine, &settings, &noise(48_000, 10));
    let tail = play(&mut engine, &settings, &vec![0.0; 60 * 48_000]);
    assert!(tail.iter().flatten().all(|x| *x == 0.0 || x.is_normal()));
    assert!(tail[59 * 48_000..].iter().flatten().all(|x| *x == 0.0));
}

#[test]
fn reset_forgets_the_sound_and_repeats_the_same_grains() {
    let settings = Settings { feedback: 0.9, spread: 1.0, pitch_st: 5.0, ..wet() };
    let input = noise(48_000, 11);
    let mut engine = GranularDelay::new(SR);
    let first = play(&mut engine, &settings, &input);
    engine.reset();
    assert_eq!(first, play(&mut engine, &settings, &input));
}

#[test]
fn there_is_always_room_for_the_next_grain() {
    let settings = Settings { grain_ms: 400.0, density_hz: 40.0, ..wet() };
    let mut engine = GranularDelay::new(SR);
    for _ in 0..96_000 {
        engine.process(&settings, &mut [0.0; 2]);
        assert!(engine.playing <= 17);
    }
}

#[test]
fn processing_never_allocates() {
    let mut engine = GranularDelay::new(SR);
    let input = noise(1_000, 12);
    nice_assert_no_alloc::assert_no_alloc(|| {
        for settings in extremes() {
            for x in &input {
                engine.process(&settings, &mut [*x; 2]);
            }
        }
        engine.reset();
    });
}
