use super::*;
use crate::pattern::{PatternData, MAX_STEPS};
use crate::sequencer::{step_start, Direction, Rate, Sequencer, Timeline};
use std::collections::BTreeMap;

/// `count` rows with every step on, `length` steps long, in the first two patterns.
fn rows(count: usize, length: usize) -> Rows {
    let rows = Rows::default();
    for _ in 0..count {
        let row = rows.add().unwrap();
        for pattern in 0..2 {
            rows.set_length(pattern, row, length);
            fill(&rows, pattern, row, RowLane::On, 1);
        }
    }
    rows
}

fn fill(rows: &Rows, pattern: usize, row: usize, lane: RowLane, value: u8) {
    for step in 0..MAX_STEPS {
        rows.set_step(pattern, row, lane, step, value);
    }
}

fn set(rows: &Rows, row: usize, change: impl Fn(&mut crate::rows::RowSettings)) {
    let mut settings = rows.settings(row);
    change(&mut settings);
    rows.set_settings(row, settings);
}

/// Plays rows on a simulated transport, keeping every event with its sample from the start.
struct Run {
    sample_rate: f32,
    tempo: f64,
    block: u32,
    settings: Settings,
    line: Sequencer,
    player: RowPlayer,
    played: u64,
    events: Vec<(u64, Event)>,
}

impl Run {
    fn new(sample_rate: f32, tempo: f64, block: u32) -> Self {
        Self {
            sample_rate,
            tempo,
            block,
            settings: Settings::default(),
            line: Sequencer::default(),
            player: RowPlayer::default(),
            played: 0,
            events: Vec::new(),
        }
    }

    fn samples_per_beat(&self) -> f64 {
        self.sample_rate as f64 * 60.0 / self.tempo
    }

    fn block(&mut self, playing: bool, beat: f64, len: u32, pattern: usize, rows: &Rows) {
        let timeline = Timeline { playing, tempo: Some(self.tempo), pos_beats: Some(beat), sample_rate: self.sample_rate };
        self.line.begin_block();
        self.player.begin_block();
        match self.line.run(&timeline, 0, len, &self.settings, &PatternData::default()) {
            Some(stretch) => self.player.run(&stretch, &self.settings, pattern, rows, |_| {}),
            None => self.player.all_notes_off(0),
        }
        self.events.extend(self.player.events().map(|event| (self.played + event.timing() as u64, event)));
        self.played += len as u64;
    }

    fn play(&mut self, from_beat: f64, samples: u64, rows: &Rows) {
        let mut done = 0;
        while done < samples {
            let len = (samples - done).min(self.block as u64) as u32;
            self.block(true, from_beat + done as f64 / self.samples_per_beat(), len, 0, rows);
            done += len as u64;
        }
    }

    fn stop(&mut self) {
        self.block(false, 0.0, self.block, 0, &Rows::default());
    }

    /// Plays from the start, stops, and checks that every note ended.
    fn all(mut self, samples: u64, rows: &Rows) -> Vec<(u64, Event)> {
        self.play(0.0, samples, rows);
        self.stop();
        assert_no_hanging_notes(&self.events);
        self.events
    }
}

/// Checks that events are in order, that every note-on has a later note-off, and that no note
/// starts while it is sounding.
fn assert_no_hanging_notes(events: &[(u64, Event)]) {
    let mut sounding = BTreeMap::new();
    let mut last = 0;
    for &(sample, event) in events {
        assert!(sample >= last, "events out of order at {sample}");
        last = sample;
        match event {
            Event::NoteOn { note, channel, .. } => {
                assert_eq!(channel, DRUM_CHANNEL);
                assert!(sounding.insert(note, sample).is_none(), "note {note} started twice at {sample}");
            }
            Event::NoteOff { note, .. } => {
                let start = sounding.remove(&note);
                assert!(start.is_some_and(|start| start < sample), "note {note} ended at {sample}, started at {start:?}");
            }
        }
    }
    assert!(sounding.is_empty(), "notes left hanging: {sounding:?}");
}

/// The samples at which `note` starts.
fn starts(events: &[(u64, Event)], note: u8) -> Vec<u64> {
    events.iter().filter(|(_, e)| matches!(e, Event::NoteOn { note: n, .. } if *n == note)).map(|(sample, _)| *sample).collect()
}

