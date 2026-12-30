//! The meters beside a graph: the input's and the output's levels, the ducking and the mix.

use crate::{level_bar, panel, Theme};
use egui::{Align2, FontId, Painter, Pos2, Rect, Stroke, Vec2};
use nice_plug::prelude::AtomicF32;
use std::ops::RangeInclusive;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

/// The quietest level a [`Peak`] tells from silence, in dB.
pub const FLOOR_DB: f32 = -120.0;

/// One signal's peak since the window last read it, in dB, so a peak between two frames isn't lost.
/// The audio thread calls [`Self::store`], which never locks or allocates.
pub struct Peak(AtomicF32);

impl Default for Peak {
    fn default() -> Self {
        Self(AtomicF32::new(FLOOR_DB))
    }
}

impl Peak {
    /// Keeps `gain`, a linear peak, if it's the loudest since the window last read it.
    pub fn store(&self, gain: f32) {
        let db = if gain > 0.0 { (20.0 * gain.log10()).max(FLOOR_DB) } else { FLOOR_DB };
        self.0.fetch_max(db, Ordering::Relaxed);
    }

    /// The peak in dB, which starts again from silence.
    pub fn take(&self) -> f32 {
        self.0.swap(FLOOR_DB, Ordering::Relaxed)
    }
}

/// The input's and the output's peaks, on their way from the audio thread to [`InOutMeters`].
pub struct InOutPeaks {
    input: [Peak; 2],
    output: [Peak; 2],
    channels: AtomicUsize,
}

impl Default for InOutPeaks {
    fn default() -> Self {
        Self { input: Default::default(), output: Default::default(), channels: AtomicUsize::new(2) }
    }
}

impl InOutPeaks {
    /// One bar each for a mono track, and two for stereo. Call it in `activate`.
    pub fn set_channels(&self, channels: usize) {
        self.channels.store(channels.clamp(1, 2), Ordering::Relaxed);
    }

    /// Hands over a block's linear peaks.
    pub fn store(&self, input: [f32; 2], output: [f32; 2]) {
        for (peaks, block) in [(&self.input, input), (&self.output, output)] {
            peaks.iter().zip(block).for_each(|(peak, gain)| peak.store(gain));
        }
    }
}

/// A level as it's drawn: it jumps up to a new peak and falls back at a steady rate.
#[derive(Clone, Copy, Debug)]
pub struct Falling(pub f32);

impl Default for Falling {
    fn default() -> Self {
        Self(FLOOR_DB)
    }
}

impl Falling {
    /// `fall_db` is how far it falls in the time since the last frame.
    pub fn follow(&mut self, peak: &Peak, fall_db: f32) {
        self.0 = (self.0 - fall_db).max(peak.take());
    }
}

/// The input's and the output's [`in_out_meters`] with the levels they show.
#[derive(Default)]
pub struct InOutMeters {
    input: [Falling; 2],
    output: [Falling; 2],
    last: Option<Instant>,
}

impl InOutMeters {
    /// Takes the new peaks, once a frame, and returns the seconds since the last one.
    pub fn follow(&mut self, peaks: &InOutPeaks, fall_db_per_second: f32) -> f32 {
        let now = Instant::now();
        let seconds = self.last.replace(now).map_or(0.0, |last| (now - last).as_secs_f32());
        for (levels, peaks) in [(&mut self.input, &peaks.input), (&mut self.output, &peaks.output)] {
            levels.iter_mut().zip(peaks).for_each(|(level, peak)| level.follow(peak, seconds * fall_db_per_second));
        }
        seconds
    }

    /// Draws them side by side in a panel of their own, 116 points wide or more.
    pub fn show(&self, painter: &Painter, theme: &Theme, rect: Rect, range: RangeInclusive<f32>, peaks: &InOutPeaks) {
        panel(painter, rect, theme.panel);
        let bars = Rect::from_min_max(rect.min + Vec2::new(6.0, 30.0), rect.max - Vec2::new(6.0, 28.0));
        let channels = peaks.channels.load(Ordering::Relaxed);
        let (input, output) = (self.input.map(|level| level.0), self.output.map(|level| level.0));
        in_out_meters(painter, theme, bars, range, &input[..channels], &output[..channels]);
    }
}

/// The input's and the output's [`level_meter`]s, side by side in `bars`.
pub fn in_out_meters(painter: &Painter, theme: &Theme, bars: Rect, range: RangeInclusive<f32>, input: &[f32], output: &[f32]) {
    let (left, right) = bars.split_left_right_at_fraction(0.5);
    level_meter(painter, theme, left, range.clone(), "IN", input);
    level_meter(painter, theme, right, range, "OUT", output);
}

