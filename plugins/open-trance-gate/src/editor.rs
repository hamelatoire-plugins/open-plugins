//! The window: the gate over one bar of the song, what the slicer plays in each eighth, and the controls.

use crate::gate::{Gate, Pattern};
use crate::slicer::{Order, SLICE_BEATS};
use crate::view::{Seen, Shared};
use crate::TranceGateParams;
use egui::{Align2, Button, Color32, FontId, Painter, Pos2, Rect, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo};
use look::{
    at_right, choice, fill_to, focus_outline, header, legend, mix, panel, panel_title, set, title, Axis, InOutMeters, Knob, Plot, Theme,
};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::Arc;

/// The family's look, in the plugin's own accent (ADR 0018 at the root). An eighth played again is in the
/// colour for below a knob's origin.
const THEME: Theme = Theme::new(Color32::from_rgb(150, 140, 240));

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(760.0, 490.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(660.0, 410.0);
const PATTERNS_HEIGHT: f32 = 54.0;
const CONTROLS_HEIGHT: f32 = 118.0;
const METERS_WIDTH: f32 = 116.0;
const GAP: f32 = 8.0;
const FALL_DB_PER_SECOND: f32 = 30.0;
/// The points of the gain's curve over a bar.
const CURVE_STEPS: usize = 2_048;
/// How much of an opening and of a closing the edge's graph shows, in ms.
const EDGE_MS: f32 = 60.0;

const PATTERNS: [(Pattern, &str); 6] = [
    (Pattern::Straight, "Eighth notes"),
    (Pattern::Dotted, "Notes of three sixteenths, across the beat"),
    (Pattern::Triplet, "Three notes a beat"),
    (Pattern::Swing, "Eighth notes, with every second one late"),
    (Pattern::Offbeat, "Closed on the beat, open after it"),
    (Pattern::Gallop, "An eighth, then two sixteenths"),
];
const ORDERS: [(Order, &str); 5] = [
    (Order::Off, "The bar as you play it"),
    (Order::Repeat, "Each beat's first eighth twice"),
    (Order::Double, "Each odd beat twice"),
    (Order::Shuffle, "The bar's eighths, out of order"),
    (Order::TurnBack, "Half the bar, then back to its start"),
];

pub type Editor = EguiEditor<TranceGateEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<TranceGateParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        TranceGateEditor::new(params, shared),
    )
}

pub struct TranceGateEditor {
    params: Arc<TranceGateParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    levels: InOutMeters,
}

impl NiceEguiApp for TranceGateEditor {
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

impl TranceGateEditor {
    fn new(params: Arc<TranceGateParams>, shared: Arc<Shared>) -> Self {
        Self { params, shared, gui: None, levels: InOutMeters::default() }
    }

    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut Ui) {
        let Some(gui) = self.gui.clone() else {
            return;
        };
        let (params, shared) = (self.params.clone(), self.shared.clone());
        self.levels.follow(&shared.levels, FALL_DB_PER_SECOND);
        ui.ctx().request_repaint();
        let seen = shared.seen();

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                header(ui, |ui| {
                    title(ui, &THEME, "OPEN TRANCE GATE");
                    at_right(ui, |ui| {
                        let from = if seen.host_tempo { "from the host" } else { "no host tempo" };
                        let text = format!("{:.1} BPM, {from}", seen.tempo_bpm);
                        ui.label(egui::RichText::new(text).size(12.0).color(THEME.label));
                    });
                });
                ui.add_space(8.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let (top, controls) = full.split_top_bottom_at_y(full.bottom() - CONTROLS_HEIGHT);
                let (graph, patterns) = top.with_max_y(top.bottom() - GAP).split_top_bottom_at_y(top.bottom() - GAP - PATTERNS_HEIGHT);
                let (bar, meters) = graph.with_max_y(graph.bottom() - GAP).split_left_right_at_x(graph.right() - METERS_WIDTH);

                draw_bar(ui.painter(), bar.with_max_x(bar.right() - GAP), &params, &seen);
                self.levels.show(ui.painter(), &THEME, meters, -60.0..=6.0, &shared.levels);
                draw_patterns(ui, patterns, &gui.param_setter(), &params);
                draw_controls(ui, controls, &gui.param_setter(), &params, &seen);
            });
        });
    }
}

