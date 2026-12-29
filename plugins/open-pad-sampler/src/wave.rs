//! What the waveform shows: the visible part of the sample, and the levels to draw in each column
//! of it. Nothing here is for the audio thread.

use samples::Sample;

/// The fewest frames the waveform zooms in to.
const MIN_FRAMES: f64 = 32.0;

/// The visible part of a sample, as fractions of its length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub start: f64,
    pub len: f64,
}

impl Default for View {
    fn default() -> Self {
        Self { start: 0.0, len: 1.0 }
    }
}

impl View {
    /// Whether it shows less than the whole sample.
    pub fn zoomed(&self) -> bool {
        self.len < 1.0
    }

    /// Where a place in the sample is across the view: 0 at its left edge, 1 at its right.
    pub fn across(&self, place: f32) -> f32 {
        ((place as f64 - self.start) / self.len) as f32
    }

    /// The place in the sample that is `across` the view, the opposite of [`Self::across`].
    pub fn place(&self, across: f32) -> f32 {
        (self.start + across as f64 * self.len).clamp(0.0, 1.0) as f32
    }

    /// Shows `factor` times as much, keeping the place that is `across` the view where it is.
    pub fn zoom(&mut self, factor: f64, across: f32, frames: usize) {
        let shortest = (MIN_FRAMES / frames.max(1) as f64).min(1.0);
        let len = (self.len * factor).clamp(shortest, 1.0);
        let start = self.start + across as f64 * (self.len - len);
        *self = Self { start: start.clamp(0.0, 1.0 - len), len };
    }

    /// Moves by a fraction of what it shows, stopping at the sample's ends.
    pub fn scroll(&mut self, by: f64) {
        self.start = (self.start + by * self.len).clamp(0.0, 1.0 - self.len);
    }

    /// Shows from `start` to `end`, with a little room around them.
    pub fn show(&mut self, start: f32, end: f32, frames: usize) {
        let (start, end) = (start as f64, end as f64);
        let shortest = (MIN_FRAMES / frames.max(1) as f64).min(1.0);
        let len = ((end - start) * 1.1).clamp(shortest, 1.0);
        *self = Self { start: ((start + end - len) / 2.0).clamp(0.0, 1.0 - len), len };
    }
}

/// The lowest and highest level in each of `count` columns across the view, over both channels.
/// Between two frames the wave is a straight line, so neighbouring columns always join up.
pub fn columns(sample: &Sample, view: View, count: usize) -> Vec<(f32, f32)> {
    let frames = sample.frames();
    if frames == 0 {
        return vec![(0.0, 0.0); count];
    }
    let last = (frames - 1) as f64;
    let at = |channel: &[f32], frame: f64| {
        let before = frame as usize;
        let after = (before + 1).min(frames - 1);
        channel[before] + (channel[after] - channel[before]) * (frame - before as f64) as f32
    };
    let edge = |column: usize| ((view.start + column as f64 / count as f64 * view.len) * frames as f64).clamp(0.0, last);
    (0..count)
        .map(|column| {
            let (from, to) = (edge(column), edge(column + 1));
            let (mut low, mut high) = (f32::INFINITY, f32::NEG_INFINITY);
            for channel in [&sample.left, &sample.right] {
                for level in [at(channel, from), at(channel, to)] {
                    low = low.min(level);
                    high = high.max(level);
                }
                let (first, end) = (from.ceil() as usize, to as usize + 1);
                for &level in channel.get(first..end).unwrap_or_default() {
                    low = low.min(level);
                    high = high.max(level);
                }
            }
            (low, high)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zooming_keeps_the_place_under_the_pointer_and_stops_at_the_ends() {
        let mut view = View::default();
        let under = view.place(0.3);
        view.zoom(0.25, 0.3, 48_000);
        assert!((view.place(0.3) - under).abs() < 1e-6, "{view:?}");
        assert!((view.len - 0.25).abs() < 1e-9);
        view.zoom(1e-9, 0.5, 48_000);
        assert!((view.len * 48_000.0 - MIN_FRAMES).abs() < 1e-6, "{view:?}");
        view.zoom(1e9, 0.5, 48_000);
        assert_eq!(view, View::default());
        // A sample shorter than the closest zoom always shows whole.
        view.zoom(0.1, 0.5, 8);
        assert_eq!(view, View::default());
    }

    #[test]
    fn scrolling_stays_inside_the_sample() {
        let mut view = View { start: 0.5, len: 0.25 };
        view.scroll(0.5);
        assert_eq!(view.start, 0.625);
        view.scroll(100.0);
        assert_eq!(view.start, 0.75);
        view.scroll(-100.0);
        assert_eq!(view.start, 0.0);
    }

    #[test]
    fn showing_the_trim_puts_both_ends_in_the_view() {
        for (start, end) in [(0.0, 0.1), (0.4, 0.6), (0.95, 1.0), (0.0, 1.0), (0.5, 0.5)] {
            let mut view = View::default();
            view.show(start, end, 48_000);
            assert!((-1e-3..=1.001).contains(&view.across(start)) && (-1e-3..=1.001).contains(&view.across(end)), "{start} {end} {view:?}");
        }
    }

    #[test]
    fn one_loud_frame_shows_at_any_zoom() {
        let mut left = vec![0.0; 10_000];
        left[5_000] = 0.8;
        let sample = Sample::from_frames("click", 48_000.0, left, None);
        for len in [1.0, 0.1, 0.01] {
            let view = View { start: 0.5 - len / 2.0, len };
            let highest = columns(&sample, view, 100).iter().map(|c| c.1).fold(0.0, f32::max);
            assert!(highest > 0.7, "{highest} at {len}");
        }
    }

    #[test]
    fn neighbouring_columns_join_when_zoomed_past_the_frames() {
        let sample = Sample::from_frames("ramp", 48_000.0, (0..100).map(|n| n as f32 / 100.0).collect(), None);
        let columns = columns(&sample, View { start: 0.2, len: 0.32 }, 500);
        for pair in columns.windows(2) {
            assert!((pair[0].1 - pair[1].0).abs() < 1e-5, "{pair:?}");
        }
    }
}
