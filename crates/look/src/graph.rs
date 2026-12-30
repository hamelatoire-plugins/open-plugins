//! What graphs are made of: axes with their lines and labels, filled curves, traces and waveforms.
//!
//! A plugin chooses which graph it shows, its ranges and what its colours mean (ADR 0018). It lays
//! out a [`Plot`] inside the graph's box, draws the lines it wants, then its own curves over them.

use crate::Theme;
use egui::{Align2, Color32, FontId, Mesh, Painter, Pos2, Rect, Shape, Stroke};

/// The size of an axis's labels, in points.
const LABEL_SIZE: f32 = 10.0;

/// One of a [`Plot`]'s axes: the values at its two ends, and whether equal ratios or equal steps
/// are equally far apart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Axis {
    from: f32,
    to: f32,
    log: bool,
}

impl Axis {
    /// Equal steps are equally far apart, as for dB, ms or semitones. `from` is at the left or the
    /// bottom, and may be the larger.
    pub const fn linear(from: f32, to: f32) -> Self {
        Self { from, to, log: false }
    }

    /// Equal ratios are equally far apart, as for a frequency in Hz. Both ends are above zero.
    pub const fn log(from: f32, to: f32) -> Self {
        Self { from, to, log: true }
    }

    /// How far along the axis `value` is, from 0 to 1 between its ends.
    pub fn position(&self, value: f32) -> f32 {
        if self.log {
            (value / self.from).ln() / (self.to / self.from).ln()
        } else {
            (value - self.from) / (self.to - self.from)
        }
    }

    /// The value at `position`, the other way round from [`Self::position`].
    pub fn value(&self, position: f32) -> f32 {
        if self.log {
            self.from * (self.to / self.from).powf(position)
        } else {
            self.from + (self.to - self.from) * position
        }
    }
}

/// Which of the lines at 1, 2 and 5 times each power of ten [`Plot::hz_lines`] names.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HzLabels {
    /// All of them.
    Every,
    /// 100, 1k and 10k, whose lines are also stronger, for a graph too narrow for all of them.
    Decades,
}

/// The part of a graph its curves are drawn in, with an axis each way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plot {
    pub rect: Rect,
    pub x: Axis,
    pub y: Axis,
}

impl Plot {
    /// `rect` leaves room for the labels: 34 points at its left, and 20 below it, or 26 with
    /// [`HzLabels::Decades`].
    pub const fn new(rect: Rect, x: Axis, y: Axis) -> Self {
        Self { rect, x, y }
    }

    /// Where `value` is across the screen. A value past the axis is past the plot.
    pub fn x_of(&self, value: f32) -> f32 {
        self.rect.left() + self.x.position(value) * self.rect.width()
    }

    /// Where `value` is down the screen. A value past the axis is held at the plot's edge.
    pub fn y_of(&self, value: f32) -> f32 {
        self.rect.bottom() - self.y.position(value).clamp(0.0, 1.0) * self.rect.height()
    }

    pub fn at(&self, x: f32, y: f32) -> Pos2 {
        Pos2::new(self.x_of(x), self.y_of(y))
    }

    /// The value at a place across the screen, for a handle that's dragged.
    pub fn x_value(&self, screen_x: f32) -> f32 {
        self.x.value((screen_x - self.rect.left()) / self.rect.width())
    }

    /// `y` at `steps` equal steps along the plot's whole width, and at its two ends.
    pub fn curve(&self, steps: usize, y: impl Fn(f32) -> f32) -> Vec<Pos2> {
        (0..=steps)
            .map(|i| {
                let position = i as f32 / steps as f32;
                Pos2::new(self.rect.left() + position * self.rect.width(), self.y_of(y(self.x.value(position))))
            })
            .collect()
    }

    /// A line across at each of `values`, named by `text` at its left. The one at `origin`, such as
    /// 0 dB, is stronger.
    pub fn y_lines(
        &self,
        painter: &Painter,
        theme: &Theme,
        values: impl IntoIterator<Item = f32>,
        origin: Option<f32>,
        text: impl Fn(f32) -> String,
    ) {
        for value in values {
            let y = self.y_of(value);
            let color = if origin == Some(value) { theme.grid } else { theme.faint };
            painter.hline(self.rect.x_range(), y, Stroke::new(1.0, color));
            let at = Pos2::new(self.rect.left() - 6.0, y);
            painter.text(at, Align2::RIGHT_CENTER, text(value), FontId::proportional(LABEL_SIZE), theme.dim);
        }
    }

    /// A line down at 1, 2 and 5 times each power of ten between the ends of an x axis in Hz.
    pub fn hz_lines(&self, painter: &Painter, theme: &Theme, labels: HzLabels) {
        for hz in hz_between(self.x.from, self.x.to) {
            let x = self.x_of(hz);
            let strong = labels == HzLabels::Decades && is_decade(hz);
            painter.vline(x, self.rect.y_range(), Stroke::new(1.0, if strong { theme.grid } else { theme.faint }));
            let (down, align, size) = match labels {
                HzLabels::Every => (4.0, Align2::CENTER_TOP, LABEL_SIZE),
                HzLabels::Decades if strong => (12.0, Align2::CENTER_CENTER, 11.0),
                HzLabels::Decades => continue,
            };
            painter.text(Pos2::new(x, self.rect.bottom() + down), align, hz_label(hz), FontId::proportional(size), theme.dim);
        }
    }
}