/// The gate's state, its colour, and what there is to say about it.
fn state(seen: &Seen, params: &TranceGateParams) -> (&'static str, Color32, String) {
    let depth = params.depth.value();
    let slicing = params.slicer.value() != Order::Off;
    if seen.bar_beat.is_none() {
        return ("STOPPED", THEME.label, "The sound passes until the host plays".to_owned());
    }
    match (depth > 0.0, slicing) {
        (false, false) => ("PASSING", THEME.label, "Depth is at 0% and the slicer is off".to_owned()),
        (false, true) => ("SLICING", THEME.negative, "Depth is at 0%, so the gate stays open".to_owned()),
        (true, _) => {
            let floor = 20.0 * (1.0 - depth).log10();
            let to = if floor < -60.0 { "Closed steps are silent".to_owned() } else { format!("Closed steps are {:.1} dB down", -floor) };
            (if slicing { "GATING AND SLICING" } else { "GATING" }, THEME.level, to)
        }
    }
}

/// How many of the pattern's steps start in the bar.
fn steps_in(per_beat: usize, bar_beats: f32) -> usize {
    (bar_beats * per_beat as f32 - 1e-3).ceil().max(1.0) as usize
}

/// The gate's gain over the bar, worked out by the gate itself, coming from a bar like it.
fn gains(pattern: Pattern, depth: f32, edge_ms: f32, bar_beats: f32, tempo_bpm: f32) -> Vec<f32> {
    let seconds = bar_beats * 60.0 / tempo_bpm;
    let mut gate = Gate::new(CURVE_STEPS as f32 / seconds, edge_ms);
    let mut bar = || (0..CURVE_STEPS).map(|i| gate.next(pattern.is_open(bar_at(i, bar_beats)), depth)).collect::<Vec<f32>>();
    bar();
    bar()
}

/// The middle of one of the curve's steps, in beats.
fn bar_at(i: usize, bar_beats: f32) -> f64 {
    (i as f64 + 0.5) / CURVE_STEPS as f64 * bar_beats as f64
}

