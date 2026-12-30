use crate::cabinet::{self, Mic, Speaker};
use crate::filters::Coefficients;
use crate::loader::{Loader, Status};
use crate::{CabinetParam, IrLoader, IrLoaderParams, MicParam, Task};
use convolution::ir::response_frequency;
use egui::{self, Align2, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};
use file_picker::{neighbour, Dialog, FilePicker};
use look::{
    choice, fill_to, knob_row, on_off, panel, panel_title, set, title, Axis, FileAction, FileRow, HzLabels, Knob, Plot, Theme, BLUE,
};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use update_notice::{Product, Updates};

/// The family's look, in the family's blue (ADR 0018 at the root).
const THEME: Theme = Theme::new(BLUE);

/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-ir-loader", name: "OpenIRLoader", version: env!("CARGO_PKG_VERSION") };
const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(880.0, 540.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(800.0, 500.0);

/// The files the plugin loads.
const DIALOG: Dialog = Dialog { title: "Load an impulse response", filter: "WAV impulse responses", extensions: &["wav", "wave", "WAV"] };

pub type Editor = EguiEditor<IrLoaderEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(
    editor_state: Arc<EguiEditorState>,
    params: Arc<IrLoaderParams>,
    loader: Arc<Loader>,
    executor: AsyncExecutor<IrLoader>,
) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        IrLoaderEditor::new(params, loader, executor),
    )
}

pub struct IrLoaderEditor {
    params: Arc<IrLoaderParams>,
    loader: Arc<Loader>,
    executor: AsyncExecutor<IrLoader>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    picker: FilePicker,
    /// The opt-in update check (ADR 0012). Only the editor's thread uses it.
    updates: Mutex<Updates>,
}

impl IrLoaderEditor {
    fn current_path(&self) -> String {
        self.params.ir_path.lock().map(|p| p.clone()).unwrap_or_default()
    }

    /// Saves the path in the plugin's state and loads it on the background thread.
    fn load(&self, path: String) {
        if let Ok(mut p) = self.params.ir_path.lock() {
            *p = path;
        }
        let executor = &self.executor;
        self.loader.request(|| executor.execute_background(Task::Load));
    }

    /// What a click in the file's row asks for.
    fn act(&self, action: FileAction) {
        let current = self.current_path();
        match action {
            FileAction::Open => self.picker.open((), DIALOG, &current),
            FileAction::Step(direction) => {
                if let Some(path) = neighbour(Path::new(&current), DIALOG.extensions, direction) {
                    self.load(path.to_string_lossy().into_owned());
                }
            }
            FileAction::Clear => self.load(String::new()),
        }
    }
}

impl NiceEguiApp for IrLoaderEditor {
    fn build(
        &mut self,
        ctx: egui::Context,
        gui: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        THEME.apply(&ctx);
        self.gui = Some(gui);
        // Only does anything if the player has turned the update check on (ADR 0012).
        if let Ok(mut updates) = self.updates.lock() {
            updates.start();
        }
        Ok(())
    }

    fn editor_closed(&mut self) {
        self.gui = None;
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut nice_plug_egui::Frame) {
        self.draw(ui);
    }
}

