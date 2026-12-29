//! The rows' sound, from the whole plugin on a simulated host at 120 BPM and 48 kHz, where a step
//! lasts 6000 samples. The host checks that no block allocates.

use super::*;
use crate::pattern::{pitch_to_raw, MAX_STEPS};
use crate::row_player::DRUM_CHANNEL;
use crate::rows::{RowLane, RowSettings};
use crate::tests::{on_channel, play_in, Host, Played};
use crate::StepSequencer;
use nice_plug::params::InternalParamMut;
use nice_plug::prelude::Plugin;
use sample_voice::DECLICK_MS;
use samples::Sample;
use std::f32::consts::TAU;
use std::sync::atomic::Ordering;

const RATE: f32 = 48_000.0;
const STEP: usize = 6000;
/// The samples a fade-out takes, and the one after it.
const FADE: usize = (DECLICK_MS * RATE / 1000.0) as usize + 1;

/// A plugin with a row for each sample, in both of the first two patterns, with no step on.
fn plugin(samples: Vec<Sample>) -> StepSequencer {
    let plugin = StepSequencer::default();
    let rows = &plugin.params.rows;
    for sample in samples {
        let row = rows.add().unwrap();
        rows.set_sample(row, sample).unwrap();
        for pattern in 0..2 {
            rows.set_length(pattern, row, MAX_STEPS);
            fill(rows, pattern, row, RowLane::Velocity, 127);
        }
    }
    plugin
}

fn fill(rows: &Rows, pattern: usize, row: usize, lane: RowLane, value: u8) {
    for step in 0..MAX_STEPS {
        rows.set_step(pattern, row, lane, step, value);
    }
}

/// Turns on one step of a row in the first pattern.
fn on(plugin: &StepSequencer, row: usize, step: usize) {
    plugin.params.rows.set_step(0, row, RowLane::On, step, 1);
}

fn set(rows: &Rows, row: usize, change: impl Fn(&mut RowSettings)) {
    let mut settings = rows.settings(row);
    change(&mut settings);
    rows.set_settings(row, settings);
}

fn set_bypass(plugin: &StepSequencer, bypass: bool) {
    // SAFETY: nothing else uses the parameters here.
    unsafe { plugin.params.bypass._internal_set_plain_value(bypass) };
}

fn play(plugin: &mut StepSequencer, samples: usize) -> Played {
    play_with(plugin, samples, |_, _, _| {})
}

/// Plays in blocks of 100, which divide a step.
fn play_with(plugin: &mut StepSequencer, samples: usize, each: impl FnMut(usize, &mut StepSequencer, &mut Host)) -> Played {
    play_in(0, plugin, samples, 100, each)
}

fn constant(name: &str, level: f32, frames: usize) -> Sample {
    Sample::from_frames(name, RATE, vec![level; frames], None)
}

fn sine(hz: f32, file_rate: f32, frames: usize) -> Sample {
    Sample::from_frames("sine", file_rate, (0..frames).map(|n| (TAU * hz * n as f32 / file_rate).sin()).collect(), None)
}

/// The largest change from one sample to the next.
fn steepest(signal: &[f32]) -> f32 {
    signal.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max)
}

fn close(got: f32, want: f32) -> bool {
    (got - want).abs() < 1e-4
}

#[test]
fn sixteen_rows_start_on_one_sample() {
    // Each row's sample is one click, a frame later than the last row's.
    let clicks =
        (0..ROWS).map(|row| Sample::from_frames(&row.to_string(), RATE, (0..ROWS).map(|n| (n == row) as u8 as f32).collect(), None));
    let mut plugin = plugin(clicks.collect());
    for row in 0..ROWS {
        on(&plugin, row, 1);
    }
    let played = play(&mut plugin, STEP + 1000);
    for out in [&played.left, &played.right] {
        assert!(out[..STEP].iter().all(|x| *x == 0.0), "a sound before the step");
        assert!(out[STEP..STEP + ROWS].iter().all(|x| close(*x, 1.0)), "{:?}", &out[STEP..STEP + ROWS]);
        assert!(out[STEP + ROWS..].iter().all(|x| *x == 0.0), "a sound after the samples");
    }
}

