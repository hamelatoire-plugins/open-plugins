use super::*;

const SR: f32 = 48_000.0;
/// One 4/4 bar at 120 BPM.
const BAR: usize = 96_000;
const FADE: usize = 240;
const BEATS_PER_SAMPLE: f64 = 2.0 / 48_000.0;
const GAINS: Gains = Gains { dry: 1.0, wet: 1.0, feedback: 1.0 };
const OFF: Controls =
    Controls { record: false, play: true, clear: false, undo: false, redo: false, bars: 1, tempo_bpm: 120.0, beats_per_bar: 4.0 };
const RECORD: Controls = Controls { record: true, ..OFF };
const UNDO: Controls = Controls { undo: true, ..OFF };
const REDO: Controls = Controls { redo: true, ..OFF };

/// A looper in a host, which counts samples.
struct Rig {
    looper: Looper,
    /// The song's position in samples, while the host plays.
    song: Option<usize>,
    block: usize,
    beats_per_sample: f64,
    gains: Gains,
    time: usize,
}

impl Rig {
    /// The host is stopped, so recording starts at once.
    fn new() -> Self {
        Self { looper: Looper::new(SR, OFF), song: None, block: 512, beats_per_sample: BEATS_PER_SAMPLE, gains: GAINS, time: 0 }
    }

    fn playing_from(sample: usize) -> Self {
        Self { song: Some(sample), ..Self::new() }
    }

    /// Plays `samples` of `input`, a function of the samples since the rig was made. Returns the left output.
    fn play(&mut self, controls: Controls, samples: usize, input: impl Fn(usize) -> f32) -> Vec<f32> {
        let mut out = Vec::with_capacity(samples);
        while out.len() < samples {
            let song = self.song.map(|s| {
                let beats = s as f64 * self.beats_per_sample;
                Song { beats, beats_per_sample: self.beats_per_sample, bar_start: (beats / 4.0).floor() * 4.0 }
            });
            self.looper.begin_block(controls, song);
            let n = self.block.min(samples - out.len());
            for _ in 0..n {
                let x = input(self.time);
                let [left, right] = self.looper.process_frame([x, -x], &self.gains);
                assert_eq!(left, -right, "the channels differ");
                out.push(left);
                self.time += 1;
            }
            self.song = self.song.map(|s| s + n);
        }
        out
    }

    /// Plays silence, so what comes out is the loop.
    fn listen(&mut self, controls: Controls, samples: usize) -> Vec<f32> {
        self.play(controls, samples, |_| 0.0)
    }
}

/// A sine whose period doesn't divide the bar, so a bad join is a jump.
fn sine(i: usize) -> f32 {
    0.5 * (i as f32 * 0.013_37).sin()
}

/// Silence with a click every `period` samples.
fn clicks(period: usize) -> impl Fn(usize) -> f32 {
    move |i| if i.is_multiple_of(period) { 1.0 } else { 0.0 }
}

/// Where the samples above a half are.
fn hits(out: &[f32]) -> Vec<usize> {
    (0..out.len()).filter(|&i| out[i] > 0.5).collect()
}

/// The largest step between two samples.
fn steepest(out: &[f32]) -> f32 {
    out.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max)
}

/// What a sine of `level` times `sine` steps by, and a fade of twice that on top of it.
fn smooth(level: f32) -> f32 {
    level * 0.5 * (0.013_37 + 2.0 / FADE as f32)
}

#[test]
fn an_empty_looper_passes_the_input_through_bit_for_bit() {
    let mut rig = Rig::playing_from(100);
    rig.gains.dry = 0.0;
    let out = rig.play(OFF, 5_000, sine);
    assert!(out.iter().enumerate().all(|(i, x)| *x == sine(i)));
}

#[test]
fn recording_passes_the_input_through_and_a_stopped_loop_does_too() {
    let mut rig = Rig::new();
    let out = rig.play(RECORD, BAR / 2, sine);
    assert!(out.iter().enumerate().all(|(i, x)| *x == sine(i)));
    let stopped = Controls { play: false, ..OFF };
    rig.play(stopped, BAR, sine);
    let start = rig.time;
    assert!(rig.play(stopped, 5_000, sine).iter().enumerate().all(|(i, x)| *x == sine(start + i)));
}

