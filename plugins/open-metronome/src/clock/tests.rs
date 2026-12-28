//! Each test plays a host's transport through the clock and compares every click's sample with
//! where the song says it is, in long blocks, single samples and odd sizes.

use super::*;

const RATE: f64 = 48_000.0;
/// Block sizes, used in turn.
const SPLITS: [&[usize]; 5] = [&[512], &[1], &[37, 100, 1, 64, 256], &[4_096], &[441]];

/// A tick's sample since the start, its beat and its part.
type Heard = (usize, u32, u32);

fn host(pos_beats: f64, tempo: f64, signature: (i32, i32)) -> HostTime {
    let bar = signature.0 as f64 * 4.0 / signature.1 as f64;
    HostTime {
        playing: true,
        tempo: Some(tempo),
        pos_beats: Some(pos_beats),
        bar_start: Some((pos_beats / bar).floor() * bar),
        signature: Some(signature),
        loop_range: None,
    }
}

/// Plays `samples` in blocks of `sizes`, with `at` giving the host's transport at a sample. A block
/// also ends at each of `cuts`.
fn play(
    clock: &mut Clock,
    settings: &ClockSettings,
    sizes: &[usize],
    samples: usize,
    cuts: &[usize],
    at: impl Fn(usize) -> HostTime,
) -> Vec<Heard> {
    let (mut heard, mut done) = (Vec::new(), 0);
    for size in sizes.iter().cycle() {
        if done == samples {
            break;
        }
        let end = cuts.iter().copied().filter(|cut| *cut > done).min().unwrap_or(samples).min(samples);
        let n = (*size).min(end - done);
        clock.run(&at(done), settings, n, |tick| {
            assert!(tick.offset < n, "{tick:?} is outside a block of {n}");
            heard.push((done + tick.offset, tick.beat, tick.part));
        });
        done += n;
    }
    heard
}

#[test]
fn every_click_is_on_the_nearest_sample_at_any_block_size() {
    for rate in [44_100.0, 48_000.0, 192_000.0] {
        for tempo in [40.0, 97.3, 120.0, 174.0, 300.0] {
            for (signature, per_beat) in [((4, 4), 1), ((4, 4), 4), ((3, 4), 3), ((7, 8), 2), ((5, 16), 1), ((6, 8), 3), ((1, 4), 2)] {
                let samples = (rate * 6.0) as usize;
                let spb = rate * 60.0 / tempo;
                let step = 4.0 / signature.1 as f64 / per_beat as f64;
                let expected: Vec<Heard> = (0..)
                    .map(|i| {
                        let sample = (i as f64 * step * spb + 0.499).floor() as usize;
                        (sample, i / per_beat % signature.0 as u32, i % per_beat)
                    })
                    .take_while(|(sample, _, _)| *sample < samples)
                    .collect();
                let settings = ClockSettings { per_beat, ..Default::default() };
                for sizes in SPLITS {
                    let heard = play(&mut Clock::new(rate), &settings, sizes, samples, &[], |n| host(n as f64 / spb, tempo, signature));
                    assert_eq!(heard, expected, "{rate} Hz, {tempo} BPM, {signature:?}, {per_beat} per beat, blocks of {sizes:?}");
                }
            }
        }
    }
}

#[test]
fn a_position_rounded_as_clap_rounds_it_moves_no_click() {
    // CLAP gives positions in steps of 2^-31 quarter notes. A sixteenth here is 5,512.5 samples.
    let spb = 22_050.0;
    let settings = ClockSettings { per_beat: 4, ..Default::default() };
    let fixed = |beats: f64, round: fn(f64) -> f64| round(beats * 2f64.powi(31)) / 2f64.powi(31);
    let whole = play(&mut Clock::new(44_100.0), &settings, &[4_410_000], 4_410_000, &[], |_| host(0.0, 120.0, (4, 4)));
    assert_eq!(whole.len(), 800);
    for round in [f64::floor, f64::ceil] {
        for sizes in [&[512][..], &[37, 100, 1, 64, 256]] {
            let heard =
                play(&mut Clock::new(44_100.0), &settings, sizes, 4_410_000, &[], |n| host(fixed(n as f64 / spb, round), 120.0, (4, 4)));
            assert_eq!(heard, whole);
        }
    }
}