#[test]
fn a_step_plays_at_its_pitch_from_any_files_sample_rate() {
    for (file_rate, semitones) in [(48_000.0, 0), (44_100.0, 0), (44_100.0, -24), (96_000.0, 7), (48_000.0, 24)] {
        let mut plugin = plugin(vec![sine(440.0, file_rate, 400_000)]);
        plugin.params.rows.set_step(0, 0, RowLane::Pitch, 0, pitch_to_raw(semitones));
        on(&plugin, 0, 0);
        let out = play(&mut plugin, 48_000).left;
        // Rising zero crossings, placed between samples by a straight line.
        let crossings: Vec<f64> = (1..out.len())
            .filter(|&n| out[n - 1] < 0.0 && out[n] >= 0.0)
            .map(|n| n as f64 - out[n] as f64 / (out[n] - out[n - 1]) as f64)
            .collect();
        let period = (crossings.last().unwrap() - crossings[0]) / (crossings.len() - 1) as f64;
        let expected = 440.0 * 2f64.powf(semitones as f64 / 12.0);
        let cents = 1200.0 * (RATE as f64 / period / expected).log2();
        assert!(cents.abs() < 0.5, "{cents} cents off at {file_rate} Hz, {semitones} semitones");
    }
}

#[test]
fn a_sample_plays_to_its_end_whatever_the_steps_length() {
    let frames = STEP * 3 + 123;
    let mut plugin = plugin(vec![constant("long", 0.5, frames)]);
    on(&plugin, 0, 0);
    let played = play(&mut plugin, STEP * 5);
    assert!(played.left[..frames].iter().all(|x| close(*x, 0.5)));
    assert!(played.left[frames..].iter().all(|x| *x == 0.0));
    // Kept alive while it rings, and no longer.
    let ends = frames.div_ceil(100);
    assert!(played.kept_alive[..ends - 1].iter().all(|kept| *kept));
    assert!(played.kept_alive[ends + 1..].iter().all(|kept| !kept));
}

#[test]
fn a_choke_group_fades_out_its_other_rows_and_no_more() {
    let mut plugin = plugin(vec![constant("open", 0.5, 90_000), constant("closed", 0.25, 10), constant("crash", 0.125, 90_000)]);
    let rows = &plugin.params.rows;
    set(rows, 0, |s| s.choke = 3);
    set(rows, 1, |s| s.choke = 3);
    set(rows, 2, |s| s.choke = 4);
    on(&plugin, 0, 0);
    on(&plugin, 2, 0);
    on(&plugin, 1, 2);
    let out = play(&mut plugin, STEP * 3).left;
    assert!(close(out[STEP * 2 - 1], 0.625));
    assert!(out[STEP * 2 + FADE..].iter().all(|x| close(*x, 0.125)), "only the other group rings on");
    assert!(steepest(&out[STEP * 2 + 10..]) < 0.51 / (FADE - 1) as f32, "the choke clicks");
}

#[test]
fn rows_without_a_choke_group_leave_each_other_alone() {
    let mut plugin = plugin(vec![constant("a", 0.5, 90_000), constant("b", 0.25, 90_000)]);
    on(&plugin, 0, 0);
    on(&plugin, 1, 1);
    assert!(close(*play(&mut plugin, STEP * 2).left.last().unwrap(), 0.75));
}

#[test]
fn a_row_without_a_sample_still_chokes() {
    let mut plugin = plugin(vec![constant("open", 0.5, 90_000), constant("empty", 0.5, 10)]);
    let rows = &plugin.params.rows;
    rows.clear_sample(1);
    for row in 0..2 {
        set(rows, row, |s| s.choke = 1);
    }
    on(&plugin, 0, 0);
    on(&plugin, 1, 1);
    let out = play(&mut plugin, STEP * 2).left;
    assert!(close(out[STEP - 1], 0.5));
    assert!(out[STEP + FADE..].iter().all(|x| *x == 0.0));
}