impl IrLoaderEditor {
    fn new(params: Arc<IrLoaderParams>, loader: Arc<Loader>, executor: AsyncExecutor<IrLoader>) -> Self {
        Self { params, loader, executor, gui: None, picker: FilePicker::default(), updates: Mutex::new(Updates::new(PRODUCT)) }
    }

    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let Some(gui) = self.gui.clone() else {
            return;
        };
        let setter = &gui.param_setter();
        ui.ctx().request_repaint();
        // Free the engine the audio thread last replaced.
        self.loader.mailbox.collect();
        if let Some(((), path)) = self.picker.take() {
            self.load(path.to_string_lossy().into_owned());
        }
        let status = self.loader.status.lock().map(|s| s.clone()).unwrap_or_default();
        let params = self.params.clone();
        let sample_rate = self.loader.sample_rate.load(Ordering::Relaxed);

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                ui.horizontal(|ui| {
                    title(ui, &THEME, "OPEN IR LOADER");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new("zero latency").color(THEME.label))
                            .on_hover_text("The start of the response is convolved directly and the rest by FFT, so nothing is delayed");
                        if let Ok(mut updates) = self.updates.lock() {
                            updates.menu(ui);
                        }
                    });
                });
                ui.add_space(6.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let gap = 10.0;
                let file_rect = Rect::from_min_size(full.min, Vec2::new(full.width(), 58.0));
                let bottom = Rect::from_min_max(Pos2::new(full.left(), full.bottom() - 150.0), full.max);
                let middle =
                    Rect::from_min_max(Pos2::new(full.left(), file_rect.bottom() + gap), Pos2::new(full.right(), bottom.top() - gap));
                let wave_rect = Rect::from_min_max(middle.min, Pos2::new(middle.center().x - gap / 2.0, middle.bottom()));
                let response_rect = Rect::from_min_max(Pos2::new(middle.center().x + gap / 2.0, middle.top()), middle.max);
                let switch_rect = Rect::from_min_max(Pos2::new(bottom.right() - 150.0, bottom.top()), bottom.max);
                let normalize_rect = Rect::from_min_max(switch_rect.min, Pos2::new(switch_rect.right(), switch_rect.top() + 66.0));
                let cabinet_rect = Rect::from_min_max(Pos2::new(switch_rect.left(), normalize_rect.bottom() + gap / 2.0), switch_rect.max);
                let knobs_rect = Rect::from_min_max(bottom.min, Pos2::new(switch_rect.left() - gap, bottom.bottom()));

                let row = FileRow {
                    load: ("Load IR…", "Choose a WAV file: a cabinet, a room or a short reverb"),
                    step: "file in this folder",
                    clear: "Unload the response, so the sound passes through",
                    empty: ("No impulse response loaded", "Load one, or pick a built-in cabinet. Otherwise the sound passes through"),
                    path: &self.current_path(),
                    name: &status.name,
                    details: &details(&status),
                    error: status.error.as_deref(),
                    dialog_open: self.picker.is_open(),
                };
                if let Some(action) = row.show(ui, &THEME, file_rect, |_| (), |_| ()) {
                    self.act(action);
                }
                waveform(ui, wave_rect, &params, &status);
                response(ui, response_rect, &params, &status, sample_rate);
                knobs(ui, setter, knobs_rect, &params);
                normalize_switch(ui, setter, normalize_rect, &params);
                cabinet_controls(ui, setter, cabinet_rect, &params);
            });
        });
    }
}

/// "Stereo · 44.1 kHz · 512 ms, using 200 ms".
fn details(status: &Status) -> String {
    let channels = if status.file_channels > 1 { "Stereo" } else { "Mono" };
    let rate = status.file_sample_rate / 1000.0;
    let rate = if rate.fract() == 0.0 { format!("{rate:.0} kHz") } else { format!("{rate:.1} kHz") };
    let more = if status.file_truncated { "+" } else { "" };
    format!("{channels} · {rate} · {}{more}, using {}", duration(status.file_seconds), duration(status.used_seconds))
}

fn duration(seconds: f32) -> String {
    if seconds >= 1.0 {
        format!("{seconds:.2} s")
    } else {
        format!("{:.0} ms", seconds * 1000.0)
    }
}

/// The response's envelope in dB, with the part Start and Length leave out dimmed.
fn waveform(ui: &mut egui::Ui, rect: Rect, params: &IrLoaderParams, status: &Status) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.graph);
    panel_title(&painter, &THEME, rect, "WAVEFORM");
    let plot = Rect::from_min_max(rect.min + Vec2::new(12.0, 30.0), rect.max - Vec2::new(12.0, 26.0));
    painter
        .line_segment([Pos2::new(plot.left(), plot.center().y), Pos2::new(plot.right(), plot.center().y)], Stroke::new(1.0, THEME.faint));
    if status.peaks.is_empty() || status.file_seconds <= 0.0 {
        return;
    }
    let file = status.file_seconds;
    let start = (params.start.value() / 1000.0).min(file);
    let end = (start + params.length.value() / 1000.0).min(file);
    let peak = status.peaks.iter().fold(1e-9f32, |m, &v| m.max(v));
    // Show up to where the response fades below the display's floor, or the end marker if
    // that's later, rather than a long silent tail.
    let n = status.peaks.len();
    let audible = status.peaks.iter().rposition(|&p| p > peak * 1e-3).map_or(n, |i| i + 1);
    let total = (file * audible as f32 / n as f32 * 1.15).max(end * 1.05).min(file);
    let x_of = |t: f32| plot.left() + plot.width() * t / total;
    // One bar per pixel column, the loudest peak within it.
    let columns = plot.width().max(1.0) as usize;
    let bars = (0..columns).map(|col| {
        let (t0, t1) = (col as f32 / columns as f32 * total, (col + 1) as f32 / columns as f32 * total);
        let i0 = ((t0 / file * n as f32) as usize).min(n - 1);
        let i1 = ((t1 / file * n as f32).ceil() as usize).clamp(i0 + 1, n);
        let p = status.peaks[i0..i1].iter().fold(0.0f32, |m, &v| m.max(v));
        let t = (t0 + t1) / 2.0;
        (p / peak, if t >= start && t <= end { THEME.accent } else { THEME.dim.gamma_multiply(0.7) })
    });
    let area = Rect::from_min_size(plot.min, Vec2::new(columns as f32, plot.height()));
    look::waveform(&painter, area, -60.0, bars);
    for (t, label) in [(start, "start"), (end, "end")] {
        let x = x_of(t);
        painter.line_segment([Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())], Stroke::new(1.0, THEME.negative.gamma_multiply(0.8)));
        // A tag on a dark background, so it reads over the waveform.
        let galley = painter.layout_no_wrap(label.to_owned(), FontId::proportional(11.0), THEME.negative);
        let size = galley.size() + Vec2::new(8.0, 2.0);
        let left = if label == "start" { x } else { x - size.x };
        let tag = Rect::from_min_size(Pos2::new(left, plot.top()), size);
        painter.rect_filled(tag, 2.0, THEME.graph);
        painter.galley(tag.min + Vec2::new(4.0, 1.0), galley, THEME.negative);
    }
    let y = rect.bottom() - 14.0;
    painter.text(Pos2::new(plot.left(), y), Align2::LEFT_CENTER, "0", FontId::proportional(11.0), THEME.dim);
    painter.text(Pos2::new(plot.right(), y), Align2::RIGHT_CENTER, duration(total), FontId::proportional(11.0), THEME.dim);
    painter.text(rect.right_top() + Vec2::new(-12.0, 10.0), Align2::RIGHT_TOP, "dB scale", FontId::proportional(11.0), THEME.dim);
}

