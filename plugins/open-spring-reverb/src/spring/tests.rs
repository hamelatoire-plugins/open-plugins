use super::*;
use reverb_blocks::measure::{noise, rms_db, rt60, sine};

const SR: f32 = 48_000.0;
const WET: Settings =
    Settings { mix: 1.0, decay_s: 2.0, tension: 0.5, drip: 0.0, low_cut_hz: 20.0, high_cut_hz: 20_000.0, output_gain: 1.0 };

/// Plays a mono sound into both sides and returns the left output.
fn play(engine: &mut Spring, s: &Settings, input: impl IntoIterator<Item = f32>) -> Vec<f32> {
    input
        .into_iter()
        .map(|x| {
            let mut frame = [x; 2];
            engine.process(s, &mut frame);
            frame[0]
        })
        .collect()
}

fn silence(seconds: f32) -> impl Iterator<Item = f32> {
    std::iter::repeat_n(0.0, (seconds * SR) as usize)
}

fn click(seconds: f32) -> impl Iterator<Item = f32> {
    std::iter::once(1.0).chain(silence(seconds))
}

/// `x` with only what is between two frequencies left.
fn band(x: &[f32], sr: f32, from_hz: f32, to_hz: f32) -> Vec<f32> {
    let (mut low, mut high) = (SteepCut::<4>::default(), SteepCut::<4>::default());
    low.set(from_hz, sr);
    high.set(to_hz, sr);
    x.iter().map(|&x| high.low_pass(low.high_pass(x))).collect()
}

/// When a click's first echo arrives in a band, in ms: the middle of its energy in the first trip.
fn arrival_ms(s: &Settings, from_hz: f32, to_hz: f32) -> f32 {
    let mut engine = Spring::new(SR);
    let out = play(&mut engine, s, click(0.2));
    let heard = band(&out, SR, from_hz, to_hz);
    // Up to where the shortest spring's second echo starts.
    let first = &heard[..(1.4 * TRIP_MS[0] * 0.001 * SR) as usize];
    let energy: f32 = first.iter().map(|y| y * y).sum();
    first.iter().enumerate().map(|(i, y)| i as f32 * y * y).sum::<f32>() / energy / SR * 1000.0
}

#[test]
fn mix_zero_is_bit_transparent() {
    let input = noise(9_600, 1);
    assert_eq!(play(&mut Spring::new(SR), &Settings { mix: 0.0, ..Settings::default() }, input.clone()), input);
}

#[test]
fn the_dry_sound_is_not_delayed_and_the_echo_comes_half_a_trip_later() {
    let out = play(&mut Spring::new(SR), &Settings { mix: 0.5, ..WET }, click(0.1));
    assert_eq!(out[0], 1.0);
    // What is above the springs' range travels faster, and is quieter.
    let start = band(&out[1..], SR, 20.0, 1_500.0).iter().position(|y| y.abs() > 0.01).unwrap() as f32 / SR * 1000.0;
    assert!((start - 0.5 * TRIP_MS[0]).abs() < 1.5, "{start} ms");
}

#[test]
fn the_tail_lasts_as_long_as_the_decay_says() {
    for decay_s in [0.5, 2.0, 5.0] {
        for tension in [0.0, 1.0] {
            let s = Settings { decay_s, tension, ..WET };
            let mut engine = Spring::new(SR);
            play(&mut engine, &s, noise(9_600, 3));
            let tail = play(&mut engine, &s, silence(decay_s * 0.7));
            let measured = rt60(&band(&tail, SR, 200.0, 1_000.0), SR, 5.0, 30.0);
            assert!((measured / decay_s - 1.0).abs() < 0.15, "{decay_s} s at a tension of {tension} measures {measured} s");
        }
    }
}

