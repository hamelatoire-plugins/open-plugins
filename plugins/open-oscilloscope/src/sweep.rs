//! The picture of a few beats: every sample drawn at its place in the song, over the last pass.

use crate::history::{push_column, Outline};

/// How finely a pass is kept: more columns than most windows have pixels across.
const COLUMNS: usize = 2048;
/// Further apart than this, in beats, two samples aren't neighbours in the song. It's 2.5 ms at 120
/// BPM, above what hosts round by.
const JUMP: f64 = 0.005;

/// What one column has seen of a pass.
#[derive(Clone, Copy, Default)]
struct Column {
    low: [f32; 2],
    high: [f32; 2],
    /// 0 for none.
    pass: u64,
}

impl Column {
    fn new(signals: [f32; 2], pass: u64) -> Self {
        Self { low: signals, high: signals, pass }
    }

    fn add(&mut self, signals: [f32; 2]) {
        for (signal, x) in signals.into_iter().enumerate() {
            self.low[signal] = self.low[signal].min(x);
            self.high[signal] = self.high[signal].max(x);
        }
    }
}

pub struct Sweep {
    columns: Vec<Column>,
    /// How many beats the picture shows.
    beats: f64,
    at: usize,
    last: Option<(f64, [f32; 2])>,
    pass: u64,
}

impl Default for Sweep {
    fn default() -> Self {
        Self { columns: vec![Column::default(); COLUMNS], beats: 1.0, at: 0, last: None, pass: 0 }
    }
}

impl Sweep {
    /// Empties the picture.
    pub fn clear(&mut self) {
        self.columns.fill(Column::default());
        self.last = None;
    }

    /// Draws the sample at `beat`, in a picture of `beats` beats.
    pub fn push(&mut self, beat: f64, signals: [f32; 2], beats: f64) {
        if beats != self.beats {
            self.beats = beats;
            self.clear();
        }
        let column = (((beat / beats).rem_euclid(1.0) * COLUMNS as f64) as usize).min(COLUMNS - 1);
        let last = self.last.filter(|(last, _)| (beat - last).abs() < JUMP);
        self.last = Some((beat, signals));
        let Some((_, from)) = last else {
            // The song started, looped or jumped here.
            self.pass += 1;
            self.at = column;
            self.columns[column] = Column::new(signals, self.pass);
            return;
        };
        let half = COLUMNS as i64 / 2;
        let steps = (column as i64 - self.at as i64 + half).rem_euclid(COLUMNS as i64) - half;
        if steps <= 0 {
            // Still in the column, or a rounding error behind it.
            return self.columns[self.at].add(signals);
        }
        let between = |step: i64| [0, 1].map(|i| from[i] + (signals[i] - from[i]) * step as f32 / steps as f32);
        for step in 1..=steps {
            self.at = (self.at + 1) % COLUMNS;
            self.pass += u64::from(self.at == 0);
            // From where the last column ended, so the line has no steps.
            self.columns[self.at] = Column::new(between(step - 1), self.pass);
            self.columns[self.at].add(between(step));
        }
    }

    /// The line to draw for a signal.
    pub fn outline(&self, signal: usize) -> Outline {
        let mut line = Vec::with_capacity(2 * COLUMNS);
        let mut pass = 0;
        for (i, column) in self.columns.iter().enumerate() {
            if column.pass != pass {
                line.push(None);
                pass = column.pass;
            }
            let range = (pass > 0).then(|| (column.low[signal], column.high[signal]));
            push_column(&mut line, (i as f32 + 0.5) / COLUMNS as f32, range);
        }
        line
    }