/// The response's frequency response with Low cut and High cut applied, relative to its peak.
fn response(ui: &mut egui::Ui, rect: Rect, params: &IrLoaderParams, status: &Status, sample_rate: f32) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.graph);
    panel_title(&painter, &THEME, rect, "FREQUENCY RESPONSE");
    let plot = Rect::from_min_max(rect.min + Vec2::new(36.0, 30.0), rect.max - Vec2::new(12.0, 26.0));
    let graph = Plot::new(plot, Axis::log(20.0, 20_000.0), Axis::linear(-42.0, 6.0));
    graph.y_lines(&painter, &THEME, [0.0, -12.0, -24.0, -36.0], Some(0.0), |db| format!("{db:.0}"));
    graph.hz_lines(&painter, &THEME, HzLabels::Decades);

    let low = Coefficients::low_cut(params.low_cut.value(), sample_rate);
    let high = Coefficients::high_cut(params.high_cut.value(), sample_rate);
    let n = status.response.len();
    let filters = |hz: f32| low.gain_db(hz, sample_rate) + high.gain_db(hz, sample_rate);
    // The curve: the loaded response relative to its peak, or else the built-in cabinet if one is
    // chosen (it plays only with no response loaded). With neither, the filters are shown alone.
    let points: Vec<Pos2> = if n >= 2 {
        let reference = status.response.iter().fold(-200.0f32, |m, &v| m.max(v));
        (0..n)
            .map(|i| {
                let hz = response_frequency(i, n);
                graph.at(hz, status.response[i] - reference + filters(hz))
            })
            .collect()
    } else if let Some((speaker, mic)) = cabinet_choice(params) {
        const POINTS: usize = 96;
        (0..POINTS)
            .map(|i| {
                let hz = response_frequency(i, POINTS);
                graph.at(hz, cabinet::response_db(speaker, mic, hz) + filters(hz))
            })
            .collect()
    } else {
        return;
    };
    fill_to(&painter, &points, plot.bottom(), THEME.accent.gamma_multiply(0.12));
    painter.add(Shape::line(points, Stroke::new(2.0, THEME.accent)));
    // Where the filters are, when they're on.
    for (on, hz) in [
        (params.low_cut.value() > crate::filters::LOW_CUT_MIN_HZ, params.low_cut.value()),
        (params.high_cut.value() < crate::filters::HIGH_CUT_MAX_HZ, params.high_cut.value()),
    ] {
        if on {
            let x = graph.x_of(hz);
            painter.line_segment(
                [Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())],
                Stroke::new(1.0, THEME.negative.gamma_multiply(0.6)),
            );
        }
    }
    painter.text(rect.right_top() + Vec2::new(-12.0, 10.0), Align2::RIGHT_TOP, "dB, from the peak", FontId::proportional(11.0), THEME.dim);
}

