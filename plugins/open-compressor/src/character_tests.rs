//! What makes each character different, measured on the whole compressor (ADR 0023), and what the
//! Compression knob and Saturation promise.

use crate::characters::Character;
use crate::compressor::{Compressor, Settings};
use crate::dynamics::detector::Detection;
use crate::dynamics::gain_computer::GainComputer;
use crate::dynamics::{db_to_gain, gain_to_db};
use k_weighting::KWeighting;
use std::f32::consts::TAU;

const RATE: f32 = 48_000.0;

fn hard(threshold_db: f32, ratio: f32) -> GainComputer {
    GainComputer { threshold_db, ratio, knee_db: 0.0 }
}

fn with(character: Character) -> Settings {
    Settings { character, ..Settings::default() }
}

#[test]
fn a_steady_tone_settles_on_the_curve_the_editor_draws() {
    for character in Character::ALL {
        for peak_db in [-30.0, -20.0, -12.0, -3.0] {
            // A fast attack and a slow release hold the reduction still between the tone's peaks.
            let settings = Settings {
                curve: GainComputer { threshold_db: -24.0, ratio: 4.0, knee_db: 8.0 },
                attack_ms: 0.5,
                release_ms: 2_000.0,
                ..with(character)
            };
            let input = sine(1_000.0, db_to_gain(peak_db), RATE, 1.0);
            let (_, reduction) = play(&settings, RATE, &input);
            let level = if settings.applied_detection() == Detection::Rms { peak_db - 3.01 } else { peak_db };
            let (got, drawn) = (reduction[47_999], settings.applied_curve().gain_reduction(level));
            assert!((got - drawn).abs() < 0.35, "{character:?} at {peak_db} dB: {got}, drawn {drawn}");
        }
    }
}

#[test]
fn the_knee_and_the_ratio_belong_to_the_character() {
    let knobs = GainComputer { threshold_db: -24.0, ratio: 4.0, knee_db: 6.0 };
    let curve = |c: Character| c.curve(knobs);
    assert_eq!(curve(Character::Clean).knee(), (-27.0, -21.0));
    // The dB each dB of input adds to the output, at a level.
    let slope = |c: Character, x: f32| curve(c).output_level(x + 0.5) - curve(c).output_level(x - 0.5);
    let width = |c: Character| curve(c).knee().1 - curve(c).knee().0;
    // VCA and FET are firmer than Clean at the threshold, and optical and valve softer.
    assert!(width(Character::Vca) < width(Character::Fet) && width(Character::Fet) < width(Character::Clean));
    assert!(width(Character::Clean) < width(Character::Optical) && width(Character::Optical) < width(Character::Valve));
    // The valve's ratio keeps rising where Clean is long at its 4:1.
    let ratios = [-28.0, -20.0, -10.0, 0.0].map(|x| 1.0 / slope(Character::Valve, x));
    assert!(ratios.windows(2).all(|r| r[1] > r[0] + 0.2), "{ratios:?}");
    assert!((1.0 / slope(Character::Clean, -10.0) - 4.0).abs() < 0.01);
}

/// The time in ms for the reduction to come back to `left` of what it was, after a loud tone.
fn recovery_ms(character: Character, loud_seconds: f32, left: f32) -> f32 {
    let settings = Settings { curve: hard(-30.0, 8.0), attack_ms: 1.0, release_ms: 100.0, ..with(character) };
    let mut input = sine(1_000.0, 0.7, RATE, loud_seconds);
    let end = input.len();
    input.resize(end + 240_000, 0.0);
    let (_, reduction) = play(&settings, RATE, &input);
    let after = reduction[end..].iter().position(|&g| g > reduction[end - 1] * left).expect("it recovers");
    after as f32 / RATE * 1_000.0
}

#[test]
fn the_release_depends_on_how_long_it_compressed() {
    // For each: the last of the reduction after a 50 ms hit and after 4 s, and how much longer that is.
    let last = |c| (recovery_ms(c, 0.05, 0.1), recovery_ms(c, 4.0, 0.1));
    for (character, least, most) in [
        (Character::Clean, 0.95, 1.05),
        (Character::Vca, 0.95, 1.05),
        (Character::Fet, 1.5, 4.0),
        (Character::Valve, 2.0, 4.5),
        (Character::Optical, 2.0, 6.0),
    ] {
        let (hit, held) = last(character);
        println!("{character:?}: {hit} ms after a hit, {held} ms after 4 s");
        assert!((least..most).contains(&(held / hit)), "{character:?}: {hit} and {held} ms");
    }
    // The optical one gives back its first part quickly even then, and lingers on the rest.
    let (first, rest) = (recovery_ms(Character::Optical, 4.0, 0.6), recovery_ms(Character::Optical, 4.0, 0.25));
    assert!(first < 250.0 && rest > 1_000.0, "{first} and {rest} ms");
}

