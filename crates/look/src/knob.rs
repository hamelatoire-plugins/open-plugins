//! The family's knob.

use crate::keyboard::turn_with_rounded_keys;
use crate::{set, Theme};
use egui::{Align2, Color32, FontId, Pos2, Rect, Response, Role, Sense, Shape, Stroke, Ui, Vec2, WidgetInfo};
use nice_plug::prelude::*;
use std::f32::consts::PI;

/// The width of a knob with its name under it, in points.
pub const KNOB_SIZE: f32 = 44.0;

/// A knob for a parameter, with its name and value under it.
///
/// Drag up and down to turn it, with Shift for fine steps, and double-click to reset it. Tab
/// reaches it: then the arrow keys and Page Up and Down turn it, and Delete resets it. A click
/// doesn't take the keyboard focus, because the host loses its space bar while anything has it.
#[must_use = "a knob is drawn by `show`"]
pub struct Knob<'a, P: Param> {
    param: &'a P,
    name: &'a str,
    hover: &'a str,
    origin: f32,
    active: bool,
    beside: bool,
    compact: bool,
    spoken: Option<&'a str>,
    color: Option<Color32>,
    value: Option<&'a str>,
    /// Rounds a normalized value, given the keyboard's step to it or 0 from the mouse.
    round: Option<fn(&P, f32, f32) -> f32>,
}

impl<'a, P: Param> Knob<'a, P> {
    /// `name` is what's shown, and what a screen reader says unless [`Self::spoken`] differs.
    pub fn new(param: &'a P, name: &'a str) -> Self {
        Self {
            param,
            name,
            hover: "",
            origin: 0.0,
            active: true,
            beside: false,
            compact: false,
            spoken: None,
            color: None,
            value: None,
            round: None,
        }
    }

    /// What the parameter does, shown over the knob.
    pub fn hover(mut self, text: &'a str) -> Self {
        self.hover = text;
        self
    }

    /// Where the lit part of the ring starts, such as 0 dB. Without it, that's the bottom.
    pub fn origin(mut self, value: P::Plain) -> Self {
        self.origin = self.param.preview_normalized(value);
        self
    }

    /// Another colour for the lit part than the theme's accent, such as a band's own.
    pub fn color(mut self, color: Color32) -> Self {
        self.color = Some(color);
        self
    }

    /// Shows this in place of the parameter's value, such as "auto".
    pub fn value(mut self, text: &'a str) -> Self {
        self.value = Some(text);
        self
    }

    /// Whether the parameter does anything now. The knob still turns when it doesn't.
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// Puts the name and value to the right of the knob, which is then as tall as its area.
    pub fn beside(mut self) -> Self {
        self.beside = true;
        self
    }

    /// Shrinks the knob to fit a low `area`, down to 24 points, with smaller text under it.
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    /// What a screen reader says in place of the shown name, where two sections have a knob of the
    /// same name.
    pub fn spoken(mut self, name: &'a str) -> Self {
        self.spoken = Some(name);
        self
    }

    /// Draws the knob at the top of `area`, in the middle, or at its left with [`Self::beside`].
    pub fn show(self, ui: &mut Ui, setter: &ParamSetter, theme: &Theme, area: Rect) -> Response {
        let rect = if self.beside {
            Rect::from_min_size(area.min, Vec2::splat(area.height()))
        } else if self.compact {
            let size = (area.height() - 34.0).clamp(24.0, KNOB_SIZE).min(area.width() - 10.0);
            Rect::from_center_size(Pos2::new(area.center().x, area.top() + 2.0 + size / 2.0), Vec2::splat(size))
        } else {
            Rect::from_center_size(Pos2::new(area.center().x, area.top() + KNOB_SIZE / 2.0), Vec2::splat(KNOB_SIZE))
        };
        // Told apart by the parameter, since two bands' knobs often share a name.
        let id = ui.scope_id().with(std::ptr::from_ref(self.param) as usize);
        let mut response = ui.interact(rect, id, Sense::click_and_drag());
        if !self.hover.is_empty() {
            response = response.on_hover_text(self.hover);
        }
        self.turn_with_the_mouse(ui, setter, &response);
        turn_with_rounded_keys(ui, setter, self.param, &response, self.round);
        response.widget_info(|| {
            WidgetInfo::labeled(Role::Slider, self.active, format!("{}: {}", self.spoken.unwrap_or(self.name), self.value_text()))
        });
        self.paint(ui, theme, area, rect, &response);
        response
    }