/// One bar of the song: the pattern's steps, the gate's gain over them, and the slicer's eighths.
fn draw_bar(painter: &Painter, rect: Rect, params: &TranceGateParams, seen: &Seen) {
    panel(painter, rect, THEME.graph);
    let (name, color, detail) = state(seen, params);
    let said = painter.text(rect.min + Vec2::new(12.0, 6.0), Align2::LEFT_TOP, name, FontId::proportional(15.0), color);
    let small = FontId::proportional(12.0);
    let detail = painter.text(Pos2::new(rect.right() - 12.0, rect.top() + 8.0), Align2::RIGHT_TOP, detail, small, THEME.label);

    let (pattern, order) = (params.pattern.value(), params.slicer.value());
    let bar_beats = seen.bar_beats.max(0.25);
    let across = rect.left() + 50.0..=rect.right() - 12.0;
    let slices = Rect::from_x_y_ranges(across.clone(), rect.bottom() - 36.0..=rect.bottom() - 10.0);
    let area = Rect::from_x_y_ranges(across, rect.top() + 36.0..=slices.top() - 24.0);
    let plot = Plot::new(area, Axis::linear(0.0, bar_beats), Axis::linear(0.0, 1.0));
    let playing = seen.bar_beat.is_some();

    let (per_beat, steps) = pattern.steps();
    let now = seen.bar_beat.map(|beat| (beat * per_beat as f32) as usize);
    for step in (0..steps_in(per_beat, bar_beats)).filter(|step| steps[step % steps.len()]) {
        let (from, to) = (step as f32 / per_beat as f32, ((step + 1) as f32 / per_beat as f32).min(bar_beats));
        let lit = if now == Some(step) { 0.34 } else { 0.13 };
        let cell = Rect::from_x_y_ranges(plot.x_of(from)..=plot.x_of(to), area.y_range()).shrink2(Vec2::new(0.5, 0.0));
        painter.rect_filled(cell, 0.0, mix(THEME.graph, THEME.accent, lit));
    }
    plot.y_lines(painter, &THEME, [0.0, 0.5, 1.0], None, |gain| format!("{:.0}%", gain * 100.0));
    for beat in 0..bar_beats.ceil() as u32 {
        let x = plot.x_of(beat as f32);
        painter.vline(x, area.y_range(), Stroke::new(1.0, THEME.grid));
        painter.text(
            Pos2::new(x + 1.0, area.bottom() + 4.0),
            Align2::LEFT_TOP,
            format!("{}", beat + 1),
            FontId::proportional(10.0),
            THEME.dim,
        );
    }

    let gains = gains(pattern, params.depth.value(), params.edge.value(), bar_beats, seen.tempo_bpm.max(1.0));
    let curve: Vec<Pos2> = gains.iter().enumerate().map(|(i, gain)| plot.at(bar_at(i, bar_beats) as f32, *gain)).collect();
    let line = if playing { THEME.accent } else { mix(THEME.graph, THEME.accent, 0.6) };
    fill_to(painter, &curve, area.bottom(), THEME.accent.gamma_multiply(0.12));
    painter.add(egui::Shape::line(curve, Stroke::new(1.8, line)));

    draw_slices(painter, slices, order, seen, bar_beats);
    if order != Order::Off {
        let between = Rect::from_min_max(Pos2::new(said.right(), rect.top()), Pos2::new(detail.left() - 8.0, rect.bottom()));
        legend(painter, &THEME, between, 16.0, [("Eighth played again", THEME.negative)]);
    }

    if let Some(beat) = seen.bar_beat {
        let x = plot.x_of(beat.min(bar_beats));
        painter.vline(x, area.y_range(), Stroke::new(2.0, Color32::WHITE));
        painter.circle(Pos2::new(x, plot.y_of(seen.gain)), 4.5, THEME.accent, Stroke::new(1.5, Color32::WHITE));
    }
}

/// Which of the bar's eighths is heard in each one's place.
fn draw_slices(painter: &Painter, rect: Rect, order: Order, seen: &Seen, bar_beats: f32) {
    let at = Pos2::new(rect.left() - 6.0, rect.center().y);
    painter.text(at, Align2::RIGHT_CENTER, "PLAYS", FontId::proportional(10.0), THEME.dim);
    let slice_beats = SLICE_BEATS as f32;
    let x_of = |beat: f32| rect.left() + (beat / bar_beats).min(1.0) * rect.width();
    let now = seen.bar_beat.map(|beat| (beat / slice_beats) as usize);
    let heard = |place: usize| {
        let missed = seen.bar_beat.is_some() && place < 32 && seen.missed >> place & 1 == 1;
        (if missed { place } else { place - order.back(place) }, missed)
    };
    for place in 0..steps_in((1.0 / SLICE_BEATS) as usize, bar_beats) {
        let cell =
            Rect::from_x_y_ranges(x_of(place as f32 * slice_beats) + 1.0..=x_of((place + 1) as f32 * slice_beats) - 1.0, rect.y_range());
        let (source, missed) = heard(place);
        let again = source != place;
        let (fill, text) = match (order, again) {
            (Order::Off, _) => (THEME.faint, THEME.dim),
            (_, true) => (THEME.lit(THEME.negative), Color32::WHITE),
            (_, false) => (THEME.panel, THEME.text),
        };
        painter.rect_filled(cell, 3.0, fill);
        // The bar may end inside an eighth, which leaves no room for its number.
        if cell.width() > 18.0 {
            // What the order wanted here wasn't heard, so the live sound passes.
            let words = if missed && cell.width() > 30.0 { "live".to_owned() } else { format!("{}", source + 1) };
            painter.text(cell.center(), Align2::CENTER_CENTER, words, FontId::proportional(13.0), text);
        }
        if now == Some(place) {
            painter.rect_stroke(cell, 3.0, Stroke::new(1.5, Color32::WHITE), StrokeKind::Inside);
        }
    }
}