#[test]
fn a_loop_repeats_what_was_played() {
    let mut rig = Rig::new();
    rig.play(RECORD, BAR - 1, sine);
    rig.play(OFF, 1, sine);
    for lap in 0..3 {
        let out = rig.listen(OFF, BAR);
        // The end fades into what came before the recording, which was silence.
        let furthest = out[..BAR - FADE].iter().enumerate().map(|(i, x)| (x - sine(i)).abs()).fold(0.0, f32::max);
        assert!(furthest < 1e-6, "lap {lap} is {furthest} away from what was played");
    }
}

#[test]
fn recording_waits_for_the_next_bar_line() {
    let mut rig = Rig::playing_from(BAR / 2);
    // The click is on the bar line, half a bar from now.
    let on_the_bar = |i: usize| if i == BAR / 2 { 1.0 } else { 0.0 };
    rig.play(RECORD, BAR, on_the_bar);
    rig.play(OFF, BAR / 2, on_the_bar);
    assert_eq!(hits(&rig.listen(OFF, 2 * BAR)), [0, BAR]);
}

#[test]
fn recording_that_starts_on_a_bar_line_doesnt_wait() {
    let mut rig = Rig::playing_from(3 * BAR);
    rig.play(RECORD, BAR - 1, clicks(BAR));
    rig.play(OFF, 1, |_| 0.0);
    assert_eq!(hits(&rig.listen(OFF, BAR)), [0]);
}

#[test]
fn the_length_sets_how_many_bars_are_recorded() {
    for bars in [1, 2, 4, 8] {
        let mut rig = Rig::new();
        let controls = Controls { bars, ..RECORD };
        let length = bars as usize * BAR;
        // Record stays on past the end, where it goes on as an overdub of silence.
        rig.play(controls, length, clicks(length));
        assert_eq!(hits(&rig.listen(OFF, 2 * length)), [0, length], "{bars} bars");
    }
}

#[test]
fn stopping_early_ends_the_loop_on_the_nearest_bar_line_that_makes_sense() {
    let eight = Controls { bars: 8, ..RECORD };
    // Half a beat is 12,000 samples. In the first bar there is no line behind to go back to.
    for (released, bars) in [(1_000, 1), (BAR, 1), (BAR + 11_000, 1), (BAR + 13_000, 2), (2 * BAR - 300, 2), (2 * BAR + 100, 2)] {
        let mut rig = Rig::new();
        rig.play(eight, released, clicks(8 * BAR));
        let out = rig.listen(OFF, 6 * BAR);
        // Each lap starts with the click. A lap that starts on the release itself fades in over it.
        let laps = (1..8).map(|lap| lap * bars * BAR).filter(|at| *at > released).map(|at| at - released);
        let expected: Vec<_> = laps.filter(|at| *at < out.len()).collect();
        assert_eq!(hits(&out), expected, "released at {released}");
    }
}

#[test]
fn an_overdub_adds_to_the_loop_and_keeps_it() {
    let mut rig = Rig::new();
    rig.play(RECORD, BAR, clicks(BAR));
    rig.listen(OFF, 1_000);
    // One click, a quarter of the way round.
    let at = rig.time + BAR / 4 - 1_000;
    rig.play(RECORD, BAR / 2, |i| if i == at { 0.8 } else { 0.0 });
    rig.listen(OFF, BAR / 2 - 1_000);
    for _ in 0..3 {
        assert_eq!(hits(&rig.listen(OFF, BAR)), [0, BAR / 4]);
    }
}

#[test]
fn an_overdub_isnt_heard_twice_as_it_is_played() {
    let mut rig = Rig::new();
    rig.play(RECORD, BAR, |_| 0.0);
    let start = rig.time;
    let out = rig.play(RECORD, BAR / 2, sine);
    assert!(out.iter().enumerate().all(|(i, x)| (x - sine(start + i)).abs() < 1e-6));
}