#[test]
fn a_tempo_change_between_blocks_moves_the_next_click_to_its_new_place() {
    // 120 BPM for 36,000 samples, 1.5 beats, then 90 BPM: 32,000 samples a beat.
    let change = 36_000;
    let at = |n: usize| {
        if n < change {
            host(n as f64 / 24_000.0, 120.0, (4, 4))
        } else {
            host(1.5 + (n - change) as f64 / 32_000.0, 90.0, (4, 4))
        }
    };
    for sizes in SPLITS {
        let heard = play(&mut Clock::new(RATE), &ClockSettings::default(), sizes, 120_000, &[change], at);
        assert_eq!(heard, [(0, 0, 0), (24_000, 1, 0), (52_000, 2, 0), (84_000, 3, 0), (116_000, 0, 0)], "{sizes:?}");
    }
}

#[test]
fn a_tempo_ramp_inside_the_blocks_neither_drops_nor_doubles_a_click() {
    // The tempo goes from 60 to 240 BPM and part of the way back. The clock knows each block's
    // first tempo only, so a click may be out by what the ramp does in one block, and no more.
    let samples = 18 * 48_000;
    let bpm = |t: f64| if t < 10.0 { 60.0 + 18.0 * t } else { 240.0 - 18.0 * (t - 10.0) };
    let mut positions = Vec::with_capacity(samples);
    let mut pos = 0.0;
    for n in 0..samples {
        positions.push(pos);
        pos += bpm(n as f64 / RATE) / 60.0 / RATE;
    }
    let at = |n: usize| host(positions[n], bpm(n as f64 / RATE), (4, 4));
    let true_place = |beat: usize| positions.partition_point(|p| *p < beat as f64);
    for sizes in SPLITS {
        let heard = play(&mut Clock::new(RATE), &ClockSettings::default(), sizes, samples, &[], at);
        assert_eq!(heard.len(), pos.ceil() as usize, "{sizes:?}");
        let block = *sizes.iter().max().unwrap() as f64;
        // 18 BPM a second, from 60 BPM up: half of slope x length squared, over the slowest tempo.
        let allowed = 0.5 * 18.0 / 60.0 * block * block / RATE + 1.0;
        for (i, (sample, beat, _)) in heard.iter().enumerate() {
            assert_eq!(*beat as usize, i % 4);
            let out = (*sample as f64 - true_place(i) as f64).abs();
            assert!(out <= allowed, "beat {i} is {out} samples out with {sizes:?}, more than {allowed}");
        }
    }
}

#[test]
fn a_loop_clicks_on_its_start_whether_or_not_the_host_splits_the_block() {
    // Beats 4 to 6 at 125 BPM, 23,040 samples a beat, from beat 5.
    let at = |looping: bool| {
        move |n: usize| {
            let beats = 1.0 + n as f64 / 23_040.0;
            HostTime { loop_range: looping.then_some((4.0, 6.0)), ..host(4.0 + beats % 2.0, 125.0, (4, 4)) }
        }
    };
    let expected: Vec<Heard> = (0..9).map(|i| (i * 23_040, (i as u32 + 1) % 2, 0)).collect();
    let cuts: Vec<usize> = (0..5).map(|i| 23_040 + i * 46_080).collect();
    for sizes in SPLITS {
        let samples = 9 * 23_040;
        let in_one_block = play(&mut Clock::new(RATE), &ClockSettings::default(), sizes, samples, &[], at(true));
        assert_eq!(in_one_block, expected, "one block over the loop's end, {sizes:?}");
        for looping in [true, false] {
            let split = play(&mut Clock::new(RATE), &ClockSettings::default(), sizes, samples, &cuts, at(looping));
            assert_eq!(split, expected, "split at the loop's end, {sizes:?}, loop given: {looping}");
        }
    }
}