/// 1, 2 and 5 times each power of ten, strictly between `from` and `to`, where a line would only
/// be drawn over the plot's edge.
fn hz_between(from: f32, to: f32) -> impl Iterator<Item = f32> {
    let decades = [1.0, 10.0, 100.0, 1_000.0, 10_000.0];
    decades.into_iter().flat_map(|decade| [1.0, 2.0, 5.0].map(|m| m * decade)).filter(move |&hz| hz > from && hz < to)
}

fn is_decade(hz: f32) -> bool {
    [1.0, 10.0, 100.0, 1_000.0, 10_000.0].contains(&hz)
}

/// `"500"` or `"5k"`, as an axis names a frequency.
fn hz_label(hz: f32) -> String {
    if hz >= 1_000.0 {
        format!("{}k", hz / 1_000.0)
    } else {
        format!("{hz}")
    }
}

/// Fills between a curve, from left to right, and the line across at `y`: the plot's bottom, or
/// 0 dB for a curve that goes both ways.
pub fn fill_to(painter: &Painter, points: &[Pos2], y: f32, color: Color32) {
    // One mesh, because polygons side by side show their seams.
    let mut mesh = Mesh::default();
    for (i, p) in points.iter().enumerate() {
        mesh.colored_vertex(*p, color);
        mesh.colored_vertex(Pos2::new(p.x, y), color);
        if i > 0 {
            let b = 2 * i as u32;
            mesh.add_triangle(b - 2, b - 1, b);
            mesh.add_triangle(b, b - 1, b + 1);
        }
    }
    painter.add(Shape::mesh(mesh));
}

/// The names of what a graph shows, each after a dot of its colour, along the title line of the box
/// `rect`. The first dot is `left` points in, past the title, and a name with no room is left out.
pub fn legend<S: Into<String>>(painter: &Painter, theme: &Theme, rect: Rect, left: f32, names: impl IntoIterator<Item = (S, Color32)>) {
    let mut x = rect.left() + left;
    for (name, color) in names {
        let text = painter.layout_no_wrap(name.into(), FontId::proportional(12.0), theme.label);
        let width = text.size().x;
        if x + 10.0 + width > rect.right() - 8.0 {
            break;
        }
        painter.circle_filled(Pos2::new(x + 3.0, rect.top() + 15.0), 3.5, color);
        painter.galley(Pos2::new(x + 10.0, rect.top() + 8.0), text, theme.label);
        x += width + 22.0;
    }
}

/// A line that can change colour and have gaps, such as a value over the last few seconds. `None`
/// is a gap.
pub fn trace(painter: &Painter, width: f32, points: impl IntoIterator<Item = Option<(Pos2, Color32)>>) {
    for (color, line) in runs(points) {
        painter.add(Shape::line(line, Stroke::new(width, color)));
    }
}

/// The lines of one colour that a [`trace`] is made of. Where the colour changes, the old one goes
/// on to the point that has the new one, so there's no gap.
fn runs(points: impl IntoIterator<Item = Option<(Pos2, Color32)>>) -> Vec<(Color32, Vec<Pos2>)> {
    let mut runs: Vec<(Color32, Vec<Pos2>)> = Vec::new();
    let mut joined = false;
    for point in points {
        let Some((at, color)) = point else {
            joined = false;
            continue;
        };
        match runs.last_mut().filter(|_| joined) {
            Some((last, line)) => {
                line.push(at);
                if *last != color {
                    runs.push((color, vec![at]));
                }
            }
            None => runs.push((color, vec![at])),
        }
        joined = true;
    }
    runs.retain(|(_, line)| line.len() > 1);
    runs
}

/// A waveform's peaks, mirrored about the middle of `area` on a dB scale so quiet parts still show:
/// nothing at `floor_db`, and all of `area`'s height at 0 dB. The bars share `area`'s width, each
/// with its peak, as a gain from 0 to 1, and its colour.
///
/// Call it again for a second signal over the first, such as the output over the input.
pub fn waveform(painter: &Painter, area: Rect, floor_db: f32, bars: impl ExactSizeIterator<Item = (f32, Color32)>) {
    // One mesh, because bars drawn one by one show their seams.
    let mut mesh = Mesh::default();
    let width = area.width() / bars.len().max(1) as f32;
    for (i, (peak, color)) in bars.enumerate() {
        let half = bar_height(peak, floor_db) * area.height() / 2.0;
        if half > 0.0 {
            let left = area.left() + i as f32 * width;
            mesh.add_colored_rect(Rect::from_x_y_ranges(left..=left + width, area.center().y - half..=area.center().y + half), color);
        }
    }
    painter.add(Shape::mesh(mesh));
}

