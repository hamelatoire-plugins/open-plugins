use crate::dsp::RANGE_MIN_DB;
use crate::presets::{current, KEPT, PRESETS};
use crate::{Column, GateParams, Mains, Mode, Shared, COLUMNS_PER_SECOND, HISTORY_COLUMNS};
use egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};
use look::{at_right, choice, header, panel, set, title, together, toggle, Knob, Theme, BLUE};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use update_notice::{Product, Updates};
use user_presets::{Factory, PresetMenu};

/// The family's look, in the family's blue (ADR 0018 at the root).
const THEME: Theme = Theme::new(BLUE);
const INPUT: Color32 = Color32::from_rgb(92, 104, 120);
const ENVELOPE: Color32 = Color32::from_rgb(255, 196, 70);
const THRESHOLD: Color32 = Color32::from_rgb(235, 120, 90);

/// The waveform's dB scale runs from this at the centre line to 0 dBFS at the edges.
const WAVE_FLOOR_DB: f32 = -60.0;
/// The gain envelope's scale runs from 0 dB at the top to this at the bottom.
const GAIN_FLOOR_DB: f32 = -60.0;
/// How many seconds the display shows across its width.
const SPAN_SECONDS: f32 = 5.0;
const SIDE_WIDTH: f32 = 150.0;

/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-gate", name: "OpenGate", version: env!("CARGO_PKG_VERSION") };
const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(1000.0, 560.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(800.0, 480.0);

pub type Editor = EguiEditor<GateEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<GateParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        GateEditor::new(params, shared),
    )
}

pub struct GateEditor {
    params: Arc<GateParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    /// A copy of the history, oldest first.
    columns: Vec<Column>,
    written: u64,
    paused: bool,
    /// The preset menu, with the user presets (ADR 0015).
    presets: PresetMenu,
    /// The opt-in update notice (ADR 0017).
    updates: Updates,
}

impl GateEditor {
    fn take_history(&mut self) {
        if self.paused {
            return;
        }
        let Ok(history) = self.shared.history.lock() else {
            return;
        };
        if history.written == self.written {
            return;
        }
        self.written = history.written;
        let (newer, older) = history.columns.split_at(history.next);
        self.columns[..older.len()].copy_from_slice(older);
        self.columns[older.len()..].copy_from_slice(newer);
    }
}

impl NiceEguiApp for GateEditor {
    fn build(
        &mut self,
        ctx: egui::Context,
        gui: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        THEME.apply(&ctx);
        self.gui = Some(gui);
        self.presets.refresh();
        self.updates.start();
        Ok(())
    }

    fn editor_closed(&mut self) {
        self.gui = None;
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut nice_plug_egui::Frame) {
        self.draw(ui);
    }
}

impl GateEditor {
    fn new(params: Arc<GateParams>, shared: Arc<Shared>) -> Self {
        Self {
            presets: PresetMenu::new(crate::GatePlugin::NAME, crate::GatePlugin::CLAP_ID, &KEPT, params.user_preset.clone()),
            params,
            shared,
            gui: None,
            columns: vec![Column::default(); HISTORY_COLUMNS],
            written: 0,
            paused: false,
            updates: Updates::new(PRODUCT),
        }
    }

    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let Some(gui) = self.gui.clone() else {
            return;
        };
        let setter = &gui.param_setter();
        ui.ctx().request_repaint();
        self.take_history();
        let params = self.params.clone();
        let params = &*params;

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                let advanced = params.advanced_view.load(Ordering::Relaxed);
                if top_bar(ui, &gui, params, &mut self.paused, &mut self.presets, advanced) {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| switches(ui, setter, params));
                }
                ui.add_space(6.0);
                let expander = params.mode.value() == Mode::Expander;
                if advanced {
                    knob_row(
                        ui,
                        setter,
                        &[
                            (&params.threshold, "THRESHOLD", true),
                            (&params.hysteresis, "HYSTERESIS", !expander),
                            (&params.range, "RANGE", true),
                            (&params.ratio, "RATIO", expander),
                            (&params.lookahead, "LOOKAHEAD", true),
                        ],
                    );
                    ui.add_space(6.0);
                    knob_row(
                        ui,
                        setter,
                        &[
                            (&params.attack, "ATTACK", true),
                            (&params.hold, "HOLD", true),
                            (&params.release, "RELEASE", true),
                            (&params.sc_hpf, "SC HPF", true),
                            (&params.sc_lpf, "SC LPF", true),
                            (&params.link, "LINK", true),
                        ],
                    );
                } else {
                    // One row of knobs, so the waveform gets the other row's height.
                    knob_row(
                        ui,
                        setter,
                        &[
                            (&params.threshold, "THRESHOLD", true),
                            (&params.range, "RANGE", true),
                            (&params.ratio, "RATIO", expander),
                            (&params.attack, "ATTACK", true),
                            (&params.release, "RELEASE", true),
                        ],
                    );
                }
                ui.add_space(8.0);

                let full = ui.available_rect_before_wrap();
                let side = Rect::from_min_max(Pos2::new(full.right() - SIDE_WIDTH, full.top()), full.max);
                let graph = Rect::from_min_max(full.min, Pos2::new(side.left() - 10.0, full.bottom()));
                if ui.allocate_rect(graph, Sense::click()).clicked_by(egui::PointerButton::Middle) {
                    self.paused = !self.paused;
                }
                waveform(ui, graph, params, &self.columns);
                status(ui, side, params, &self.shared);
                // The update menu (ADR 0017) sits at the foot of the side panel, where
                // there is room for it at every window size.
                let foot = Rect::from_min_max(Pos2::new(side.left(), side.bottom() - 28.0), side.max);
                let layout = egui::Layout::top_down(egui::Align::Center);
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(foot.shrink2(Vec2::new(20.0, 3.0))).layout(layout));
                self.updates.menu(&mut child);
            });
        });
    }
}

