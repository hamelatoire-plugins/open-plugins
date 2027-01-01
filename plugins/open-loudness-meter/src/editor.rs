use crate::files::{FileChecks, FileReadings, State};
use crate::meter::STEPS_PER_SECOND;
use crate::{LoudnessParams, Shared, Units, GAIN_RANGE_DB, HISTORY_LEN};
use egui::{self, Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Vec2};
use file_picker::{Dialog, FilePicker};
use look::{choice, panel, set, title, toggle, Theme, BLUE};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{create_egui_editor, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use update_notice::{Product, Updates};

/// The family's look, in the family's blue (ADR 0018 at the root).
const THEME: Theme = Theme::new(BLUE);
/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-loudness-meter", name: "OpenLoudnessMeter", version: env!("CARGO_PKG_VERSION") };
/// The peak bars, lighter than the marks over them.
const PEAK: Color32 = Color32::from_rgb(150, 166, 186);

/// Loudness within this many LU of the target counts as on target.
const ON_TARGET_LU: f32 = 1.0;
/// True peaks above this many dBTP are flagged, after EBU R128's -1 dBTP ceiling.
const TRUE_PEAK_CEILING: f32 = -1.0;
/// How fast the peak bars fall, in dB per second.
const PEAK_FALL_DB: f32 = 24.0;
/// The bottom of the peak scale in dBFS.
const PEAK_FLOOR: f32 = -60.0;

/// Common delivery targets.
const PRESETS: &[(&str, f32)] = &[
    ("Streaming (-14)", -14.0),
    ("Apple Music, podcast (-16)", -16.0),
    ("EBU R128 (-23)", -23.0),
    ("ATSC A/85 (-24)", -24.0),
    ("Club / loud (-9)", -9.0),
];

const SPANS: &[(&str, usize)] = &[("30 s", 30), ("1 min", 60), ("2 min", 120), ("5 min", 300)];

/// What the Files view's dialog offers.
const FILE_DIALOG: Dialog = Dialog {
    title: "Measure files",
    filter: "WAV, AIFF and FLAC files",
    extensions: &["wav", "wave", "aif", "aiff", "aifc", "flac", "WAV", "WAVE", "AIF", "AIFF", "AIFC", "FLAC"],
};

/// What the right-hand panel shows.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    History,
    Files,
}

struct View {
    side: Side,
    peak_db: [f32; 2],
    true_peak_db: [f32; 2],
    /// The point the graph stops at while paused.
    paused_at: Option<usize>,
    span: usize,
}

impl Default for View {
    fn default() -> Self {
        Self { side: Side::History, peak_db: [f32::NEG_INFINITY; 2], true_peak_db: [f32::NEG_INFINITY; 2], paused_at: None, span: 1 }
    }
}

/// What the editor shows this frame.
struct Readings {
    target: f32,
    scale: (f32, f32),
    units: Units,
    channels: usize,
    momentary: f32,
    short_term: f32,
    integrated: f32,
    momentary_max: f32,
    short_term_max: f32,
    range: Option<(f32, f32)>,
    max_peak: [f32; 2],
    max_true_peak: [f32; 2],
}

impl Readings {
    /// A loudness in the chosen units, as its number and its unit.
    fn loudness_parts(&self, lufs: f32) -> (String, &'static str) {
        match self.units {
            _ if !lufs.is_finite() => ("–".to_owned(), ""),
            Units::Relative => (format!("{:+.1}", lufs - self.target), "LU"),
            Units::Absolute => (format!("{lufs:.1}"), "LUFS"),
        }
    }

    fn loudness_text(&self, lufs: f32) -> String {
        let (number, unit) = self.loudness_parts(lufs);
        format!("{number} {unit}").trim_end().to_owned()
    }

    /// The scale's label at `lu` from the target.
    fn tick_text(&self, lu: f32) -> String {
        match self.units {
            Units::Relative if lu.abs() < 0.01 => "0".to_owned(),
            Units::Relative => format!("{lu:+.0}"),
            Units::Absolute => format!("{:.0}", lu + self.target),
        }
    }
}

fn amp_to_db(amp: f32) -> f32 {
    if amp > 0.0 {
        20.0 * amp.log10()
    } else {
        f32::NEG_INFINITY
    }
}

fn db_text(db: f32, unit: &str) -> String {
    if db.is_finite() {
        format!("{db:.1} {unit}")
    } else {
        format!("–∞ {unit}")
    }
}

fn loudness_color(lu: f32) -> Color32 {
    if lu > ON_TARGET_LU {
        THEME.warn
    } else if lu >= -ON_TARGET_LU {
        THEME.level
    } else {
        THEME.accent
    }
}

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(980.0, 600.0);

pub type Editor = EguiEditor<LoudnessEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<LoudnessParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::non_resizable()),
        LoudnessEditor::new(params, shared),
    )
}

pub struct LoudnessEditor {
    params: Arc<LoudnessParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    /// The opt-in update notice (ADR 0017 at the repository's root).
    updates: Updates,
    view: View,
    files: FileChecks,
    picker: FilePicker,
}

