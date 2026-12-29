//! Each drum's sound, measured.

use super::*;
use std::f32::consts::TAU;

const SR: f32 = 48_000.0;
const HIT: Hit = Hit { velocity: 1.0, tune: 1.0, decay: 1.0 };

/// One hit until it has rung out.
fn play_at(drum: Drum, hit: Hit, sample_rate: f32) -> Vec<f32> {
    let mut voice = Voice::new(drum, sample_rate);
    voice.trigger(&hit);
    let mut out = Vec::new();
    while voice.is_sounding() {
        out.push(voice.next_sample());
        assert!(out.len() < sample_rate as usize * 10, "{drum:?} never ends");
    }
    out
}

fn play(drum: Drum, hit: Hit) -> Vec<f32> {
    play_at(drum, hit, SR)
}

fn peak(sound: &[f32]) -> f32 {
    sound.iter().fold(0.0, |peak, x| peak.max(x.abs()))
}

fn db(gain: f32) -> f32 {
    20.0 * gain.log10()
}

fn rms(sound: &[f32]) -> f32 {
    (sound.iter().map(|x| x * x).sum::<f32>() / sound.len() as f32).sqrt()
}

/// Seconds until the last sample louder than -40 dB from the peak.
fn length(sound: &[f32]) -> f32 {
    let floor = peak(sound) * 0.01;
    sound.iter().rposition(|x| x.abs() > floor).unwrap() as f32 / SR
}

/// The power at each of `hz`, from a windowed Fourier transform.
fn power(sound: &[f32], sample_rate: f32, hz: impl Iterator<Item = f32>) -> Vec<(f32, f32)> {
    let n = sound.len() as f32;
    hz.map(|hz| {
        let (mut re, mut im) = (0.0, 0.0);
        for (i, x) in sound.iter().enumerate() {
            let window = 0.5 - 0.5 * (TAU * i as f32 / n).cos();
            let angle = TAU * (hz * i as f32 / sample_rate).fract();
            re += x * window * angle.cos();
            im += x * window * angle.sin();
        }
        (hz, re * re + im * im)
    })
    .collect()
}

/// The loudest frequency from `from` to `to` Hz, in steps of `step`.
fn loudest(sound: &[f32], from: u32, to: u32, step: usize) -> f32 {
    let power = power(sound, SR, (from..to).step_by(step).map(|hz| hz as f32));
    power.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0
}

/// The share of the power below `split` Hz, in the first tenth of a second.
fn share_below(sound: &[f32], split: f32) -> f32 {
    let sound = &sound[..sound.len().min(4_800)];
    // Close enough together that no note falls between two.
    let power = power(sound, SR, (1..1_150).map(|n| n as f32 * 20.0));
    let sum = |keep: &dyn Fn(f32) -> bool| power.iter().filter(|(hz, _)| keep(*hz)).map(|(_, p)| p).sum::<f32>();
    sum(&|hz| hz < split) / sum(&|_| true)
}

#[test]
fn every_drum_is_silent_until_it_is_hit_and_rings_out() {
    for drum in Drum::ALL {
        let mut voice = Voice::new(drum, SR);
        assert!((0..1_000).all(|_| voice.next_sample() == 0.0), "{drum:?}");
        let sound = play(drum, HIT);
        assert!(sound.iter().all(|x| x.is_finite()));
        // Loud enough to use as it is, and never past full scale.
        let peak = db(peak(&sound));
        assert!((-10.0..=0.01).contains(&peak), "{drum:?} peaks at {peak:.1} dB");
    }
}

#[test]
fn each_drum_rings_as_long_as_it_should() {
    let lengths = [
        (Drum::Kick, 0.6, 1.1),
        (Drum::Snare, 0.2, 0.45),
        (Drum::Clap, 0.2, 0.45),
        (Drum::ClosedHat, 0.05, 0.13),
        (Drum::OpenHat, 0.45, 0.9),
        (Drum::Tom, 0.6, 1.2),
    ];
    for (drum, from, to) in lengths {
        let seconds = length(&play(drum, HIT));
        assert!((from..to).contains(&seconds), "{drum:?} rings for {seconds:.3} s");
    }
}

