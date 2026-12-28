use crate::dsp::RANGE_MIN_DB;
use crate::presets::{KEPT, PRESETS};
use crate::{Column, GateParams, Mains, Mode, Shared, COLUMNS_PER_SECOND, HISTORY_COLUMNS};
use egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};
use look::{at_right, choice, header, panel, panel_title, set, title, together, toggle, Knob, Theme, BLUE};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use update_notice::{Product, Updates};
use user_presets::PresetMenu;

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
                top_bar(ui, &gui, params, &mut self.paused, &mut self.presets);
                ui.add_space(6.0);
                knobs(ui, setter, params);
                ui.add_space(6.0);
                sidechain(ui, setter, params);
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

fn top_bar(ui: &mut egui::Ui, gui: &GuiContext, params: &GateParams, paused: &mut bool, presets: &mut PresetMenu) {
    let setter = &gui.param_setter();
    header(ui, |ui| {
        title(ui, &THEME, "OPEN GATE");
        ui.add_space(16.0);
        together(ui, "preset", |ui| {
            presets.ui(ui, params, gui, &PRESETS);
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
        toggle(
            ui,
            setter,
            &THEME,
            &params.flip,
            "Flip",
            "Ducks instead: turns the signal down by the range while the key is above the threshold",
            THEME.accent,
        );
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
        });
    });
}

/// A line between two groups of controls in a panel.
fn divider(ui: &egui::Ui, x: f32, panel: Rect) {
    let ends = [Pos2::new(x, panel.top() + 12.0), Pos2::new(x, panel.bottom() - 12.0)];
    ui.painter().line_segment(ends, Stroke::new(1.0, THEME.grid));
}

/// What the gate does: the levels it works at, then how fast it moves between them.
fn knobs(ui: &mut egui::Ui, setter: &ParamSetter, params: &GateParams) {
    let expander = params.mode.value() == Mode::Expander;
    let knobs = [
        (&params.threshold, "THRESHOLD", "The gate opens when the sound rises to this level", true),
        (&params.range, "RANGE", "How far down a closed gate turns the sound at most", true),
        (
            &params.hysteresis,
            "HYSTERESIS",
            "How far under the threshold the gate closes again, so a level that hovers there doesn't make it chatter. Gate mode only",
            !expander,
        ),
        (&params.ratio, "RATIO", "How hard the expander turns the sound down under the threshold. Expander mode only", expander),
        (&params.attack, "ATTACK", "How fast it opens", true),
        (&params.hold, "HOLD", "How long it stays open after the sound falls", true),
        (&params.release, "RELEASE", "How fast it closes", true),
        (&params.lookahead, "LOOKAHEAD", "Opens the gate this long before a hit arrives. The latency stays the same", true),
    ];
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 94.0), Sense::hover());
    panel(ui.painter(), rect, THEME.panel);
    let cell = Vec2::new(rect.width() / knobs.len() as f32, rect.height() - 16.0);
    for (i, (param, label, hover, enabled)) in knobs.into_iter().enumerate() {
        let area = Rect::from_min_size(rect.min + Vec2::new(cell.x * i as f32, 8.0), cell);
        Knob::new(param, label).hover(hover).active(enabled).show(ui, setter, &THEME, area);
    }
    divider(ui, rect.left() + 4.0 * cell.x, rect);
}