/// Roughly how wide [`switches`] is, in points.
const SWITCHES_WIDTH: f32 = 450.0;

/// Draws the header, and returns whether the advanced view's switches didn't fit on it and
/// need a row of their own.
fn top_bar(ui: &mut egui::Ui, gui: &GuiContext, params: &GateParams, paused: &mut bool, presets: &mut PresetMenu, advanced: bool) -> bool {
    let setter = &gui.param_setter();
    let mut wrapped = false;
    header(ui, |ui| {
        title(ui, &THEME, "OPEN GATE");
        ui.add_space(16.0);
        for (text, value, hover) in [
            ("SIMPLE", false, "The main controls only. The hidden ones keep working as set"),
            ("ADVANCED", true, "Every control: hysteresis, hold, lookahead, flip, stereo link and the sidechain"),
        ] {
            if choice(ui, advanced == value, text, hover, 84.0).clicked() {
                params.advanced_view.store(value, Ordering::Relaxed);
            }
        }
        ui.separator();
        together(ui, "preset", |ui| {
            ui.label(RichText::new("PRESET").color(THEME.label));
            let factory: Vec<Factory> = PRESETS.iter().map(|p| Factory { name: p.name, description: p.description }).collect();
            let selected = current(params).and_then(|c| PRESETS.iter().position(|p| p.name == c.name));
            if let Some(preset) = presets.ui(ui, params, gui, &factory, selected).and_then(|i| PRESETS.get(i)) {
                preset.apply(params, gui);
            }
        });
        ui.add_space(8.0);
        together(ui, "mode", |ui| {
            let mode = params.mode.value();
            for option in [Mode::Gate, Mode::Expander] {
                let name = Mode::variants()[option.to_index()];
                if choice(ui, mode == option, name, "", 0.0).clicked() {
                    set(setter, &params.mode, option);
                }
            }
        });
        // The advanced view's switches stay on this row when there's room for them.
        let inline = advanced && ui.available_size_before_wrap().x >= SWITCHES_WIDTH + 80.0;
        if inline {
            ui.separator();
            switches(ui, setter, params);
        }
        wrapped = advanced && !inline;
        at_right(ui, |ui| {
            if choice(
                ui,
                *paused,
                if *paused { "▶ Resume" } else { "⏸ Pause" },
                "Freezes the display. Middle-click the graph to do the same.",
                0.0,
            )
            .clicked()
            {
                *paused = !*paused;
            }
            // In the simple view, name the hidden controls that are shaping the sound.
            let hidden = if advanced { Vec::new() } else { params.hidden_changes() };
            if !hidden.is_empty() {
                ui.add_space(8.0);
                let text = format!("Also set in Advanced: {}", hidden.join(", "));
                let label = egui::Label::new(RichText::new(text).size(12.0).color(THEME.negative)).truncate().sense(Sense::click());
                if ui.add(label).on_hover_text("These controls are hidden here but still shape the sound. Click to show them").clicked() {
                    params.advanced_view.store(true, Ordering::Relaxed);
                }
            }
        });
    });
    wrapped
}