/// A button for each pattern, with its rhythm over a 4/4 bar.
fn draw_patterns(ui: &mut Ui, area: Rect, setter: &ParamSetter, params: &TranceGateParams) {
    let width = (area.width() - 5.0 * GAP) / 6.0;
    let current = params.pattern.value();
    for (i, (pattern, hover)) in PATTERNS.into_iter().enumerate() {
        let rect = Rect::from_min_size(area.min + Vec2::new(i as f32 * (width + GAP), 0.0), Vec2::new(width, area.height()));
        let on = pattern == current;
        let name = Pattern::variants()[pattern.to_index()];
        let fill = if on { THEME.lit(THEME.accent) } else { THEME.panel };
        let response = ui.put(rect, Button::selectable(on, "").fill(fill).corner_radius(6.0));
        response.widget_info(|| WidgetInfo::selected(Role::Button, true, on, format!("Pattern: {name}")));
        focus_outline(ui, &response, rect, 6.0);
        let [text, open, closed] =
            if on { [Color32::WHITE, Color32::WHITE, mix(fill, Color32::WHITE, 0.25)] } else { [THEME.text, THEME.accent, THEME.grid] };
        let painter = ui.painter();
        painter.text(rect.center_top() + Vec2::new(0.0, 9.0), Align2::CENTER_TOP, name, FontId::proportional(14.0), text);
        let (per_beat, steps) = pattern.steps();
        let row = Rect::from_x_y_ranges(rect.left() + 10.0..=rect.right() - 10.0, rect.bottom() - 18.0..=rect.bottom() - 9.0);
        let step_width = row.width() / (4 * per_beat) as f32;
        painter.hline(row.x_range(), row.bottom() - 0.5, Stroke::new(1.0, closed));
        // One bar for each run of open steps, so two in a row read as one longer note.
        let is_open = |step: usize| step < 4 * per_beat && steps[step % steps.len()];
        let mut step = 0;
        while step < 4 * per_beat {
            let start = step;
            while is_open(step) {
                step += 1;
            }
            if step > start {
                let x = |step: usize| row.left() + step as f32 * step_width;
                painter.rect_filled(Rect::from_x_y_ranges(x(start)..=x(step) - 0.75, row.y_range()), 0.0, open);
            }
            step += 1;
        }
        if response.on_hover_text(hover).clicked() && !on {
            set(setter, &params.pattern, pattern);
        }
    }
}

fn draw_controls(ui: &mut Ui, area: Rect, setter: &ParamSetter, params: &TranceGateParams, seen: &Seen) {
    let (slicer, gate) = area.split_left_right_at_fraction(0.44);
    let slicer = slicer.with_max_x(slicer.right() - GAP);
    panel(ui.painter(), slicer, THEME.panel);
    panel_title(ui.painter(), &THEME, slicer, "SLICER, BEFORE THE GATE");
    let current = params.slicer.value();
    let rows = slicer.shrink2(Vec2::new(12.0, 0.0)).with_min_y(slicer.top() + 32.0);
    let width = (rows.width() - 2.0 * 4.0) / 3.0;
    for (i, (order, hover)) in ORDERS.into_iter().enumerate() {
        let at = rows.min + Vec2::new((i % 3) as f32 * (width + 4.0), (i / 3) as f32 * 28.0);
        let mut child =
            ui.new_child(egui::UiBuilder::new().id_salt(("order", i)).max_rect(Rect::from_min_size(at, Vec2::new(width, 22.0))));
        let name = Order::variants()[order.to_index()];
        let response = choice(&mut child, order == current, name, hover, width);
        response.widget_info(|| WidgetInfo::selected(Role::Button, true, order == current, format!("Slicer: {name}")));
        if response.clicked() && order != current {
            set(setter, &params.slicer, order);
        }
    }

    let missed = seen.bar_beat.is_some() && seen.missed != 0;
    let does = ORDERS.iter().find(|(order, _)| *order == current).map_or("", |(_, does)| does);
    let words = if missed { "Live: the earlier eighth wasn't heard" } else { does };
    let at = Pos2::new(rows.left(), slicer.bottom() - 10.0);
    ui.painter().text(at, Align2::LEFT_BOTTOM, words, FontId::proportional(12.0), if missed { THEME.warn } else { THEME.label });

    panel(ui.painter(), gate, THEME.panel);
    panel_title(ui.painter(), &THEME, gate, "GATE");
    let knobs = gate.with_min_y(gate.top() + 30.0);
    let cell = |i: f32| Rect::from_min_size(knobs.min + Vec2::new(12.0 + i * 74.0, 0.0), Vec2::new(74.0, knobs.height()));
    let depth = params.depth.value();
    Knob::new(&params.depth, "DEPTH").hover("How far the closed steps drop. 100% is silent").show(ui, setter, &THEME, cell(0.0));
    let hover = "How softly the gate opens and closes";
    Knob::new(&params.edge, "EDGE").hover(hover).active(depth > 0.0).show(ui, setter, &THEME, cell(1.0));
    let edge = Rect::from_min_max(Pos2::new(cell(2.0).left() + 8.0, gate.top() + 8.0), gate.max - Vec2::splat(8.0));
    draw_edge(ui.painter(), edge, depth, params.edge.value());
}