#[test]
fn a_vca_recovers_the_same_decibels_each_second() {
    let settings = Settings { curve: hard(-40.0, 8.0), attack_ms: 1.0, release_ms: 200.0, ..with(Character::Vca) };
    let mut input = sine(1_000.0, 0.7, RATE, 0.5);
    input.resize(input.len() + 48_000, 0.0);
    let (_, reduction) = play(&settings, RATE, &input);
    // From 100 ms on, when the detector has let go: 10 dB in the release time, so 5 dB in each half of it.
    let at = |ms: usize| reduction[24_000 + ms * 48];
    for ms in [100, 200, 300] {
        let step = at(ms + 100) - at(ms);
        assert!((step - 5.0).abs() < 0.05, "{step} dB from {ms} ms");
    }
}

#[test]
fn each_character_has_its_own_harmonics() {
    let under = |c| {
        let h = harmonics(c, 1.0, 0.25);
        (gain_to_db(h[1] / h[0]), gain_to_db(h[2] / h[0]))
    };
    let [clean, optical, fet, vca, valve] = Character::ALL.map(under);
    println!("second and third harmonic: {clean:?} {optical:?} {fet:?} {vca:?} {valve:?}");
    assert!(clean.0 < -100.0 && clean.1 > -30.0, "clean is odd only: {clean:?}");
    assert!(optical.0 > optical.1 + 5.0, "optical is mostly even: {optical:?}");
    assert!(fet.1 > fet.0 + 3.0 && fet.0 > -35.0, "FET leans odd, with some even: {fet:?}");
    assert!(vca.0 < -30.0 && vca.1 < -30.0, "VCA is the cleanest: {vca:?}");
    assert!(valve.0 > valve.1 + 5.0 && valve.0 > optical.0 + 3.0, "valve is the most even: {valve:?}");
    for c in Character::ALL {
        let total = |amount| harmonics(c, amount, 0.25)[1..].iter().map(|h| h * h).sum::<f32>();
        assert!(total(1.0) > 4.0 * total(0.4) && total(0.4) > 4.0 * total(0.1), "{c:?}: more amount, more harmonics");
        // The level it's set to keep, and a quieter one that rises a little.
        let level = |amplitude| gain_to_db(harmonics(c, 1.0, amplitude)[0] / amplitude);
        assert!(level(0.25).abs() < 1.0 && (0.0..3.5).contains(&level(0.05)), "{c:?}: {} and {}", level(0.25), level(0.05));
    }
}

#[test]
fn a_little_saturation_keeps_the_treble_and_lines_up_with_the_dry_sound() {
    for character in Character::ALL {
        for mix in [0.5, 1.0] {
            let settings = Settings { curve: hard(0.0, 1.0), saturation: 0.1, mix, ..with(character) };
            for hz in [40.0, 1_000.0, 10_000.0, 18_000.0] {
                let (out, _) = play(&settings, RATE, &sine(hz, 0.1, RATE, 0.5));
                let level = gain_to_db(tone(&out[12_000..], hz) / 0.1);
                assert!(level.abs() < 0.1, "{character:?}, mix {mix}, {hz} Hz: {level} dB");
            }
        }
    }
}

#[test]
fn the_aliases_stay_far_under_the_tone() {
    for character in Character::ALL {
        let loudest = |amount: f32| {
            let settings = Settings { curve: hard(0.0, 1.0), saturation: amount, ..with(character) };
            let (out, _) = play(&settings, RATE, &sine(7_000.0, 0.25, RATE, 0.75));
            let out = &out[12_000..];
            // 7, 14 and 21 kHz are harmonics. Everything else on a whole kHz has folded back.
            let folded = (1..24).filter(|k| k % 7 != 0).map(|k| tone(out, 1_000.0 * k as f32)).fold(0.0, f32::max);
            gain_to_db(folded / tone(out, 7_000.0))
        };
        println!("{character:?}: aliases at {:.1} dB, and {:.1} at half", loudest(1.0), loudest(0.5));
        assert!(loudest(1.0) < -36.0 && loudest(0.5) < -50.0, "{character:?}: {} and {}", loudest(1.0), loudest(0.5));
    }
}

