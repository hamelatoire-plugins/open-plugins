use crate::loader::{CabStatus, Loader, ModelStatus};
use crate::tone::{Coefficients, GATE_OFF_DB};
use crate::tuner::{nearest_note, note_name};
use crate::{Meters, NamPlayer, NamPlayerParams, Task};
use convolution::ir::response_frequency;
use egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};
use file_picker::{neighbour, Dialog, FilePicker};
use look::{choice, fill_to, knob_row, on_off, panel, set, title, Axis, FileAction, FileRow, HzLabels, Knob, Plot, Theme};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use update_notice::{Product, Updates};

/// The family's look, in the plugin's own accent (ADR 0018 at the root).
const THEME: Theme = Theme::new(Color32::from_rgb(240, 164, 64)).with_negative(Color32::from_rgb(110, 170, 230));
/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-nam-player", name: "OpenNAMPlayer", version: env!("CARGO_PKG_VERSION") };

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(900.0, 620.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(820.0, 580.0);

pub type Editor = EguiEditor<NamPlayerEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(
    editor_state: Arc<EguiEditorState>,
    params: Arc<NamPlayerParams>,
    loader: Arc<Loader>,
    meters: Arc<Meters>,
    executor: AsyncExecutor<NamPlayer>,
) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        NamPlayerEditor::new(params, loader, meters, executor),
    )
}

/// Which file a button, the dialog or a step through a folder is about.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Model,
    Cab,
}

impl Kind {
    fn dialog(self) -> Dialog {
        match self {
            Self::Model => Dialog { title: "Load a NAM model", filter: "NAM models", extensions: &["nam", "NAM"] },
            Self::Cab => Dialog { title: "Load a cabinet IR", filter: "WAV impulse responses", extensions: &["wav", "wave", "WAV"] },
        }
    }
}

pub struct NamPlayerEditor {
    params: Arc<NamPlayerParams>,
    loader: Arc<Loader>,
    meters: Arc<Meters>,
    executor: AsyncExecutor<NamPlayer>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    /// The opt-in update notice (ADR 0017 at the repository's root).
    updates: Updates,
    picker: FilePicker<Kind>,
    /// The meters' displayed peaks, falling back slowly.
    shown: [f32; 2],
}

impl NamPlayerEditor {
    fn path(&self, kind: Kind) -> String {
        let m = match kind {
            Kind::Model => &self.params.model_path,
            Kind::Cab => &self.params.ir_path,
        };
        m.lock().map(|p| p.clone()).unwrap_or_default()
    }

    /// Saves the path in the plugin's state and loads it on the background thread.
    fn load(&self, kind: Kind, path: String) {
        let (m, task) = match kind {
            Kind::Model => (&self.params.model_path, Task::LoadModel),
            Kind::Cab => (&self.params.ir_path, Task::LoadCab),
        };
        if let Ok(mut p) = m.lock() {
            *p = path;
        }
        let executor = &self.executor;
        match kind {
            Kind::Model => self.loader.request_model(|| executor.execute_background(task)),
            Kind::Cab => self.loader.request_cab(|| executor.execute_background(task)),
        }
    }

    /// What a click in a file's row asks for.
    fn act(&self, kind: Kind, action: FileAction) {
        let current = self.path(kind);
        match action {
            FileAction::Open => self.picker.open(kind, kind.dialog(), &current),
            FileAction::Step(direction) => {
                if let Some(path) = neighbour(Path::new(&current), kind.dialog().extensions, direction) {
                    self.load(kind, path.to_string_lossy().into_owned());
                }
            }
            FileAction::Clear => self.load(kind, String::new()),
        }
    }
}

impl NiceEguiApp for NamPlayerEditor {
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
        self.meters.tuner_shown.store(false, Ordering::Relaxed);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut nice_plug_egui::Frame) {
        self.draw(ui);
    }
}