impl NiceEguiApp for LoudnessEditor {
    fn build(
        &mut self,
        ctx: egui::Context,
        gui: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        THEME.apply(&ctx);
        self.gui = Some(gui);
        // Only does anything if the user has turned the update check on.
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

impl LoudnessEditor {
    fn new(params: Arc<LoudnessParams>, shared: Arc<Shared>) -> Self {
        Self {
            params,
            shared,
            gui: None,
            updates: Updates::new(PRODUCT),
            view: View::default(),
            files: FileChecks::default(),
            picker: FilePicker::default(),
        }
    }

    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        let setter = &gui.param_setter();
        let (params, shared, view) = (&*self.params, &*self.shared, &mut self.view);

        ui.ctx().request_repaint();
        let dt = ui.input(|i| i.stable_dt).min(0.1);

        let load = |a: &AtomicF32| a.load(Ordering::Relaxed);
        let range_low = load(&shared.range_low);
        let range_high = load(&shared.range_high);
        let readings = Readings {
            target: params.target.value(),
            scale: params.scale.value().range(),
            units: params.units.value(),
            channels: shared.channels.load(Ordering::Relaxed),
            momentary: load(&shared.momentary),
            short_term: load(&shared.short_term),
            integrated: load(&shared.integrated),
            momentary_max: load(&shared.momentary_max),
            short_term_max: load(&shared.short_term_max),
            range: (range_low.is_finite() && range_high.is_finite()).then_some((range_low, range_high)),
            max_peak: [0, 1].map(|ch| amp_to_db(load(&shared.max_peak[ch]))),
            max_true_peak: [0, 1].map(|ch| amp_to_db(load(&shared.max_true_peak[ch]))),
        };

        // The bars jump up to new peaks and fall back slowly.
        for ch in 0..2 {
            let fall = PEAK_FALL_DB * dt;
            let peak = amp_to_db(shared.recent_peak[ch].swap(0.0, Ordering::Relaxed));
            view.peak_db[ch] = peak.max(view.peak_db[ch] - fall);
            let tp = amp_to_db(shared.recent_true_peak[ch].swap(0.0, Ordering::Relaxed));
            view.true_peak_db[ch] = tp.max(view.true_peak_db[ch] - fall);
        }

        egui::CentralPanel::default().frame(egui::Frame::default().fill(THEME.background).inner_margin(14.0)).show(ui, |ui| {
            header(ui, setter, params, shared, &readings, &mut self.updates);
            ui.add_space(10.0);
            let body = ui.available_rect_before_wrap();
            let left = Rect::from_min_size(body.min, Vec2::new(470.0, body.height()));
            let right = Rect::from_min_max(Pos2::new(left.right() + 12.0, body.top()), body.max);
            meters(ui, left, view, &readings);
            let painter = ui.painter_at(right);
            panel(&painter, right, THEME.panel);
            let bar = Rect::from_min_size(right.min + Vec2::new(10.0, 8.0), Vec2::new(right.width() - 20.0, 24.0));
            let mut controls = ui.new_child(egui::UiBuilder::new().max_rect(bar).layout(egui::Layout::left_to_right(egui::Align::Center)));
            for (side, name, hover) in [
                (Side::History, "History", "The loudness of what is playing"),
                (Side::Files, "Files", "Measures exported files without playing them"),
            ] {
                if choice(&mut controls, view.side == side, name, hover, 0.0).clicked() {
                    view.side = side;
                }
            }
            controls.add_space(14.0);
            match view.side {
                Side::History => graph(ui, &mut controls, right, view, shared, &readings),
                Side::Files => file_list(ui, &mut controls, right, &mut self.files, &self.picker, &readings),
            }
        });
    }
}

/// A drag value bound to a float parameter, with the begin and end gestures hosts expect.
fn drag_param(ui: &mut egui::Ui, setter: &ParamSetter, param: &FloatParam, range: std::ops::RangeInclusive<f32>, speed: f64, suffix: &str) {
    let mut value = param.value();
    let drag = ui.add(egui::DragValue::new(&mut value).range(range).speed(speed).fixed_decimals(1).suffix(suffix));
    if drag.drag_started() {
        setter.begin_set_parameter(param);
    }
    if drag.changed() {
        if !drag.dragged() {
            setter.begin_set_parameter(param);
        }
        setter.set_parameter(param, value);
        if !drag.dragged() {
            setter.end_set_parameter(param);
        }
    }
    if drag.drag_stopped() {
        setter.end_set_parameter(param);
    }
    if drag.double_clicked() {
        set(setter, param, param.default_plain_value());
    }
}

fn enum_combo<T: Enum + PartialEq + Copy + 'static>(ui: &mut egui::Ui, setter: &ParamSetter, param: &EnumParam<T>, id: &str, width: f32) {
    let current = param.value();
    egui::ComboBox::from_id_salt(id).selected_text(T::variants()[current.to_index()]).width(width).show_ui(ui, |ui| {
        for (i, name) in T::variants().iter().enumerate() {
            let option = T::from_index(i);
            if ui.selectable_label(option == current, *name).clicked() {
                set(setter, param, option);
            }
        }
    });
}