#[test]
fn the_kick_and_the_tom_fall_to_their_own_note() {
    for (drum, start, tail) in [(Drum::Kick, 90.0, 45.0), (Drum::Tom, 150.0, 110.0)] {
        let sound = play(drum, HIT);
        let late = loudest(&sound[SR as usize / 5..SR as usize * 6 / 10], 20, 300, 1);
        assert!((late - tail).abs() <= 2.0, "{drum:?} settles on {late} Hz");
        // Its first two half waves, from when the sign first changes.
        let crossings: Vec<_> = (1..sound.len()).filter(|&i| (sound[i - 1] < 0.0) != (sound[i] < 0.0)).take(2).collect();
        let early = SR / 2.0 / (crossings[1] - crossings[0]) as f32;
        assert!(early > start, "{drum:?} starts at {early:.0} Hz");
    }
}

#[test]
fn the_snare_has_a_head_and_brighter_wires_that_outlast_it() {
    let sound = play(Drum::Snare, HIT);
    let head = loudest(&sound[..4_800], 100, 1_000, 5);
    assert!((180.0..=205.0).contains(&head), "the head sounds at {head} Hz");
    let (start, end) = (share_below(&sound[..4_800], 1_000.0), share_below(&sound[9_600..14_400], 1_000.0));
    assert!((0.3..0.95).contains(&start), "{start:.2} of the start is the head");
    assert!(end < start / 2.0, "{end:.2} of the end is the head, after {start:.2}");
}

#[test]
fn the_clap_is_three_bursts_and_a_tail_around_one_kilohertz() {
    let sound = play(Drum::Clap, HIT);
    let gap = (0.011 * SR) as usize;
    for burst in 0..4 {
        let at = burst * gap;
        let (start, end) = (rms(&sound[at..at + gap / 4]), rms(&sound[at + gap * 3 / 4..at + gap]));
        // The bursts die away before the next one. The tail doesn't.
        assert_eq!(start > end * 2.5, burst < 3, "burst {burst}: {start:.3} to {end:.3}");
    }
    let middle = share_below(&sound, 2_500.0) - share_below(&sound, 500.0);
    assert!(middle > 0.75, "only {middle:.2} is between 500 Hz and 2.5 kHz");
}

#[test]
fn the_hats_are_bright_and_never_the_same_twice() {
    for drum in [Drum::ClosedHat, Drum::OpenHat] {
        let below = share_below(&play(drum, HIT), 5_000.0);
        assert!(below < 0.03, "{drum:?}: {below:.3} is below 5 kHz");
        let mut voice = Voice::new(drum, SR);
        let mut hit = || {
            voice.trigger(&HIT);
            (0..48_000).map(|_| voice.next_sample()).collect::<Vec<_>>()
        };
        assert_ne!(hit()[100..200], hit()[100..200]);
    }
}

#[test]
fn a_reset_plays_the_same_again() {
    for drum in Drum::ALL {
        let mut voice = Voice::new(drum, SR);
        let mut play = || {
            voice.reset();
            voice.trigger(&HIT);
            (0..5_000).map(|_| voice.next_sample()).collect::<Vec<_>>()
        };
        assert_eq!(play(), play(), "{drum:?}");
    }
}

#[test]
fn velocity_sets_the_level() {
    for drum in Drum::ALL {
        let (loud, soft) = (play(drum, HIT), play(drum, Hit { velocity: 0.5, ..HIT }));
        let change = db(peak(&soft)) - db(peak(&loud));
        assert!((change + 6.02).abs() < 0.1, "{drum:?}: half the velocity is {change:.2} dB");
    }
}