/// What the gate listens to: set once for a sound, so it's one quieter row.
fn sidechain(ui: &mut egui::Ui, setter: &ParamSetter, params: &GateParams) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 62.0), Sense::hover());
    panel(ui.painter(), rect, THEME.panel);
    panel_title(ui.painter(), &THEME, rect, "SIDECHAIN");
    let row = Rect::from_min_max(rect.min + Vec2::new(12.0, 25.0), rect.max - Vec2::new(8.0, 5.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let ui = &mut child;
    ui.spacing_mut().item_spacing.x = 4.0;
    // Room that a wider window has over the smallest goes between the groups.
    let gap = 10.0 + (rect.width() - 780.0).max(0.0) / 5.0;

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
    // Amber, since it replaces the sound.
    toggle(
        ui,
        setter,
        &THEME,
        &params.listen,
        "🎧 Listen",
        "Plays the filtered key signal, to set the sidechain filters by ear",
        THEME.warn,
    );
    let knob = |ui: &mut egui::Ui, param: &FloatParam, label: &str, hover: &str, width: f32| {
        let (area, _) = ui.allocate_exact_size(Vec2::new(width, 32.0), Sense::hover());
        Knob::new(param, label).hover(hover).beside().show(ui, setter, &THEME, area);
    };
    ui.add_space(gap);
    knob(ui, &params.sc_hpf, "HIGH-PASS", "Keeps the lows from opening the gate. Filters only what the gate hears", 112.0);
    knob(ui, &params.sc_lpf, "LOW-PASS", "Keeps the highs from opening the gate. Filters only what the gate hears", 108.0);
    ui.add_space(gap);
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
    ui.add_space(gap);
    let hover = "At 100 % both channels open together, so the stereo image holds still. At 0 % each gates on its own";
    knob(ui, &params.link, "STEREO LINK", hover, 128.0);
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
    let center = Pos2::new(rect.center().x, rect.top() + 40.0);
    let closed = if params.mode.value() == Mode::Expander { "EXPANDING" } else { "CLOSED" };
    let (color, text) = if open { (THEME.level, "OPEN") } else { (THEME.clip, closed) };
    ui.interact(rect, ui.scope_id().with("status"), Sense::hover())
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("Gate {}, gain {gain:.0} dB", text.to_lowercase())));
    painter.circle_filled(center, 28.0, color.gamma_multiply(0.25));
    painter.circle_filled(center, 21.0, color);
    painter.text(Pos2::new(center.x, center.y + 34.0), Align2::CENTER_TOP, text, FontId::proportional(18.0), color);

    // The gain as a bar going down from 0 dB.
    let meter =
        Rect::from_min_max(Pos2::new(rect.center().x - 10.0, rect.top() + 108.0), Pos2::new(rect.center().x + 10.0, rect.bottom() - 96.0));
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

    /// One sample of a drum loop at 120 BPM and 48 kHz, over a little noise.
    fn drums(i: usize) -> f32 {
        let t = i as f32 / 48_000.0;
        let since = |every: f32, offset: f32| (t - offset).rem_euclid(every);
        let mut hash = (i as u32).wrapping_mul(0x9E37_79B1);
        hash = (hash ^ (hash >> 15)).wrapping_mul(0x85EB_CA77);
        let noise = (hash ^ (hash >> 13)) as i32 as f32 / 2_147_483_648.0;
        let (kick, snare, hat) = (since(0.5, 0.0), since(1.0, 0.5), since(0.25, 0.0));
        let body = (std::f32::consts::TAU * (50.0 * kick + 4.0 * (1.0 - (-30.0 * kick).exp()))).sin() * (-9.0 * kick).exp();
        0.4 * body + noise * (0.2 * (-18.0 * snare).exp() + 0.12 * (-60.0 * hat).exp() + 0.002)
    }

    /// Applies a factory preset, the way a host does.
    fn load(params: &impl Params, name: &str) {
        let preset = PRESETS.iter().find(|p| p.name == name).unwrap();
        for (ptr, value) in preset.targets(params, &KEPT) {
            // SAFETY: the parameters outlive the call, and nothing else reads them meanwhile.
            unsafe { ptr._internal_set_normalized_value(value) };
        }
        for (_, ptr, _) in params.param_map() {
            // SAFETY: as above.
            unsafe { ptr._internal_update_smoother(48_000.0, true) };
        }
    }

    /// Plays the drum loop until just after a hit, and keeps what the display shows of it.
    fn play(plugin: &mut crate::GatePlugin) {
        let mut gate = crate::dsp::Gate::new(48_000.0);
        gate.set(&plugin.params.settings());
        gate.reset();
        plugin.shared.latency.store(gate.latency() as u32, Ordering::Relaxed);
        let samples: Vec<f32> = (0..266_000).map(drums).collect();
        let mut history = plugin.shared.history.lock().unwrap();
        for column in samples.chunks((48_000.0 / COLUMNS_PER_SECOND) as usize) {
            let mut shown = Column::default();
            for &x in column {
                let frame = gate.process(&mut [x, x], &[x, x]);
                shown.input = shown.input.max(frame.input);
                shown.output = shown.output.max(frame.output);
                shown.gain_db = shown.gain_db.min(frame.gain_db);
                shown.open |= frame.open;
                plugin.shared.open.store(frame.open, Ordering::Relaxed);
                plugin.shared.gain_db.store(frame.gain_db, Ordering::Relaxed);
            }
            let next = history.next;
            history.columns[next] = shown;
            history.next = (next + 1) % HISTORY_COLUMNS;
            history.written += 1;
        }
    }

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
        for (size, preset, picture) in [
            (MIN_SIZE, "Snare with Room", "gate-smallest"),
            (WINDOW_SIZE, "Snare with Room", "gate"),
            (WINDOW_SIZE, "Gentle Expander", "gate-expander"),
        ] {
            let mut plugin = crate::GatePlugin::default();
            load(&*plugin.params, preset);
            if preset == "Gentle Expander" {
                // The preset's threshold is for a voice: raised, so the expander works on these drums.
                let threshold = &plugin.params.threshold;
                // SAFETY: as in `load`.
                unsafe { threshold.as_ptr()._internal_set_normalized_value(threshold.preview_normalized(-15.0)) };
            }
            let mut editor = GateEditor::new(plugin.params.clone(), plugin.shared.clone());
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            editor.gui = Some(window.gui());
            window.frame(vec![], |ui| editor.draw(ui));
            play(&mut plugin);
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            for control in [
                "THRESHOLD: ",
                "RANGE: ",
                "HYSTERESIS: ",
                "RATIO: ",
                "ATTACK: ",
                "HOLD: ",
                "RELEASE: ",
                "LOOKAHEAD: ",
                "Flip",
                "External",
                "HIGH-PASS: ",
                "LOW-PASS: ",
                "Mains hum filter Off",
                "STEREO LINK: ",
            ] {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }
}