/// The first sample at or after `beat`.
fn sample_at(beat: f64, samples_per_beat: f64) -> u64 {
    (beat * samples_per_beat - 1e-6).ceil() as u64
}

#[test]
fn hits_land_on_the_exact_sample_at_any_tempo_rate_and_block_size() {
    // A row on every step, and one that repeats three times on each.
    let rows = rows(2, 16);
    fill(&rows, 0, 1, RowLane::Ratchet, 3);
    for sample_rate in [44_100.0, 48_000.0, 96_000.0] {
        for tempo in [60.0, 97.3, 174.0] {
            for block in [1, 64, 441, 4096] {
                for (rate, swing) in [(Rate::Sixteenth, 0.5), (Rate::EighthTriplet, 0.6), (Rate::ThirtySecond, 0.75), (Rate::Quarter, 0.5)]
                {
                    let mut run = Run::new(sample_rate, tempo, block);
                    run.settings = Settings { rate, swing, ..Settings::default() };
                    let total = (sample_rate * 2.0) as u64;
                    let spb = run.samples_per_beat();
                    let step = |n| step_start(n, rate.beats(), swing);
                    let events = run.all(total, &rows);
                    let expected = |ratchets: i64| -> Vec<u64> {
                        (0..)
                            .flat_map(|n| (0..ratchets).map(move |k| step(n) + (step(n + 1) - step(n)) / ratchets as f64 * k as f64))
                            .map(|beat| sample_at(beat, spb))
                            .take_while(|&sample| sample < total)
                            .collect()
                    };
                    let what = format!("{sample_rate} Hz, {tempo} BPM, blocks of {block}, {rate:?}");
                    assert_eq!(starts(&events, 36), expected(1), "{what}");
                    assert_eq!(starts(&events, 37), expected(3), "{what}, repeated");
                }
            }
        }
    }
}

#[test]
fn the_block_size_never_changes_what_is_sent() {
    let rows = rows(16, 16);
    for row in 0..16 {
        rows.set_length(0, row, 3 + row * 2);
        for step in 0..MAX_STEPS {
            rows.set_step(0, row, RowLane::Chance, step, (20 + (row * 13 + step * 7) % 80) as u8);
            rows.set_step(0, row, RowLane::Ratchet, step, (1 + (row + step) % 8) as u8);
            rows.set_step(0, row, RowLane::Velocity, step, (1 + (row * 5 + step * 11) % 127) as u8);
        }
        // Several rows share a note.
        set(&rows, row, |s| s.note = 36 + row as u8 % 11);
    }
    for direction in [Direction::Forward, Direction::PingPong, Direction::Random] {
        let play = |block| {
            let mut run = Run::new(48_000.0, 133.0, block);
            run.settings = Settings { direction, swing: 0.6, ..Settings::default() };
            // Without each event's place in its block, which differs.
            let untimed = |event| match event {
                Event::NoteOn { note, velocity, .. } => (note, velocity),
                Event::NoteOff { note, .. } => (note, 0),
            };
            // A whole number of the longest blocks, so the stop falls on the same sample.
            run.all(4096 * 40, &rows).into_iter().map(|(sample, event)| (sample, untimed(event))).collect::<Vec<_>>()
        };
        let sorted = |mut events: Vec<(u64, (u8, u8))>| {
            events.sort_by_key(|&(sample, (note, velocity))| (sample, velocity > 0, note));
            events
        };
        let whole = sorted(play(4096));
        for block in [32, 512, 1024] {
            assert!(sorted(play(block)) == whole, "blocks of {block}, {direction:?}");
        }
    }
}

#[test]
fn a_song_position_that_slips_back_a_little_doesnt_repeat_a_hit() {
    let rows = rows(1, 16);
    let mut run = Run::new(48_000.0, 120.0, 6010);
    // The first two steps play, then the host says the next block starts 20 samples early.
    run.play(0.0, 6010, &rows);
    run.play(5990.0 / 24_000.0, 6010, &rows);
    assert_eq!(starts(&run.events, 36), [0, 6000]);
}

#[test]
fn rows_of_different_lengths_drift_apart() {
    let rows = rows(3, 16);
    for (row, length) in [(0, 4), (1, 3), (2, 7)] {
        rows.set_length(0, row, length);
        fill(&rows, 0, row, RowLane::On, 0);
        rows.set_step(0, row, RowLane::On, 0, 1);
    }
    // A sixteenth at 120 BPM is 6000 samples.
    let events = Run::new(48_000.0, 120.0, 512).all(6000 * 28, &rows);
    for (note, length) in [(36, 4), (37, 3), (38, 7)] {
        assert_eq!(starts(&events, note), (0..28).step_by(length).map(|n| n as u64 * 6000).collect::<Vec<_>>(), "{length} steps");
    }
}