fn header(ui: &mut egui::Ui, setter: &ParamSetter, params: &LoudnessParams, shared: &Shared, readings: &Readings, updates: &mut Updates) {
    ui.horizontal(|ui| {
        title(ui, &THEME, "OPEN LOUDNESS METER");
        ui.label(egui::RichText::new("BS.1770-4 · EBU R128").size(12.0).color(THEME.label));
        // How the readings are shown, which is set once. Right to left, so in reverse.
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            updates.menu(ui);
            ui.add_space(8.0);
            enum_combo(ui, setter, &params.units, "units", 60.0);
            ui.label("Units");
            ui.add_space(8.0);
            enum_combo(ui, setter, &params.scale, "scale", 80.0);
            ui.label("Scale");
        });
    });
    ui.add_space(6.0);

    egui::Frame::default().fill(THEME.panel).corner_radius(6.0).inner_margin(10.0).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label("Target");
            drag_param(ui, setter, &params.target, -36.0..=0.0, 0.1, " LUFS");
            let preset = PRESETS.iter().find(|&&(_, lufs)| lufs == readings.target).map_or("Custom", |&(name, _)| name);
            egui::ComboBox::from_id_salt("preset").selected_text(preset).width(190.0).show_ui(ui, |ui| {
                for &(name, lufs) in PRESETS {
                    if ui.selectable_label(readings.target == lufs, name).clicked() {
                        set(setter, &params.target, lufs);
                    }
                }
            });
            ui.add_space(20.0);
            ui.label("Output");
            drag_param(ui, setter, &params.gain, -GAIN_RANGE_DB..=GAIN_RANGE_DB, 0.05, " dB");
            let can_match = readings.integrated.is_finite();
            let auto = ui.add_enabled(can_match, egui::Button::new("Auto-gain")).on_hover_text(
                "Change the output gain so the integrated loudness meets the target, \
                         then start a new measurement. This changes the audio, exports included",
            );
            if auto.clicked() {
                let gain = (params.gain.value() + readings.target - readings.integrated).clamp(-GAIN_RANGE_DB, GAIN_RANGE_DB);
                set(setter, &params.gain, (gain * 100.0).round() / 100.0);
                shared.reset_requested.store(true, Ordering::Relaxed);
            }
            // The one way this meter changes the sound, so it shows when it does. Below this, the
            // field reads 0.0 dB.
            if params.gain.value().abs() >= 0.05 {
                ui.label(egui::RichText::new("Changes your level").color(THEME.warn))
                    .on_hover_text("The output gain changes the audio, exports included. Double-click it for 0 dB");
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                toggle(
                    ui,
                    setter,
                    &THEME,
                    &params.reset_on_play,
                    "Reset on play",
                    "Starts a new measurement each time the host starts to play",
                    THEME.accent,
                );
                if ui.button("Reset").on_hover_text("Starts a new measurement").clicked() {
                    shared.reset_requested.store(true, Ordering::Relaxed);
                }
            });
        });
    });
}

const LABEL_W: f32 = 112.0;
const VALUE_W: f32 = 128.0;

/// Splits a row into its label, bar and value columns.
fn columns(row: Rect) -> (Rect, Rect, Rect) {
    let label = Rect::from_min_size(row.min, Vec2::new(LABEL_W, row.height()));
    let value = Rect::from_min_max(Pos2::new(row.right() - VALUE_W, row.top()), row.max);
    let bar = Rect::from_min_max(Pos2::new(label.right(), row.top()), Pos2::new(value.left() - 12.0, row.bottom()));
    (label, bar, value)
}