impl NamPlayerEditor {
    fn new(params: Arc<NamPlayerParams>, loader: Arc<Loader>, meters: Arc<Meters>, executor: AsyncExecutor<NamPlayer>) -> Self {
        Self { params, loader, meters, executor, gui: None, updates: Updates::new(PRODUCT), picker: FilePicker::default(), shown: [0.0; 2] }
    }

    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let Some(gui) = self.gui.clone() else {
            return;
        };
        let setter = &gui.param_setter();
        ui.ctx().request_repaint();
        // The audio thread listens to the input for the tuner only while this is set.
        self.meters.tuner_shown.store(true, Ordering::Relaxed);
        let tuner_hz = self.meters.tuner.load(Ordering::Relaxed);
        // Free the engines the audio thread last replaced.
        self.loader.collect();
        if let Some((kind, path)) = self.picker.take() {
            self.load(kind, path.to_string_lossy().into_owned());
        }
        let model = self.loader.model_status.lock().map(|s| s.clone()).unwrap_or_default();
        let cab = self.loader.cab_status.lock().map(|s| s.clone()).unwrap_or_default();
        let sample_rate = self.loader.sample_rate.load(Ordering::Relaxed);
        for (shown, meter) in self.shown.iter_mut().zip([&self.meters.input, &self.meters.output]) {
            let peak = meter.swap(0.0, Ordering::Relaxed);
            *shown = peak.max(*shown * 0.9);
        }
        let gate = self.meters.gate.load(Ordering::Relaxed);
        let params = self.params.clone();

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                ui.horizontal(|ui| {
                    title(ui, &THEME, "OPEN NAM PLAYER");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        self.updates.menu(ui);
                        let (text, hover) = rate_note(&model, sample_rate);
                        ui.label(RichText::new(text).color(THEME.label)).on_hover_text(hover);
                    });
                });
                ui.add_space(6.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let gap = 10.0;
                let bar = 58.0;
                let model_rect = Rect::from_min_size(full.min, Vec2::new(full.width(), bar));
                let cab_rect = Rect::from_min_size(Pos2::new(full.left(), model_rect.bottom() + gap), Vec2::new(full.width(), bar));
                let tuner_rect = Rect::from_min_size(Pos2::new(full.left(), cab_rect.bottom() + gap), Vec2::new(full.width(), 64.0));
                let bottom = Rect::from_min_max(Pos2::new(full.left(), full.bottom() - 108.0), full.max);
                let middle =
                    Rect::from_min_max(Pos2::new(full.left(), tuner_rect.bottom() + gap), Pos2::new(full.right(), bottom.top() - gap));
                let meter_rect = Rect::from_min_max(Pos2::new(middle.right() - 150.0, middle.top()), middle.max);
                let curve_rect = Rect::from_min_max(middle.min, Pos2::new(meter_rect.left() - gap, middle.bottom()));
                let switch_rect = Rect::from_min_max(Pos2::new(bottom.right() - 150.0, bottom.top()), bottom.max);
                let lows_rect = Rect::from_min_max(
                    Pos2::new(switch_rect.left() - gap - 200.0, bottom.top()),
                    Pos2::new(switch_rect.left() - gap, bottom.bottom()),
                );
                let knobs_rect = Rect::from_min_max(bottom.min, Pos2::new(lows_rect.left() - gap, bottom.bottom()));

                self.file_bar(ui, setter, model_rect, Kind::Model, &model.name, model.error.as_deref(), &model_details(&model));
                self.file_bar(ui, setter, cab_rect, Kind::Cab, &cab.name, cab.error.as_deref(), &cab_details(&cab));
                tuner_strip(ui, tuner_rect, tuner_hz);
                tone_curve(ui, curve_rect, &params, &cab, sample_rate);
                meters(ui, meter_rect, self.shown, gate, params.gate.value() > GATE_OFF_DB, input_level_dbu(&model));
                knobs(ui, setter, knobs_rect, &params);
                clean_lows(ui, setter, lows_rect, &params);
                normalize_switch(ui, setter, switch_rect, &params, model.metadata.loudness.is_some() || model.name.is_empty());
            });
        });
    }
}