#[test]
fn the_compression_knob_compresses_more_at_the_same_loudness() {
    for character in Character::ALL {
        for (name, sound) in programmes(RATE) {
            for trim_db in [0.0, -12.0] {
                let input: Vec<f32> = sound.iter().map(|x| x * db_to_gain(trim_db)).collect();
                let at = |compression: f32| {
                    let (out, reduction) = play(&Settings { compression, ..with(character) }, RATE, &input);
                    let mean = reduction[96_000..].iter().sum::<f32>() / (reduction.len() - 96_000) as f32;
                    (loudness(&out[..48_000], RATE), loudness(&out[96_000..], RATE), mean)
                };
                let (plain, half, full) = (at(0.0), at(0.5), at(1.0));
                let what = format!("{character:?}, {name} at {trim_db} dB: {plain:?}, {half:?}, {full:?}");
                assert!(half.2 < plain.2 - 0.5 && full.2 < half.2 - 3.0, "it compresses more. {what}");
                assert!((half.1 - plain.1).abs() < 0.6 && (full.1 - plain.1).abs() < 1.0, "the loudness holds. {what}");
                // From the first second on, and never much louder.
                assert!((-3.0..1.5).contains(&(full.0 - plain.0)), "from the start. {what}");
            }
        }
    }
}

#[test]
fn the_match_waits_through_silence_and_the_knob_at_zero_leaves_nothing_behind() {
    let settings = Settings { compression: 0.7, ..with(Character::Vca) };
    let mut compressor = Compressor::new(RATE);
    let mut run = |settings: &Settings, input: &[f32]| -> Vec<f32> {
        compressor.set(settings);
        let mut out = [0.0];
        input.iter().map(|&x| (compressor.process(&[x], &[x], &mut out), out[0]).1).collect()
    };
    let tone = sine(1_000.0, 0.3, RATE, 3.0);
    let before = run(&settings, &tone);
    let gap = run(&settings, &vec![0.0; 240_000]);
    assert!(gap.iter().all(|&y| y == 0.0));
    let after = run(&settings, &tone);
    let (before, after) = (loudness(&before[120_000..], RATE), loudness(&after[24_000..], RATE));
    assert!((before - after).abs() < 0.5, "{before} and {after} LUFS");
    // Back at zero, once the release is over, it's the compressor that never had the knob turned.
    let off = Settings { compression: 0.0, ..settings };
    run(&off, &vec![0.0; 96_000]);
    assert_eq!(run(&off, &tone), play(&off, RATE, &tone).0);
}

#[test]
fn the_sample_rate_does_not_change_the_sound() {
    for character in Character::ALL {
        let at = |rate: f32| {
            let settings = Settings { compression: 0.5, saturation: 0.3, ..with(character) };
            let mut input = sine(200.0, 0.6, rate, 0.6);
            input.extend(sine(200.0, 0.03, rate, 0.9));
            let (out, reduction) = play(&settings, rate, &input);
            // The reduction over a cycle, through the attack and the release, and the loudness of the rest.
            let cycle = (rate / 200.0) as usize;
            let mean = |t: f32| reduction[(t * rate) as usize..][..cycle].iter().sum::<f32>() / cycle as f32;
            ([0.01, 0.03, 0.1, 0.5, 0.65, 0.8, 1.2].map(mean), loudness(&out[rate as usize..], rate))
        };
        let (want, loud) = at(48_000.0);
        for rate in [44_100.0, 96_000.0, 192_000.0] {
            let (got, loudness) = at(rate);
            for (g, w) in got.iter().zip(&want) {
                assert!((g - w).abs() < 0.3, "{character:?} at {rate} Hz: {got:?}, not {want:?}");
            }
            assert!((loudness - loud).abs() < 0.2, "{character:?} at {rate} Hz: {loudness}, not {loud} LUFS");
        }
    }
}

#[test]
fn switching_characters_never_clicks() {
    // A low note, whose own steps are small, so a click would stand out above it.
    let input = sine(60.0, 0.5, RATE, 1.4);
    let mut compressor = Compressor::new(RATE);
    let settings = Settings { attack_ms: 20.0, compression: 0.3, saturation: 0.6, ..Settings::default() };
    let mut last = 0.0;
    let mut steepest: f32 = 0.0;
    for (i, &x) in input.iter().enumerate() {
        let step = i / 6_000;
        compressor.set(&Settings { character: Character::ALL[step % 5], ..settings });
        let mut out = [0.0];
        compressor.process(&[x], &[x], &mut out);
        if i > 6_000 {
            steepest = steepest.max((out[0] - last).abs());
        }
        last = out[0];
    }
    // The note's own steepest step at this level is 0.004.
    assert!(steepest < 0.012, "{steepest}");
}