#[test]
fn a_loop_that_ends_between_samples_clicks_once_each_time_round() {
    // One bar of 3/4 at 131 BPM is 65,954.2 samples. Some hosts make it a whole number of samples and
    // start again exactly at the loop's start. Others keep the fraction, and land that far past it.
    let spb = RATE * 60.0 / 131.0;
    let bar = 3.0 * spb;
    type Turn = fn(usize, f64) -> usize;
    let turns: [(&str, bool, Turn); 3] = [
        ("whole, rounded down", false, |i, bar| i * bar.floor() as usize),
        ("whole, rounded up", false, |i, bar| i * bar.ceil() as usize),
        ("exact", true, |i, bar| (i as f64 * bar).ceil() as usize),
    ];
    for (name, exact, turn) in turns {
        let cuts: Vec<usize> = (1..=4).map(|i| turn(i, bar)).collect();
        for given in [true, false] {
            for sizes in SPLITS {
                let at = |n: usize| {
                    let round = cuts.iter().filter(|cut| **cut <= n).count();
                    let from = if exact { round as f64 * bar } else { turn(round, bar) as f64 };
                    HostTime { loop_range: given.then_some((0.0, 3.0)), ..host((n as f64 - from) / spb, 131.0, (3, 4)) }
                };
                let heard = play(&mut Clock::new(RATE), &ClockSettings::default(), sizes, cuts[3] - 10, &cuts, at);
                let what = format!("{name}, loop given: {given}, {sizes:?}: {heard:?}");
                let beats: Vec<u32> = heard.iter().map(|(_, beat, _)| *beat).collect();
                assert_eq!(beats, [0, 1, 2].repeat(4), "{what}");
                for (i, (sample, _, _)) in heard.iter().enumerate() {
                    let from = if exact { (i / 3) as f64 * bar } else { turn(i / 3, bar) as f64 };
                    let expected = from + (i % 3) as f64 * spb;
                    assert!((*sample as f64 - expected).abs() <= 1.0, "click {i}, not {expected}: {what}");
                }
            }
        }
    }
}

#[test]
fn a_jump_drops_the_clicks_it_passes_and_plays_the_one_it_lands_on() {
    // From beat 1.5 to beat 9 exactly, then from 9.25 back to 2.75.
    let at = |n: usize| {
        let pos = match n {
            0..=35_999 => n as f64 / 24_000.0,
            36_000..=41_999 => 9.0 + (n - 36_000) as f64 / 24_000.0,
            _ => 2.75 + (n - 42_000) as f64 / 24_000.0,
        };
        host(pos, 120.0, (4, 4))
    };
    for sizes in SPLITS {
        let heard = play(&mut Clock::new(RATE), &ClockSettings::default(), sizes, 73_000, &[36_000, 42_000], at);
        assert_eq!(heard, [(0, 0, 0), (24_000, 1, 0), (36_000, 1, 0), (48_000, 3, 0), (72_000, 0, 0)], "{sizes:?}");
    }
}

#[test]
fn a_new_time_signature_counts_from_its_own_bar() {
    // One bar of 7/8, 3.5 quarter notes, then bars of 3/4.
    let change = 84_000;
    let at = |n: usize| {
        let pos = n as f64 / 24_000.0;
        if n < change {
            return host(pos, 120.0, (7, 8));
        }
        let bar_start = 3.5 + ((pos - 3.5) / 3.0).floor() * 3.0;
        HostTime { bar_start: Some(bar_start), ..host(pos, 120.0, (3, 4)) }
    };
    let mut expected: Vec<Heard> = (0..7).map(|i| (i * 12_000, i as u32, 0)).collect();
    expected.extend((0..4).map(|i| (change + i * 24_000, i as u32 % 3, 0)));
    for sizes in SPLITS {
        let heard = play(&mut Clock::new(RATE), &ClockSettings::default(), sizes, 180_000, &[change], at);
        assert_eq!(heard, expected, "{sizes:?}");
    }
}

#[test]
fn a_count_in_before_the_song_ends_on_beat_one() {
    // Two beats before zero, with the bar's start as hosts give it and with one that never moves.
    for moves in [true, false] {
        let at = |n: usize| {
            let mut time = host(-2.0 + n as f64 / 24_000.0, 120.0, (4, 4));
            if !moves {
                time.bar_start = Some(0.0);
            }
            time
        };
        let heard = play(&mut Clock::new(RATE), &ClockSettings::default(), &[512], 73_000, &[], at);
        assert_eq!(heard, [(0, 2, 0), (24_000, 3, 0), (48_000, 0, 0), (72_000, 1, 0)]);
    }
}

#[test]
fn a_stopped_host_is_silent_or_leaves_the_own_clock_to_start_on_beat_one() {
    let at = |n: usize| match n {
        0..=29_999 => HostTime { playing: false, ..host(5.2, 120.0, (4, 4)) },
        _ => host(6.0 + (n - 30_000) as f64 / 24_000.0, 120.0, (4, 4)),
    };
    for sizes in SPLITS {
        let run = |source| {
            // 240 BPM is 12,000 samples a beat.
            let settings = ClockSettings { source, own_tempo: 240.0, own_beats: 3, ..Default::default() };
            play(&mut Clock::new(RATE), &settings, sizes, 60_000, &[30_000], at)
        };
        assert_eq!(run(Source::Host), [(30_000, 2, 0), (54_000, 3, 0)]);
        assert_eq!(run(Source::HostThenOwn), [(0, 0, 0), (12_000, 1, 0), (24_000, 2, 0), (30_000, 2, 0), (54_000, 3, 0)]);
        assert_eq!(run(Source::Own), [(0, 0, 0), (12_000, 1, 0), (24_000, 2, 0), (36_000, 0, 0), (48_000, 1, 0)]);
    }
}