impl NamPlayerEditor {
    /// A file's row. The cabinet's also has the Cab switch.
    #[allow(clippy::too_many_arguments)]
    fn file_bar(&self, ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, kind: Kind, name: &str, error: Option<&str>, details: &str) {
        let (load, empty, tag, color) = match kind {
            Kind::Model => (
                ("Load model…", "Choose a .nam file: a capture of an amp, a pedal or a whole rig"),
                ("No model loaded", "The sound passes through the tone controls unchanged until you load one"),
                "AMP",
                THEME.accent,
            ),
            Kind::Cab => (
                ("Load IR…", "Choose a WAV impulse response of a speaker cabinet"),
                ("No cabinet loaded", "Load an IR when the model is an amp or pedal on its own"),
                "CAB",
                THEME.negative,
            ),
        };
        let row = FileRow {
            load,
            step: "file in this folder",
            clear: "Unload the file",
            empty,
            path: &self.path(kind),
            name,
            details,
            error,
            dialog_open: self.picker.is_open(),
        };
        let action = row.show(
            ui,
            &THEME,
            rect,
            |ui| {
                ui.add_sized([34.0, 30.0], egui::Label::new(RichText::new(tag).size(12.0).strong().color(color)));
            },
            |ui| {
                if kind == Kind::Cab {
                    let on = self.params.cab.value();
                    if choice(ui, on, if on { "Cab on" } else { "Cab off" }, "Play through the cabinet, or hear the model without it", 60.0)
                        .clicked()
                    {
                        set(setter, &self.params.cab, !on);
                    }
                }
            },
        );
        if let Some(action) = action {
            self.act(kind, action);
        }
    }
}

/// The header's note on the rates and the delay resampling adds.
fn rate_note(model: &ModelStatus, sample_rate: f32) -> (String, String) {
    match model.sample_rate {
        Some(rate) if !model.name.is_empty() && model.error.is_none() && rate.round() != sample_rate.round() => (
            format!("resampled to {} · {:.1} ms latency", khz(rate), model.latency as f32 / sample_rate * 1000.0),
            format!(
                "The model was trained at {}, so it runs at that rate and the plugin converts to and from the session's {}. That adds {} samples of latency, which the host compensates.",
                khz(rate),
                khz(sample_rate),
                model.latency
            ),
        ),
        _ => ("zero latency".to_owned(), "The model runs at the session's rate, so nothing is delayed".to_owned()),
    }
}

fn khz(hz: f32) -> String {
    let k = hz / 1000.0;
    if k.fract().abs() < 0.01 {
        format!("{k:.0} kHz")
    } else {
        format!("{k:.1} kHz")
    }
}

/// "Fender Deluxe Reverb · amp · by Someone · WaveNet, 48 kHz".
fn model_details(s: &ModelStatus) -> String {
    let m = &s.metadata;
    let mut parts = Vec::new();
    let gear = [m.gear_make.as_deref(), m.gear_model.as_deref()].into_iter().flatten().collect::<Vec<_>>();
    let gear = match gear.as_slice() {
        [make, model] if model.starts_with(make) => model.to_string(),
        _ => gear.join(" "),
    };
    if !gear.is_empty() {
        parts.push(gear);
    }
    if let Some(t) = &m.gear_type {
        parts.push(t.replace('_', " + "));
    }
    if let Some(by) = &m.modeled_by {
        parts.push(format!("by {by}"));
    }
    let mut arch = s.architecture.clone();
    if let Some(rate) = s.sample_rate {
        arch = format!("{arch}, {}", khz(rate));
    }
    if s.sizes > 1 {
        arch = format!("{arch}, largest of {} sizes", s.sizes);
    }
    parts.push(arch);
    parts.join(" · ")
}

/// "Mono · 48 kHz · 200 ms".
fn cab_details(s: &CabStatus) -> String {
    let channels = if s.channels > 1 { "Stereo" } else { "Mono" };
    let more = if s.truncated { ", cut to" } else { "" };
    format!("{channels} · {} ·{more} {:.0} ms", khz(s.file_sample_rate), s.seconds * 1000.0)
}