fn fraction(value: f32, (low, high): (f32, f32)) -> f32 {
    if value.is_finite() {
        ((value - low) / (high - low)).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn fill_bar(painter: &Painter, bar: Rect, amount: f32, color: Color32) {
    painter.rect_filled(bar, 3.0, THEME.graph);
    if amount > 0.0 {
        let filled = Rect::from_min_size(bar.min, Vec2::new(bar.width() * amount, bar.height()));
        painter.rect_filled(filled, 3.0, color);
    }
}

fn marker(painter: &Painter, bar: Rect, amount: f32, color: Color32) {
    let x = bar.left() + bar.width() * amount;
    painter.line_segment([Pos2::new(x, bar.top() - 2.0), Pos2::new(x, bar.bottom() + 2.0)], Stroke::new(2.0_f32, color));
}

/// The tick labels above a group of bars.
fn scale_ticks(painter: &Painter, bar: Rect, range: (f32, f32), ticks: &[f32], label: impl Fn(f32) -> String) {
    for &t in ticks {
        let x = bar.left() + bar.width() * fraction(t, range);
        painter.text(Pos2::new(x, bar.bottom()), Align2::CENTER_BOTTOM, label(t), FontId::proportional(11.0), THEME.label);
    }
}

fn row_name(painter: &Painter, label: Rect, name: &str) {
    painter.text(label.left_center() + Vec2::new(12.0, 0.0), Align2::LEFT_CENTER, name, FontId::proportional(15.0), THEME.text);
}

fn row_text(painter: &Painter, label: Rect, value: Rect, name: &str, reading: String, color: Color32) {
    row_name(painter, label, name);
    row_reading(painter, value, reading, color);
}

fn row_reading(painter: &Painter, value: Rect, reading: String, color: Color32) {
    painter.text(value.right_center() - Vec2::new(12.0, 0.0), Align2::RIGHT_CENTER, reading, FontId::monospace(15.0), color);
}

fn lu_ticks(scale: (f32, f32)) -> Vec<f32> {
    let step = if scale.1 - scale.0 > 30.0 { 6.0 } else { 3.0 };
    let mut ticks = Vec::new();
    let mut t = scale.0;
    while t <= scale.1 + 0.01 {
        ticks.push(t);
        t += step;
    }
    ticks
}

/// The next `height` pixels of the panel, moving `y` down past them.
fn next_row(y: &mut f32, rect: Rect, height: f32) -> Rect {
    let row = Rect::from_min_size(Pos2::new(rect.left(), *y), Vec2::new(rect.width(), height));
    *y += height;
    row
}

fn meters(ui: &mut egui::Ui, rect: Rect, view: &View, r: &Readings) {
    ui.allocate_rect(rect, Sense::hover());
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.panel);

    let mut y = rect.top() + 10.0;

    // Loudness, on the LU scale around the target.
    let (_, bar, _) = columns(next_row(&mut y, rect, 16.0));
    scale_ticks(&painter, bar, r.scale, &lu_ticks(r.scale), |t| r.tick_text(t));
    let target_x = bar.left() + bar.width() * fraction(0.0, r.scale);
    let loudness_top = y;

    // The integrated loudness, which is what a delivery target is about, so it's the largest.
    let (label, bar, value) = columns(next_row(&mut y, rect, 78.0).shrink2(Vec2::new(0.0, 14.0)));
    let lu = r.integrated - r.target;
    fill_bar(&painter, bar, fraction(lu, r.scale), loudness_color(lu));
    row_name(&painter, label, "Integrated");
    let color = if r.integrated.is_finite() { loudness_color(lu) } else { THEME.label };
    let (number, unit) = r.loudness_parts(r.integrated);
    let unit = painter.text(
        Pos2::new(value.right() - 12.0, value.center().y + 9.0),
        Align2::RIGHT_BOTTOM,
        unit,
        FontId::proportional(13.0),
        color,
    );
    let gap = if unit.width() > 0.0 { 5.0 } else { 0.0 };
    painter.text(Pos2::new(unit.left() - gap, value.center().y), Align2::RIGHT_CENTER, number, FontId::monospace(26.0), color);

    for (name, lufs, max) in [("Momentary", r.momentary, r.momentary_max), ("Short-term", r.short_term, r.short_term_max)] {
        let (label, bar, value) = columns(next_row(&mut y, rect, 60.0).shrink2(Vec2::new(0.0, 14.0)));
        let lu = lufs - r.target;
        fill_bar(&painter, bar, fraction(lu, r.scale), loudness_color(lu));
        let color = if lufs.is_finite() { loudness_color(lu) } else { THEME.label };
        // The highest since the reset, as a mark and a number.
        let mut reading = value;
        if max.is_finite() {
            marker(&painter, bar, fraction(max - r.target, r.scale), THEME.label);
            reading = value.translate(Vec2::new(0.0, -8.0));
            painter.text(
                value.right_center() + Vec2::new(-12.0, 11.0),
                Align2::RIGHT_CENTER,
                format!("max {}", r.loudness_text(max)),
                FontId::proportional(12.0),
                THEME.label,
            );
        }
        row_name(&painter, label, name);
        row_reading(&painter, reading, r.loudness_text(lufs), color);
    }

    // The loudness range, drawn as the span it covers.
    let (label, bar, value) = columns(next_row(&mut y, rect, 52.0).shrink2(Vec2::new(0.0, 14.0)));
    painter.rect_filled(bar, 3.0, THEME.graph);
    let text = match r.range {
        Some((low, high)) => {
            let a = fraction(low - r.target, r.scale);
            let b = fraction(high - r.target, r.scale);
            let span = Rect::from_x_y_ranges(
                bar.left() + bar.width() * a..=(bar.left() + bar.width() * b).max(bar.left() + bar.width() * a + 2.0),
                bar.y_range(),
            );
            painter.rect_filled(span, 3.0, THEME.accent.gamma_multiply(0.8));
            format!("{:.1} LU", high - low)
        }
        None => "–".to_owned(),
    };
    row_text(&painter, label, value, "Range", text, if r.range.is_some() { THEME.text } else { THEME.label });

    // The target line through every loudness bar.
    painter.line_segment(
        [Pos2::new(target_x, loudness_top), Pos2::new(target_x, y - 6.0)],
        Stroke::new(1.0_f32, THEME.text.gamma_multiply(0.5)),
    );

    // Peaks, in dBFS.
    y += 14.0;
    let peak_range = (PEAK_FLOOR, 0.0);
    let (_, bar, _) = columns(next_row(&mut y, rect, 16.0));
    scale_ticks(&painter, bar, peak_range, &[-60.0, -48.0, -36.0, -24.0, -12.0, 0.0], |t| format!("{t:.0}"));
    for (name, live, max, unit) in [("Peak", view.peak_db, r.max_peak, "dBFS"), ("True peak", view.true_peak_db, r.max_true_peak, "dBTP")] {
        let (label, bar, value) = columns(next_row(&mut y, rect, 44.0).shrink2(Vec2::new(0.0, 7.0)));
        let channels = r.channels.max(1);
        let gap = 3.0;
        let h = (bar.height() - gap * (channels - 1) as f32) / channels as f32;
        for ch in 0..channels {
            let lane = Rect::from_min_size(Pos2::new(bar.left(), bar.top() + ch as f32 * (h + gap)), Vec2::new(bar.width(), h));
            let color = if live[ch] > TRUE_PEAK_CEILING { THEME.clip } else { PEAK };
            fill_bar(&painter, lane, fraction(live[ch], peak_range), color);
            if max[ch].is_finite() {
                marker(&painter, lane, fraction(max[ch], peak_range), THEME.label);
            }
        }
        let worst = max[0].max(if channels > 1 { max[1] } else { max[0] });
        let color = if worst > TRUE_PEAK_CEILING { THEME.clip } else { THEME.text };
        row_text(&painter, label, value, name, db_text(worst, unit), color);
    }

    // What follows from the readings, along the bottom: the integrated loudness in the units it isn't
    // shown in above, and how far there is to go.
    let or_dash = |value: f32, text: String| if value.is_finite() { text } else { "–".to_owned() };
    let integrated = match r.units {
        Units::Relative => format!("{:.1} LUFS", r.integrated),
        Units::Absolute => format!("{lu:+.1} LU"),
    };
    let plr = r.max_true_peak[0].max(r.max_true_peak[1]) - r.integrated;
    let stats = [
        ("Integrated", or_dash(r.integrated, integrated)),
        ("Gain to target", or_dash(r.integrated, format!("{:+.1} dB", r.target - r.integrated))),
        ("Peak to loudness (PLR)", or_dash(plr, format!("{plr:.1} LU"))),
    ];
    let bottom = Rect::from_min_max(Pos2::new(rect.left() + 12.0, rect.bottom() - 48.0), rect.max - Vec2::new(12.0, 8.0));
    painter.line_segment([bottom.left_top(), bottom.right_top()], Stroke::new(1.0_f32, THEME.grid));
    let cell_w = bottom.width() / stats.len() as f32;
    for (i, (name, value)) in stats.iter().enumerate() {
        let x = bottom.left() + cell_w * i as f32;
        painter.text(Pos2::new(x, bottom.top() + 7.0), Align2::LEFT_TOP, *name, FontId::proportional(12.0), THEME.label);
        painter.text(Pos2::new(x, bottom.top() + 23.0), Align2::LEFT_TOP, value, FontId::monospace(14.0), THEME.text);
    }
}

/// Fills in the place kept for a backing, behind texts drawn over the graph.
fn back_texts(painter: &Painter, place: egui::layers::ShapeIdx, texts: Rect) {
    painter.set(place, Shape::rect_filled(texts.expand2(Vec2::new(5.0, 2.0)), 3.0, THEME.graph.gamma_multiply(0.8)));
}

fn graph(ui: &mut egui::Ui, controls: &mut egui::Ui, rect: Rect, view: &mut View, shared: &Shared, r: &Readings) {
    let painter = ui.painter_at(rect);
    for (i, (name, _)) in SPANS.iter().enumerate() {
        if choice(controls, view.span == i, name, "", 0.0).clicked() {
            view.span = i;
        }
    }
    let written = shared.history.written.load(Ordering::Acquire);
    controls.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let paused = view.paused_at.is_some();
        if choice(ui, paused, if paused { "▶ Resume" } else { "⏸ Pause" }, "Freezes the history", 0.0).clicked() {
            view.paused_at = if paused { None } else { Some(written) };
        }
    });
    // A reset empties the history, so a pause from before it no longer applies.
    if view.paused_at.is_some_and(|p| p > written) {
        view.paused_at = None;
    }

    let plot = Rect::from_min_max(rect.min + Vec2::new(46.0, 42.0), rect.max - Vec2::new(12.0, 30.0));
    painter.rect_filled(plot, 2.0, THEME.graph);
    let y_for = |lu: f32| plot.bottom() - plot.height() * fraction(lu, r.scale);

    for t in lu_ticks(r.scale) {
        let y = y_for(t);
        let zero = t.abs() < 0.01;
        painter.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            Stroke::new(1.0_f32, if zero { THEME.text.gamma_multiply(0.45) } else { THEME.grid }),
        );
        painter.text(Pos2::new(plot.left() - 6.0, y), Align2::RIGHT_CENTER, r.tick_text(t), FontId::proportional(11.0), THEME.label);
    }

    let seconds = SPANS[view.span].1;
    let points = (seconds * STEPS_PER_SECOND).min(HISTORY_LEN);
    let end = view.paused_at.unwrap_or(written);
    let available = end.min(HISTORY_LEN).min(points);
    let x_for = |age: usize| plot.right() - plot.width() * age as f32 / points as f32;

    // Time labels every fifth of the span.
    for i in 0..=5 {
        let age = points * i / 5;
        let x = x_for(age);
        painter.line_segment([Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())], Stroke::new(1.0_f32, THEME.grid.gamma_multiply(0.6)));
        let secs = age / STEPS_PER_SECOND;
        let label = if secs == 0 {
            "now".to_owned()
        } else if secs.is_multiple_of(60) {
            format!("-{}m", secs / 60)
        } else {
            format!("-{secs}s")
        };
        // The ends stay within the graph.
        let align = match i {
            0 => Align2::RIGHT_TOP,
            5 => Align2::LEFT_TOP,
            _ => Align2::CENTER_TOP,
        };
        painter.text(Pos2::new(x, plot.bottom() + 5.0), align, label, FontId::proportional(11.0), THEME.label);
    }

    // One column per pixel: the short-term loudness filled in, the momentary as a line.
    let columns = plot.width().floor().max(1.0) as usize;
    let mut momentary_line = Vec::with_capacity(columns);
    let floor_y = plot.bottom();
    for col in 0..columns {
        let age_hi = points * (columns - col) / columns;
        let age_lo = points * (columns - col - 1) / columns;
        let (mut st, mut m) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
        for age in age_lo..age_hi.max(age_lo + 1) {
            if age >= available {
                break;
            }
            let slot = (end - 1 - age) % HISTORY_LEN;
            st = st.max(shared.history.short_term[slot].load(Ordering::Relaxed));
            m = m.max(shared.history.momentary[slot].load(Ordering::Relaxed));
        }
        let x = plot.left() + col as f32 + 0.5;
        if st.is_finite() {
            let lu = st - r.target;
            let y = y_for(lu);
            painter.line_segment([Pos2::new(x, floor_y), Pos2::new(x, y)], Stroke::new(1.0_f32, loudness_color(lu).gamma_multiply(0.35)));
            painter.circle_filled(Pos2::new(x, y), 0.9, loudness_color(lu));
        }
        if m.is_finite() {
            momentary_line.push(Pos2::new(x, y_for(m - r.target)));
        } else if momentary_line.len() > 1 {
            painter.add(Shape::line(std::mem::take(&mut momentary_line), Stroke::new(1.0_f32, THEME.text.gamma_multiply(0.7))));
        } else {
            momentary_line.clear();
        }
    }
    if momentary_line.len() > 1 {
        painter.add(Shape::line(momentary_line, Stroke::new(1.0_f32, THEME.text.gamma_multiply(0.7))));
    }

    // The integrated loudness so far.
    if r.integrated.is_finite() {
        let lu = r.integrated - r.target;
        let y = y_for(lu);
        painter.add(Shape::dashed_line(
            &[Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            Stroke::new(1.5_f32, loudness_color(lu)),
            6.0,
            4.0,
        ));
        let place = painter.add(Shape::Noop);
        // Under the line at the top of the graph, where there's no room over it.
        let (at, align) = if y - plot.top() > 20.0 { (y - 4.0, Align2::LEFT_BOTTOM) } else { (y + 4.0, Align2::LEFT_TOP) };
        let text = format!("Integrated {}", r.loudness_text(r.integrated));
        let text = painter.text(Pos2::new(plot.left() + 8.0, at), align, text, FontId::proportional(12.0), THEME.text);
        back_texts(&painter, place, text);
    }
    painter.rect_stroke(plot, CornerRadius::same(2), Stroke::new(1.0_f32, THEME.grid), StrokeKind::Inside);

    // A legend in the top right.
    let place = painter.add(Shape::Noop);
    let font = FontId::proportional(12.0);
    let mut texts = Rect::NOTHING;
    let mut x = plot.right() - 8.0;
    let y = plot.top() + 14.0;
    for (name, short_term) in [("short-term", true), ("momentary", false)] {
        let text = painter.text(Pos2::new(x, y), Align2::RIGHT_CENTER, name, font.clone(), THEME.label);
        let swatch =
            Rect::from_center_size(Pos2::new(text.left() - 12.0, y), if short_term { Vec2::new(8.0, 8.0) } else { Vec2::new(12.0, 1.5) });
        let color = if short_term { THEME.level.gamma_multiply(0.7) } else { THEME.text.gamma_multiply(0.7) };
        painter.rect_filled(swatch, 1.0, color);
        texts = texts.union(text).union(swatch);
        x = swatch.left() - 14.0;
    }
    back_texts(&painter, place, texts);
}