#[test]
fn a_chain_in_segments_is_one_in_a_single_piece_a_little_later() {
    // The same stages, one after the other.
    let one_piece = |held: &mut [Lanes], mut x: Lanes, a: f32| {
        let c = (1.0 - a * a).sqrt();
        for held in held {
            for (x, held) in x.iter_mut().zip(held) {
                let keep = c * *x - a * *held;
                *x = a * *x + c * *held;
                *held = if keep.abs() < 1e-20 { 0.0 } else { keep };
            }
        }
        x
    };
    for (stages, stretch) in [(STAGES, 6), (HIGH_STAGES, 1), (STAGES, 1)] {
        let mut chain = Chain::new(stages, stretch);
        let mut held = vec![vec![[0.0; SPRINGS]; stages]; stretch];
        let mut expected = std::collections::VecDeque::from(vec![[0.0; SPRINGS]; SEGMENTS_LATE]);
        for (i, x) in noise(4_000, 5).into_iter().enumerate() {
            let x = [x, -0.5 * x, 0.25 * x, x * x];
            // As fast as Tension could ever move, and then some.
            let a = 0.56 + 0.21 * (i as f32 * 0.1).sin();
            expected.push_back(one_piece(&mut held[i % stretch], x, a));
            assert_eq!(chain.process(x, a), expected.pop_front().unwrap(), "{stages} stages of {stretch}, sample {i}");
        }
    }
}

#[test]
fn an_echo_is_a_chirp_that_rises() {
    let at = |from, to| arrival_ms(&WET, from, to);
    let (low, middle, high) = (at(300.0, 800.0), at(2_200.0, 2_600.0), at(3_200.0, 3_500.0));
    assert!(middle > low + 1.0 && high > middle + 3.0, "{low}, {middle} and {high} ms");
}

#[test]
fn tension_lengthens_the_chirp_and_brightens_the_sound() {
    // How much later the highest sound heard arrives than the lowest.
    let chirp = |tension| {
        let (s, top) = (Settings { tension, ..WET }, 4_000.0 * brightness(tension));
        arrival_ms(&s, 0.9 * top, top) - arrival_ms(&s, 300.0, 800.0)
    };
    let (slack, middle, tight) = (chirp(0.0), chirp(0.5), chirp(1.0));
    assert!(slack > 0.5 && middle > 2.0 * slack && tight > 1.2 * middle, "{slack}, {middle} and {tight} ms");

    let bright = |tension| {
        let out = play(&mut Spring::new(SR), &Settings { tension, ..WET }, noise(48_000, 5));
        rms_db(&band(&out, SR, 2_500.0, 20_000.0)) - rms_db(&band(&out, SR, 200.0, 1_000.0))
    };
    assert!(bright(1.0) > bright(0.0) + 6.0, "{} and {} dB", bright(0.0), bright(1.0));
}

#[test]
fn the_drawn_echoes_are_what_is_heard() {
    for tension in [0.3, 0.5, 0.8] {
        let s = Settings { tension, ..WET };
        for (from, to) in [(300.0, 800.0), (1_900.0, 2_100.0), (2_700.0, 2_900.0)] {
            let heard = arrival_ms(&s, from, to);
            // The two springs of the left side.
            let drawn = [0, 1].map(|spring| echo_ms(&s, spring, 0, 0.5 * (from + to), SR)).iter().sum::<f32>() / 2.0;
            // The band's own filters hold the sound back too. What's left is the chirp inside the band,
            // which is steep where the springs are tight.
            let click = band(&click(0.05).collect::<Vec<_>>(), SR, from, to);
            let energy: f32 = click.iter().map(|y| y * y).sum();
            let late = click.iter().enumerate().map(|(i, y)| i as f32 * y * y).sum::<f32>() / energy / SR * 1000.0;
            assert!(
                (heard - late - drawn).abs() < 2.0,
                "{from} to {to} Hz at {tension} arrives after {heard} - {late} ms, and is drawn at {drawn}"
            );
        }
    }
    // Over a decay's worth of trips, an echo falls by 60 dB.
    let s = Settings { decay_s: 2.0, ..WET };
    let trips = 2_000.0 / TRIP_MS[0];
    let fall = (echo_db(&s, 0, 10, 200.0, SR) - echo_db(&s, 0, 0, 200.0, SR)) * trips / 10.0;
    assert!((fall + 60.0).abs() < 1.0, "{fall} dB");
}

#[test]
fn drip_adds_to_the_start_of_a_note_and_not_to_a_held_one() {
    // A held note, then the same level of a chord that starts from silence.
    let level = |drip, from: f32, to: f32| {
        let mut engine = Spring::new(SR);
        let input = sine(2_000.0, 0.2, SR, 3.0);
        let out = play(&mut engine, &Settings { drip, decay_s: 0.3, ..WET }, input);
        rms_db(&out[(from * SR) as usize..(to * SR) as usize])
    };
    let start = level(1.0, 0.02, 0.08) - level(0.0, 0.02, 0.08);
    let held = level(1.0, 2.0, 3.0) - level(0.0, 2.0, 3.0);
    assert!(start > 6.0, "{start} dB more at the start");
    assert!(held.abs() < 0.1, "{held} dB more while it's held");
}