/// The level in dBu that 0 dBFS into the loaded model stands for, if its file says.
fn input_level_dbu(s: &ModelStatus) -> Option<f32> {
    s.metadata.input_level_dbu.filter(|dbu| dbu.is_finite() && s.error.is_none())
}

fn panel_title(painter: &egui::Painter, rect: Rect, title: &str) {
    painter.text(rect.left_top() + Vec2::new(12.0, 10.0), Align2::LEFT_TOP, title, FontId::proportional(12.0), THEME.label);
}

/// The tone stack's response, and the cabinet's when one is loaded and on.
fn tone_curve(ui: &mut egui::Ui, rect: Rect, params: &NamPlayerParams, cab: &CabStatus, sample_rate: f32) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.graph);
    panel_title(&painter, rect, "TONE");
    let plot = Rect::from_min_max(rect.min + Vec2::new(36.0, 30.0), rect.max - Vec2::new(12.0, 26.0));
    let graph = Plot::new(plot, Axis::log(20.0, 20_000.0), Axis::linear(-15.0, 15.0));
    graph.y_lines(&painter, &THEME, [-12.0, -6.0, 0.0, 6.0, 12.0], Some(0.0), |db| format!("{db:+.0}"));
    graph.hz_lines(&painter, &THEME, HzLabels::Decades);
    let stack = [
        Coefficients::bass(params.bass.value(), sample_rate),
        Coefficients::middle(params.middle.value(), sample_rate),
        Coefficients::treble(params.treble.value(), sample_rate),
    ];
    let tone_at = |hz: f32| stack.iter().map(|c| c.gain_db(hz, sample_rate)).sum::<f32>();

    // The cabinet, centred on its level around 1 kHz, behind the tone curve.
    if params.cab.value() && cab.response.len() > 1 && cab.error.is_none() {
        let m = cab.response.len();
        let reference =
            (0..m).filter(|&i| (500.0..2000.0).contains(&response_frequency(i, m))).map(|i| cab.response[i]).fold(-200.0f32, f32::max);
        let points: Vec<Pos2> = (0..m)
            .map(|i| {
                let hz = response_frequency(i, m);
                graph.at(hz, cab.response[i] - reference + tone_at(hz))
            })
            .filter(|p| p.x <= plot.right())
            .collect();
        painter.add(Shape::line(points, Stroke::new(1.5, THEME.negative.gamma_multiply(0.8))));
        painter.text(
            rect.right_top() + Vec2::new(-12.0, 10.0),
            Align2::RIGHT_TOP,
            "with the cabinet",
            FontId::proportional(11.0),
            THEME.negative.gamma_multiply(0.8),
        );
    }

    let points = graph.curve(160, tone_at);
    fill_to(&painter, &points, graph.y_of(0.0), THEME.accent.gamma_multiply(0.1));
    painter.add(Shape::line(points, Stroke::new(2.0, THEME.accent)));
}