/// The advanced view's switches: Flip, and the sidechain's External and Listen.
fn switches(ui: &mut egui::Ui, setter: &ParamSetter, params: &GateParams) {
    toggle(
        ui,
        setter,
        &THEME,
        &params.flip,
        "Flip",
        "Ducks instead: turns the signal down by the range while the key is above the threshold",
        THEME.accent,
    );
    ui.separator();
    ui.label(RichText::new("Sidechain").color(THEME.label));
    toggle(
        ui,
        setter,
        &THEME,
        &params.external,
        "External",
        "Listens to the sidechain input instead of the track itself. Route a signal to the \
         plugin's sidechain input in the host.",
        THEME.accent,
    );
    toggle(
        ui,
        setter,
        &THEME,
        &params.listen,
        "🎧 Listen",
        "Plays the filtered key signal, to set the sidechain filters by ear",
        THEME.accent,
    );
    ui.separator();
    ui.label(RichText::new("Hum").color(THEME.label));
    let mains = params.sc_mains.value();
    for (value, label) in [(Mains::Off, "Off"), (Mains::Fifty, "50 Hz"), (Mains::Sixty, "60 Hz")] {
        let response =
            choice(ui, mains == value, label, "Keeps mains hum from holding the gate open. Filters only what the gate hears", 0.0);
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, mains == value, format!("Mains hum filter {label}")));
        if response.clicked() {
            set(setter, &params.sc_mains, value);
        }
    }
}

fn knob_row(ui: &mut egui::Ui, setter: &ParamSetter, knobs: &[(&FloatParam, &str, bool)]) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 58.0), Sense::hover());
    panel(ui.painter(), rect, THEME.panel);
    let cell = rect.width() / knobs.len() as f32;
    for (i, &(param, label, enabled)) in knobs.iter().enumerate() {
        let area = Rect::from_min_size(Pos2::new(rect.left() + cell * i as f32 + 10.0, rect.top() + 7.0), Vec2::new(cell - 20.0, 44.0));
        Knob::new(param, label).active(enabled).beside().show(ui, setter, &THEME, area);
    }
}

/// How far from the centre line a level sits, from 0 at the floor to 1 at 0 dBFS.
fn wave_height(db: f32) -> f32 {
    ((db - WAVE_FLOOR_DB) / -WAVE_FLOOR_DB).clamp(0.0, 1.0)
}

fn db(gain: f32) -> f32 {
    if gain <= 0.0 {
        -200.0
    } else {
        20.0 * gain.log10()
    }
}