#[test]
fn the_own_clock_stays_exact_for_an_hour() {
    let settings = ClockSettings { source: Source::Own, own_tempo: 133.7, ..Default::default() };
    let heard = play(&mut Clock::new(RATE), &settings, &[512], 3_600 * 48_000, &[], |_| HostTime::default());
    assert_eq!(heard.len(), (3_600.0_f64 * 133.7 / 60.0).ceil() as usize);
    for (i, (sample, beat, _)) in heard.iter().enumerate() {
        let out = *sample as f64 - i as f64 * RATE * 60.0 / 133.7;
        // The nearest sample is within a half. The rest is the tie's margin, and rounding.
        assert!(out.abs() < 0.502 && *beat == i as u32 % 4, "click {i} is {out} samples out, on beat {beat}");
    }
}

#[test]
fn a_new_number_of_own_beats_counts_from_the_bar_it_is_in() {
    let mut clock = Clock::new(RATE);
    let four = ClockSettings { source: Source::Own, ..Default::default() };
    let three = ClockSettings { own_beats: 3, ..four };
    let stopped = |_| HostTime::default();
    // A bar and a half of four, so the bar began on beat 4.
    play(&mut clock, &four, &[512], 6 * 24_000, &[], stopped);
    let heard = play(&mut clock, &three, &[512], 4 * 24_000, &[], stopped);
    assert_eq!(heard, [(0, 2, 0), (24_000, 0, 0), (48_000, 1, 0), (72_000, 2, 0)]);
}

#[test]
fn turned_off_it_is_silent_and_turned_on_the_own_clock_starts_on_beat_one() {
    let mut clock = Clock::new(RATE);
    let on = ClockSettings { source: Source::Own, ..Default::default() };
    let off = ClockSettings { on: false, ..on };
    let stopped = |_| HostTime::default();
    play(&mut clock, &on, &[512], 30_000, &[], stopped);
    assert_eq!(play(&mut clock, &off, &[512], 30_000, &[], stopped), []);
    assert_eq!(play(&mut clock, &on, &[512], 30_000, &[], stopped), [(0, 0, 0), (24_000, 1, 0)]);
}

#[test]
fn a_host_that_gives_no_position_plays_from_beat_one_at_its_tempo() {
    let at = |_| HostTime { playing: true, tempo: Some(60.0), signature: Some((2, 4)), ..Default::default() };
    let heard = play(&mut Clock::new(RATE), &ClockSettings::default(), &[512], 100_000, &[], at);
    assert_eq!(heard, [(0, 0, 0), (48_000, 1, 0), (96_000, 0, 0)]);
}

#[test]
fn nonsense_from_the_host_is_replaced_by_the_own_settings() {
    let settings = ClockSettings { own_tempo: 100.0, own_beats: 5, ..Default::default() };
    for tempo in [f64::NAN, f64::INFINITY, 0.0, -120.0, 1e9] {
        for signature in [(0, 4), (4, 0), (-3, 8), (1_000, 4)] {
            let broken = HostTime { tempo: Some(tempo), signature: Some(signature), ..Default::default() };
            assert_eq!(Meter::of_host(&broken, &settings), Meter { tempo: 100.0, beats: 5, unit: 4 });
        }
    }
    for broken in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let mut clock = Clock::new(RATE);
        let time = HostTime { bar_start: Some(broken), loop_range: Some((broken, broken)), ..host(0.0, 120.0, (4, 4)) };
        assert_eq!(play(&mut clock, &settings, &[100], 100, &[], |_| time), [(0, 0, 0)]);
        play(&mut clock, &settings, &[100], 100, &[], |_| HostTime { pos_beats: Some(broken), ..time });
        // A loop of no length, and one that ends before it starts.
        for loop_range in [(1.0, 1.0), (2.0, 1.0)] {
            play(&mut clock, &settings, &[100], 100, &[], |_| HostTime { loop_range: Some(loop_range), ..time });
        }
    }
}