/// Minutes and seconds, or tenths of a second for a sound too short for those.
fn duration_text(seconds: f64) -> String {
    if seconds < 9.95 {
        return format!("{seconds:.1} s");
    }
    let seconds = seconds.round() as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// What a measured file's second line says.
fn file_details(file: &FileReadings, target: f32) -> String {
    let mut parts = vec![duration_text(file.seconds)];
    if file.mono {
        parts.push("mono".to_owned());
    }
    if let Some(range) = file.range {
        parts.push(format!("range {range:.1} LU"));
    }
    if file.integrated.is_finite() {
        parts.push(format!("{:+.1} dB to target", target - file.integrated));
    } else {
        parts.push("too short or quiet for a loudness".to_owned());
    }
    if file.damaged {
        parts.push("damaged, parts left out".to_owned());
    }
    parts.join(" · ")
}

const FILE_ROW_H: f32 = 46.0;
/// The widths of the two columns of numbers, from the right.
const FILE_COLUMNS: [f32; 2] = [104.0, 104.0];

/// The files measured without playing them, and the buttons that choose them (ADR 0015).
fn file_list(ui: &mut egui::Ui, controls: &mut egui::Ui, rect: Rect, files: &mut FileChecks, picker: &FilePicker, r: &Readings) {
    if let Some(((), paths)) = picker.take_all() {
        files.add(paths);
    }
    let rows = files.list();
    controls.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let choose = ui.add_enabled(!picker.is_open(), egui::Button::new("Check files…"));
        if choose.on_hover_text("Measures WAV, AIFF or FLAC files as they are, without playing them").clicked() {
            let latest = rows.last().map(|row| row.path.to_string_lossy().into_owned()).unwrap_or_default();
            picker.open_many((), FILE_DIALOG, &latest);
        }
        if !rows.is_empty() {
            if ui.button("Recheck").on_hover_text("Measures every file again, after a new export").clicked() {
                files.recheck();
            }
            if ui.button("Clear").on_hover_text("Empties the list. The files stay where they are").clicked() {
                files.clear();
            }
        }
    });

    let area = Rect::from_min_max(rect.min + Vec2::new(12.0, 42.0), rect.max - Vec2::new(12.0, 12.0));
    let painter = ui.painter_at(area);
    painter.rect_filled(area, 2.0, THEME.graph);
    if rows.is_empty() {
        let text =
            "Check the song you exported\n\nIt's measured from start to end without playing,\nand Output doesn't change the reading.";
        painter.text(area.center(), Align2::CENTER_CENTER, text, FontId::proportional(14.0), THEME.label);
        return;
    }

    let number_x = [area.right() - 12.0 - FILE_COLUMNS[0], area.right() - 12.0];
    for (x, name) in number_x.into_iter().zip(["Integrated", "True peak"]) {
        painter.text(Pos2::new(x, area.top() + 14.0), Align2::RIGHT_CENTER, name, FontId::proportional(12.0), THEME.label);
    }
    let list = Rect::from_min_max(area.min + Vec2::new(0.0, 26.0), area.max);
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(list));
    egui::ScrollArea::vertical().auto_shrink(false).show(&mut ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for file in &rows {
            let (row, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), FILE_ROW_H), Sense::hover());
            let path = file.path.to_string_lossy();
            response.on_hover_text(match &file.state {
                // The row may be too narrow for all of it.
                State::Failed(error) => format!("{path}\n{error}"),
                _ => path.into_owned(),
            });
            let painter = ui.painter_at(row);
            painter.line_segment([row.left_top(), row.right_top()], Stroke::new(1.0_f32, THEME.grid));
            let measured = match &file.state {
                State::Done(readings) => Some(readings),
                _ => None,
            };
            let (details, color) = match &file.state {
                State::Waiting => ("Waiting".to_owned(), THEME.label),
                State::Measuring(done) => (format!("Measuring, {:.0}%", done * 100.0), THEME.label),
                State::Done(readings) => (file_details(readings, r.target), THEME.label),
                State::Failed(error) => (error.clone(), THEME.warn),
            };
            // The details have the whole row under the numbers; the name stops before them.
            let name_end = if measured.is_some() { number_x[1] - FILE_COLUMNS[0] - FILE_COLUMNS[1] } else { row.right() - 12.0 };
            let left = row.left() + 12.0;
            for (text, size, color, y, end) in
                [(file.name(), 14.0, THEME.text, 15.0, name_end), (details, 12.0, color, 34.0, row.right() - 12.0)]
            {
                let mut job = egui::text::LayoutJob::simple_singleline(text, FontId::proportional(size), color);
                job.wrap = egui::text::TextWrapping::truncate_at_width(end - left);
                let text = painter.layout_job(job);
                painter.galley(Pos2::new(left, row.top() + y - text.size().y / 2.0), text, color);
            }
            if let Some(readings) = measured {
                let peak = amp_to_db(readings.true_peak);
                let loudness = if readings.integrated.is_finite() { loudness_color(readings.integrated - r.target) } else { THEME.label };
                let over = if peak > TRUE_PEAK_CEILING { THEME.clip } else { THEME.text };
                for (x, text, color) in
                    [(number_x[0], r.loudness_text(readings.integrated), loudness), (number_x[1], db_text(peak, "dBTP"), over)]
                {
                    painter.text(Pos2::new(x, row.top() + 15.0), Align2::RIGHT_CENTER, text, FontId::monospace(14.0), color);
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meter::Meter;
    use look::headless::Headless;
    use std::f32::consts::TAU;

    /// A minute of a song with quiet verses and a louder chorus, measured as `process` does. The low
    /// sample rate keeps the test quick.
    fn play_a_song(shared: &Shared) {
        const RATE: usize = 8000;
        let mut meter = Meter::new(RATE as f32, 2);
        for n in 0..60 * RATE {
            let t = n as f32 / RATE as f32;
            let section = [0.28, 0.5, 0.7, 0.4, 0.73, 0.76][n / (10 * RATE)];
            // Four beats to a bar of two seconds, and a swell over every two bars.
            let level = section * (0.55 + 0.45 * (-6.0 * (t % 0.5)).exp()) * (0.85 + 0.15 * (TAU * t / 4.0).sin());
            let tone = |hz: f32| (TAU * hz * t).sin();
            let middle = 0.5 * tone(110.0) + 0.3 * tone(277.0) + 0.2 * tone(659.0);
            let side = 0.12 * tone(880.0);
            if meter.push_frame([level * (middle + side), level * (middle - side)]) {
                shared.publish(&meter);
                shared.push_history(&meter);
            }
            if n % 400 == 399 {
                shared.publish_peaks(&mut meter);
            }
        }
    }

    #[test]
    fn every_control_is_reached_from_the_keyboard() {
        let plugin = crate::LoudnessMeter::default();
        let mut editor = LoudnessEditor::new(plugin.params.clone(), plugin.shared.clone());
        let mut window = Headless::new(WINDOW_SIZE.width, WINDOW_SIZE.height);
        THEME.apply(window.ctx());
        editor.gui = Some(window.gui());
        window.frame(vec![], |ui| editor.draw(ui));
        window.frame(vec![], |ui| editor.draw(ui));
        window.picture("loudness-meter-silent");
        let names = window.tab_through(|ui| editor.draw(ui));
        for control in ["Reset on play", "⏸ Pause", "Reset"] {
            assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
        }
    }

    #[test]
    fn the_readings_of_a_song_fit_in_either_unit() {
        let plugin = crate::LoudnessMeter::default();
        let shared = &plugin.shared;
        play_a_song(shared);
        for (units, picture) in [("lufs", "loudness-meter-lufs"), ("lu", "loudness-meter")] {
            let mut editor = LoudnessEditor::new(plugin.params.clone(), plugin.shared.clone());
            let mut window = Headless::new(WINDOW_SIZE.width, WINDOW_SIZE.height);
            THEME.apply(window.ctx());
            let gui = window.gui();
            set(&gui.param_setter(), &plugin.params.units, if units == "lu" { Units::Relative } else { Units::Absolute });
            editor.gui = Some(gui);
            window.frame(vec![], |ui| editor.draw(ui));
            // Drawing takes the recent peaks, so give it some that are a little under the highest.
            for (recent, max) in [(&shared.recent_peak, &shared.max_peak), (&shared.recent_true_peak, &shared.max_true_peak)] {
                for (recent, max) in recent.iter().zip(max) {
                    recent.store(0.8 * max.load(Ordering::Relaxed), Ordering::Relaxed);
                }
            }
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
        }
    }

    #[test]
    fn checked_files_are_listed_with_their_readings() {
        use crate::files::tests::{wait, Folder};
        let folder = Folder::new("editor");
        let plugin = crate::LoudnessMeter::default();
        let mut editor = LoudnessEditor::new(plugin.params.clone(), plugin.shared.clone());
        let mut window = Headless::new(WINDOW_SIZE.width, WINDOW_SIZE.height);
        THEME.apply(window.ctx());
        let gui = window.gui();
        set(&gui.param_setter(), &plugin.params.gain, -3.0);
        editor.gui = Some(gui);
        editor.view.side = Side::Files;
        window.frame(vec![], |ui| editor.draw(ui));
        window.picture("loudness-meter-files-empty");

        let not_audio = folder.tone("Artwork.wav", 48_000.0, -20.0, 1.0, true);
        std::fs::write(&not_audio, "not audio").unwrap();
        editor.files.add(vec![
            folder.tone("Night Drive (master 3).wav", 48_000.0, -14.2, 12.0, true),
            folder.tone("Night Drive (instrumental, with a very long name, final).wav", 44_100.0, -0.5, 8.0, true),
            folder.tone("Voice memo.wav", 48_000.0, -24.0, 5.0, false),
            folder.tone("Kick.wav", 48_000.0, -6.0, 0.15, true),
            not_audio,
        ]);
        wait(&editor.files);
        window.frame(vec![], |ui| editor.draw(ui));
        window.frame(vec![], |ui| editor.draw(ui));
        window.picture("loudness-meter-files");
        let names = window.tab_through(|ui| editor.draw(ui));
        for control in ["History", "Files", "Check files…", "Recheck", "Clear"] {
            assert!(names.iter().any(|name| name == control), "{control} isn't among {names:?}");
        }
        assert!(window.crowded().is_empty(), "{:?}", window.crowded());
    }
}
