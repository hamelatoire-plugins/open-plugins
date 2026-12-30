//! The colours, and the arithmetic that keeps them readable.

use egui::{Color32, Stroke};

/// The family's accent, for a plugin with no colour of its own.
pub const BLUE: Color32 = Color32::from_rgb(72, 176, 235);
/// The colour below a knob's origin, beside a cool accent.
pub const AMBER: Color32 = Color32::from_rgb(240, 160, 70);

/// An editor's colours. All of them are the family's but `accent` and `negative`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    /// Behind everything.
    pub background: Color32,
    /// Behind a group of controls.
    pub panel: Color32,
    /// Behind a graph or a meter's bar.
    pub graph: Color32,
    /// A graph's main lines, and the unlit part of a knob's ring.
    pub grid: Color32,
    /// A graph's lesser lines.
    pub faint: Color32,
    /// The plugin's name and the controls' names.
    pub text: Color32,
    /// Panel titles and values.
    pub label: Color32,
    /// Axis scales, notes, and the names of controls that do nothing now.
    pub dim: Color32,
    /// The ring and pointer of a knob that does nothing now. Too dark for text.
    pub off: Color32,
    /// The plugin's own colour.
    pub accent: Color32,
    /// A knob's ring below its origin. It has to differ from `accent` for colour-blind eyes.
    pub negative: Color32,
    /// A meter's normal level.
    pub level: Color32,
    /// Something to notice: a level near full scale, a switch that changes the signal's routing.
    pub warn: Color32,
    /// Clipping, mute and errors.
    pub clip: Color32,
}

impl Theme {
    pub const fn new(accent: Color32) -> Self {
        Self {
            background: Color32::from_rgb(18, 22, 28),
            panel: Color32::from_rgb(27, 34, 43),
            graph: Color32::from_rgb(13, 17, 23),
            grid: Color32::from_rgb(44, 53, 66),
            faint: Color32::from_rgb(28, 35, 45),
            text: Color32::from_gray(225),
            label: Color32::from_rgb(130, 142, 158),
            dim: Color32::from_gray(136),
            off: Color32::from_gray(80),
            accent,
            negative: AMBER,
            level: Color32::from_rgb(90, 200, 130),
            warn: Color32::from_rgb(255, 196, 70),
            clip: Color32::from_rgb(255, 90, 80),
        }
    }

    /// With another colour below a knob's origin, for a warm accent that amber is too close to.
    pub const fn with_negative(mut self, negative: Color32) -> Self {
        self.negative = negative;
        self
    }

    /// Sets egui's own widgets to match. Call it once, in the editor's `build`.
    pub fn apply(&self, ctx: &egui::Context) {
        let mut style = (*ctx.global_style()).clone();
        style.visuals = egui::Visuals::dark();
        style.visuals.panel_fill = self.background;
        style.visuals.selection.bg_fill = self.lit(self.accent);
        style.visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        ctx.set_global_style(style);
    }

    /// The fill of a switch that's on, dark enough for white text.
    pub fn lit(&self, color: Color32) -> Color32 {
        mix(self.panel, color, 0.5)
    }

    /// A meter's colour at `db`: `warn` from 6 dB below full scale and `clip` at full scale.
    pub fn level_color(&self, db: f32) -> Color32 {
        // Just under 0 dB, so a level shown as 0.0 is red.
        if db > -0.1 {
            self.clip
        } else if db > -6.0 {
            self.warn
        } else {
            self.level
        }
    }
}

/// `a` moved towards `b` by `t`, from 0 to 1. Both are opaque, and so is the result.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let channel = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    Color32::from_rgb(channel(a.r(), b.r()), channel(a.g(), b.g()), channel(a.b(), b.b()))
}

/// The WCAG 2 contrast ratio of two opaque colours, from 1 to 21. Text needs 4.5.
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let luminance = |c: Color32| {
        let linear = |v: u8| {
            let v = v as f32 / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(c.r()) + 0.7152 * linear(c.g()) + 0.0722 * linear(c.b())
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every accent an editor has today, on 26 December 2026.
    const ACCENTS: [(u8, u8, u8); 14] = [
        (72, 176, 235),
        (110, 200, 220),
        (120, 170, 255),
        (150, 140, 240),
        (200, 140, 245),
        (240, 130, 165),
        (240, 150, 110),
        (232, 168, 92),
        (235, 150, 80),
        (235, 170, 80),
        (240, 150, 60),
        (240, 164, 64),
        (245, 140, 60),
        (255, 150, 60),
    ];

    #[test]
    fn black_on_white_is_21_to_1() {
        assert!((contrast(Color32::BLACK, Color32::WHITE) - 21.0).abs() < 0.01);
    }

    #[test]
    fn every_text_colour_reads_at_4_5_to_1_on_every_panel_with_every_accent() {
        for (r, g, b) in ACCENTS {
            let t = Theme::new(Color32::from_rgb(r, g, b));
            for back in [t.background, t.panel, t.graph] {
                for text in [t.text, t.label, t.dim, t.accent, t.negative, t.level, t.warn, t.clip] {
                    assert!(contrast(text, back) >= 4.5, "{text:?} on {back:?} is {:.2}:1", contrast(text, back));
                }
            }
        }
    }

    #[test]
    fn white_text_reads_on_a_lit_switch_in_every_accent() {
        for (r, g, b) in ACCENTS {
            let t = Theme::new(Color32::from_rgb(r, g, b));
            for lit in [t.lit(t.accent), t.lit(t.warn), t.lit(t.clip)] {
                assert!(contrast(Color32::WHITE, lit) >= 4.5, "white on {lit:?} is {:.2}:1", contrast(Color32::WHITE, lit));
            }
        }
    }

    #[test]
    fn a_level_turns_amber_near_full_scale_and_red_at_it() {
        let t = Theme::new(BLUE);
        assert_eq!([-20.0, -3.0, 0.0].map(|db| t.level_color(db)), [t.level, t.warn, t.clip]);
    }
}