/// The gate opening and then closing, close enough to see its edge.
fn draw_edge(painter: &Painter, rect: Rect, depth: f32, edge_ms: f32) {
    panel(painter, rect, THEME.graph);
    let halves = rect.with_max_y(rect.bottom() - 18.0).shrink2(Vec2::new(10.0, 0.0)).with_min_y(rect.top() + 26.0);
    // Ten points a ms, which is far finer than the shortest edge.
    let rate = 10_000.0;
    let (left, right) = halves.split_left_right_at_fraction(0.5);
    for (half, open, name) in
        [(left.with_max_x(left.right() - 6.0), true, "OPENS"), (right.with_min_x(right.left() + 6.0), false, "CLOSES")]
    {
        let plot = Plot::new(half, Axis::linear(0.0, EDGE_MS), Axis::linear(0.0, 1.0));
        painter.text(half.left_top() - Vec2::new(0.0, 8.0), Align2::LEFT_BOTTOM, name, FontId::proportional(10.0), THEME.label);
        painter.hline(half.x_range(), half.bottom(), Stroke::new(1.0, THEME.grid));
        for (ms, align) in [(0.0, Align2::LEFT_TOP), (20.0, Align2::CENTER_TOP), (40.0, Align2::CENTER_TOP)] {
            painter.vline(plot.x_of(ms), half.y_range(), Stroke::new(1.0, THEME.faint));
            painter.text(Pos2::new(plot.x_of(ms), half.bottom() + 3.0), align, format!("{ms:.0}"), FontId::proportional(10.0), THEME.dim);
        }
        let end = Pos2::new(half.right(), half.bottom() + 3.0);
        painter.text(end, Align2::RIGHT_TOP, "ms", FontId::proportional(10.0), THEME.dim);
        let mut gate = Gate::new(rate, 0.01);
        (0..200).for_each(|_| {
            gate.next(!open, depth);
        });
        gate.set_edge(rate, edge_ms);
        let line: Vec<Pos2> = std::iter::once(plot.at(0.0, gate.gain()))
            .chain((1..=600).map(|i| (i as f32 / 10.0, gate.next(open, depth))).map(|(ms, gain)| plot.at(ms, gain)))
            .collect();
        fill_to(painter, &line, half.bottom(), THEME.accent.gamma_multiply(0.12));
        painter.add(egui::Shape::line(line, Stroke::new(1.8, THEME.accent)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{set, Host};
    use look::headless::Headless;

    /// At 120 BPM and 48 kHz.
    const BEAT: f32 = 24_000.0;

    #[test]
    fn the_curve_is_the_gain_the_gate_plays() {
        let mut host = Host::new(480);
        host.depth(0.8);
        set(&host.plugin.params.pattern, Pattern::Swing);
        host.play(&vec![1.0; 4 * BEAT as usize]);
        let played = host.play(&vec![1.0; 4 * BEAT as usize]);
        let edge = host.plugin.params.edge.value();
        for (i, gain) in gains(Pattern::Swing, 0.8, edge, 4.0, 120.0).into_iter().enumerate() {
            let sample = (bar_at(i, 4.0) * BEAT as f64) as usize;
            // One of the curve's points is about 1 ms, a third of the edge.
            let near = &played[sample.saturating_sub(60)..(sample + 60).min(played.len())];
            let (low, high) = near.iter().fold((1.0f32, 0.0f32), |(low, high), &x| (low.min(x), high.max(x)));
            assert!(gain > low - 0.05 && gain < high + 0.05, "{gain} at sample {sample}, not {low} to {high}");
        }
    }

    /// Also draws the README's picture.
    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        struct Case {
            name: &'static str,
            pattern: Pattern,
            order: Order,
            depth: f32,
            edge: f32,
            /// Where playback starts, and how long it plays, in beats.
            from: f64,
            beats: f32,
            signature: (i32, i32),
            says: &'static str,
        }
        let usual = Case {
            name: "",
            pattern: Pattern::Gallop,
            order: Order::Shuffle,
            depth: 1.0,
            edge: 6.0,
            from: 0.0,
            beats: 6.6,
            signature: (4, 4),
            says: "GATING AND SLICING",
        };
        let cases = [
            Case { name: "-defaults", pattern: Pattern::Straight, order: Order::Off, edge: 3.0, says: "GATING", ..usual },
            Case { name: "-stopped", beats: 0.0, says: "STOPPED", ..usual },
            Case { name: "-passing", order: Order::Off, depth: 0.0, says: "PASSING", ..usual },
            Case { name: "-slicing", order: Order::Repeat, depth: 0.0, says: "SLICING", ..usual },
            Case { name: "-soft", pattern: Pattern::Dotted, order: Order::Double, depth: 0.7, edge: 20.0, ..usual },
            Case { name: "-missed", pattern: Pattern::Offbeat, order: Order::TurnBack, from: 2.0, beats: 1.9, ..usual },
            Case { name: "-seven-eight", pattern: Pattern::Triplet, signature: (7, 8), beats: 5.2, ..usual },
            Case { name: "-long-bar", pattern: Pattern::Swing, signature: (9, 4), beats: 13.0, ..usual },
            usual,
        ];
        let controls = [
            "Pattern: Straight",
            "Pattern: Dotted",
            "Pattern: Triplet",
            "Pattern: Swing",
            "Pattern: Offbeat",
            "Pattern: Gallop",
            "Slicer: Off",
            "Slicer: Repeat",
            "Slicer: Double",
            "Slicer: Shuffle",
            "Slicer: Turn back",
            "DEPTH: ",
            "EDGE: ",
        ];
        // At the same time, since drawing takes a while.
        std::thread::scope(|scope| {
            for (size, suffix) in [(WINDOW_SIZE, ""), (MIN_SIZE, "-smallest")] {
                for case in &cases {
                    scope.spawn(move || {
                        let mut host = Host::new(480);
                        let (params, shared) = (host.plugin.params.clone(), host.plugin.shared.clone());
                        set(&params.pattern, case.pattern);
                        set(&params.slicer, case.order);
                        set(&params.edge, case.edge);
                        host.depth(case.depth);
                        (host.beat, host.signature) = (case.from, Some(case.signature));
                        host.play(&vec![0.3; (case.beats * BEAT) as usize]);
                        assert_eq!(state(&shared.seen(), &params).0, case.says, "{}", case.name);
                        let mut editor = TranceGateEditor::new(params, shared.clone());
                        let mut window = Headless::new(size.width, size.height);
                        THEME.apply(window.ctx());
                        editor.gui = Some(window.gui());
                        for _ in 0..2 {
                            // As if no time had passed, so a slow machine draws the same picture.
                            editor.levels = InOutMeters::default();
                            shared.levels.store([0.45, 0.4], [0.36, 0.33]);
                            window.frame(vec![], |ui| editor.draw(ui));
                        }
                        window.picture(&format!("trance-gate{}{suffix}", case.name));
                        if size.width > MIN_SIZE.width {
                            return;
                        }
                        let names = window.tab_through(|ui| editor.draw(ui));
                        for control in controls {
                            assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
                        }
                    });
                }
            }
        });
    }
}