#[test]
fn a_repeat_fades_out_the_rows_last_hit() {
    let mut plugin = plugin(vec![constant("long", 0.5, 90_000)]);
    fill(&plugin.params.rows, 0, 0, RowLane::Ratchet, 3);
    fill(&plugin.params.rows, 0, 0, RowLane::On, 1);
    let out = play(&mut plugin, STEP * 4).left;
    for hit in (STEP / 3..STEP * 4).step_by(STEP / 3) {
        assert!(close(out[hit - 1], 0.5), "more than one hit sounds before {hit}");
        // The new one is at its full level at once, over the last one's fade.
        assert!(close(out[hit], 1.0) && close(out[hit + FADE], 0.5), "at {hit}");
    }
}

#[test]
fn stopping_bypassing_and_resetting_fade_to_silence_without_a_click() {
    type Change = fn(&mut StepSequencer, &mut Host);
    let changes: [(&str, Change); 3] = [
        ("a stop", |_, host| host.transport.playing = false),
        ("a bypass", |plugin, _| set_bypass(plugin, true)),
        ("a reset", |plugin, host| {
            plugin.reset();
            // Between two steps, so nothing starts again.
            host.transport.pos_beats = Some(0.1);
        }),
    ];
    const THEN: usize = 5000;
    for (name, change) in changes {
        let mut plugin = plugin(vec![sine(50.0, RATE, 90_000), constant("dc", 0.5, 90_000)]);
        on(&plugin, 0, 0);
        on(&plugin, 1, 0);
        let played = play_with(&mut plugin, THEN + 500, |from, plugin, host| {
            if from == THEN || (from > THEN && name == "a stop") {
                change(plugin, host);
            }
        });
        let out = &played.left;
        assert!(out[THEN - 1].abs() > 0.1, "nothing sounds before {name}");
        assert!(out[THEN + FADE..].iter().all(|x| *x == 0.0), "not silent after {name}");
        // The sine's own slope, and both samples falling to zero over the fade.
        let limit = TAU * 50.0 / RATE + 1.5 / (FADE - 1) as f32;
        assert!(steepest(&out[1..]) <= limit * 1.01, "a click of {} on {name}", steepest(&out[1..]));
        assert!(!played.kept_alive.last().unwrap(), "kept alive after {name}");
    }
}

#[test]
fn a_repeat_starts_without_a_click() {
    let mut plugin = plugin(vec![sine(50.0, RATE, 90_000)]);
    fill(&plugin.params.rows, 0, 0, RowLane::On, 1);
    fill(&plugin.params.rows, 0, 0, RowLane::Ratchet, 7);
    let out = play(&mut plugin, STEP * 4).left;
    // Two sines overlap, and one of them falls to zero over the fade.
    let limit = 2.0 * TAU * 50.0 / RATE + 1.0 / (FADE - 1) as f32;
    assert!(steepest(&out) <= limit, "a click of {}", steepest(&out));
}

#[test]
fn a_loop_and_a_new_pattern_let_the_samples_ring_on() {
    let mut plugin = plugin(vec![constant("cymbal", 0.5, 90_000)]);
    on(&plugin, 0, 0);
    let played = play_with(&mut plugin, STEP * 6, |from, plugin, host| {
        // A jump to the second step, again and again, and then the second pattern, which is empty.
        if from >= STEP * 2 {
            host.transport.pos_beats = Some(0.25 + (from % STEP) as f64 / 24_000.0);
        }
        if from == STEP * 4 {
            // SAFETY: nothing else uses the parameters here.
            unsafe { plugin.params.pattern._internal_set_plain_value(2) };
        }
    });
    assert!(played.left.iter().all(|x| close(*x, 0.5)));
}

#[test]
fn the_velocity_and_the_level_set_the_loudness() {
    let loudness = |velocity, level_db| {
        let mut plugin = plugin(vec![constant("dc", 1.0, 1000)]);
        plugin.params.rows.set_step(0, 0, RowLane::Velocity, 0, velocity);
        set(&plugin.params.rows, 0, |s| s.level_db = level_db);
        on(&plugin, 0, 0);
        // From the first sample: a level set while the row is silent doesn't glide.
        20.0 * play(&mut plugin, 100).left[0].log10()
    };
    for (velocity, level_db, expected) in [(127, 0.0, 0.0), (127, -6.0, -6.0), (127, 12.0, 12.0), (64, 0.0, -11.9), (64, 6.0, -5.9)] {
        let db = loudness(velocity, level_db);
        assert!((db - expected).abs() < 0.05, "{db} dB at velocity {velocity} and {level_db} dB");
    }
    assert_eq!(loudness(127, MIN_LEVEL_DB), f32::NEG_INFINITY);
}