/// The tuner: the nearest note to the input, how many cents it is off, and a needle from flat
/// to sharp. `hz` is 0 when no clear note is playing (ADR 0014).
fn tuner_strip(ui: &mut egui::Ui, rect: Rect, hz: f32) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.panel);
    let mid_y = rect.center().y;
    let left = rect.left() + 14.0;
    let track = Rect::from_min_max(Pos2::new(rect.left() + 200.0, mid_y - 1.0), Pos2::new(rect.right() - 24.0, mid_y + 1.0));
    let x_of = |cents: f32| track.center().x + track.width() / 2.0 * cents.clamp(-50.0, 50.0) / 50.0;

    if hz > 0.0 {
        let (midi, cents) = nearest_note(hz);
        let color = if cents.abs() < 5.0 {
            THEME.level
        } else if cents.abs() < 20.0 {
            THEME.accent
        } else {
            THEME.clip
        };
        painter.text(Pos2::new(left, mid_y), Align2::LEFT_CENTER, note_name(midi), FontId::proportional(28.0), color);
        painter.text(
            Pos2::new(left + 80.0, mid_y - 9.0),
            Align2::LEFT_CENTER,
            format!("{cents:+.0} ¢"),
            FontId::proportional(14.0),
            THEME.text,
        );
        painter.text(
            Pos2::new(left + 80.0, mid_y + 10.0),
            Align2::LEFT_CENTER,
            format!("{hz:.1} Hz"),
            FontId::proportional(11.0),
            THEME.label,
        );
        painter.circle_filled(Pos2::new(x_of(cents), mid_y), 6.0, color);
    } else {
        painter.text(Pos2::new(left, mid_y), Align2::LEFT_CENTER, "Play a note", FontId::proportional(15.0), THEME.dim);
    }

    painter.line_segment([track.left_center(), track.right_center()], Stroke::new(2.0, THEME.grid));
    for cents in [-50.0f32, -25.0, 0.0, 25.0, 50.0] {
        let x = x_of(cents);
        let tick = if cents == 0.0 { THEME.text } else { THEME.label };
        painter.line_segment([Pos2::new(x, mid_y - 9.0), Pos2::new(x, mid_y + 9.0)], Stroke::new(1.0, tick));
        let label = match cents as i32 {
            -50 => "−50",
            0 => "0",
            50 => "+50",
            _ => "",
        };
        if !label.is_empty() {
            painter.text(Pos2::new(x, rect.bottom() - 6.0), Align2::CENTER_BOTTOM, label, FontId::proportional(10.0), THEME.dim);
        }
    }
    painter.text(Pos2::new(rect.right() - 14.0, rect.top() + 8.0), Align2::RIGHT_TOP, "TUNER", FontId::proportional(11.0), THEME.label);
}

/// Input and output peak meters, a light for the gate, and the level the capture was made at.
fn meters(ui: &mut egui::Ui, rect: Rect, shown: [f32; 2], gate: f32, gate_on: bool, input_dbu: Option<f32>) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.panel);
    panel_title(&painter, rect, "LEVELS");
    let floor = -60.0;
    let top = rect.top() + 32.0;
    // The capture's own level goes under the meters, when its file gives one.
    let foot = if input_dbu.is_some() { rect.bottom() - 20.0 } else { rect.bottom() };
    let bottom = foot - 30.0;
    let y_of = |db: f32| bottom - (db.clamp(floor, 0.0) - floor) / -floor * (bottom - top);
    for db in [0.0f32, -12.0, -24.0, -36.0, -48.0] {
        let y = y_of(db);
        painter.text(Pos2::new(rect.center().x, y), Align2::CENTER_CENTER, format!("{db:.0}"), FontId::proportional(10.0), THEME.dim);
    }
    for (i, (value, label)) in shown.into_iter().zip(["IN", "OUT"]).enumerate() {
        let x = if i == 0 { rect.left() + 34.0 } else { rect.right() - 34.0 };
        let bar = Rect::from_min_max(Pos2::new(x - 9.0, top), Pos2::new(x + 9.0, bottom));
        painter.rect_filled(bar, 2.0, THEME.graph);
        let db = 20.0 * value.max(1e-6).log10();
        let color = if db > -1.0 {
            THEME.clip
        } else if db > -12.0 {
            THEME.accent
        } else {
            THEME.level
        };
        if db > floor {
            painter.rect_filled(Rect::from_min_max(Pos2::new(bar.left(), y_of(db)), bar.max), 2.0, color);
        }
        painter.text(Pos2::new(x, foot - 16.0), Align2::CENTER_CENTER, label, FontId::proportional(11.0), THEME.label);
    }
    if let Some(dbu) = input_dbu {
        let line = Rect::from_min_max(Pos2::new(rect.left(), foot - 4.0), rect.max);
        painter.text(line.center(), Align2::CENTER_CENTER, format!("0 dBFS in = {dbu:.1} dBu"), FontId::proportional(11.0), THEME.label);
        ui.interact(line, ui.scope_id().with("input-dbu"), Sense::hover()).on_hover_text(
            "The level the capture was made at. To drive it as hard as the real amp was, set Input to the level your interface reaches 0 dBFS at, in dBu, minus this one",
        );
    }
    if gate_on {
        let centre = Pos2::new(rect.center().x, rect.top() + 16.0);
        let closed = 1.0 - gate.clamp(0.0, 1.0);
        painter.circle_filled(centre + Vec2::new(30.0, 0.0), 4.0, if closed > 0.5 { THEME.clip } else { THEME.dim });
        painter.text(centre + Vec2::new(26.0, 0.0), Align2::RIGHT_CENTER, "gate", FontId::proportional(11.0), THEME.label);
    }
}