#[test]
fn feedback_wears_the_loop_down_only_while_overdubbing() {
    let mut rig = Rig::new();
    rig.play(RECORD, BAR, sine);
    rig.gains.feedback = 0.5;
    let peak = |out: Vec<f32>| out[BAR / 4..BAR / 2].iter().fold(0.0f32, |a, x| a.max(x.abs()));
    assert!((peak(rig.listen(OFF, BAR)) - 0.5).abs() < 0.01);
    assert!((peak(rig.listen(RECORD, BAR)) - 0.5).abs() < 0.01, "the pass being worn is heard as it was");
    assert!((peak(rig.listen(OFF, BAR)) - 0.25).abs() < 0.01);
    assert!((peak(rig.listen(OFF, BAR)) - 0.25).abs() < 0.01);
}

#[test]
fn stop_keeps_the_loop_and_play_starts_it_from_the_top() {
    let mut rig = Rig::new();
    let stopped = Controls { play: false, ..OFF };
    let at = |i: usize| if i == 5_000 { 1.0 } else { 0.0 };
    rig.play(RECORD, BAR, at);
    rig.listen(OFF, 1_000);
    assert!(rig.listen(stopped, 3 * BAR)[FADE..].iter().all(|x| *x == 0.0));
    assert_eq!(hits(&rig.listen(OFF, BAR)), [5_000]);
}

#[test]
fn clear_throws_the_loop_away_and_waits_for_record_to_be_pressed_again() {
    let mut rig = Rig::new();
    rig.play(RECORD, BAR + 5_000, sine);
    let clear = Controls { clear: true, ..RECORD };
    assert!(rig.play(clear, 2 * BAR, |_| 0.0)[FADE..].iter().all(|x| *x == 0.0));
    // Clear can stay on: only turning it on clears.
    let still_on = Controls { clear: true, ..OFF };
    rig.listen(still_on, 100);
    rig.play(Controls { clear: true, ..RECORD }, BAR, sine);
    assert!(rig.listen(still_on, BAR).iter().any(|x| x.abs() > 0.4), "no new loop after a clear");
}

#[test]
fn nothing_clicks_however_the_loop_is_joined_stopped_moved_or_cleared() {
    // The input goes on throughout, so every switch cuts into a held note.
    let stopped = Controls { play: false, ..OFF };
    let clear = Controls { clear: true, ..OFF };
    let mut rig = Rig::playing_from(BAR - 7_000);
    let mut out = rig.play(OFF, 3_000, sine);
    out.extend(rig.play(RECORD, 4_000 + 2 * BAR + 1_234, sine));
    out.extend(rig.play(OFF, BAR + 777, sine));
    out.extend(rig.play(RECORD, BAR / 3, sine));
    out.extend(rig.play(stopped, 3_333, sine));
    out.extend(rig.play(OFF, 2 * BAR, sine));
    rig.song = Some(12_345);
    out.extend(rig.play(OFF, 2 * BAR, sine));
    rig.song = Some(70_000);
    out.extend(rig.play(RECORD, 2 * BAR, sine));
    out.extend(rig.play(OFF, 2 * BAR, sine));
    // An overdub undone while it's played, brought back, and undone and redone faster than the fade.
    out.extend(rig.play(RECORD, BAR / 2, sine));
    out.extend(rig.play(Controls { undo: true, ..RECORD }, BAR, sine));
    out.extend(rig.play(REDO, BAR, sine));
    for controls in [UNDO, REDO, UNDO, RECORD, UNDO] {
        out.extend(rig.play(controls, 100, sine));
    }
    out.extend(rig.play(OFF, 2 * BAR, sine));
    out.extend(rig.play(clear, 3_000, sine));
    // A late stop, and one just before the bar, with longer loops.
    for released in [BAR + 3_000, 2 * BAR - 100] {
        rig.song = None;
        out.extend(rig.play(Controls { bars: 8, ..RECORD }, released, sine));
        out.extend(rig.play(OFF, 4 * BAR, sine));
        out.extend(rig.play(clear, 3_000, sine));
    }
    let loudest = out.iter().fold(0.0f32, |a, x| a.max(x.abs()));
    let step = steepest(&out);
    assert!(loudest > 1.1, "the loop and its overdubs aren't there: {loudest}");
    // As steep as a sine at the loudest level, with a fade over it. A cut would be up to 1.
    let limit = smooth(2.0 * loudest);
    assert!(step < limit, "a step of {step}, and {limit} is the most a fade makes");
}