#[test]
fn a_new_level_a_mute_a_solo_and_a_removed_row_dont_click() {
    type Change = fn(&Rows);
    let changes: [(&str, Change, f32); 4] = [
        ("a new level", |rows| set(rows, 0, |s| s.level_db = -6.0), 0.5 * 0.5012),
        ("a mute", |rows| set(rows, 0, |s| s.mute = true), 0.0),
        ("a solo", |rows| set(rows, 1, |s| s.solo = true), 0.0),
        ("a removed row", |rows| rows.remove(0), 0.0),
    ];
    for (name, change, after) in changes {
        let mut plugin = plugin(vec![constant("long", 0.5, 90_000), constant("silent", 0.0, 10)]);
        on(&plugin, 0, 0);
        let out = play_with(&mut plugin, STEP, |from, plugin, _| {
            if from == 3000 {
                change(&plugin.params.rows);
            }
        })
        .left;
        assert!(close(out[2999], 0.5));
        assert!(steepest(&out) < 0.51 / (FADE - 1) as f32, "{name} clicks");
        assert!(close(*out.last().unwrap(), after), "{} after {name}", out.last().unwrap());
    }
}

#[test]
fn the_midi_switch_leaves_the_sound_alone() {
    let run = |midi| {
        let mut plugin = plugin(vec![sine(300.0, RATE, 9000)]);
        plugin.params.rows.set_midi(midi);
        fill(&plugin.params.rows, 0, 0, RowLane::On, 1);
        play(&mut plugin, STEP * 3)
    };
    let (with, without) = (run(true), run(false));
    assert_eq!(on_channel(&with.events, DRUM_CHANNEL).len(), 6);
    assert!(on_channel(&without.events, DRUM_CHANNEL).is_empty());
    assert_eq!(with.left, without.left);
    assert!(with.left[10] != 0.0);
}

#[test]
fn without_an_audio_output_the_rows_only_send_midi() {
    let mut plugin = plugin(vec![constant("dc", 0.5, 90_000)]);
    on(&plugin, 0, 0);
    let played = play_in(1, &mut plugin, STEP, 100, |_, _, _| {});
    assert_eq!(on_channel(&played.events, DRUM_CHANNEL).len(), 2);
    assert!(!played.kept_alive.contains(&true));
}

/// 16 rows with every lane in use, in shared choke groups.
fn busy() -> StepSequencer {
    let plugin = plugin((0..ROWS).map(|row| sine(100.0 + 37.0 * row as f32, 44_100.0, 500 + row * 3000)).collect());
    let rows = &plugin.params.rows;
    for row in 0..ROWS {
        rows.set_length(0, row, 3 + row);
        set(rows, row, |s| {
            s.choke = row as u8 % 5;
            s.level_db = -(row as f32);
        });
        for step in 0..MAX_STEPS {
            for (lane, value) in [
                (RowLane::On, ((row + step) % 3 > 0) as usize),
                (RowLane::Velocity, 1 + (row * 5 + step * 11) % 127),
                (RowLane::Pitch, (row * 7 + step * 3) % 49),
                (RowLane::Chance, 40 + (row * 13 + step * 7) % 61),
                (RowLane::Ratchet, 1 + (row + step) % 8),
            ] {
                rows.set_step(0, row, lane, step, value as u8);
            }
        }
    }
    plugin
}