/// One signal's level on a scale of `range` dB: a bar for each channel, a line at 0 dB, the name
/// above and the louder channel's level below. The texts go outside `area`, up to 20 points above
/// it and below it.
pub fn level_meter(painter: &Painter, theme: &Theme, area: Rect, range: RangeInclusive<f32>, name: &str, levels: &[f32]) {
    let width = (area.width() - 14.0) / levels.len() as f32;
    for (channel, &db) in levels.iter().enumerate() {
        let left = area.left() + 5.0 + channel as f32 * (width + 3.0);
        let bar = Rect::from_min_max(Pos2::new(left, area.top()), Pos2::new(left + width, area.bottom()));
        level_bar(painter, theme, bar, range.clone(), db);
    }
    let zero = area.bottom() - (-range.start() / (range.end() - range.start())) * area.height();
    painter.line_segment([Pos2::new(area.left() + 3.0, zero), Pos2::new(area.right() - 3.0, zero)], Stroke::new(1.0, theme.label));
    name_and_value(painter, theme, area, name, &peak_text(levels, *range.start()));
}

/// How far the effect is pushed down, from 0 to 1, hanging from the top of `area`. Its texts go
/// where a [`level_meter`]'s do, so it can stand beside them.
pub fn duck_meter(painter: &Painter, theme: &Theme, area: Rect, reduction: f32) {
    let bar = area.shrink2(Vec2::new(8.0, 0.0));
    painter.rect_filled(bar, 2.0, theme.graph);
    painter.rect_filled(Rect::from_min_max(bar.min, Pos2::new(bar.right(), bar.top() + reduction * bar.height())), 2.0, theme.negative);
    let text = if reduction < 0.005 { "0".to_owned() } else { format!("-{:.0}%", reduction * 100.0) };
    name_and_value(painter, theme, area, "DUCK", &text);
}

/// The mix, from 0 to 1, as a bar filled from the dry end, with the ends' names over it.
pub fn mix_bar(painter: &Painter, theme: &Theme, bar: Rect, mix: f32, dry: &str, wet: &str) {
    let above = Vec2::new(0.0, -4.0);
    painter.text(bar.left_top() + above, Align2::LEFT_BOTTOM, dry, FontId::proportional(10.0), theme.label);
    painter.text(bar.right_top() + above, Align2::RIGHT_BOTTOM, wet, FontId::proportional(10.0), theme.label);
    painter.rect_filled(bar, 2.0, theme.graph);
    painter.rect_filled(Rect::from_min_max(bar.min, Pos2::new(bar.left() + mix * bar.width(), bar.bottom())), 2.0, theme.accent);
}

fn name_and_value(painter: &Painter, theme: &Theme, area: Rect, name: &str, value: &str) {
    let font = FontId::proportional(12.0);
    painter.text(area.center_top() - Vec2::new(0.0, 20.0), Align2::CENTER_TOP, name, font.clone(), theme.label);
    painter.text(area.center_bottom() + Vec2::new(0.0, 6.0), Align2::CENTER_TOP, value, font, theme.text);
}

/// The loudest of `levels`, or "-∞" at the scale's bottom.
fn peak_text(levels: &[f32], floor: f32) -> String {
    let peak = levels.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    if peak <= floor {
        "-∞".to_owned()
    } else {
        format!("{peak:.1}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_peak_waits_for_the_window_and_then_starts_again() {
        let peak = Peak::default();
        [0.1, 0.5, 0.0, f32::NAN, 0.25].into_iter().for_each(|gain| peak.store(gain));
        assert!((peak.take() + 6.02).abs() < 0.01);
        assert_eq!(peak.take(), FLOOR_DB);
    }

    #[test]
    fn handing_over_peaks_never_allocates() {
        let peaks = InOutPeaks::default();
        nice_assert_no_alloc::assert_no_alloc(|| (0..100).for_each(|i| peaks.store([i as f32 * 0.01; 2], [0.5; 2])));
        assert!(peaks.input[0].take() > -0.1);
    }

    #[test]
    fn a_drawn_level_jumps_up_and_falls_back() {
        let (peak, mut level) = (Peak::default(), Falling::default());
        peak.store(1.0);
        level.follow(&peak, 3.0);
        assert_eq!(level.0, 0.0);
        level.follow(&peak, 3.0);
        assert_eq!(level.0, -3.0);
    }

    #[test]
    fn a_meter_shows_its_louder_channel_and_silence_as_minus_infinity() {
        assert_eq!(peak_text(&[-20.0, -3.04], -60.0), "-3.0");
        assert_eq!(peak_text(&[2.0], -60.0), "2.0");
        assert_eq!(peak_text(&[-60.0, -90.0], -60.0), "-∞");
    }
}