#[test]
fn decay_scales_how_long_each_drum_rings() {
    for drum in Drum::ALL {
        let ring = |decay| length(&play(drum, Hit { decay, ..HIT }));
        let (half, one, double) = (ring(0.5), ring(1.0), ring(2.0));
        assert!(half < one * 0.75 && double > one * 1.5, "{drum:?}: {half:.3}, {one:.3} and {double:.3} s");
    }
}

#[test]
fn tune_moves_each_drum_by_that_interval() {
    let tuned = |drum, tune| play(drum, Hit { tune, ..HIT });
    for (drum, hz) in [(Drum::Kick, 45.0), (Drum::Tom, 110.0)] {
        for tune in [0.5, 2.0] {
            let tail = loudest(&tuned(drum, tune)[SR as usize / 5..SR as usize * 6 / 10], 15, 300, 1);
            assert!((tail - hz * tune).abs() <= 2.0, "{drum:?} at {tune}: {tail} Hz");
        }
    }
    let snares = [0.7, 1.4].map(|tune| loudest(&tuned(Drum::Snare, tune)[..4_800], 100, 1_000, 5));
    assert!((snares[1] / snares[0] - 2.0).abs() < 0.1, "an octave apart, the snare's head is at {snares:?} Hz");
    // The others are noise or many notes at once, so compare how much is low.
    for (drum, split) in [(Drum::Clap, 1_200.0), (Drum::ClosedHat, 9_000.0), (Drum::OpenHat, 9_000.0)] {
        let [low, own, high] = [0.7, 1.0, 1.4].map(|tune| share_below(&tuned(drum, tune), split));
        assert!(low > own && own > high, "{drum:?}: {low:.2}, {own:.2} and {high:.2} below {split} Hz");
    }
}

#[test]
fn the_sample_rate_does_not_change_the_level() {
    for drum in Drum::ALL {
        // Up to 15 kHz, which every rate has.
        let level = |sample_rate: f32| {
            let mut sound = play_at(drum, HIT, sample_rate);
            sound.truncate((sample_rate * 0.3) as usize);
            let bins = power(&sound, sample_rate, (1..500).map(|n| n as f32 * 30.0));
            10.0 * (bins.iter().map(|(_, p)| p).sum::<f32>() / (sample_rate * sample_rate)).log10()
        };
        let reference = level(SR);
        for sample_rate in [44_100.0, 96_000.0] {
            let change = level(sample_rate) - reference;
            // Room for noise being different noise.
            assert!(change.abs() < 1.5, "{drum:?} is {change:.1} dB louder at {sample_rate} Hz");
        }
    }
}

#[test]
fn hitting_a_ringing_drum_does_not_click() {
    // The kick is the smoothest, so a step would show most.
    let biggest_step = |sound: &[f32]| sound.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    let own = biggest_step(&play(Drum::Kick, HIT));
    for after in (2_000..4_000).step_by(97) {
        let mut voice = Voice::new(Drum::Kick, SR);
        voice.trigger(&HIT);
        let mut sound: Vec<_> = (0..after).map(|_| voice.next_sample()).collect();
        voice.trigger(&HIT);
        sound.extend((0..1_000).map(|_| voice.next_sample()));
        let step = biggest_step(&sound);
        assert!(step < own * 2.5, "a step of {step:.3} after {after} samples, against {own:.3} in one hit");
    }
}

#[test]
fn a_choke_silences_a_drum_within_forty_milliseconds() {
    let mut voice = Voice::new(Drum::OpenHat, SR);
    voice.trigger(&HIT);
    for _ in 0..4_800 {
        voice.next_sample();
    }
    voice.choke();
    let tail: Vec<_> = (0..1_920).map(|_| voice.next_sample()).collect();
    assert!(!voice.is_sounding());
    assert!(peak(&tail[480..]) < peak(&tail[..100]) * 0.15);
    // Hit again, it rings in full.
    voice.trigger(&HIT);
    assert!((0..9_600).map(|_| voice.next_sample()).last().is_some() && voice.is_sounding());
}