/// The scrolling waveform: input in grey, output over it, both on a dB scale mirrored about the
/// centre, with the thresholds across it and the gain envelope on its own scale.
fn waveform(ui: &mut egui::Ui, rect: Rect, params: &GateParams, columns: &[Column]) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, THEME.graph);
    let plot = rect.shrink2(Vec2::new(38.0, 8.0));
    let mid = plot.center().y;
    let half = plot.height() / 2.0;

    // The level grid, mirrored.
    for level in [-48.0, -36.0, -24.0, -12.0, 0.0] {
        let h = wave_height(level) * half;
        for y in [mid - h, mid + h] {
            painter.line_segment([Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], Stroke::new(1.0, THEME.grid));
        }
        painter.text(
            Pos2::new(rect.left() + 4.0, mid - h),
            Align2::LEFT_CENTER,
            format!("{level:.0}"),
            FontId::proportional(11.0),
            THEME.label,
        );
    }
    painter.line_segment([Pos2::new(plot.left(), mid), Pos2::new(plot.right(), mid)], Stroke::new(1.0, THEME.grid));
    // The gain envelope's scale, on the right.
    for gain in [0.0, -20.0, -40.0, -60.0] {
        let y = plot.top() + gain / GAIN_FLOOR_DB * plot.height();
        painter.text(
            Pos2::new(rect.right() - 4.0, y),
            Align2::RIGHT_CENTER,
            format!("{gain:.0}"),
            FontId::proportional(11.0),
            ENVELOPE.gamma_multiply(0.7),
        );
    }

    let shown = ((SPAN_SECONDS * COLUMNS_PER_SECOND) as usize).min(columns.len());
    let recent = &columns[columns.len() - shown..];
    let dx = plot.width() / shown as f32;
    let x_of = |i: usize| plot.left() + (i as f32 + 0.5) * dx;

    // Where the gate was open, as a faint band along the bottom.
    for (i, column) in recent.iter().enumerate() {
        if column.open {
            let x = x_of(i);
            painter.line_segment(
                [Pos2::new(x, plot.bottom() + 2.0), Pos2::new(x, plot.bottom() + 6.0)],
                Stroke::new(dx.max(1.0), THEME.level.gamma_multiply(0.6)),
            );
        }
    }

    let bar = |level: f32| wave_height(db(level)) * half;
    let width = dx.max(1.0);
    for (i, column) in recent.iter().enumerate() {
        let x = x_of(i);
        let h = bar(column.input);
        if h > 0.0 {
            painter.line_segment([Pos2::new(x, mid - h), Pos2::new(x, mid + h)], Stroke::new(width, INPUT));
        }
        let h = bar(column.output);
        if h > 0.0 {
            painter.line_segment([Pos2::new(x, mid - h), Pos2::new(x, mid + h)], Stroke::new(width, THEME.accent));
        }
    }

    // The thresholds: open solid, close dashed (Gate mode only).
    let threshold = params.threshold.value();
    let mut lines = vec![(threshold, false)];
    if params.mode.value() == Mode::Gate && params.hysteresis.value() > 0.0 {
        lines.push((threshold - params.hysteresis.value(), true));
    }
    for (level, dashed) in lines {
        let h = wave_height(level) * half;
        for y in [mid - h, mid + h] {
            let a = Pos2::new(plot.left(), y);
            let b = Pos2::new(plot.right(), y);
            if dashed {
                painter.extend(Shape::dashed_line(&[a, b], Stroke::new(1.0, THRESHOLD), 6.0, 4.0));
            } else {
                painter.line_segment([a, b], Stroke::new(1.5, THRESHOLD));
            }
        }
        // The open label sits above its line and the close label below, so they don't collide.
        let (y, align) = if dashed { (mid - h + 2.0, Align2::LEFT_TOP) } else { (mid - h - 2.0, Align2::LEFT_BOTTOM) };
        let text = if dashed { format!("close {level:.1} dB") } else { format!("open {level:.1} dB") };
        let galley = painter.layout_no_wrap(text, FontId::proportional(11.0), THRESHOLD);
        let label = align.anchor_size(Pos2::new(plot.left() + 4.0, y), galley.size());
        painter.rect_filled(label.expand(2.0), 2.0, THEME.graph.gamma_multiply(0.85));
        painter.galley(label.min, galley, THRESHOLD);
    }

    // The gain envelope.
    let points: Vec<Pos2> = recent
        .iter()
        .enumerate()
        .map(|(i, column)| {
            let g = column.gain_db.clamp(GAIN_FLOOR_DB, 0.0);
            Pos2::new(x_of(i), plot.top() + g / GAIN_FLOOR_DB * plot.height())
        })
        .collect();
    painter.add(Shape::line(points, Stroke::new(1.5, ENVELOPE)));
}