    /// Where it draws now, from 0 to 1. What's to the right is from the pass before.
    pub fn playhead(&self) -> Option<f32> {
        self.last.map(|_| (self.at as f32 + 0.5) / COLUMNS as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The value drawn at each place of a picture of the song from beat `from` to `to`, at 120 BPM.
    fn play(sweep: &mut Sweep, from: f64, to: f64, beats: f64, song: impl Fn(f64) -> f32) {
        let samples = ((to - from) * 24_000.0).round() as usize;
        for i in 0..samples {
            let beat = from + i as f64 / 24_000.0;
            sweep.push(beat, [song(beat), 0.0], beats);
        }
    }

    /// The highest value drawn within a hundredth of the width of `x`.
    fn near(line: &Outline, x: f32) -> f32 {
        line.iter().flatten().filter(|p| (p.0 - x).abs() < 0.01).map(|p| p.1).fold(f32::MIN, f32::max)
    }

    /// A click on the first sample of every beat.
    fn clicks(beat: f64) -> f32 {
        if (beat - beat.round()).abs() < 1e-6 {
            1.0
        } else {
            0.0
        }
    }

    #[test]
    fn what_repeats_with_the_beat_stays_where_it_is() {
        let mut sweep = Sweep::default();
        let mut pictures = Vec::new();
        for pass in 0..4 {
            play(&mut sweep, pass as f64 * 2.0, (pass + 1) as f64 * 2.0, 2.0, |beat| (beat.fract() * 40.0).sin() as f32);
            pictures.push(sweep.outline(0));
        }
        for picture in &pictures[2..] {
            let far = picture.iter().flatten().zip(pictures[1].iter().flatten()).map(|(a, b)| (a.1 - b.1).abs()).fold(0.0, f32::max);
            assert!(far < 1e-2, "the picture moved by {far}");
        }
    }

    #[test]
    fn a_click_is_drawn_on_its_beat_however_many_are_shown() {
        for beats in [0.25, 0.5, 1.0, 3.0, 4.0, 8.0] {
            let mut sweep = Sweep::default();
            // Under a beat, the next pass wouldn't have the click.
            play(&mut sweep, 0.0, if beats < 1.0 { beats * 0.9 } else { beats * 1.5 }, beats, clicks);
            let line = sweep.outline(0);
            assert_eq!(near(&line, 0.0), 1.0, "{beats} beats");
            if beats > 1.0 {
                assert_eq!(near(&line, (1.0 / beats) as f32), 1.0, "{beats} beats");
                assert_eq!(near(&line, (1.5 / beats) as f32), 0.0, "{beats} beats");
            }
        }
    }

    #[test]
    fn a_loop_keeps_every_beat_in_its_place() {
        // Beats 2 to 4 around and around, in a picture of 4.
        let mut sweep = Sweep::default();
        for _ in 0..5 {
            play(&mut sweep, 2.0, 4.0, 4.0, clicks);
        }
        let line = sweep.outline(0);
        assert_eq!([0.5, 0.75].map(|x| near(&line, x)), [1.0, 1.0]);
        assert_eq!([0.52, 0.7, 0.98].map(|x| near(&line, x)), [0.0; 3]);
        assert!(line.iter().flatten().all(|p| p.0 >= 0.5), "beats 0 to 2 never played");
    }

    #[test]
    fn a_jump_goes_on_at_the_new_place_with_no_line_across() {
        let mut sweep = Sweep::default();
        play(&mut sweep, 0.0, 1.0, 4.0, |_| 0.9);
        play(&mut sweep, 102.0, 102.5, 4.0, |_| -0.9);
        let line = sweep.outline(0);
        assert!((sweep.playhead().unwrap() - 0.625).abs() < 1e-3);
        assert_eq!([0.1, 0.55].map(|x| near(&line, x)), [0.9, -0.9]);
        assert!(near(&line, 0.4) == f32::MIN && near(&line, 0.8) == f32::MIN, "something is drawn where nothing played");
        assert!(line.iter().flatten().all(|p| p.1.abs() == 0.9), "the jump is joined by a line");
        // Just behind where it draws, which leaves the old pass beside the new.
        play(&mut sweep, 0.5, 0.6, 4.0, |_| 0.1);
        for pair in sweep.outline(0).windows(2) {
            if let [Some(a), Some(b)] = pair {
                assert!((a.1 - b.1).abs() < 0.01, "two passes are joined at {}", a.0);
            }
        }
    }

    #[test]
    fn a_tempo_too_fast_for_a_sample_in_every_column_leaves_no_holes() {
        let mut sweep = Sweep::default();
        // 999 BPM at 44.1 kHz: 662 samples for 2048 columns.
        let step = 999.0 / 60.0 / 44_100.0;
        for i in 0..2_000 {
            sweep.push(i as f64 * step, [(i as f32 * 0.01).sin(), 0.0], 0.25);
        }
        assert!(sweep.outline(0).iter().filter(|p| p.is_none()).count() <= 2);
    }

    #[test]
    fn a_host_that_rounds_the_position_starts_no_new_pass() {
        let mut sweep = Sweep::default();
        for i in 0..24_000 {
            let wobble = if (i / 64) % 2 == 0 { 0.0 } else { -0.0005 };
            sweep.push(i as f64 / 24_000.0 + wobble, [0.5, 0.0], 1.0);
        }
        assert_eq!(sweep.pass, 1);
    }
}