fn knobs(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &NamPlayerParams) {
    panel(ui.painter(), rect, THEME.panel);
    let knobs = [
        Knob::new(&params.input, "INPUT")
            .hover("How hard the model is driven. Captures are made for a DI guitar around -18 dBFS")
            .origin(1.0),
        Knob::new(&params.gate, "GATE")
            .hover("Silences the input while it's below this level, so the amp doesn't amplify hiss and hum")
            .origin(GATE_OFF_DB),
        Knob::new(&params.bass, "BASS").hover("A shelf below about 120 Hz, after the model").origin(0.0),
        Knob::new(&params.middle, "MIDDLE").hover("A wide peak or dip around 650 Hz, after the model").origin(0.0),
        Knob::new(&params.treble, "TREBLE").hover("A shelf above about 2.8 kHz, after the model").origin(0.0),
        Knob::new(&params.output, "OUTPUT").hover("The level after everything else").origin(1.0),
    ];
    knob_row(ui, setter, &THEME, rect.with_min_y(rect.top() + 10.0), knobs);
}

/// The clean lows' switch, and the crossover it turns on (ADR 0016).
fn clean_lows(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &NamPlayerParams) {
    panel(ui.painter(), rect, THEME.panel);
    let on = params.clean_lows.value();
    let (left, right) = rect.split_left_right_at_fraction(0.57);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_center_size(left.center(), Vec2::new(94.0, 28.0))));
    let hover = "Keeps the sound below the crossover out of the model and adds it back clean, so a bass keeps its low end under a capture that thins or distorts it";
    if choice(&mut child, on, "CLEAN LOWS", hover, 94.0).clicked() {
        set(setter, &params.clean_lows, !on);
    }
    Knob::new(&params.clean_lows_hz, "BELOW").spoken("CLEAN LOWS BELOW").hover("Where Clean lows splits the sound").active(on).show(
        ui,
        setter,
        &THEME,
        right.with_min_y(rect.top() + 10.0),
    );
}