/// A peak's part of the height, from 0 to 1.
fn bar_height(peak: f32, floor_db: f32) -> f32 {
    // Silence is minus infinity, and a NaN shows as silence too.
    let db = if peak > 0.0 { 20.0 * peak.log10() } else { floor_db };
    (1.0 - db / floor_db).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::headless::Headless;
    use crate::BLUE;
    use egui::Vec2;

    const RECT: Rect = Rect { min: Pos2::new(40.0, 20.0), max: Pos2::new(340.0, 120.0) };

    fn response() -> Plot {
        Plot::new(RECT, Axis::log(20.0, 20_000.0), Axis::linear(-48.0, 12.0))
    }

    #[test]
    fn an_axis_ends_at_the_plots_edges_and_reads_back_what_it_drew() {
        let plot = response();
        assert_eq!([20.0, 20_000.0].map(|hz| plot.x_of(hz).round()), [40.0, 340.0]);
        assert_eq!([-48.0, 12.0].map(|db| plot.y_of(db).round()), [120.0, 20.0]);
        assert!((plot.x_of(200.0) - 140.0).abs() < 0.01, "a decade is a third of the width");
        for hz in [20.0, 440.0, 15_000.0] {
            assert!((plot.x_value(plot.x_of(hz)) / hz - 1.0).abs() < 1e-3, "{hz} Hz came back as {}", plot.x_value(plot.x_of(hz)));
        }
        let ms = Axis::linear(5.0, 25.0);
        assert_eq!([ms.position(10.0), ms.value(0.25)], [0.25, 10.0]);
    }

    #[test]
    fn a_curve_spans_the_plot_and_stays_inside_it() {
        let points = response().curve(100, |hz| if hz < 1_000.0 { -200.0 } else { 200.0 });
        assert_eq!(points.len(), 101);
        assert_eq!((points[0], points[100]), (RECT.left_bottom(), RECT.right_top()));
    }

    #[test]
    fn frequency_lines_are_at_1_2_and_5_and_skip_the_edges() {
        let audible: Vec<f32> = hz_between(20.0, 20_000.0).collect();
        assert_eq!(audible, [50.0, 100.0, 200.0, 500.0, 1_000.0, 2_000.0, 5_000.0, 10_000.0]);
        assert_eq!([50.0, 1_000.0, 10_000.0].map(hz_label), ["50", "1k", "10k"]);
    }

    #[test]
    fn the_labels_fit_in_the_margins_a_plot_asks_for() {
        for labels in [HzLabels::Every, HzLabels::Decades] {
            let mut window = Headless::new(340.0, if labels == HzLabels::Every { 124.0 } else { 130.0 });
            let theme = Theme::new(BLUE);
            let below = if labels == HzLabels::Every { 20.0 } else { 26.0 };
            window.frame(vec![], |ui| {
                let box_ = ui.max_rect();
                let rect = Rect::from_min_max(box_.min + Vec2::new(34.0, 30.0), box_.max - Vec2::new(12.0, below));
                let plot = Plot { rect, ..response() };
                plot.y_lines(ui.painter(), &theme, [-48.0, -24.0, 0.0, 12.0], Some(0.0), |db| format!("{db:+.0}"));
                plot.hz_lines(ui.painter(), &theme, labels);
            });
            assert_eq!(window.crowded(), Vec::<String>::new(), "{labels:?}");
        }
    }

    #[test]
    fn a_legend_leaves_out_what_has_no_room() {
        for width in [300.0, 120.0] {
            let mut window = Headless::new(width, 40.0);
            window.frame(vec![], |ui| {
                legend(ui.painter(), &Theme::new(BLUE), ui.max_rect(), 10.0, [("reverb", BLUE), ("goes up again", BLUE)]);
            });
            assert_eq!(window.crowded(), Vec::<String>::new(), "at {width} points");
        }
    }

    #[test]
    fn a_trace_breaks_at_a_gap_and_joins_where_its_colour_changes() {
        let (a, b) = (Color32::RED, Color32::BLUE);
        let p = |x: f32| Pos2::new(x, 0.0);
        let points =
            [Some((p(0.0), a)), Some((p(1.0), a)), Some((p(2.0), b)), Some((p(3.0), b)), None, Some((p(5.0), b)), Some((p(6.0), b))];
        let expected = vec![(a, vec![p(0.0), p(1.0), p(2.0)]), (b, vec![p(2.0), p(3.0)]), (b, vec![p(5.0), p(6.0)])];
        assert_eq!(runs(points), expected);
        assert!(runs([None, Some((p(0.0), a)), None]).is_empty(), "one point is no line");
    }

    #[test]
    fn a_waveforms_bars_are_in_decibels_and_silence_has_none() {
        assert_eq!(bar_height(1.0, -60.0), 1.0);
        assert!((bar_height(0.031_622_8, -60.0) - 0.5).abs() < 1e-3, "-30 dB is half way");
        assert_eq!([0.0, 0.0001, f32::NAN, 4.0].map(|peak| bar_height(peak, -60.0)), [0.0, 0.0, 0.0, 1.0]);
    }
}