#[test]
fn sixteen_rows_can_start_on_one_sample() {
    let events = Run::new(48_000.0, 120.0, 256).all(3000, &rows(16, 16));
    let ons: Vec<u8> = events.iter().filter_map(|&(s, e)| matches!(e, Event::NoteOn { .. }).then_some(s)).map(|s| s as u8).collect();
    assert_eq!(ons, [0; 16]);
}

#[test]
fn a_note_has_its_steps_velocity_and_lasts_half_the_way_to_the_next_repeat() {
    let rows = rows(1, 16);
    fill(&rows, 0, 0, RowLane::Ratchet, 2);
    fill(&rows, 0, 0, RowLane::Velocity, 77);
    set(&rows, 0, |s| s.note = 51);
    let events = Run::new(48_000.0, 120.0, 10_000).all(6000, &rows);
    let on = |timing| (timing as u64, Event::NoteOn { timing, note: 51, velocity: 77, channel: 9 });
    let off = |timing| (timing as u64, Event::NoteOff { timing, note: 51, channel: 9 });
    assert_eq!(events, [on(0), off(1500), on(3000), off(4500)]);
}

#[test]
fn each_row_has_a_chance_of_its_own_that_plays_the_same_way_every_time() {
    let rows = rows(2, 16);
    for row in 0..2 {
        fill(&rows, 0, row, RowLane::Chance, 50);
    }
    let total = 6000 * 400;
    let events = Run::new(48_000.0, 120.0, 512).all(total, &rows);
    let (first, second) = (starts(&events, 36), starts(&events, 37));
    assert_ne!(first, second, "the rows skip together");
    for played in [&first, &second] {
        // Four standard deviations either side of half.
        assert!((160..=240).contains(&played.len()), "{} of 400 steps at 50%", played.len());
    }
    // From the middle of the song, the same steps play.
    let mut later = Run::new(48_000.0, 120.0, 100);
    later.play(50.0, total / 2, &rows);
    let shifted: Vec<u64> = starts(&later.events, 36).iter().map(|sample| sample + total / 2).collect();
    assert_eq!(shifted, first.iter().copied().filter(|&sample| sample >= total / 2).collect::<Vec<_>>());
    // Removing the first row leaves the second's chance alone.
    rows.remove(0);
    assert_eq!(starts(&Run::new(48_000.0, 120.0, 512).all(total, &rows), 37), second);

    fill(&rows, 0, 1, RowLane::Chance, 0);
    assert!(Run::new(48_000.0, 120.0, 512).all(total, &rows).is_empty());
}

#[test]
fn the_keyboard_the_root_and_the_scale_dont_move_the_rows() {
    let mut run = Run::new(48_000.0, 120.0, 512);
    run.settings = Settings { root: 20, transpose: 7, channel: 3, ..Settings::default() };
    let rows = rows(1, 16);
    fill(&rows, 0, 0, RowLane::Pitch, crate::pattern::pitch_to_raw(5));
    assert_eq!(starts(&run.all(12_000, &rows), 36), [0, 6000]);
}

#[test]
fn mute_and_solo_apply_to_the_notes() {
    let heard = |rows: &Rows| {
        let events = Run::new(48_000.0, 120.0, 512).all(3000, rows);
        (36..52).filter(|&note| !starts(&events, note).is_empty()).collect::<Vec<u8>>()
    };
    let rows = rows(4, 16);
    set(&rows, 1, |s| s.mute = true);
    assert_eq!(heard(&rows), [36, 38, 39]);
    set(&rows, 2, |s| s.solo = true);
    assert_eq!(heard(&rows), [38]);
    // A mute wins over the same row's solo.
    set(&rows, 1, |s| s.solo = true);
    assert_eq!(heard(&rows), [38]);
    // Removing the last soloed rows brings the others back.
    rows.remove(2);
    rows.remove(1);
    assert_eq!(heard(&rows), [36, 39]);
}