#[test]
fn every_character_stays_finite_and_ends_in_silence() {
    for character in Character::ALL {
        for (attack_ms, ratio) in [(0.05, f32::INFINITY), (250.0, 1.0), (0.05, 20.0)] {
            for auto_release in [false, true] {
                let settings = Settings {
                    curve: GainComputer { threshold_db: -60.0, ratio, knee_db: 24.0 },
                    attack_ms,
                    release_ms: 5.0,
                    auto_release,
                    saturation: 1.0,
                    compression: 1.0,
                    ..with(character)
                };
                // Far over full scale, tiny, and jumps between.
                let mut input: Vec<f32> = (0..9_600).map(|i| [50.0, -50.0, 1e-9, 0.0, 1.0][(i / 7) % 5] * (i as f32).sin()).collect();
                input.resize(9_600 + 96_000, 0.0);
                let (out, reduction) = play(&settings, RATE, &input);
                assert!(out.iter().chain(&reduction).all(|x| x.is_finite() && x.abs() < 200.0), "{settings:?}");
                assert_eq!(out[out.len() - 1], 0.0, "{settings:?}");
            }
        }
    }
}

fn sine(hz: f32, amplitude: f32, rate: f32, seconds: f32) -> Vec<f32> {
    let step = std::f64::consts::TAU * f64::from(hz) / f64::from(rate);
    (0..(seconds * rate).round() as usize).map(|i| amplitude * (step * i as f64).sin() as f32).collect()
}

/// The signals the loudness is matched on: drums, a sung line with gaps and a dense mix.
fn programmes(rate: f32) -> [(&'static str, Vec<f32>); 3] {
    let mut seed = 1u32;
    let mut noise = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        seed as i32 as f32 / 2_147_483_648.0
    };
    let mut drums = Vec::new();
    let mut voice = Vec::new();
    let mut mix = Vec::new();
    for i in 0..(6.0 * rate) as usize {
        let t = i as f32 / rate;
        let (k, s, h) = (t % 0.5, (t + 0.5) % 1.0, t % 0.25);
        let n = noise();
        let kick = (TAU * (50.0 * k + 4.0 * (1.0 - (-30.0 * k).exp()))).sin() * (-9.0 * k).exp();
        let drum = 0.6 * kick + n * (0.35 * (-18.0 * s).exp() + 0.12 * (-60.0 * h).exp());
        let phrase = (TAU * 0.35 * t).sin().max(0.0) * (0.6 + 0.4 * (TAU * 2.3 * t).sin());
        let tone = |f: f32| (TAU * f * t).sin() + 0.5 * (TAU * 2.0 * f * t).sin() + 0.25 * (TAU * 5.0 * f * t).sin();
        drums.push(drum);
        voice.push(0.4 * phrase * tone(196.0));
        mix.push(0.4 * drum + 0.12 * tone(110.0) + 0.1 * phrase * tone(392.0) + 0.02 * n);
    }
    [("drums", drums), ("voice", voice), ("mix", mix)]
}

/// The output, and the gain reduction in dB at each sample.
fn play(settings: &Settings, rate: f32, input: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let mut compressor = Compressor::new(rate);
    compressor.set(settings);
    compressor.reset();
    input
        .iter()
        .map(|&x| {
            let mut out = [0.0];
            let frame = compressor.process(&[x], &[x], &mut out);
            (out[0], frame.gain_reduction_db)
        })
        .unzip()
}

fn loudness(sound: &[f32], rate: f32) -> f32 {
    let mut filter = KWeighting::new(f64::from(rate));
    let energy: f64 = sound.iter().map(|&x| filter.process(f64::from(x)).powi(2)).sum();
    k_weighting::energy_to_lufs(energy / sound.len() as f64) as f32
}

/// Harmonics 1 to 5 of a 1 kHz sine that isn't compressed.
fn harmonics(character: Character, saturation: f32, amplitude: f32) -> [f32; 5] {
    let settings = Settings { curve: hard(0.0, 1.0), saturation, ..with(character) };
    let input: Vec<f32> = (0..36_000).map(|n| amplitude * (TAU * (n % 48) as f32 / 48.0).sin()).collect();
    let (out, _) = play(&settings, RATE, &input);
    std::array::from_fn(|k| tone(&out[24_000..], 1_000.0 * (k + 1) as f32))
}

/// The level of one frequency, over whole cycles.
fn tone(sound: &[f32], hz: f32) -> f32 {
    let (mut re, mut im) = (0.0f64, 0.0f64);
    for (n, &x) in sound.iter().enumerate() {
        let phase = std::f64::consts::TAU * f64::from(hz) * n as f64 / f64::from(RATE);
        re += f64::from(x) * phase.cos();
        im += f64::from(x) * phase.sin();
    }
    (2.0 * re.hypot(im) / sound.len() as f64) as f32
}