fn knobs(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &IrLoaderParams) {
    panel(ui.painter(), rect, THEME.panel);
    // Output fills from 0 dB, the others from their minimum.
    let knobs = [
        Knob::new(&params.start, "START").hover("Skips the start of the response, such as silence before it"),
        Knob::new(&params.length, "LENGTH").hover("How much of the response to keep. Shorter is tighter and lighter on the CPU"),
        Knob::new(&params.low_cut, "LOW CUT").hover("Takes the lows out of the convolved sound, 12 dB per octave"),
        Knob::new(&params.high_cut, "HIGH CUT").hover("Takes the highs out of the convolved sound, 12 dB per octave"),
        Knob::new(&params.mix, "MIX").hover("The convolved sound against the original"),
        Knob::new(&params.output, "OUTPUT").hover("The level after everything else").origin(1.0),
    ];
    // Centred vertically in the panel: the knob and its two lines of text.
    let top = rect.top() + ((rect.height() - 66.0) / 2.0).max(8.0);
    knob_row(ui, setter, &THEME, rect.with_min_y(top), knobs);
}

fn normalize_switch(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &IrLoaderParams) {
    panel(ui.painter(), rect, THEME.panel);
    let hover =
        "Scales the response so noise comes out at the level it went in. Off plays the file at its own level, which may be much louder";
    ui.painter().text(rect.center_top() + Vec2::new(0.0, 16.0), Align2::CENTER_CENTER, "NORMALIZE", FontId::proportional(13.0), THEME.text);
    let mut child =
        ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_center_size(rect.center() + Vec2::new(0.0, 10.0), Vec2::new(124.0, 28.0))));
    on_off(&mut child, setter, &params.normalize, hover);
}

/// The built-in cabinet the parameters choose, or none.
fn cabinet_choice(params: &IrLoaderParams) -> Option<(Speaker, Mic)> {
    let speaker = match params.cabinet.value() {
        CabinetParam::Off => return None,
        CabinetParam::OneTwelve => Speaker::OneTwelve,
        CabinetParam::TwoTwelve => Speaker::TwoTwelve,
        CabinetParam::FourTwelve => Speaker::FourTwelve,
        CabinetParam::FourTen => Speaker::FourTen,
    };
    let mic = match params.cabinet_mic.value() {
        MicParam::Centre => Mic::Centre,
        MicParam::Edge => Mic::Edge,
    };
    Some((speaker, mic))
}

const CABINETS: [(CabinetParam, &str); 5] = [
    (CabinetParam::Off, "Off"),
    (CabinetParam::OneTwelve, "1x12 combo"),
    (CabinetParam::TwoTwelve, "2x12"),
    (CabinetParam::FourTwelve, "4x12"),
    (CabinetParam::FourTen, "4x10 bass"),
];