#[test]
fn the_join_keeps_the_attack_of_the_first_note() {
    let mut rig = Rig::new();
    // A note that starts at full level on the first sample.
    let note = |i: usize| if i < 2_000 { 0.7 * (1.0 - i as f32 / 2_000.0) } else { 0.0 };
    rig.play(RECORD, BAR, note);
    let out = rig.listen(OFF, 100);
    assert!((0..100).all(|i| (out[i] - note(i)).abs() < 1e-6), "the first repeat starts at {}", out[0]);
}

#[test]
fn the_loop_follows_the_song_when_it_jumps() {
    let mut rig = Rig::playing_from(4 * BAR);
    rig.play(RECORD, BAR, clicks(BAR));
    rig.listen(OFF, 10_000);
    // The host goes back to a quarter of the way through a bar.
    rig.song = Some(BAR + BAR / 4);
    assert_eq!(hits(&rig.listen(OFF, 2 * BAR)), [BAR * 3 / 4, BAR * 7 / 4]);
    // It stops, and the loop goes on. It starts again half a bar in, and the loop follows.
    rig.song = None;
    rig.listen(OFF, 5_000);
    rig.song = Some(BAR / 2);
    assert_eq!(hits(&rig.listen(OFF, BAR)), [BAR / 2]);
}

#[test]
fn play_starts_the_loop_where_the_song_is() {
    let mut rig = Rig::playing_from(0);
    rig.play(RECORD, BAR, clicks(BAR));
    rig.listen(Controls { play: false, ..OFF }, BAR / 4);
    assert_eq!(hits(&rig.listen(OFF, BAR)), [BAR * 3 / 4]);
}

#[test]
fn a_loop_stays_on_the_bar_when_a_bar_isnt_a_whole_number_of_samples() {
    // A very fast tempo, for short laps: a bar is 8,616.3 samples, so 500 laps left alone drift by 152 samples.
    let tempo_bpm = 1_337.0;
    let bar = 4.0 * 60.0 / tempo_bpm * SR as f64;
    let mut rig = Rig::playing_from(0);
    rig.beats_per_sample = tempo_bpm / 60.0 / SR as f64;
    let laps = 500;
    rig.play(Controls { tempo_bpm, ..RECORD }, bar as usize, clicks(usize::MAX));
    let out = rig.listen(Controls { tempo_bpm, ..OFF }, laps * bar as usize);
    let heard = hits(&out);
    assert!(heard.len() >= laps - 2, "{} laps", heard.len());
    let furthest = heard.iter().map(|at| (*at as f64 + bar.floor()) / bar).map(|lap| (lap - lap.round()).abs() * bar).fold(0.0, f64::max);
    assert!(furthest <= 0.0011 * SR as f64, "{furthest} samples from the bar line");
}

#[test]
fn a_new_tempo_doesnt_change_or_move_the_loop() {
    let mut rig = Rig::playing_from(0);
    rig.play(RECORD, BAR, clicks(BAR));
    rig.beats_per_sample *= 1.25;
    assert_eq!(hits(&rig.listen(Controls { tempo_bpm: 150.0, ..OFF }, 3 * BAR)), [0, BAR, 2 * BAR]);
}

#[test]
fn a_loop_too_long_for_the_memory_has_fewer_bars() {
    // A bar lasts 24 seconds at 10 BPM, so two fit in 60 seconds.
    let slow = Controls { tempo_bpm: 10.0, bars: 8, ..OFF };
    let mut rig = Rig::new();
    let length = 48 * SR as usize;
    rig.play(Controls { record: true, ..slow }, length, clicks(length));
    assert_eq!(hits(&rig.listen(slow, length + 10)), [0, length]);
    // And at 1 BPM not even one does: the loop is as long as the memory.
    let slower = Controls { tempo_bpm: 1.0, ..slow };
    let mut rig = Rig::new();
    let length = 60 * SR as usize;
    rig.play(Controls { record: true, ..slower }, length, clicks(length));
    assert_eq!(hits(&rig.listen(slower, length + 10)), [0, length]);
}