#[test]
fn the_switch_turns_the_notes_off_and_leaves_none_hanging() {
    let rows = rows(3, 16);
    let mut run = Run::new(48_000.0, 120.0, 100);
    run.play(0.0, 1000, &rows);
    rows.set_midi(false);
    run.play(1000.0 / run.samples_per_beat(), 20_000, &rows);
    // Without a stop: the notes that were sounding ended by themselves.
    assert_no_hanging_notes(&run.events);
    assert_eq!(starts(&run.events, 36), [0]);
}

#[test]
fn rows_with_the_same_note_send_it_once_at_the_louder_velocity() {
    let rows = rows(3, 16);
    for (row, velocity) in [(0, 60), (1, 110), (2, 90)] {
        set(&rows, row, |s| s.note = 40);
        fill(&rows, 0, row, RowLane::Velocity, velocity);
    }
    // The last one repeats while the others are still sounding.
    fill(&rows, 0, 2, RowLane::Ratchet, 4);
    let events = Run::new(48_000.0, 120.0, 512).all(6000, &rows);
    assert_eq!(starts(&events, 40), [0, 1500, 3000, 4500]);
    assert!(matches!(events[0].1, Event::NoteOn { velocity: 110, .. }), "{:?}", events[0]);
}

#[test]
fn stopping_and_jumping_release_every_note() {
    let rows = rows(16, 5);
    for row in 0..16 {
        fill(&rows, 0, row, RowLane::Ratchet, 1 + row as u8 % 8);
    }
    for samples in (100..20_000).step_by(1_337) {
        let mut run = Run::new(44_100.0, 133.0, 64);
        run.play(0.0, samples, &rows);
        // Back to the start, as a loop does, and then to the middle of a step.
        run.play(0.0, samples, &rows);
        run.play(10.1, samples, &rows);
        run.stop();
        assert_no_hanging_notes(&run.events);
    }
    let mut run = Run::new(48_000.0, 120.0, 500);
    run.play(0.0, 1000, &rows);
    run.play(0.0, 500, &rows);
    assert_eq!(starts(&run.events, 36), [0, 1000], "the first step plays again after the jump");
}

#[test]
fn a_change_of_note_a_mute_or_a_removed_row_leaves_nothing_hanging() {
    let rows = rows(3, 16);
    let mut run = Run::new(48_000.0, 120.0, 100);
    run.play(0.0, 6100, &rows);
    set(&rows, 0, |s| s.note = 99);
    set(&rows, 1, |s| s.mute = true);
    rows.remove(2);
    run.play(6100.0 / run.samples_per_beat(), 12_100, &rows);
    run.stop();
    assert_no_hanging_notes(&run.events);
    assert_eq!(starts(&run.events, 99), [12_000, 18_000]);
}

#[test]
fn a_block_with_more_hits_than_fit_still_ends_every_note() {
    let rows = rows(16, 16);
    for row in 0..16 {
        fill(&rows, 0, row, RowLane::Ratchet, 8);
    }
    let mut run = Run::new(48_000.0, 960.0, 1 << 17);
    run.settings.rate = Rate::ThirtySecondTriplet;
    let events = run.all(1 << 18, &rows);
    assert!(events.len() > MAX_EVENTS / 2, "{} events isn't a full block", events.len());
}

#[test]
fn processing_never_allocates() {
    let rows = rows(16, 7);
    for row in 0..16 {
        fill(&rows, 0, row, RowLane::Ratchet, 8);
    }
    let (mut line, mut player, pattern) = (Sequencer::default(), RowPlayer::default(), PatternData::default());
    let settings = Settings { rate: Rate::ThirtySecondTriplet, swing: 0.6, direction: Direction::Random, ..Settings::default() };
    nice_assert_no_alloc::assert_no_alloc(|| {
        let mut count = 0;
        for block in 0..500u32 {
            // The longest blocks hold more events than fit.
            let len = [64, 512, 100_000][block as usize % 3];
            let timeline = Timeline {
                playing: block % 50 != 49,
                tempo: Some(140.0),
                pos_beats: Some((block % 30) as f64 * 0.1),
                sample_rate: 48_000.0,
            };
            line.begin_block();
            player.begin_block();
            match line.run(&timeline, 0, len, &settings, &pattern) {
                Some(stretch) => player.run(&stretch, &settings, 0, &rows, |_| {}),
                None => player.all_notes_off(0),
            }
            count += player.events().count();
        }
        assert!(count > 0);
    });
}
