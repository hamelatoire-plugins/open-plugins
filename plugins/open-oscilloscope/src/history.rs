//! The window's own copy of the last few seconds, and the line it draws from them.

/// Places along the picture, from 0 to 1, with a sample's value at each. `None` is a gap.
pub type Outline = Vec<Option<(f32, f32)>>;

/// The newest frames, numbered from the first one ever kept.
pub struct History {
    /// A power of two long, so finding a frame is quick.
    frames: Vec<[f32; 2]>,
    /// The number of the next frame.
    end: u64,
    /// The oldest frame that belongs with the newest.
    start: u64,
}

impl History {
    /// Keeps at least `frames` frames.
    pub fn new(frames: usize) -> Self {
        Self { frames: vec![[0.0; 2]; frames.next_power_of_two()], end: 0, start: 0 }
    }

    pub fn push(&mut self, signals: [f32; 2]) {
        let at = self.index(self.end);
        self.frames[at] = signals;
        self.end += 1;
        self.start = self.start.max(self.end.saturating_sub(self.frames.len() as u64));
    }

    /// Forgets every frame, for when some went missing. The numbers go on.
    pub fn clear(&mut self) {
        self.start = self.end;
    }

    /// One past the newest frame's number.
    pub fn end(&self) -> u64 {
        self.end
    }

    fn index(&self, n: u64) -> usize {
        n as usize & (self.frames.len() - 1)
    }

    /// A signal at frame `n`, if it's still here.
    pub fn sample(&self, n: i64, signal: usize) -> Option<f32> {
        let n = u64::try_from(n).ok().filter(|n| (self.start..self.end).contains(n))?;
        Some(self.frames[self.index(n)][signal])
    }

    /// A signal between two frames, on the straight line that joins them.
    fn at(&self, place: f64, signal: usize) -> Option<f32> {
        let before = place.floor();
        let t = (place - before) as f32;
        let a = self.sample(before as i64, signal)?;
        if t == 0.0 {
            return Some(a);
        }
        Some(a + (self.sample(before as i64 + 1, signal)? - a) * t)
    }

    /// The line to draw for `span` frames from `start`, neither a whole number, in a picture of
    /// `columns` columns. With more samples than columns, each column goes from its lowest to its
    /// highest, so no peak is lost (ADR 0001).
    pub fn outline(&self, start: f64, span: f64, signal: usize, columns: usize) -> Outline {
        let mut line = Vec::with_capacity(2 * columns + 2);
        if span <= columns as f64 {
            let inside = (start.floor() as i64 + 1..).map(|n| n as f64).take_while(|&n| n < start + span);
            for place in std::iter::once(start).chain(inside).chain([start + span]) {
                line.push(self.at(place, signal).map(|value| (((place - start) / span) as f32, value)));
            }
            return line;
        }
        let width = span / columns as f64;
        for column in 0..columns {
            let (from, to) = (start + column as f64 * width, start + (column + 1) as f64 * width);
            let inside = (from.floor() as i64 + 1..=to.floor() as i64).map(|n| self.sample(n, signal));
            // The ends are shared with the columns beside it, so the line has no steps.
            let ends = [self.at(from, signal), self.at(to, signal)];
            let range = ends.into_iter().chain(inside).flatten().fold(None, |range, x| match range {
                None => Some((x, x)),
                Some((low, high)) => Some((x.min(low), x.max(high))),
            });
            push_column(&mut line, (column as f32 + 0.5) / columns as f32, range);
        }
        line
    }
}

/// Adds a column's lowest and highest values, the one nearer the end of the line first.
pub fn push_column(line: &mut Outline, x: f32, range: Option<(f32, f32)>) {
    let Some((low, high)) = range else {
        return line.push(None);
    };
    let last = line.last().copied().flatten().map_or(low, |(_, y)| y);
    let (first, second) = if (last - low).abs() <= (last - high).abs() { (low, high) } else { (high, low) };
    line.push(Some((x, first)));
    if second != first {
        line.push(Some((x, second)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp(frames: usize) -> History {
        let mut history = History::new(frames);
        (0..frames).for_each(|n| history.push([n as f32, -(n as f32)]));
        history
    }

    #[test]
    fn one_sample_is_never_lost_at_any_range() {
        let mut history = History::new(200_000);
        (0..200_000).for_each(|n| history.push([if n == 123_457 { 0.8 } else { 0.0 }, 0.0]));
        for span in [48.0, 480.7, 1_900.0, 9_600.3, 48_000.0, 192_000.0] {
            for offset in [0.1, 0.5, 0.913] {
                let start = 123_457.0 - span * offset;
                let line = history.outline(start, span, 0, 1_700);
                let (x, y) = line.iter().flatten().copied().fold((0.0, 0.0), |a, b| if b.1 > a.1 { b } else { a });
                assert_eq!(y, 0.8, "lost in {span} samples");
                assert!((x as f64 - offset).abs() < 1.0 / 1_700.0, "drawn at {x} instead of {offset}");
            }
        }
    }

    #[test]
    fn a_picture_starts_and_ends_between_samples() {
        let line = ramp(64).outline(10.25, 3.5, 0, 100);
        let values: Vec<f32> = line.iter().flatten().map(|p| p.1).collect();
        assert_eq!(values, [10.25, 11.0, 12.0, 13.0, 13.75]);
        assert_eq!((line[0].unwrap().0, line[4].unwrap().0), (0.0, 1.0));
    }

    #[test]
    fn neighbouring_columns_touch() {
        // A steep line, with 4 samples in a column.
        let line = ramp(4_096).outline(0.5, 4_000.0, 0, 1_000);
        let points: Vec<(f32, f32)> = line.into_iter().flatten().collect();
        for column in points.chunks(2).collect::<Vec<_>>().windows(2) {
            assert!((column[0][1].1 - column[1][0].1).abs() < 0.01, "{column:?}");
        }
    }

    #[test]
    fn what_is_missing_is_a_gap() {
        let mut history = ramp(64);
        assert!(history.outline(60.0, 10.0, 0, 100)[5].is_none(), "not here yet");
        history.clear();
        history.push([1.0, 1.0]);
        assert_eq!(history.sample(63, 0), None);
        assert_eq!(history.sample(64, 0), Some(1.0));
        assert!(history.outline(0.0, 60.0, 0, 8).iter().all(Option::is_none));
    }
}