    fn value_text(&self) -> String {
        self.value.map_or_else(|| self.param.to_string(), str::to_owned)
    }

    fn turn_with_the_mouse(&self, ui: &Ui, setter: &ParamSetter, response: &Response) {
        let param = self.param;
        if response.double_clicked() {
            set(setter, param, param.default_plain_value());
        } else if response.drag_started() {
            setter.begin_set_parameter(param);
            ui.data_mut(|d| d.insert_temp(response.id, param.unmodulated_normalized_value()));
        } else if response.dragged() {
            // Add the drag up separately, since the parameter rounds to its step size.
            let fine = ui.input(|i| i.modifiers.shift);
            let delta = -response.drag_delta().y / if fine { 1000.0 } else { 200.0 };
            let normalized = ui.data_mut(|d| {
                let value = d.get_temp_mut_or(response.id, param.unmodulated_normalized_value());
                *value = (*value + delta).clamp(0.0, 1.0);
                *value
            });
            setter.set_parameter_normalized(param, self.round.map_or(normalized, |round| round(param, normalized, 0.0)));
        }
        if response.drag_stopped() {
            setter.end_set_parameter(param);
        }
    }

    fn paint(&self, ui: &Ui, theme: &Theme, area: Rect, rect: Rect, response: &Response) {
        let painter = ui.painter();
        let center = rect.center();
        let radius = rect.width() / 2.0 - 3.0;
        let (start, sweep) = (0.75 * PI, 1.5 * PI);
        let arc = |from: f32, to: f32| -> Vec<Pos2> {
            (0..=32).map(|i| center + Vec2::angled(start + sweep * (from + (to - from) * i as f32 / 32.0)) * radius).collect()
        };
        let value = self.param.unmodulated_normalized_value();
        let lit = match self.active {
            false => theme.off,
            true if value < self.origin => theme.negative,
            true => self.color.unwrap_or(theme.accent),
        };
        painter.add(Shape::line(arc(0.0, 1.0), Stroke::new(4.0, theme.grid)));
        painter.add(Shape::line(arc(self.origin.min(value), self.origin.max(value)), Stroke::new(4.0, lit)));
        let hovered = response.hovered() || response.dragged();
        painter.circle_filled(center, radius - 6.0, Color32::from_gray(if hovered { 70 } else { 55 }));
        if response.has_focus() {
            painter.circle_stroke(center, radius + 4.0, Stroke::new(1.5, Color32::WHITE));
        }
        let pointer = Vec2::angled(start + sweep * value);
        painter.line_segment(
            [center + pointer * (radius - 14.0).max(2.0), center + pointer * (radius - 7.0)],
            Stroke::new(3.0, if self.active { Color32::WHITE } else { theme.dim }),
        );

        let (name_at, name_align, value_at, value_align, size) = if self.beside {
            let x = rect.right() + 8.0;
            let y = area.center().y;
            (Pos2::new(x, y - 2.0), Align2::LEFT_BOTTOM, Pos2::new(x, y + 2.0), Align2::LEFT_TOP, 13.0)
        } else {
            let (x, y) = (area.center().x, rect.bottom());
            let (name, value, size) = if self.compact { (3.0, 17.0, 11.0) } else { (5.0, 21.0, 12.0) };
            (Pos2::new(x, y + name), Align2::CENTER_TOP, Pos2::new(x, y + value), Align2::CENTER_TOP, size)
        };
        let (name_color, value_color) = if self.active { (theme.text, theme.label) } else { (theme.dim, theme.dim) };
        painter.text(name_at, name_align, self.name, FontId::proportional(size), name_color);
        painter.text(value_at, value_align, self.value_text(), FontId::proportional(size), value_color);
    }
}

