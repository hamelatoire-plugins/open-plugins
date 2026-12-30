//! The window: how the tail of one hit climbs and what climbs, over every control. Both graphs are drawn from
//! the engine's own functions, and the marks at the right of the first are what's playing now.

use crate::shimmer::{round_db, rounds, send_db, wet_db, Settings};
use crate::{Interval, Shared, ShimmerParams};
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2};
use look::{choice, fill_to, header, mix, panel, panel_title, set, title, Axis, Falling, HzLabels, InOutMeters, Knob, Plot, Theme};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::atomic::Ordering;
use std::sync::Arc;

/// The family's look, in the plugin's own accent (ADR 0018 at the root).
const THEME: Theme = Theme::new(Color32::from_rgb(200, 140, 245));
/// What the rounds' colour goes towards as they climb.
const SKY: Color32 = Color32::from_rgb(130, 235, 245);

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(820.0, 480.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(740.0, 400.0);
const CONTROLS_HEIGHT: f32 = 120.0;
const METERS_WIDTH: f32 = 116.0;
const GAP: f32 = 8.0;

/// The tail's graph, from its loudest to silence, in dB.
const TAIL_FLOOR_DB: f32 = -60.0;
/// More rounds than this are only more of the same.
const DRAWN_ROUNDS: usize = 4;
const TONE_DB: (f32, f32) = (-36.0, 6.0);
const FALL_DB_PER_SECOND: f32 = 30.0;

pub type Editor = EguiEditor<ShimmerEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<ShimmerParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        ShimmerEditor::new(params, shared),
    )
}

pub struct ShimmerEditor {
    params: Arc<ShimmerParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    levels: InOutMeters,
    wet: Falling,
    shimmer: Falling,
}

impl NiceEguiApp for ShimmerEditor {
    fn build(
        &mut self,
        ctx: egui::Context,
        gui: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        THEME.apply(&ctx);
        self.gui = Some(gui);
        Ok(())
    }

    fn editor_closed(&mut self) {
        self.gui = None;
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut nice_plug_egui::Frame) {
        self.draw(ui);
    }
}

impl ShimmerEditor {
    fn new(params: Arc<ShimmerParams>, shared: Arc<Shared>) -> Self {
        Self { params, shared, gui: None, levels: InOutMeters::default(), wet: Falling::default(), shimmer: Falling::default() }
    }

    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut Ui) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        let (params, shared) = (&*self.params, &*self.shared);
        let fall = self.levels.follow(&shared.levels, FALL_DB_PER_SECOND) * FALL_DB_PER_SECOND;
        self.wet.follow(&shared.wet, fall);
        self.shimmer.follow(&shared.shimmer, fall);
        let (levels, now) = (&self.levels, (self.wet.0, self.shimmer.0));
        ui.ctx().request_repaint();

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                header(ui, |ui| title(ui, &THEME, "OPEN SHIMMER REVERB"));
                ui.add_space(8.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let (top, controls) = full.split_top_bottom_at_y(full.bottom() - CONTROLS_HEIGHT);
                let (graphs, meters) = top.with_max_y(top.bottom() - GAP).split_left_right_at_x(top.right() - METERS_WIDTH);
                let (climb, tone) = graphs.with_max_x(graphs.right() - GAP).split_left_right_at_fraction(0.58);

                let settings = params.settings();
                let sample_rate = shared.sample_rate.load(Ordering::Relaxed).max(8_000.0);
                draw_climb(ui.painter(), climb, &settings, params.interval.value(), sample_rate, now);
                draw_tone(ui.painter(), tone.with_min_x(tone.left() + GAP), &settings, sample_rate);
                panel(ui.painter(), meters, THEME.panel);
                let bars = Rect::from_min_max(meters.min + Vec2::new(6.0, 30.0), meters.max - Vec2::new(6.0, 28.0));
                levels.show(ui.painter(), &THEME, bars, -60.0..=6.0, &shared.levels);
                draw_controls(ui, controls, &gui.param_setter(), params);
            });
        });
    }
}

/// Each round's colour: the reverb's is the accent, and they get lighter and bluer as they climb.
fn round_color(round: usize) -> Color32 {
    let t = if round == 0 { 0.0 } else { 0.25 + 0.75 * round as f32 / DRAWN_ROUNDS as f32 };
    mix(THEME.accent, SKY, t)
}

/// The names of what's drawn, each after its colour, from `left` along a graph's title line. One that
/// wouldn't fit before `right` is left out.
fn legend(painter: &Painter, rect: Rect, mut left: f32, right: f32, names: impl Iterator<Item = (String, Color32)>) {
    for (name, color) in names {
        let text = painter.layout_no_wrap(name, FontId::proportional(12.0), THEME.label);
        let width = text.size().x;
        if left + 10.0 + width > right {
            break;
        }
        painter.circle_filled(Pos2::new(left + 3.0, rect.top() + 15.0), 3.5, color);
        painter.galley(Pos2::new(left + 10.0, rect.top() + 8.0), text, THEME.label);
        left += width + 22.0;
    }
}