#[test]
fn drip_is_as_strong_for_a_quiet_note_as_for_a_loud_one() {
    let more = |level: f32| {
        let at = |drip| {
            let input: Vec<f32> = noise(4_800, 8).iter().map(|x| x * level).chain(silence(0.3)).collect();
            rms_db(&play(&mut Spring::new(SR), &Settings { drip, ..WET }, input))
        };
        at(1.0) - at(0.0)
    };
    let (quiet, loud) = (more(0.01), more(0.5));
    assert!((quiet - loud).abs() < 0.5 && loud > 3.0, "{quiet} and {loud} dB");
}

#[test]
fn the_springs_never_add_energy_however_the_tension_moves() {
    // The chain and the coupling keep the energy, and each trip loses some. Tension jumps from one
    // end to the other as fast as it can, and the tail still only falls.
    let mut engine = Spring::new(SR);
    let s = |i: usize| Settings { decay_s: 8.0, drip: 1.0, tension: (i / 1_000 % 2) as f32, ..WET };
    let mut levels = Vec::new();
    let mut second = Vec::new();
    for (i, x) in noise(24_000, 9).into_iter().chain(silence(5.0)).enumerate() {
        let mut frame = [x; 2];
        engine.process(&s(i), &mut frame);
        second.push(frame[0]);
        if second.len() == SR as usize {
            levels.push(rms_db(&second));
            second.clear();
        }
    }
    assert!(levels[1..].windows(2).all(|w| w[1] < w[0]), "{levels:?}");
    assert!(levels[4] < levels[1] - 18.0, "{levels:?}");
}

#[test]
fn a_held_note_stays_bounded_at_the_longest_decay() {
    std::thread::scope(|scope| {
        for hz in [82.4, 220.0, 1_000.0, 3_300.0] {
            scope.spawn(move || {
                let s = Settings { decay_s: 8.0, tension: 1.0, drip: 1.0, ..WET };
                let out = play(&mut Spring::new(SR), &s, sine(hz, 1.0, SR, 6.0));
                let peak = out.iter().fold(0.0f32, |p, x| p.max(x.abs()));
                assert!(peak < 12.0, "{hz} Hz peaks at {peak}");
            });
        }
    });
}

#[test]
fn the_cuts_cut_the_wet_sound() {
    let level = |s: Settings, hz: f32| rms_db(&play(&mut Spring::new(SR), &s, sine(hz, 0.25, SR, 1.0))[SR as usize / 2..]);
    let low = level(Settings { low_cut_hz: 400.0, ..WET }, 100.0) - level(WET, 100.0);
    assert!((low + 24.0).abs() < 1.0, "{low} dB two octaves under the low cut");
    let high = level(Settings { high_cut_hz: 1_000.0, ..WET }, 3_000.0) - level(WET, 3_000.0);
    assert!((high + 19.3).abs() < 1.0, "{high} dB a tone under two octaves over the high cut");
}

#[test]
fn the_wet_sound_is_about_as_loud_as_the_dry() {
    // Noise in the range of a guitar, since the springs carry little above it.
    let input = band(&noise(SR as usize * 2, 7), SR, 150.0, 2_000.0);
    let out = play(&mut Spring::new(SR), &WET, input.clone());
    let db = rms_db(&out[SR as usize..]) - rms_db(&input);
    assert!(db.abs() < 3.0, "{db} dB");
}

#[test]
fn both_sides_differ_and_mono_works() {
    let mut engine = Spring::new(SR);
    let (mut both, mut left, mut right) = (0.0, 0.0, 0.0);
    for x in noise(48_000, 2) {
        let mut frame = [x; 2];
        engine.process(&WET, &mut frame);
        both += frame[0] * frame[1];
        left += frame[0] * frame[0];
        right += frame[1] * frame[1];
    }
    let alike = both / (left * right).sqrt();
    assert!(alike.abs() < 0.3, "{alike}");

    let mut mono = Spring::new(SR);
    let mut out = noise(48_000, 2);
    for x in &mut out {
        mono.process(&WET, std::slice::from_mut(x));
    }
    let db = rms_db(&out) - 10.0 * (left / 48_000.0).log10();
    assert!(db.abs() < 2.0, "mono is {db} dB from stereo");
}