/// The open/closed light, the gain now, and the latency.
fn status(ui: &mut egui::Ui, rect: Rect, params: &GateParams, shared: &Shared) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, THEME.panel);
    let open = shared.open.load(Ordering::Relaxed);
    let gain = shared.gain_db.load(Ordering::Relaxed);
    let center = Pos2::new(rect.center().x, rect.top() + 56.0);
    let closed = if params.mode.value() == Mode::Expander { "EXPANDING" } else { "CLOSED" };
    let (color, text) = if open { (THEME.level, "OPEN") } else { (THEME.clip, closed) };
    ui.interact(rect, ui.scope_id().with("status"), Sense::hover())
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("Gate {}, gain {gain:.0} dB", text.to_lowercase())));
    painter.circle_filled(center, 34.0, color.gamma_multiply(0.25));
    painter.circle_filled(center, 26.0, color);
    painter.text(Pos2::new(center.x, center.y + 44.0), Align2::CENTER_TOP, text, FontId::proportional(18.0), color);

    // The gain as a bar going down from 0 dB.
    let meter =
        Rect::from_min_max(Pos2::new(rect.center().x - 10.0, rect.top() + 140.0), Pos2::new(rect.center().x + 10.0, rect.bottom() - 96.0));
    if meter.height() > 20.0 {
        painter.rect_filled(meter, 2.0, THEME.graph);
        let depth = (gain.clamp(GAIN_FLOOR_DB, 0.0) / GAIN_FLOOR_DB) * meter.height();
        painter.rect_filled(Rect::from_min_max(meter.min, Pos2::new(meter.right(), meter.top() + depth)), 2.0, ENVELOPE);
        painter.text(Pos2::new(meter.right() + 6.0, meter.top()), Align2::LEFT_TOP, "0", FontId::proportional(11.0), THEME.label);
        painter.text(
            Pos2::new(meter.right() + 6.0, meter.bottom()),
            Align2::LEFT_BOTTOM,
            format!("{GAIN_FLOOR_DB:.0}"),
            FontId::proportional(11.0),
            THEME.label,
        );
    }
    let gain_text = if gain <= RANGE_MIN_DB { "-inf dB".to_owned() } else { format!("{gain:.1} dB") };
    painter.text(
        Pos2::new(rect.center().x, rect.bottom() - 78.0),
        Align2::CENTER_CENTER,
        format!("Gain {gain_text}"),
        FontId::proportional(13.0),
        THEME.text,
    );
    let latency = shared.latency.load(Ordering::Relaxed);
    let ms = latency as f32 / shared.sample_rate.load(Ordering::Relaxed) * 1000.0;
    let source = if params.external.value() { "Key: sidechain" } else { "Key: input" };
    painter.text(Pos2::new(rect.center().x, rect.bottom() - 58.0), Align2::CENTER_CENTER, source, FontId::proportional(12.0), THEME.label);
    painter.text(
        Pos2::new(rect.center().x, rect.bottom() - 40.0),
        Align2::CENTER_CENTER,
        format!("Latency {ms:.1} ms ({latency} smp)"),
        FontId::proportional(12.0),
        THEME.label,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accessibility::{contrast, delta_e, simulate};
    use look::headless::Headless;

    fn rgb(c: Color32) -> [u8; 3] {
        [c.r(), c.g(), c.b()]
    }

    /// WCAG AA for text (ADR 0021).
    #[test]
    fn text_colours_reach_4_5_to_1() {
        for bg in [THEME.background, THEME.panel, THEME.graph] {
            for text in [THEME.label, THEME.accent, ENVELOPE, THEME.level, THEME.clip, THRESHOLD, THEME.negative] {
                let ratio = contrast(rgb(text), rgb(bg));
                assert!(ratio >= 4.5, "{text:?} on {bg:?} is {ratio:.2}");
            }
        }
    }

    /// WCAG AA for graphics.
    #[test]
    fn the_waveform_reaches_3_to_1_against_the_graph() {
        for mark in [INPUT, THEME.accent, ENVELOPE, THRESHOLD] {
            let ratio = contrast(rgb(mark), rgb(THEME.graph));
            assert!(ratio >= 3.0, "{mark:?} is {ratio:.2}");
        }
    }

    /// The pairs that share the graph or swap in one place stay apart with every kind of
    /// colour vision.
    #[test]
    fn colour_pairs_stay_apart_for_colour_blind_users() {
        for kind in ["protan", "deutan", "tritan"] {
            for (a, b) in [(THEME.level, THEME.clip), (INPUT, THEME.accent), (ENVELOPE, THEME.accent), (ENVELOPE, THRESHOLD)] {
                let difference = delta_e(simulate(rgb(a), kind), simulate(rgb(b), kind));
                assert!(difference > 10.0, "{kind}: {a:?} and {b:?} are {difference:.1} apart");
            }
        }
    }

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, advanced, picture) in [(MIN_SIZE, false, "gate-simple"), (MIN_SIZE, true, "gate-smallest"), (WINDOW_SIZE, true, "gate")]
        {
            let plugin = crate::GatePlugin::default();
            plugin.params.advanced_view.store(advanced, Ordering::Relaxed);
            let mut editor = GateEditor::new(plugin.params.clone(), plugin.shared.clone());
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            editor.gui = Some(window.gui());
            window.frame(vec![], |ui| editor.draw(ui));
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            let hidden = ["HOLD: ", "SC HPF: ", "Flip", "Mains hum filter Off"].into_iter().filter(|_| advanced);
            for control in ["THRESHOLD: ", "RANGE: ", "RATIO: ", "ATTACK: ", "RELEASE: "].into_iter().chain(hidden) {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }
}