#[test]
fn the_block_size_never_changes_the_sound() {
    // The stop falls on the start of a block at every size but the odd one, which plays on.
    const STOP: usize = 4096 * 20;
    let play = |block, stop: usize| {
        play_in(0, &mut busy(), 4096 * 22, block, |from, _, host| {
            host.transport.playing = from < stop;
        })
    };
    for (stop, blocks) in [(STOP, [1, 64, 1024]), (usize::MAX, [37, 441, 1000])] {
        let whole = play(4096, stop);
        assert!(whole.left.iter().any(|x| x.abs() > 0.1));
        for block in blocks {
            let played = play(block, stop);
            assert!(played.left == whole.left && played.right == whole.right, "blocks of {block}");
        }
    }
}

#[test]
fn samples_can_be_replaced_and_removed_while_they_sound() {
    // The host checks that nothing is freed on the audio thread.
    let mut plugin = busy();
    let played = play_with(&mut plugin, STEP * 8, |from, plugin, _| {
        let rows = &plugin.params.rows;
        if from % 1000 != 0 {
            return;
        }
        let change = from / 1000;
        let row = change % ROWS;
        match change % 3 {
            0 => rows.set_sample(row, sine(500.0, RATE, 2000 + from)).unwrap(),
            1 => rows.clear_sample(row),
            _ => rows.restore(&rows.save()),
        }
    });
    assert!(played.left.iter().any(|x| x.abs() > 0.1));
}

#[test]
fn extreme_settings_and_broken_files_stay_finite() {
    let broken = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e-40, 1.0];
    let samples = (0..ROWS).map(|row| {
        let frames = (0..5000).map(|n| broken[(n + row) % broken.len()]).collect();
        Sample::from_frames(&row.to_string(), [8000.0, 192_000.0][row % 2], frames, None)
    });
    let mut plugin = plugin(samples.collect());
    for row in 0..ROWS {
        set(&plugin.params.rows, row, |s| s.level_db = 12.0);
        fill(&plugin.params.rows, 0, row, RowLane::On, 1);
        fill(&plugin.params.rows, 0, row, RowLane::Ratchet, 8);
        fill(&plugin.params.rows, 0, row, RowLane::Pitch, pitch_to_raw(if row < 8 { -24 } else { 24 }));
    }
    // Hits a few samples apart, far more than there are voices.
    let played = play_with(&mut plugin, 48_000, |from, _, host| {
        host.transport.tempo = Some(5000.0);
        host.transport.pos_beats = Some(from as f64 * 5000.0 / 60.0 / RATE as f64);
    });
    assert!(played.left.iter().chain(&played.right).all(|x| x.is_finite() && !x.is_subnormal()));
}

#[test]
fn an_audition_is_heard_while_stopped_or_muted_and_sends_no_midi() {
    for (stopped, muted) in [(true, false), (true, true), (false, true)] {
        let mut plugin = plugin(vec![constant("one", 1.0, 2000)]);
        set(&plugin.params.rows, 0, |s| s.mute = muted);
        let played = play_with(&mut plugin, 4000, |from, plugin, host| {
            host.transport.playing = !stopped;
            if from == 1000 {
                plugin.shared.audition.store(1, Ordering::Relaxed);
            }
        });
        let gain = (AUDITION_VELOCITY as f32 / 127.0).powi(2);
        assert!(played.left[..1000].iter().all(|x| *x == 0.0));
        assert!(played.left[1000..2900].iter().all(|x| close(*x, gain)), "stopped {stopped}, muted {muted}");
        assert!(played.left[3000..].iter().all(|x| *x == 0.0));
        assert_eq!(on_channel(&played.events, DRUM_CHANNEL).len(), 0);
    }
}

#[test]
fn bypassing_or_removing_the_row_ends_an_audition() {
    for remove in [false, true] {
        let mut plugin = plugin(vec![constant("one", 1.0, 48_000)]);
        let played = play_with(&mut plugin, 4000, |from, plugin, host| {
            host.transport.playing = false;
            match from {
                0 => plugin.shared.audition.store(1, Ordering::Relaxed),
                2000 if remove => plugin.params.rows.remove(0),
                2000 => set_bypass(plugin, true),
                _ => {}
            }
        });
        assert!(played.left[1999] > 0.5);
        assert!(played.left[2000 + FADE..].iter().all(|x| *x == 0.0), "removed: {remove}");
    }
}