impl Knob<'_, FloatParam> {
    /// Lights the ring from zero if the range has zero inside it, as a gain in dB does, or else
    /// from the bottom.
    pub fn from_zero(mut self) -> Self {
        let zero = self.param.preview_normalized(0.0);
        let inside = zero > 0.0 && zero < 1.0 && self.param.preview_plain(zero) == 0.0;
        self.origin = if inside { zero } else { 0.0 };
        self
    }

    /// Turns in whole units while `whole`, for a parameter that has fractions only in some modes.
    /// Each key press moves it by at least one.
    pub fn whole_units(mut self, whole: bool) -> Self {
        self.round = whole.then_some(|param, normalized, step| {
            let mut value = param.preview_plain(normalized).round();
            if step != 0.0 && value == param.value().round() {
                value += step.signum();
            }
            param.preview_normalized(value)
        });
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::headless::{Gesture, Headless};
    use crate::BLUE;
    use egui::{Event, Key, Modifiers, PointerButton};

    #[derive(Enum, PartialEq, Clone, Copy, Debug)]
    enum Shape {
        Sine,
        Triangle,
        Square,
    }

    fn mix() -> FloatParam {
        FloatParam::new("Mix", 0.5, FloatRange::Linear { min: 0.0, max: 1.0 })
    }

    fn draw<P: Param>(ui: &mut Ui, gui: &nice_plug::context::gui::GuiContext, param: &P) {
        let area = Rect::from_min_size(Pos2::ZERO, Vec2::new(80.0, 84.0));
        Knob::new(param, "MIX").show(ui, &gui.param_setter(), &Theme::new(BLUE), area);
    }

    /// A window with one knob that has the keyboard focus.
    fn focused<P: Param>(param: &P) -> (Headless, nice_plug::context::gui::GuiContext) {
        let mut window = Headless::new(80.0, 84.0);
        let gui = window.gui();
        window.frame(vec![], |ui| draw(ui, &gui, param));
        window.press(Key::Tab, Modifiers::NONE, |ui| draw(ui, &gui, param));
        (window, gui)
    }

    #[test]
    fn tab_reaches_a_knob_and_gives_its_name_and_value() {
        let param = mix();
        let (window, _) = focused(&param);
        assert_eq!(window.focused(), Some(format!("MIX: {param}").as_str()));
    }

    #[test]
    fn a_spoken_name_replaces_the_shown_one() {
        let param = mix();
        let mut window = Headless::new(80.0, 60.0);
        let gui = window.gui();
        let area = Rect::from_min_size(Pos2::ZERO, Vec2::new(80.0, 60.0));
        let mut draw = |ui: &mut Ui| {
            Knob::new(&param, "MIX").spoken("Reverb mix").compact().show(ui, &gui.param_setter(), &Theme::new(BLUE), area);
        };
        window.frame(vec![], &mut draw);
        window.press(Key::Tab, Modifiers::NONE, &mut draw);
        assert_eq!(window.focused(), Some(format!("Reverb mix: {param}").as_str()));
    }

    #[test]
    fn keys_turn_a_focused_knob_and_the_arrows_stay_on_it() {
        let param = mix();
        let (mut window, gui) = focused(&param);
        for (key, modifiers, expected) in [
            (Key::ArrowUp, Modifiers::NONE, 0.51),
            (Key::ArrowRight, Modifiers::NONE, 0.52),
            (Key::ArrowDown, Modifiers::SHIFT, 0.519),
            (Key::PageUp, Modifiers::NONE, 0.619),
            (Key::Delete, Modifiers::NONE, 0.5),
        ] {
            window.press(key, modifiers, |ui| draw(ui, &gui, &param));
            assert!((param.value() - expected).abs() < 1e-4, "{key:?} gave {} and not {expected}", param.value());
        }
    }

    #[test]
    fn an_arrow_moves_a_choice_by_a_whole_step() {
        let param = EnumParam::new("Shape", Shape::Sine);
        let (mut window, gui) = focused(&param);
        window.press(Key::ArrowUp, Modifiers::NONE, |ui| draw(ui, &gui, &param));
        assert_eq!(param.value(), Shape::Triangle);
        window.press(Key::ArrowDown, Modifiers::SHIFT, |ui| draw(ui, &gui, &param));
        assert_eq!(param.value(), Shape::Sine);
    }

    fn button(at: Pos2, pressed: bool) -> Event {
        Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
    }

    #[test]
    fn a_drag_is_one_gesture_and_200_points_is_the_whole_range() {
        let param = mix();
        let mut window = Headless::new(80.0, 84.0);
        let gui = window.gui();
        let (from, to) = (Pos2::new(40.0, 60.0 - 38.0), Pos2::new(40.0, 22.0 - 20.0));
        for events in [
            vec![Event::PointerMoved(from)],
            vec![button(from, true)],
            vec![Event::PointerMoved(from - Vec2::new(0.0, 10.0))],
            vec![Event::PointerMoved(to)],
            vec![button(to, false)],
        ] {
            window.frame(events, |ui| draw(ui, &gui, &param));
        }
        let gestures = window.take_gestures();
        assert_eq!((gestures.first(), gestures.last()), (Some(&Gesture::Begin), Some(&Gesture::End)));
        assert!(gestures[1..gestures.len() - 1].iter().all(|g| matches!(g, Gesture::Set(_))), "{gestures:?}");
        // The first 10 points start the drag, and egui may count them or not.
        assert!((0.55..=0.6).contains(&param.value()), "20 points gave {}", param.value());
    }

    #[test]
    fn a_double_click_resets_and_a_click_leaves_the_keyboard_to_the_host() {
        let param = mix();
        let mut window = Headless::new(80.0, 84.0);
        let gui = window.gui();
        gui.param_setter().set_parameter(&param, 0.9);
        let at = Pos2::new(40.0, 22.0);
        for events in [vec![Event::PointerMoved(at)], vec![button(at, true)], vec![button(at, false)]] {
            window.frame(events, |ui| draw(ui, &gui, &param));
        }
        assert_eq!(param.value(), 0.9);
        assert!(!window.ctx().egui_wants_keyboard_input());
        for events in [vec![button(at, true)], vec![button(at, false)]] {
            window.frame(events, |ui| draw(ui, &gui, &param));
        }
        assert_eq!(param.value(), 0.5);
    }

    #[test]
    fn knobs_with_one_name_turn_apart() {
        let bands = [mix(), mix()];
        let mut window = Headless::new(160.0, 84.0);
        let gui = window.gui();
        let mut draw = |ui: &mut Ui| {
            for (i, param) in bands.iter().enumerate() {
                let area = Rect::from_min_size(Pos2::new(80.0 * i as f32, 0.0), Vec2::new(80.0, 84.0));
                Knob::new(param, "MIX").show(ui, &gui.param_setter(), &Theme::new(BLUE), area);
            }
        };
        window.frame(vec![], &mut draw);
        window.press(Key::Tab, Modifiers::NONE, &mut draw);
        window.press(Key::Tab, Modifiers::NONE, &mut draw);
        window.press(Key::ArrowUp, Modifiers::NONE, &mut draw);
        assert_eq!(bands.each_ref().map(|p| p.value()), [0.5, 0.51]);
    }

    #[test]
    fn a_ring_starts_at_zero_only_when_the_range_has_zero_inside() {
        let gain = FloatParam::new("Gain", 0.0, FloatRange::Linear { min: -12.0, max: 12.0 });
        let time = FloatParam::new("Time", 5.0, FloatRange::Linear { min: 1.0, max: 9.0 });
        assert_eq!(Knob::new(&gain, "GAIN").from_zero().origin, 0.5);
        assert_eq!(Knob::new(&time, "TIME").from_zero().origin, 0.0);
    }

    #[test]
    fn a_knob_in_whole_units_skips_the_fractions() {
        let param = FloatParam::new("Bits", 8.0, FloatRange::Linear { min: 1.0, max: 24.0 });
        let mut window = Headless::new(80.0, 84.0);
        let gui = window.gui();
        let area = Rect::from_min_size(Pos2::ZERO, Vec2::new(80.0, 84.0));
        let mut draw = |ui: &mut Ui| {
            Knob::new(&param, "BITS").whole_units(true).show(ui, &gui.param_setter(), &Theme::new(BLUE), area);
        };
        window.frame(vec![], &mut draw);
        window.press(Key::Tab, Modifiers::NONE, &mut draw);
        window.press(Key::ArrowUp, Modifiers::NONE, &mut draw);
        assert!((param.value() - 9.0).abs() < 1e-4, "an arrow gave {}", param.value());
        window.press(Key::PageDown, Modifiers::NONE, &mut draw);
        assert!((param.value() - 7.0).abs() < 1e-4, "Page Down gave {}", param.value());
        let at = Pos2::new(40.0, 22.0);
        window.frame(vec![Event::PointerMoved(at)], &mut draw);
        window.frame(vec![button(at, true)], &mut draw);
        window.frame(vec![Event::PointerMoved(at - Vec2::new(0.0, 10.0))], &mut draw);
        window.frame(vec![Event::PointerMoved(at - Vec2::new(0.0, 33.0))], &mut draw);
        window.frame(vec![button(at - Vec2::new(0.0, 33.0), false)], &mut draw);
        assert!(param.value() > 8.0 && (param.value() - param.value().round()).abs() < 1e-4, "a drag gave {}", param.value());
    }
}