/// The part of a curve that's over a graph's floor, which is at `floor` down the screen.
fn line_over(painter: &Painter, mut line: Vec<Pos2>, floor: f32, color: Color32) {
    let over = |p: &Pos2| p.y < floor;
    let (Some(first), Some(last)) = (line.iter().position(over), line.iter().rposition(over)) else {
        return;
    };
    line.truncate(last + 2);
    painter.add(Shape::line(line.split_off(first.saturating_sub(1)), Stroke::new(2.0, color)));
}

/// The reverb after a hit, in dB against time, and the rounds of the shimmer that rise out of it.
fn draw_climb(painter: &Painter, rect: Rect, s: &Settings, interval: Interval, sample_rate: f32, now: (f32, f32)) {
    panel(painter, rect, THEME.graph);
    panel_title(painter, &THEME, rect, "TAIL");
    let inner = Rect::from_min_max(rect.min + Vec2::new(34.0, 34.0), rect.max - Vec2::new(24.0, 22.0));
    let seconds = 1.25 * s.decay_s;
    let plot = Plot::new(inner, Axis::linear(0.0, seconds), Axis::linear(TAIL_FLOOR_DB, 0.0));
    plot.y_lines(painter, &THEME, [0.0, -12.0, -24.0, -36.0, -48.0, -60.0], Some(-60.0), |db| format!("{db:.0}"));
    for k in 0..=5 {
        let t = s.decay_s * k as f32 / 4.0;
        painter.vline(plot.x_of(t), inner.y_range(), Stroke::new(1.0, THEME.faint));
        let align = if k == 5 { Align2::RIGHT_TOP } else { Align2::CENTER_TOP };
        let text = if k == 0 { "0 s".to_owned() } else { format!("{}", (t * 100.0).round() / 100.0) };
        painter.text(Pos2::new(plot.x_of(t), inner.bottom() + 5.0), align, text, FontId::proportional(10.0), THEME.dim);
    }

    let shown = if s.shimmer > 0.0 { rounds(s, sample_rate).min(DRAWN_ROUNDS) } else { 0 };
    for round in 0..=shown {
        let line = plot.curve(160, |t| round_db(s, round, t));
        let color = round_color(round);
        fill_to(painter, &line, inner.bottom(), color.gamma_multiply(if round == 0 { 0.14 } else { 0.07 }));
        line_over(painter, line, inner.bottom(), color);
    }

    // What's playing now.
    for (db, color) in [(now.0, round_color(0)), (now.1, round_color(1))] {
        if db > TAIL_FLOOR_DB {
            let (x, y) = (inner.right() + 5.0, plot.y_of(db));
            let mark = vec![Pos2::new(x, y), Pos2::new(x + 9.0, y - 5.0), Pos2::new(x + 9.0, y + 5.0)];
            painter.add(Shape::convex_polygon(mark, color, Stroke::NONE));
        }
    }

    let semitones = 12.0 * interval.ratio().log2();
    let names = (0..=shown).map(|round| match round {
        0 => ("reverb".to_owned(), round_color(0)),
        1 => (format!("+{semitones:.0} semitones"), round_color(1)),
        _ => (format!("+{:.0}", semitones * round as f32), round_color(round)),
    });
    legend(painter, rect, rect.left() + 52.0, rect.right() - 8.0, names);
}

/// What the cuts leave of the reverb, and the part of it that goes up again.
fn draw_tone(painter: &Painter, rect: Rect, s: &Settings, sample_rate: f32) {
    panel(painter, rect, THEME.graph);
    panel_title(painter, &THEME, rect, "TONE");
    let inner = Rect::from_min_max(rect.min + Vec2::new(34.0, 34.0), rect.max - Vec2::new(12.0, 26.0));
    let plot = Plot::new(inner, Axis::log(20.0, 20_000.0), Axis::linear(TONE_DB.0, TONE_DB.1));
    plot.y_lines(painter, &THEME, [0.0, -12.0, -24.0, -36.0], Some(0.0), |db| format!("{db:.0}"));
    plot.hz_lines(painter, &THEME, HzLabels::Decades);
    let curve = |db: &dyn Fn(f32) -> f32, color: Color32, fill: f32| {
        let line = plot.curve(200, db);
        fill_to(painter, &line, inner.bottom(), color.gamma_multiply(fill));
        line_over(painter, line, inner.bottom(), color);
    };
    curve(&|hz| wet_db(s, hz, sample_rate), round_color(0), 0.10);
    let mut names = vec![("reverb".to_owned(), round_color(0))];
    if s.shimmer > 0.0 {
        curve(&|hz| send_db(s, hz, sample_rate), round_color(1), 0.16);
        names.push(("goes up again".to_owned(), round_color(1)));
    }
    legend(painter, rect, rect.left() + 56.0, rect.right() - 8.0, names.into_iter());
}