/// The built-in cabinet's speaker and mic, under the knobs' column. It plays only when no response
/// is loaded (ADR 0016).
fn cabinet_controls(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &IrLoaderParams) {
    panel(ui.painter(), rect, THEME.panel);
    ui.painter().text(
        rect.center_top() + Vec2::new(0.0, 14.0),
        Align2::CENTER_CENTER,
        "BUILT-IN CAB",
        FontId::proportional(13.0),
        THEME.text,
    );
    let inner = Rect::from_min_max(rect.min + Vec2::new(10.0, 30.0), rect.max - Vec2::new(10.0, 8.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    child.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        let current = params.cabinet.value();
        let hover = "Plays when no impulse response is loaded, so the sound is shaped with no file. Off passes it straight through";
        egui::ComboBox::from_id_salt("built-in-cabinet")
            .width(inner.width())
            .selected_text(CABINETS.iter().find(|(c, _)| *c == current).map_or("Off", |(_, name)| name))
            .show_ui(ui, |ui| {
                for (value, name) in CABINETS {
                    if ui.selectable_label(current == value, name).clicked() && current != value {
                        set(setter, &params.cabinet, value);
                    }
                }
            })
            .response
            .on_hover_text(hover);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let mic = params.cabinet_mic.value();
            let half = (inner.width() - 4.0) / 2.0;
            for (value, text, hover) in [
                (MicParam::Centre, "CENTRE", "The mic on the cone's axis and close: fuller low end"),
                (MicParam::Edge, "EDGE", "The mic off the cone's edge: thinner, with the top rolled off"),
            ] {
                if choice(ui, mic == value, text, hover, half).clicked() && mic != value {
                    set(setter, &params.cabinet_mic, value);
                }
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filters::Biquad;
    use conformance::sound;
    use look::headless::Headless;

    #[test]
    fn text_colours_pass_contrast_on_every_panel() {
        use crate::accessibility::contrast;
        let rgb = |c: egui::Color32| [c.r(), c.g(), c.b()];
        for background in [THEME.background, THEME.panel, THEME.graph] {
            for text in [THEME.label, THEME.text, THEME.dim, THEME.negative, THEME.accent] {
                let ratio = contrast(rgb(text), rgb(background));
                assert!(ratio >= 4.5, "{text:?} on {background:?}: {ratio:.2}");
            }
        }
    }

    #[test]
    fn describes_the_file() {
        let status = Status {
            name: "cab.wav".into(),
            file_channels: 2,
            file_sample_rate: 44_100.0,
            file_seconds: 0.5,
            used_seconds: 0.2,
            ..Status::default()
        };
        assert_eq!(details(&status), "Stereo · 44.1 kHz · 500 ms, using 200 ms");
        assert_eq!(duration(1.5), "1.50 s");
    }

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, picture) in [(MIN_SIZE, "ir-loader-smallest"), (WINDOW_SIZE, "ir-loader")] {
            let plugin = crate::IrLoader::default();
            let mut editor =
                IrLoaderEditor::new(plugin.params.clone(), plugin.loader.clone(), AsyncExecutor::new(Arc::new(|_| ()), Arc::new(|_| ())));
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            editor.gui = Some(window.gui());
            window.frame(vec![], |ui| editor.draw(ui));
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            for control in ["START: ", "LENGTH: ", "LOW CUT: ", "MIX: ", "OUTPUT: ", "Normalize: ON", "CENTRE"] {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }

    /// The README's and the website's picture: a cabinet's response, cut to 96 ms. The file is the
    /// built-in cabinet's response with the speakers' and the room's reflections added, not a
    /// recorded one.
    #[test]
    fn the_window_shows_a_cabinet() {
        if std::env::var_os("LOOK_PICTURES").is_none() {
            return;
        }
        const RATE: u32 = 44_100;
        // An impulse, the same from the next speaker a little later, and a short tail.
        let (stages, count) = crate::cabinet::stages(Speaker::FourTwelve, Mic::Edge, RATE as f32);
        let mut filters = [Biquad::default(); crate::cabinet::MAX_STAGES];
        let response = (0..RATE / 2).map(|i| {
            let t = f64::from(i) / f64::from(RATE);
            let hit = match i {
                30 => 1.0,
                58 => 0.5,
                131 => -0.3,
                _ => 0.0,
            };
            let tail = if i > 30 { 0.12 * sound::noise(t) * (-110.0 * t as f32).exp() } else { 0.0 };
            stages[..count].iter().zip(&mut filters).fold(hit + tail, |x, (stage, filter)| filter.process(stage, x))
        });
        let samples: Vec<u8> = response.flat_map(|x| x.to_le_bytes()).collect();
        // The header of a mono WAV file of 32-bit floats.
        let mut file = b"RIFF".to_vec();
        file.extend((36 + samples.len() as u32).to_le_bytes());
        file.extend(b"WAVEfmt ");
        file.extend([16u32, 1 << 16 | 3, RATE, RATE * 4, 32 << 16 | 4].iter().flat_map(|x| x.to_le_bytes()));
        file.extend(b"data");
        file.extend((samples.len() as u32).to_le_bytes());
        file.extend(samples);
        let folder = std::env::temp_dir().join(format!("ir-loader-picture-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("Closed back 4x12.wav");
        std::fs::write(&path, file).unwrap();

        let plugin = crate::IrLoader::default();
        let mut window = Headless::new(WINDOW_SIZE.width, WINDOW_SIZE.height);
        THEME.apply(window.ctx());
        let gui = window.gui();
        set(&gui.param_setter(), &plugin.params.length, 96.0);
        set(&gui.param_setter(), &plugin.params.low_cut, 47.0);
        set(&gui.param_setter(), &plugin.params.high_cut, 14_000.0);
        *plugin.params.ir_path.lock().unwrap() = path.to_str().unwrap().to_owned();
        plugin.loader.build();
        let mut editor =
            IrLoaderEditor::new(plugin.params.clone(), plugin.loader.clone(), AsyncExecutor::new(Arc::new(|_| ()), Arc::new(|_| ())));
        editor.gui = Some(gui);
        window.frame(vec![], |ui| editor.draw(ui));
        window.frame(vec![], |ui| editor.draw(ui));
        std::fs::remove_dir_all(&folder).unwrap();
        window.picture("ir-loader-cabinet");
    }
}