#[test]
fn a_looper_made_or_resumed_with_record_on_waits_until_its_pressed() {
    let mut rig = Rig::new();
    rig.looper = Looper::new(SR, RECORD);
    rig.play(RECORD, BAR, sine);
    assert!(rig.listen(OFF, BAR).iter().all(|x| *x == 0.0), "it recorded");

    rig.play(RECORD, BAR, clicks(BAR));
    let kept = hits(&rig.listen(OFF, BAR));
    rig.looper.resume(RECORD);
    rig.play(RECORD, BAR, |_| 0.3);
    assert_eq!(hits(&rig.listen(OFF, BAR)), kept, "the loop changed");
}

#[test]
fn the_block_size_changes_nothing() {
    let play = |block: usize| {
        let mut rig = Rig { block, ..Rig::playing_from(BAR - 6_000) };
        let mut out = Vec::new();
        // Every stretch is a multiple of the blocks, so the switches move at the same samples.
        for (controls, samples) in [
            (RECORD, BAR + 12_000),
            (OFF, BAR / 2),
            (RECORD, BAR),
            (Controls { play: false, ..OFF }, 6_000),
            (OFF, BAR),
            (UNDO, 6_000),
            (RECORD, 12_000),
            (Controls { undo: true, ..RECORD }, 6_000),
            (REDO, BAR),
            (Controls { clear: true, ..OFF }, 6_000),
            (Controls { bars: 4, ..RECORD }, 2 * BAR),
            (OFF, 2 * BAR),
        ] {
            out.extend(rig.play(controls, samples, sine));
            if samples == BAR / 2 {
                rig.song = Some(30_000);
            }
        }
        out
    };
    let reference = play(6_000);
    for block in [1, 50, 480] {
        let out = play(block);
        let differs = reference.iter().zip(&out).position(|(a, b)| a != b);
        assert_eq!(differs, None, "blocks of {block} differ first at this sample");
    }
}

#[test]
fn overdubbing_at_the_loudest_level_stays_finite() {
    let mut rig = Rig::new();
    let short = Controls { tempo_bpm: 2_400.0, ..RECORD };
    let out = rig.play(short, 20 * BAR, |i| if i % 3 == 0 { f32::MAX / 2.0 } else { -f32::MAX / 2.0 });
    assert!(out.iter().all(|x| x.is_finite()));
}

/// A looper with one bar of `sine` in it, its fades over, at the top of a lap.
fn one_bar() -> Rig {
    let mut rig = Rig::new();
    rig.play(RECORD, BAR - 1, sine);
    rig.play(OFF, 1 + BAR, |i| if i < BAR { sine(i) } else { 0.0 });
    rig
}

#[test]
fn undo_takes_out_the_last_overdub_and_redo_puts_it_back() {
    let mut rig = one_bar();
    let overdub = |rig: &mut Rig, at: usize| {
        let start = rig.time;
        rig.play(RECORD, BAR / 2, |i| if i == start + at { 0.8 } else { 0.0 });
        rig.listen(OFF, BAR / 2);
        rig.listen(OFF, BAR)
    };
    let first = overdub(&mut rig, 10_000);
    let second = overdub(&mut rig, 30_000);
    assert!(first != second);
    rig.listen(UNDO, BAR);
    assert!(rig.listen(UNDO, BAR) == first, "undo left something of the second overdub, or took some of the first");
    // One level: a second undo takes nothing more.
    rig.listen(OFF, BAR);
    rig.listen(UNDO, BAR);
    assert!(rig.listen(OFF, BAR) == first, "a second undo changed the loop");
    rig.listen(REDO, BAR);
    assert!(rig.listen(REDO, BAR) == second, "redo didn't bring the overdub back");
    rig.listen(UNDO, BAR);
    assert!(rig.listen(OFF, BAR) == first, "it can't be undone again");
}