fn draw_controls(ui: &mut Ui, area: Rect, setter: &ParamSetter, params: &ShimmerParams) {
    // The interval's choices are as wide as one and a half knobs.
    let cell = (area.width() - 2.0 * GAP) / 7.5;
    let mut left = area.left();
    let mut section = |cells: f32, name: &str| {
        let rect = Rect::from_min_size(Pos2::new(left, area.top()), Vec2::new(cells * cell, area.height()));
        left = rect.right() + GAP;
        panel(ui.painter(), rect, THEME.panel);
        panel_title(ui.painter(), &THEME, rect, name);
        rect
    };
    let (shimmer, reverb, output) = (section(2.5, "SHIMMER"), section(3.0, "REVERB"), section(2.0, "OUTPUT"));
    let mut knob = |section: Rect, i: usize, knob: Knob<FloatParam>| {
        let at = Rect::from_min_size(section.min + Vec2::new(i as f32 * cell, 30.0), Vec2::new(cell, area.height() - 30.0));
        knob.show(ui, setter, &THEME, at);
    };
    let hover = "How much of the tail goes round again, pitched up. At 0% it's a plain reverb";
    knob(shimmer, 0, Knob::new(&params.shimmer, "SHIMMER").hover(hover));
    knob(reverb, 0, Knob::new(&params.decay, "DECAY").hover("How long the tail takes to fall by 60 dB"));
    knob(reverb, 1, Knob::new(&params.low_cut, "LOW CUT").hover("Keeps lows out of the reverb, 12 dB per octave"));
    knob(reverb, 2, Knob::new(&params.high_cut, "HIGH CUT").hover("Takes highs out of the reverb, 12 dB per octave"));
    knob(output, 0, Knob::new(&params.mix, "MIX").hover("The reverb against the dry sound. At 50% both are at full level"));
    knob(output, 1, Knob::new(&params.output, "OUTPUT").hover("The level after the mix").from_zero());

    let column = Rect::from_min_max(shimmer.min + Vec2::new(cell, 26.0), shimmer.max - Vec2::new(12.0, 0.0));
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt("interval").max_rect(column));
    child.spacing_mut().item_spacing.y = 6.0;
    if params.shimmer.value() == 0.0 {
        // It does nothing now, but can still be set.
        child.set_opacity(0.6);
    }
    let current = params.interval.value();
    for (interval, name, hover) in [
        (Interval::Octave, "Octave", "Each round goes up 12 semitones"),
        (Interval::OctaveAndFifth, "Octave + fifth", "Each round goes up 19 semitones"),
        (Interval::TwoOctaves, "Two octaves", "Each round goes up 24 semitones"),
    ] {
        if choice(&mut child, current == interval, name, hover, column.width()).clicked() && current != interval {
            set(setter, &params.interval, interval);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use look::headless::Headless;

    /// Also draws the README's picture, with a sound playing.
    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, picture, settings) in [
            (MIN_SIZE, "shimmer-reverb-smallest", None),
            (WINDOW_SIZE, "shimmer-reverb", None),
            (MIN_SIZE, "shimmer-reverb-most-smallest", Some((0.9, 20.0, Interval::OctaveAndFifth))),
            (WINDOW_SIZE, "shimmer-reverb-none", Some((0.0, 0.2, Interval::TwoOctaves))),
        ] {
            let plugin = crate::OpenShimmerReverb::default();
            let (params, shared) = (plugin.params.clone(), plugin.shared.clone());
            shared.sample_rate.store(48_000.0, Ordering::Relaxed);
            let mut editor = ShimmerEditor::new(params.clone(), shared);
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            let gui = window.gui();
            if let Some((shimmer, decay, interval)) = settings {
                let setter = gui.param_setter();
                setter.set_parameter(&params.shimmer, shimmer);
                setter.set_parameter(&params.decay, decay);
                setter.set_parameter(&params.interval, interval);
            }
            editor.gui = Some(gui);
            for _ in 0..2 {
                editor.shared.levels.store([0.3, 0.24], [0.42, 0.5]);
                editor.shared.wet.store(0.3);
                editor.shared.shimmer.store(0.27 * params.shimmer.value());
                // As if no time had passed, so a slow machine draws the same picture.
                editor.levels = InOutMeters::default();
                window.frame(vec![], |ui| editor.draw(ui));
            }
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            let knobs = ["SHIMMER: ", "DECAY: ", "LOW CUT: ", "HIGH CUT: ", "MIX: ", "OUTPUT: "];
            for control in knobs.into_iter().chain(["Octave", "Octave + fifth", "Two octaves"]) {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }
}
