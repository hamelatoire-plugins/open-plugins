//! Rows of controls: an enum's choices, an ON/OFF pair, a stepper, and knobs side by side.

use crate::{choice, set, Knob, Theme};
use egui::{Button, Label, Pos2, Rect, Response, RichText, Role, Ui, Vec2, WidgetInfo};
use nice_plug::prelude::*;

/// The size of a stepper's two buttons, in points.
const STEP_BUTTON: Vec2 = Vec2::new(28.0, 24.0);

/// The choices of an enum parameter, each by its own name and with what it does as its hover text.
/// They go where `ui`'s layout puts them, so call it in a `ui.horizontal`.
pub fn choices<E: Enum + PartialEq + Copy + 'static>(ui: &mut Ui, setter: &ParamSetter, param: &EnumParam<E>, options: &[(E, &str)]) {
    let current = param.value();
    for &(option, hover) in options {
        let selected = current == option;
        if choice(ui, selected, E::variants()[option.to_index()], hover, 0.0).clicked() && !selected {
            set(setter, param, option);
        }
    }
}

/// An ON and an OFF button for a switch whose name is beside or above them, 124 points wide in all.
/// A screen reader hears the parameter's name with each.
pub fn on_off(ui: &mut Ui, setter: &ParamSetter, param: &BoolParam, hover: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let on = param.value();
        for (text, value) in [("ON", true), ("OFF", false)] {
            let selected = on == value;
            let response = choice(ui, selected, text, hover, 60.0);
            response.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, format!("{}: {text}", param.name())));
            if response.clicked() && !selected {
                set(setter, param, value);
            }
        }
    });
}

/// A whole number, such as a note, between a − and a + button. `steps` says what each does, for
/// their hover texts, and `active` whether the parameter does anything now: it still steps when it
/// doesn't. Call it in a `ui.horizontal`, after the name.
pub fn stepper(ui: &mut Ui, setter: &ParamSetter, theme: &Theme, param: &IntParam, hover: &str, steps: [&str; 2], active: bool) {
    let value = param.value();
    let button = |ui: &mut Ui, text: &str, to: i32, step: &str| {
        let response = ui.add_sized(STEP_BUTTON, Button::new(text)).on_hover_text(step);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{}: {param}. {step}", param.name())));
        if response.clicked() && to != value {
            set(setter, param, to);
        }
    };
    button(ui, "−", param.previous_step(value, false), steps[0]);
    let shown = RichText::new(param.to_string()).size(15.0).color(if active { theme.accent } else { theme.dim });
    ui.add_sized([48.0, STEP_BUTTON.y], Label::new(shown)).on_hover_text(hover);
    button(ui, "+", param.next_step(value, false), steps[1]);
}

/// Knobs side by side in equal cells across `area`, each at the top of its cell.
pub fn knob_row<P: Param, const N: usize>(
    ui: &mut Ui,
    setter: &ParamSetter,
    theme: &Theme,
    area: Rect,
    knobs: [Knob<P>; N],
) -> [Response; N] {
    let width = area.width() / N as f32;
    let mut left = area.left();
    knobs.map(|knob| {
        let cell = Rect::from_min_size(Pos2::new(left, area.top()), Vec2::new(width, area.height()));
        left += width;
        knob.show(ui, setter, theme, cell)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::headless::Headless;
    use crate::BLUE;
    use egui::{Key, Modifiers};

    #[derive(Enum, PartialEq, Clone, Copy, Debug)]
    enum Law {
        Balance,
        #[name = "Constant power"]
        Power,
    }

    #[test]
    fn choices_are_named_after_the_enum_and_the_keyboard_picks_one() {
        let param = EnumParam::new("Pan law", Law::Balance);
        let mut window = Headless::new(300.0, 40.0);
        let gui = window.gui();
        let mut draw = |ui: &mut Ui| {
            ui.horizontal(|ui| choices(ui, &gui.param_setter(), &param, &[(Law::Balance, "One"), (Law::Power, "The other")]));
        };
        window.frame(vec![], &mut draw);
        assert_eq!(window.tab_through(&mut draw), ["Balance", "Constant power"]);
        // Tab has come round to the first, which is already chosen.
        window.press(Key::Space, Modifiers::NONE, &mut draw);
        assert!(window.take_gestures().is_empty(), "the current choice was set again");
        window.press(Key::Tab, Modifiers::NONE, &mut draw);
        window.press(Key::Space, Modifiers::NONE, &mut draw);
        assert_eq!(param.value(), Law::Power);
    }

    #[test]
    fn an_on_off_pair_says_what_it_switches() {
        let param = BoolParam::new("Normalize", true);
        let mut window = Headless::new(300.0, 40.0);
        let gui = window.gui();
        let mut draw = |ui: &mut Ui| on_off(ui, &gui.param_setter(), &param, "Scales the response");
        window.frame(vec![], &mut draw);
        assert_eq!(window.tab_through(&mut draw), ["Normalize: ON", "Normalize: OFF"]);
        window.press(Key::Tab, Modifiers::NONE, &mut draw);
        window.press(Key::Space, Modifiers::NONE, &mut draw);
        assert!(!param.value());
    }

    #[test]
    fn a_stepper_moves_by_one_and_stops_at_the_ends_of_the_range() {
        let param = IntParam::new("Key", 10, IntRange::Linear { min: 0, max: 11 });
        let mut window = Headless::new(300.0, 40.0);
        let gui = window.gui();
        let theme = Theme::new(BLUE);
        let mut draw = |ui: &mut Ui| {
            ui.horizontal(|ui| {
                stepper(ui, &gui.param_setter(), &theme, &param, "The song's key", ["A semitone lower", "A semitone higher"], true)
            });
        };
        window.frame(vec![], &mut draw);
        let names = window.tab_through(&mut draw);
        assert_eq!(names, ["Key: 10. A semitone lower", "Key: 10. A semitone higher"]);
        window.press(Key::Tab, Modifiers::NONE, &mut draw);
        for expected in [11, 11] {
            window.press(Key::Space, Modifiers::NONE, &mut draw);
            assert_eq!(param.value(), expected);
        }
        window.press(Key::Tab, Modifiers::NONE, &mut draw);
        window.press(Key::Space, Modifiers::NONE, &mut draw);
        assert_eq!(param.value(), 10);
    }

    #[test]
    fn a_row_of_knobs_shares_its_width_and_tab_goes_along_it() {
        let params = ["Low", "Mid", "High"].map(|name| FloatParam::new(name, 0.5, FloatRange::Linear { min: 0.0, max: 1.0 }));
        let mut window = Headless::new(300.0, 100.0);
        let gui = window.gui();
        let theme = Theme::new(BLUE);
        let area = Rect::from_min_size(Pos2::new(0.0, 10.0), Vec2::new(300.0, 80.0));
        let mut centres = [0.0; 3];
        let mut draw = |ui: &mut Ui| {
            let row = params.each_ref().map(|param| Knob::new(param, param.name()));
            centres = knob_row(ui, &gui.param_setter(), &theme, area, row).map(|response| response.rect.center().x.round());
        };
        window.frame(vec![], &mut draw);
        let names = window.tab_through(&mut draw);
        assert!(names.iter().zip(["Low: ", "Mid: ", "High: "]).all(|(name, start)| name.starts_with(start)), "{names:?}");
        assert_eq!(centres, [50.0, 150.0, 250.0]);
    }
}
