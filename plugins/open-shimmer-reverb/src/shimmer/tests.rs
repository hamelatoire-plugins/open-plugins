use super::*;
use reverb_blocks::measure::{level_at, noise, peak_hz, rms_db, rt60, sine};

const SR: f32 = 48_000.0;
const WET: Settings =
    Settings { mix: 1.0, shimmer: 0.0, ratio: 2.0, decay_s: 3.0, low_cut_hz: 25.0, high_cut_hz: 20_000.0, output_gain: 1.0 };

/// Five notes with no octaves, fifths or shared overtones between them.
const NOTES: [f32; 5] = [233.0, 261.6, 293.7, 329.6, 370.0];

/// Plays a mono sound into both sides and returns the left output.
fn play(engine: &mut Shimmer, s: &Settings, input: impl IntoIterator<Item = f32>) -> Vec<f32> {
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

/// The level of each note in `NOTES` times `ratio` in what `s` makes of all of them held, in dB,
/// averaged. The network's resonances lift one note and hide another; five together even out.
fn level_of(s: &Settings, sr: f32, ratios: &[f32]) -> Vec<f32> {
    let mut engine = Shimmer::new(sr);
    let input = (0..(2.5 * sr) as usize).map(|i| NOTES.iter().map(|hz| 0.1 * (TAU * hz * i as f32 / sr).sin()).sum());
    let out = play(&mut engine, s, input);
    // An eighth of a second is as wide as the wandering lines smear a note.
    let windows: Vec<&[f32]> = out[sr as usize..].chunks_exact(sr as usize / 8).collect();
    let power = |ratio: f32| -> f32 {
        let each = windows.iter().flat_map(|w| NOTES.map(|hz| level_at(w, sr, hz * ratio).powi(2)));
        each.sum::<f32>() / (windows.len() * NOTES.len()) as f32
    };
    ratios.iter().map(|&ratio| 10.0 * power(ratio).log10()).collect()
}

/// The tail after a burst of noise.
fn tail(s: &Settings, seconds: f32) -> Vec<f32> {
    let mut engine = Shimmer::new(SR);
    play(&mut engine, s, noise(4_800, 3));
    play(&mut engine, s, silence(seconds))
}

#[test]
fn mix_zero_is_bit_transparent() {
    let mut engine = Shimmer::new(SR);
    let input = noise(9_600, 1);
    assert_eq!(play(&mut engine, &Settings { mix: 0.0, ..Settings::default() }, input.clone()), input);
}

#[test]
fn the_dry_sound_is_not_delayed() {
    let mut engine = Shimmer::new(SR);
    let out = play(&mut engine, &Settings { mix: 0.5, ..WET }, [1.0, 0.0, 0.0]);
    assert_eq!(out, [1.0, 0.0, 0.0]);
}

#[test]
fn the_tail_lasts_as_long_as_the_decay_says() {
    for decay_s in [0.5, 1.0, 3.0, 8.0] {
        let measured = rt60(&tail(&Settings { decay_s, high_cut_hz: 2_000.0, ..WET }, decay_s * 0.8), SR, 5.0, 30.0);
        assert!((measured / decay_s - 1.0).abs() < 0.15, "{decay_s} s measures {measured} s");
    }
}

#[test]
fn notes_come_back_in_tune_at_each_interval_and_then_again() {
    for ratio in [2.0, 2f32.powf(19.0 / 12.0), 4.0] {
        let s = Settings { shimmer: 0.6, ratio, ..WET };
        let mut engine = Shimmer::new(SR);
        let out = play(&mut engine, &s, sine(330.0, 0.25, SR, 2.5));
        let cents = 1200.0 * (peak_hz(&out[SR as usize..], SR, 330.0 * ratio) / (330.0 * ratio)).log2();
        assert!(cents.abs() < 6.0, "times {ratio} is {cents} cents out");
        // Each round is lower by about the shimmer (-4.4 dB), and what the shifter's grains lose.
        let db = level_of(&s, SR, &[1.0, ratio, ratio * ratio, 1.5]);
        assert!((db[1] - db[0] + 5.5).abs() < 3.0, "times {ratio}: the first round is at {db:?} dB");
        assert!(db[2] < db[1] - 2.0 && db[2] > db[1] - 14.0, "times {ratio}: the second round is at {db:?} dB");
        assert!(db[3] < db[1] - 20.0, "times {ratio} also makes a fifth: {db:?} dB");
    }
}

#[test]
fn shimmer_turns_the_octaves_up_and_leaves_the_note() {
    let at = |shimmer| level_of(&Settings { shimmer, ..WET }, SR, &[1.0, 2.0]);
    let (none, some, most) = (at(0.0), at(0.3), at(0.9));
    assert!(none[1] < none[0] - 40.0, "{none:?}");
    assert!((most[1] - some[1] - 9.5).abs() < 2.5, "{some:?} {most:?}");
    assert!((most[0] - none[0]).abs() < 1.0, "{none:?} {most:?}");
}

#[test]
fn the_lows_never_climb() {
    // A low B and a low E at full shimmer, with the low cut open.
    for hz in [31.0, 41.2] {
        let mut engine = Shimmer::new(SR);
        let out = play(&mut engine, &Settings { shimmer: 0.9, ..WET }, sine(hz, 0.5, SR, 2.0));
        let settled = &out[SR as usize..];
        let db = 20.0 * (level_at(settled, SR, 2.0 * hz) / level_at(settled, SR, hz)).log10();
        assert!(db < -60.0, "{hz} Hz climbs at {db} dB");
    }
}

#[test]
fn the_shimmer_always_decays() {
    // Loud noise, then silence, at the settings that feed back the most.
    let run = |decay_s: f32, ratio: f32, low_cut_hz: f32| {
        let mut engine = Shimmer::new(SR);
        let s = Settings { shimmer: 0.9, decay_s, ratio, low_cut_hz, ..WET };
        let loud = play(&mut engine, &s, noise(SR as usize * 2, 9));
        assert!(rms_db(&loud[SR as usize..]) < 12.0, "{s:?}: {} dB", rms_db(&loud[SR as usize..]));
        let tail = play(&mut engine, &s, silence(decay_s.max(1.0) + 1.0));
        let second = SR as usize;
        let (start, end) = (rms_db(&tail[..second / 2]), rms_db(&tail[tail.len() - second / 2..]));
        // It would be 60 dB with no shimmer. The rounds make it last longer, up to a half more.
        assert!(end < start - 40.0, "{s:?}: {start} dB to {end} dB");
    };
    std::thread::scope(|scope| {
        for (decay_s, ratio, low_cut_hz) in [(0.2, 2.0, 25.0), (3.0, 2.0, 25.0), (20.0, 2.0, 25.0), (6.0, 3.0, 200.0), (6.0, 4.0, 1_000.0)]
        {
            scope.spawn(move || run(decay_s, ratio, low_cut_hz));
        }
    });
}

#[test]
fn a_held_note_at_full_shimmer_stays_bounded() {
    // The worst case for a loop: a steady, full-scale note on the network's strongest resonances.
    std::thread::scope(|scope| {
        for hz in [220.0, 440.0] {
            scope.spawn(move || {
                let level = |shimmer| {
                    let s = Settings { shimmer, decay_s: 20.0, ..WET };
                    let out = play(&mut Shimmer::new(SR), &s, sine(hz, 1.0, SR, 8.0));
                    [&out[SR as usize * 4..SR as usize * 6], &out[SR as usize * 6..]].map(rms_db)
                };
                let (without, with) = (level(0.0), level(0.9));
                // All the rounds together are 7 dB louder than the first, and they stop growing.
                assert!(with[1] < without[1] + 10.0, "{hz} Hz: {without:?} dB, then {with:?} dB");
                assert!(with[1] < with[0] + 2.0, "{hz} Hz still grows: {with:?} dB");
            });
        }
    });
}

#[test]
fn the_cuts_cut_the_wet_sound() {
    let level = |s: Settings, hz: f32| {
        let mut engine = Shimmer::new(SR);
        let out = play(&mut engine, &s, sine(hz, 0.25, SR, 1.5));
        rms_db(&out[SR as usize / 2..])
    };
    let low = level(Settings { low_cut_hz: 400.0, ..WET }, 100.0) - level(WET, 100.0);
    assert!((low + 24.0).abs() < 1.5, "{low} dB two octaves under the low cut");
    let high = level(Settings { high_cut_hz: 1_000.0, ..WET }, 4_000.0) - level(WET, 4_000.0);
    assert!((high + 24.5).abs() < 1.5, "{high} dB two octaves over the high cut");
}

#[test]
fn the_wet_sound_is_about_as_loud_as_the_dry() {
    let mut engine = Shimmer::new(SR);
    let s = Settings { shimmer: Settings::default().shimmer, ..WET };
    let input = noise(SR as usize * 3, 7);
    let out = play(&mut engine, &s, input.clone());
    let db = rms_db(&out[SR as usize * 2..]) - rms_db(&input);
    assert!(db.abs() < 3.0, "{db} dB");
}

#[test]
fn both_sides_differ_and_mono_works() {
    let mut engine = Shimmer::new(SR);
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

    let mut mono = Shimmer::new(SR);
    let out: Vec<f32> = noise(48_000, 2)
        .into_iter()
        .map(|x| {
            let mut frame = [x];
            mono.process(&WET, &mut frame);
            frame[0]
        })
        .collect();
    let db = rms_db(&out) - 10.0 * (left / 48_000.0).log10();
    assert!(db.abs() < 2.0, "mono is {db} dB from stereo");
}

#[test]
fn it_sounds_the_same_at_every_sample_rate() {
    let at = |sr: f32| level_of(&Settings { shimmer: 0.6, ..WET }, sr, &[1.0, 2.0]);
    let at_48 = at(SR);
    for sr in [44_100.0, 96_000.0, 192_000.0] {
        // Lines round to different samples, which moves the resonances a little.
        let here = at(sr);
        assert!(here.iter().zip(&at_48).all(|(a, b)| (a - b).abs() < 2.0), "{sr}: {here:?} dB, against {at_48:?} dB");
    }
}

#[test]
fn moving_every_control_never_clicks() {
    // A smooth input, and every control swept as the plugin's smoothers do: a click would show as
    // energy far above the sound.
    let mut engine = Shimmer::new(SR);
    let mut top = SteepCut::<4>::default();
    top.set(15_000.0, SR);
    let steps = 96_000;
    let mut peak = 0.0f32;
    for (i, x) in sine(330.0, 0.5, SR, 2.0).into_iter().enumerate() {
        let sweep = 0.5 - 0.5 * (TAU * i as f32 / (steps as f32 / 8.0)).cos();
        let s = Settings {
            mix: 1.0,
            shimmer: 0.9 * sweep,
            ratio: if i / 12_000 % 2 == 0 { 2.0 } else { 4.0 },
            decay_s: 0.2 * 100f32.powf(sweep),
            low_cut_hz: 25.0 * 40f32.powf(sweep),
            high_cut_hz: 1_000.0 * 20f32.powf(sweep),
            output_gain: 1.0,
        };
        let mut frame = [x; 2];
        engine.process(&s, &mut frame);
        let above = top.high_pass(frame[0]);
        if i > 4_800 {
            peak = peak.max(above.abs());
        }
    }
    assert!(peak < 0.003, "{peak}");
}

#[test]
fn no_nans_or_subnormals_at_extreme_settings_or_sample_rates() {
    for sr in [8_000.0, 44_100.0, 192_000.0] {
        for (decay_s, shimmer, ratio) in [(0.2, 0.9, 4.0), (20.0, 0.9, 2.0), (f32::NAN, f32::NAN, f32::NAN)] {
            let mut engine = Shimmer::new(sr);
            let s = Settings { decay_s, shimmer, ratio, ..WET };
            for (i, x) in noise(20_000, 4).into_iter().enumerate() {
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
    let mut engine = Shimmer::new(SR);
    let s = Settings { decay_s: 0.3, shimmer: 0.9, ..WET };
    play(&mut engine, &s, noise(4_800, 3));
    let tail = play(&mut engine, &s, silence(6.0));
    assert!(tail.iter().all(|y| !y.is_subnormal()));
    assert!(tail[tail.len() - 480..].iter().all(|&y| y == 0.0));
}

#[test]
fn reset_starts_from_silence() {
    let s = Settings::default();
    let mut engine = Shimmer::new(SR);
    let first = play(&mut engine, &s, noise(24_000, 6));
    engine.reset();
    assert_eq!(play(&mut engine, &s, noise(24_000, 6)), first);
}

#[test]
fn processing_never_allocates() {
    let mut engine = Shimmer::new(SR);
    nice_assert_no_alloc::assert_no_alloc(|| {
        for i in 0..20_000 {
            engine.process(&Settings { shimmer: 0.9, ..WET }, &mut [(i as f32 * 0.05).sin(); 2]);
        }
        engine.reset();
    });
}

/// What the window draws for each round, against what the engine plays: noise around 400 Hz, and the
/// bands one and two octaves over it.
#[test]
fn the_drawn_rounds_are_what_is_heard() {
    let s = Settings { shimmer: 0.7, ..WET };
    let band = |x: &[f32], up: f32| -> Vec<f32> {
        let (mut low, mut high) = (SteepCut::<4>::default(), SteepCut::<4>::default());
        low.set(290.0 * up, SR);
        high.set(560.0 * up, SR);
        x.iter().map(|&x| high.low_pass(low.high_pass(x))).collect()
    };
    let half = SR as usize / 2;
    let one = |seed| {
        let mut energy = [[0.0f32; 3]; 4];
        let mut engine = Shimmer::new(SR);
        // Twice, so little of the hit is in the bands over it.
        play(&mut engine, &s, band(&band(&noise(4_800, seed), 1.0), 1.0));
        let tail = play(&mut engine, &s, silence(2.0));
        for (round, up) in [1.0, 2.0, 4.0].into_iter().enumerate() {
            let heard = band(&tail, up);
            energy.iter_mut().zip(heard.chunks(half)).for_each(|(sums, x)| sums[round] += x.iter().map(|x| x * x).sum::<f32>());
        }
        energy
    };
    let each: Vec<_> = std::thread::scope(|scope| {
        let threads: Vec<_> = (1..=6).map(|seed| scope.spawn(move || one(seed))).collect();
        threads.into_iter().map(|thread| thread.join().unwrap()).collect()
    });
    let energy: [[f32; 3]; 4] = std::array::from_fn(|i| std::array::from_fn(|round| each.iter().map(|e| e[i][round]).sum()));
    // The first half second is left out: the shifter's grains bring each round in a little later.
    for (i, sums) in energy.iter().enumerate().skip(1) {
        let seconds = 0.5 * i as f32 + 0.25;
        for round in [1, 2] {
            let heard = 10.0 * (sums[round] / sums[0]).log10();
            let drawn = round_db(&s, round, seconds) - round_db(&s, 0, seconds);
            assert!((heard - drawn).abs() < 3.0, "round {round} after {seconds} s is at {heard} dB, and drawn at {drawn}");
        }
    }
}

#[test]
fn no_more_rounds_are_drawn_than_fit_under_the_sends_top() {
    let of = |ratio: f32, low_cut_hz: f32| rounds(&Settings { ratio, low_cut_hz, ..WET }, SR);
    // An octave from 200 Hz: 400, 800, 1600, 3200, 6400 and 12800 Hz, whose next would be folded.
    assert_eq!([of(2.0, 200.0), of(4.0, 200.0), of(4.0, 1_000.0)], [6, 3, 2]);
}