#[test]
fn undo_while_overdubbing_ends_the_overdub_and_waits_for_record_to_be_pressed_again() {
    let mut rig = one_bar();
    let before = rig.listen(OFF, BAR);
    // Well into the third lap of one overdub, which has worn the loop down as well.
    rig.gains.feedback = 0.5;
    rig.play(RECORD, 2 * BAR + BAR / 3, |_| 0.2);
    let undo = Controls { undo: true, ..RECORD };
    rig.play(undo, BAR - BAR / 3, |_| 0.2);
    rig.play(undo, BAR, |_| 0.2);
    assert!(rig.listen(undo, BAR) == before, "the loop isn't what it was before the overdub");
    rig.listen(OFF, BAR);
    rig.play(RECORD, BAR, |_| 0.2);
    assert!(rig.listen(OFF, BAR) != before, "Record does nothing any more");
}

#[test]
fn undo_does_nothing_without_an_overdub_and_doesnt_wait_for_one() {
    let undo = Controls { undo: true, ..RECORD };
    let play = |undoing: bool| {
        let press = |on: Controls, off: Controls| if undoing { on } else { off };
        let mut rig = Rig::new();
        // Pressed on an empty looper, while the loop is recorded, and once it plays.
        let mut out = rig.play(press(UNDO, OFF), 1_000, sine);
        out.extend(rig.play(OFF, 1_000, sine));
        out.extend(rig.play(RECORD, BAR / 2, sine));
        out.extend(rig.play(press(undo, RECORD), BAR / 4, sine));
        out.extend(rig.play(OFF, BAR, sine));
        out.extend(rig.play(press(UNDO, OFF), BAR, sine));
        out.extend(rig.play(press(REDO, OFF), BAR, sine));
        // Still on from before the overdub.
        out.extend(rig.play(press(UNDO, OFF), BAR, sine));
        out.extend(rig.play(press(undo, RECORD), BAR / 2, sine));
        out.extend(rig.play(press(UNDO, OFF), 2 * BAR, sine));
        out
    };
    assert!(play(true) == play(false));
}

#[test]
fn a_new_overdub_replaces_the_undone_one() {
    let mut rig = one_bar();
    let before = rig.listen(OFF, BAR);
    rig.play(RECORD, BAR, |_| 0.2);
    rig.listen(UNDO, BAR);
    // Shorter than the first, so most of the loop is only reached by the one that was undone.
    let start = rig.time;
    rig.play(RECORD, BAR / 4, |i| if i == start + 5_000 { 0.8 } else { 0.0 });
    rig.listen(OFF, BAR * 3 / 4);
    let after = rig.listen(OFF, BAR);
    let changed: Vec<_> = (0..BAR).filter(|&i| after[i] != before[i]).collect();
    assert_eq!(changed, [5_000], "something else than the new overdub is in the loop");
    rig.listen(REDO, BAR);
    assert!(rig.listen(OFF, BAR) == after, "redo brought back an overdub that was replaced");
    rig.listen(UNDO, BAR);
    assert!(rig.listen(OFF, BAR) == before);
}

#[test]
fn undoing_an_overdub_that_carried_on_from_the_recording_leaves_the_recording() {
    let recorded = |record: usize| {
        let mut rig = Rig::new();
        rig.play(OFF, 1_000, sine);
        rig.play(RECORD, record, sine);
        rig.play(UNDO, 3 * BAR - record, sine);
        rig.listen(OFF, 2 * BAR)
    };
    // Released just in time, and half a bar too late.
    let (exact, late) = (recorded(BAR - 1), recorded(BAR + BAR / 2));
    assert!(exact == late, "the loop isn't the one that was recorded");
    assert!(steepest(&late) < smooth(1.0), "the join clicks: a step of {}", steepest(&late));
}