fn normalize_switch(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &NamPlayerParams, available: bool) {
    panel(ui.painter(), rect, THEME.panel);
    let hover = if available {
        "Brings every model to the same loudness, from the loudness its file records, so switching models doesn't jump in volume"
    } else {
        "This model's file doesn't record its loudness, so it plays at its own level"
    };
    ui.painter().text(rect.center_top() + Vec2::new(0.0, 16.0), Align2::CENTER_CENTER, "NORMALIZE", FontId::proportional(13.0), THEME.text);
    let mut child =
        ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_center_size(rect.center() + Vec2::new(0.0, 10.0), Vec2::new(124.0, 28.0))));
    on_off(&mut child, setter, &params.normalize, hover);
    if !available {
        ui.painter().text(
            rect.center_bottom() - Vec2::new(0.0, 14.0),
            Align2::CENTER_CENTER,
            "no loudness in file",
            FontId::proportional(11.0),
            THEME.dim,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use look::headless::Headless;
    use nam::Metadata;

    #[test]
    fn describes_the_files() {
        let model = ModelStatus {
            name: "amp.nam".into(),
            architecture: "WaveNet".into(),
            sample_rate: Some(48_000.0),
            sizes: 2,
            metadata: Metadata {
                gear_make: Some("Mark Bass".into()),
                gear_model: Some("Mark Bass Little Mark Tube 800".into()),
                gear_type: Some("amp_cab".into()),
                modeled_by: Some("someone".into()),
                ..Metadata::default()
            },
            ..ModelStatus::default()
        };
        assert_eq!(model_details(&model), "Mark Bass Little Mark Tube 800 · amp + cab · by someone · WaveNet, 48 kHz, largest of 2 sizes");
        let cab = CabStatus { channels: 1, file_sample_rate: 44_100.0, seconds: 0.2, ..CabStatus::default() };
        assert_eq!(cab_details(&cab), "Mono · 44.1 kHz · 200 ms");
        let (note, _) = rate_note(&ModelStatus { latency: 40, ..model }, 44_100.0);
        assert_eq!(note, "resampled to 48 kHz · 0.9 ms latency");
    }

    /// The window with a capture and a cabinet loaded and the clean lows on, at both sizes: the
    /// README's picture, and a check that the capture's level fits beside the rest.
    #[test]
    fn a_loaded_capture_shows_the_level_it_was_made_at() {
        for (size, picture) in [(MIN_SIZE, "nam-player-loaded-smallest"), (WINDOW_SIZE, "nam-player-loaded")] {
            let plugin = crate::NamPlayer::default();
            // SAFETY: the parameter outlives the call, and nothing else reads it meanwhile.
            unsafe { plugin.params.clean_lows.as_ptr()._internal_set_normalized_value(1.0) };
            *plugin.params.model_path.lock().unwrap() = "Example bass amp.nam".into();
            *plugin.params.ir_path.lock().unwrap() = "Example 4x10.wav".into();
            *plugin.loader.model_status.lock().unwrap() = ModelStatus {
                name: "Example bass amp.nam".into(),
                architecture: "WaveNet".into(),
                sample_rate: Some(48_000.0),
                sizes: 1,
                metadata: Metadata {
                    gear_type: Some("amp".into()),
                    loudness: Some(-20.0),
                    input_level_dbu: Some(12.2),
                    ..Metadata::default()
                },
                ..ModelStatus::default()
            };
            // A made-up speaker: it falls below 80 Hz and above 4 kHz.
            let points = crate::loader::RESPONSE_POINTS;
            let response = (0..points)
                .map(|i| {
                    let hz = response_frequency(i, points);
                    -10.0 * (1.0 + (80.0 / hz).powi(4)).log10() - 10.0 * (1.0 + (hz / 4_000.0).powi(6)).log10()
                })
                .collect();
            *plugin.loader.cab_status.lock().unwrap() = CabStatus {
                name: "Example 4x10.wav".into(),
                channels: 1,
                file_sample_rate: 48_000.0,
                seconds: 0.12,
                response,
                ..CabStatus::default()
            };
            let mut editor = NamPlayerEditor::new(
                plugin.params.clone(),
                plugin.loader.clone(),
                plugin.meters.clone(),
                AsyncExecutor::new(Arc::new(|_| ()), Arc::new(|_| ())),
            );
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            editor.gui = Some(window.gui());
            for _ in 0..2 {
                plugin.meters.input.store(0.12, Ordering::Relaxed);
                plugin.meters.output.store(0.3, Ordering::Relaxed);
                window.frame(vec![], |ui| editor.draw(ui));
            }
            window.picture(picture);
        }
        let error = ModelStatus {
            error: Some("no".into()),
            metadata: Metadata { input_level_dbu: Some(12.2), ..Metadata::default() },
            ..ModelStatus::default()
        };
        assert_eq!(input_level_dbu(&error), None, "a file that didn't load says nothing");
    }

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, picture) in [(MIN_SIZE, "nam-player-smallest"), (WINDOW_SIZE, "nam-player")] {
            let plugin = crate::NamPlayer::default();
            let mut editor = NamPlayerEditor::new(
                plugin.params.clone(),
                plugin.loader.clone(),
                plugin.meters.clone(),
                AsyncExecutor::new(Arc::new(|_| ()), Arc::new(|_| ())),
            );
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            editor.gui = Some(window.gui());
            window.frame(vec![], |ui| editor.draw(ui));
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            for control in [
                "Load model",
                "Load IR",
                "Cab o",
                "INPUT: ",
                "GATE: ",
                "OUTPUT: ",
                "CLEAN LOWS",
                "CLEAN LOWS BELOW: ",
                "Normalize: ON",
                "Normalize: OFF",
            ] {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }
}