#[test]
fn it_sounds_the_same_at_every_sample_rate() {
    let at = |sr: f32| {
        let mut engine = Spring::new(sr);
        // The same noise at every rate: band-limited, so its level in the band doesn't move.
        let mut input = SteepCut::<4>::default();
        input.set(8_000.0, sr);
        let out = play(&mut engine, &WET, noise(sr as usize, 7).into_iter().map(|x| input.low_pass(x) * (sr / SR).sqrt()));
        let out = &out[sr as usize / 4..];
        [(200.0, 1_000.0), (1_000.0, 3_000.0), (5_000.0, 7_000.0)].map(|(from, to)| rms_db(&band(out, sr, from, to)))
    };
    let at_48 = at(SR);
    for sr in [44_100.0, 96_000.0, 192_000.0] {
        let here = at(sr);
        // The range's top is a little higher or lower at each rate (`TOP_HZ`).
        assert!(here.iter().zip(&at_48).all(|(a, b)| (a - b).abs() < 2.0), "{sr}: {here:?} dB, against {at_48:?} dB");
    }
}

#[test]
fn moving_every_control_never_clicks() {
    let mut engine = Spring::new(SR);
    let mut top = SteepCut::<4>::default();
    top.set(15_000.0, SR);
    let mut peak = 0.0f32;
    for (i, x) in sine(330.0, 0.5, SR, 2.0).into_iter().enumerate() {
        let sweep = 0.5 - 0.5 * (TAU * i as f32 / 12_000.0).cos();
        let s = Settings {
            mix: 1.0,
            decay_s: 0.3 * 26f32.powf(sweep),
            tension: sweep,
            drip: sweep,
            low_cut_hz: 20.0 * 50f32.powf(sweep),
            high_cut_hz: 1_000.0 * 20f32.powf(sweep),
            output_gain: 1.0,
        };
        let mut frame = [x; 2];
        engine.process(&s, &mut frame);
        let above = top.high_pass(frame[0]);
        if i > 9_600 {
            peak = peak.max(above.abs());
        }
    }
    assert!(peak < 0.003, "{peak}");
}

#[test]
fn no_nans_or_subnormals_at_extreme_settings_or_sample_rates() {
    for sr in [8_000.0, 44_100.0, 192_000.0] {
        for (decay_s, tension) in [(0.3, 0.0), (8.0, 1.0), (f32::NAN, f32::NAN)] {
            let mut engine = Spring::new(sr);
            let s = Settings { decay_s, tension, drip: 1.0, ..WET };
            for (i, x) in noise(12_000, 4).into_iter().enumerate() {
                let x = if i % 1_000 == 0 { [f32::NAN, f32::INFINITY, f32::MAX][i / 1_000 % 3] } else { x };
                let mut frame = [x, -x];
                engine.process(&s, &mut frame);
                assert!(frame.iter().all(|y| y.is_finite() && !y.is_subnormal()), "{sr} {s:?} {frame:?}");
            }
        }
    }
}

#[test]
fn a_tail_ends_in_exact_silence() {
    let mut engine = Spring::new(SR);
    let s = Settings { decay_s: 0.3, drip: 1.0, ..WET };
    play(&mut engine, &s, noise(4_800, 3));
    let tail = play(&mut engine, &s, silence(4.0));
    assert!(tail.iter().all(|y| !y.is_subnormal()));
    assert!(tail[tail.len() - 480..].iter().all(|&y| y == 0.0));
}

#[test]
fn reset_starts_from_silence() {
    let s = Settings::default();
    let mut engine = Spring::new(SR);
    let first = play(&mut engine, &s, noise(12_000, 6));
    engine.reset();
    assert_eq!(play(&mut engine, &s, noise(12_000, 6)), first);
}

#[test]
fn processing_never_allocates() {
    let mut engine = Spring::new(SR);
    nice_assert_no_alloc::assert_no_alloc(|| {
        for i in 0..10_000 {
            engine.process(&Settings { drip: 1.0, ..WET }, &mut [(i as f32 * 0.05).sin(); 2]);
        }
        engine.reset();
    });
}