#[test]
fn undo_works_on_a_stopped_loop() {
    let mut rig = one_bar();
    let before = rig.listen(OFF, BAR);
    rig.play(RECORD, BAR, |_| 0.2);
    let stopped = Controls { play: false, ..OFF };
    rig.listen(stopped, BAR);
    rig.listen(Controls { undo: true, ..stopped }, BAR);
    assert!(rig.listen(OFF, BAR)[FADE..] == before[FADE..]);
}

#[test]
fn undo_and_redo_dont_bring_back_a_cleared_loop_or_its_overdub() {
    let mut rig = one_bar();
    rig.play(RECORD, BAR, |_| 0.2);
    rig.listen(Controls { clear: true, ..OFF }, BAR);
    for controls in [UNDO, REDO] {
        assert!(rig.listen(controls, BAR).iter().all(|x| *x == 0.0));
    }
    rig.play(RECORD, BAR - 1, sine);
    rig.listen(OFF, 1 + BAR);
    let new = rig.listen(OFF, BAR);
    for controls in [UNDO, REDO] {
        assert!(rig.listen(controls, BAR) == new, "the cleared loop's overdub changed the new loop");
    }
}

#[test]
fn a_looper_resumed_with_undo_on_keeps_the_loop_as_it_is_until_its_pressed() {
    let mut rig = one_bar();
    let before = rig.listen(OFF, BAR);
    rig.play(RECORD, BAR, |_| 0.2);
    let after = rig.listen(OFF, BAR);
    rig.looper.resume(UNDO);
    assert!(rig.listen(UNDO, BAR) == after, "resuming undid the overdub");
    rig.listen(OFF, BAR);
    rig.listen(UNDO, BAR);
    assert!(rig.listen(UNDO, BAR) == before, "it can't be undone after resuming");
    // The undone overdub outlives a resume too.
    rig.looper.resume(OFF);
    rig.listen(REDO, BAR);
    assert!(rig.listen(OFF, BAR) == after, "it can't be redone after resuming");
}

/// A generator of random numbers below `n`.
fn random(mut state: u64) -> impl FnMut(usize) -> usize {
    move |n| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % n as u64) as usize
    }
}

#[test]
fn undo_is_exact_however_the_overdubs_overlap_and_the_song_jumps() {
    // Four at once only because it's slow.
    std::thread::scope(|threads| {
        for seed in 1..=4 {
            threads.spawn(move || overdub_and_undo_at_random(seed * 0x9E37_79B9));
        }
    });
}

fn overdub_and_undo_at_random(seed: u64) {
    // Bars of 9,600 samples, which isn't a whole number of pages.
    let tempo_bpm = 1_200.0;
    let bar = BAR / 10;
    let at = |controls: Controls| Controls { tempo_bpm, ..controls };
    let mut below = random(seed);
    let mut rig = Rig { block: 64, beats_per_sample: 10.0 * BEATS_PER_SAMPLE, ..Rig::playing_from(0) };
    rig.play(at(RECORD), bar - 1, sine);
    rig.play(at(OFF), 1, |_| 0.0);
    // One lap from the top of the bar, once every fade is over.
    let lap = |rig: &mut Rig| {
        rig.song = Some(0);
        rig.listen(at(OFF), bar);
        rig.listen(at(OFF), bar)
    };
    let mut now = lap(&mut rig);
    for round in 0..50 {
        rig.gains.feedback = [1.0, 0.5, 0.0][below(3)];
        let before = now;
        for _ in 0..1 + below(3) {
            rig.song = Some(below(bar));
            let level = 0.1 + below(5) as f32 * 0.1;
            rig.play(at(RECORD), 1 + below(bar), |i| level * sine(i));
        }
        let during = below(2) == 0;
        let after = if during { None } else { Some(lap(&mut rig)) };
        rig.listen(at(UNDO), 1 + below(1_000));
        assert!(lap(&mut rig) == before, "seed {seed}, round {round}: the loop isn't what it was before the overdub");
        now = before;
        if below(2) == 0 {
            rig.listen(at(REDO), 1 + below(1_000));
            now = lap(&mut rig);
            assert!(after.is_none_or(|after| after == now), "seed {seed}, round {round}: redo didn't bring the overdub back");
        }
    }
}
