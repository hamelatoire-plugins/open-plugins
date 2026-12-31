use crate::filters::Coefficients;
use crate::loader::{Loader, Status};
use crate::rooms::{self, ROOMS};
use crate::{ConvolutionReverb, ConvolutionReverbParams, Task};
use convolution::ir::response_frequency;
use egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};
use file_picker::{neighbour, Dialog, FilePicker};
use look::{fill_to, knob_row, on_off, panel, panel_title, title, Axis, FileAction, FileRow, HzLabels, Knob, Plot, Theme, BLUE};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use update_notice::{Product, Updates};

/// The family's look, in the family's blue (ADR 0018 at the root).
const THEME: Theme = Theme::new(BLUE);
const WARM: Color32 = Color32::from_rgb(240, 130, 70);

/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-convolution-reverb", name: "OpenConvolutionReverb", version: env!("CARGO_PKG_VERSION") };
const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(1000.0, 540.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(920.0, 500.0);

/// The files the plugin loads.
const DIALOG: Dialog = Dialog { title: "Load an impulse response", filter: "WAV impulse responses", extensions: &["wav", "wave", "WAV"] };

pub type Editor = EguiEditor<ConvolutionReverbEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(
    editor_state: Arc<EguiEditorState>,
    params: Arc<ConvolutionReverbParams>,
    loader: Arc<Loader>,
    executor: AsyncExecutor<ConvolutionReverb>,
) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        ConvolutionReverbEditor::new(params, loader, executor),
    )
}

pub struct ConvolutionReverbEditor {
    params: Arc<ConvolutionReverbParams>,
    loader: Arc<Loader>,
    executor: AsyncExecutor<ConvolutionReverb>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    picker: FilePicker,
    /// The opt-in update notice (ADR 0017 at the repository's root).
    updates: Updates,
}

impl ConvolutionReverbEditor {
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
            FileAction::Open => {
                let folder = if rooms::is_built_in(&current) { "" } else { &current };
                self.picker.open((), DIALOG, folder);
            }
            FileAction::Step(direction) => {
                if rooms::is_built_in(&current) {
                    self.load(rooms::neighbour(&current, direction));
                } else if let Some(path) = neighbour(Path::new(&current), DIALOG.extensions, direction) {
                    self.load(path.to_string_lossy().into_owned());
                }
            }
            FileAction::Clear => self.load(String::new()),
        }
    }
}

impl NiceEguiApp for ConvolutionReverbEditor {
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

impl ConvolutionReverbEditor {
    fn new(params: Arc<ConvolutionReverbParams>, loader: Arc<Loader>, executor: AsyncExecutor<ConvolutionReverb>) -> Self {
        Self { params, loader, executor, gui: None, picker: FilePicker::default(), updates: Updates::new(PRODUCT) }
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
                    title(ui, &THEME, "OPEN CONVOLUTION REVERB");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new("zero latency").color(THEME.label))
                            .on_hover_text("The start of the response is convolved directly and the rest by FFT, so nothing is delayed");
                        self.updates.menu(ui);
                    });
                });
                ui.add_space(6.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let gap = 10.0;
                let file_rect = Rect::from_min_size(full.min, Vec2::new(full.width(), 58.0));
                let bottom = Rect::from_min_max(Pos2::new(full.left(), full.bottom() - 108.0), full.max);
                let middle =
                    Rect::from_min_max(Pos2::new(full.left(), file_rect.bottom() + gap), Pos2::new(full.right(), bottom.top() - gap));
                let wave_rect = Rect::from_min_max(middle.min, Pos2::new(middle.center().x - gap / 2.0, middle.bottom()));
                let response_rect = Rect::from_min_max(Pos2::new(middle.center().x + gap / 2.0, middle.top()), middle.max);
                let switch_rect = Rect::from_min_max(Pos2::new(bottom.right() - 140.0, bottom.top()), bottom.max);
                let knobs_rect = Rect::from_min_max(bottom.min, Pos2::new(switch_rect.left() - gap, bottom.bottom()));

                let current = self.current_path();
                let room = rooms::find(&current);
                let hover = room.map(|r| r.describe());
                let row = FileRow {
                    load: ("Load IR…", "Choose a WAV file: a room, a plate or a hall, up to ten seconds of it"),
                    step: if room.is_some() { "built-in room" } else { "file in this folder" },
                    clear: "Unload the response, so the sound passes through",
                    empty: ("No room loaded", "Pick a built-in room or load a WAV file. Until then the sound passes through"),
                    path: hover.as_deref().unwrap_or(&current),
                    name: &status.name,
                    details: &details(&status),
                    error: status.error.as_deref(),
                    dialog_open: self.picker.is_open(),
                };
                let mut chosen = None;
                if let Some(action) = row.show(ui, &THEME, file_rect, |ui| chosen = room_menu(ui, room), |_| ()) {
                    self.act(action);
                }
                if let Some(path) = chosen {
                    self.load(path);
                }
                waveform(ui, wave_rect, &params, &status);
                response(ui, response_rect, &params, &status, sample_rate);
                knobs(ui, setter, knobs_rect, &params);
                normalize_switch(ui, setter, switch_rect, &params);
            });
        });
    }
}

/// The menu of built-in rooms, under their headings. Gives the path of the one chosen.
fn room_menu(ui: &mut egui::Ui, current: Option<&rooms::Room>) -> Option<String> {
    let mut chosen = None;
    let shown = current.map_or("Built-in rooms", |r| r.name);
    ui.spacing_mut().interact_size.y = 30.0;
    let menu = egui::ComboBox::from_id_salt("built-in-room").width(140.0).height(400.0).selected_text(shown).show_ui(ui, |ui| {
        let mut heading = "";
        for room in &ROOMS {
            if room.kind.heading() != heading {
                heading = room.kind.heading();
                ui.label(RichText::new(heading).size(11.0).color(THEME.label));
            }
            let selected = current.is_some_and(|r| r.id == room.id);
            if ui.selectable_label(selected, room.name).on_hover_text(room.describe()).clicked() {
                chosen = Some(room.path());
            }
        }
    });
    menu.response.on_hover_text("Rooms, halls and plates that come with the plugin");
    chosen
}

/// "Stereo · 44.1 kHz · 512 ms, using 200 ms".
fn details(status: &Status) -> String {
    let size = if (status.size - 1.0).abs() < 0.005 { String::new() } else { format!(" at {:.0}% size", status.size * 100.0) };
    if status.built_in {
        return format!("Built in · {}{size}, using {}", duration(status.file_seconds), duration(status.used_seconds));
    }
    let channels = if status.file_channels > 1 { "Stereo" } else { "Mono" };
    let rate = status.file_sample_rate / 1000.0;
    let rate = if rate.fract() == 0.0 { format!("{rate:.0} kHz") } else { format!("{rate:.1} kHz") };
    let more = if status.file_truncated { "+" } else { "" };
    format!("{channels} · {rate} · {}{more}{size}, using {}", duration(status.file_seconds), duration(status.used_seconds))
}

fn duration(seconds: f32) -> String {
    if seconds >= 1.0 {
        format!("{seconds:.2} s")
    } else {
        format!("{:.0} ms", seconds * 1000.0)
    }
}

/// The response's envelope in dB as Size, Decay and Damping leave it, with the part Start and Length leave out dimmed.
fn waveform(ui: &mut egui::Ui, rect: Rect, params: &ConvolutionReverbParams, status: &Status) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.graph);
    panel_title(&painter, &THEME, rect, "WAVEFORM");
    let plot = Rect::from_min_max(rect.min + Vec2::new(12.0, 30.0), rect.max - Vec2::new(12.0, 26.0));
    painter
        .line_segment([Pos2::new(plot.left(), plot.center().y), Pos2::new(plot.right(), plot.center().y)], Stroke::new(1.0, THEME.faint));
    if status.peaks.is_empty() || status.seconds <= 0.0 {
        return;
    }
    let whole = status.seconds;
    let start = (params.start.value() / 1000.0).min(whole);
    let end = (start + params.length.value() / 1000.0).min(whole);
    let peaks = &status.peaks;
    let n = peaks.len();
    let peak = peaks.iter().fold(1e-9f32, |m, &v| m.max(v));
    // Show up to where the response fades below the display's floor, or the end marker if
    // that's later, rather than a long silent tail.
    let audible = peaks.iter().rposition(|&p| p > peak * 1e-3).map_or(n, |i| i + 1);
    let total = (whole * audible as f32 / n as f32 * 1.15).max(end * 1.05).min(whole);
    let x_of = |t: f32| plot.left() + plot.width() * t / total;
    // One bar per pixel column, the loudest peak within it.
    let columns = plot.width().max(1.0) as usize;
    let bars = (0..columns).map(|col| {
        let (t0, t1) = (col as f32 / columns as f32 * total, (col + 1) as f32 / columns as f32 * total);
        let i0 = ((t0 / whole * n as f32) as usize).min(n - 1);
        let i1 = ((t1 / whole * n as f32).ceil() as usize).clamp(i0 + 1, n);
        let p = peaks[i0..i1].iter().fold(0.0f32, |m, &v| m.max(v));
        let t = (t0 + t1) / 2.0;
        (p / peak, if t >= start && t <= end { THEME.accent } else { THEME.dim.gamma_multiply(0.7) })
    });
    let area = Rect::from_min_size(plot.min, Vec2::new(columns as f32, plot.height()));
    look::waveform(&painter, area, -60.0, bars);
    for (t, label) in [(start, "start"), (end, "end")] {
        let x = x_of(t);
        painter.line_segment([Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())], Stroke::new(1.0, WARM.gamma_multiply(0.8)));
        // A tag on a dark background, so it reads over the waveform.
        let galley = painter.layout_no_wrap(label.to_owned(), FontId::proportional(11.0), WARM);
        let size = galley.size() + Vec2::new(8.0, 2.0);
        let left = if label == "start" { x } else { x - size.x };
        let tag = Rect::from_min_size(Pos2::new(left, plot.top()), size);
        painter.rect_filled(tag, 2.0, THEME.graph);
        painter.galley(tag.min + Vec2::new(4.0, 1.0), galley, WARM);
    }
    let y = rect.bottom() - 14.0;
    painter.text(Pos2::new(plot.left(), y), Align2::LEFT_CENTER, "0", FontId::proportional(11.0), THEME.dim);
    painter.text(Pos2::new(plot.right(), y), Align2::RIGHT_CENTER, duration(total), FontId::proportional(11.0), THEME.dim);
    painter.text(rect.right_top() + Vec2::new(-12.0, 10.0), Align2::RIGHT_TOP, "dB scale", FontId::proportional(11.0), THEME.dim);
}

/// The response's frequency response with Low cut and High cut applied, relative to its peak.
fn response(ui: &mut egui::Ui, rect: Rect, params: &ConvolutionReverbParams, status: &Status, sample_rate: f32) {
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
    if n < 2 {
        // No response loaded: draw the filters alone, which is what the dry path doesn't get.
        return;
    }
    let reference = status.response.iter().fold(-200.0f32, |m, &v| m.max(v));
    let points: Vec<Pos2> = (0..n)
        .map(|i| {
            let hz = response_frequency(i, n);
            graph.at(hz, status.response[i] - reference + filters(hz))
        })
        .collect();
    fill_to(&painter, &points, plot.bottom(), THEME.accent.gamma_multiply(0.12));
    painter.add(Shape::line(points, Stroke::new(2.0, THEME.accent)));
    // Where the filters are, when they're on.
    for (on, hz) in [
        (params.low_cut.value() > crate::filters::LOW_CUT_MIN_HZ, params.low_cut.value()),
        (params.high_cut.value() < crate::filters::HIGH_CUT_MAX_HZ, params.high_cut.value()),
    ] {
        if on {
            let x = graph.x_of(hz);
            painter.line_segment([Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())], Stroke::new(1.0, WARM.gamma_multiply(0.6)));
        }
    }
    painter.text(rect.right_top() + Vec2::new(-12.0, 10.0), Align2::RIGHT_TOP, "dB, from the peak", FontId::proportional(11.0), THEME.dim);
}

fn knobs(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &ConvolutionReverbParams) {
    panel(ui.painter(), rect, THEME.panel);
    // Size and Width fill from 100% and Output from 0 dB, the others from their minimum.
    let knobs = [
        Knob::new(&params.predelay, "PRE-DELAY").hover("How long after the dry sound the reverb begins"),
        Knob::new(&params.size, "SIZE")
            .hover("Stretches the room or shrinks it: longer and darker above 100%, shorter and brighter below")
            .origin(1.0),
        Knob::new(&params.decay, "DECAY").hover("How long the reverb lasts, as a share of the response's own reverb time"),
        Knob::new(&params.damping, "DAMPING").hover("How much sooner the highs die away than the lows, as in a room with soft walls"),
        Knob::new(&params.start, "START").hover("Skips the start of the response, such as silence before it"),
        Knob::new(&params.length, "LENGTH").hover("How much of the response to keep. Shorter is tighter and lighter on the CPU"),
        Knob::new(&params.low_cut, "LOW CUT").hover("Takes the lows out of the convolved sound, 12 dB per octave"),
        Knob::new(&params.high_cut, "HIGH CUT").hover("Takes the highs out of the convolved sound, 12 dB per octave"),
        Knob::new(&params.width, "WIDTH")
            .hover("How far apart the reverb's left and right are: 0% is mono, 100% leaves them alone. Does nothing on a mono track")
            .origin(1.0),
        Knob::new(&params.mix, "MIX").hover("The convolved sound against the original"),
        Knob::new(&params.output, "OUTPUT").hover("The level after everything else").origin(1.0),
    ];
    let top = rect.top() + 10.0;
    knob_row(ui, setter, &THEME, rect.with_min_y(top), knobs);
}

fn normalize_switch(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &ConvolutionReverbParams) {
    panel(ui.painter(), rect, THEME.panel);
    let hover =
        "Scales the response so noise comes out at the level it went in. Off plays the file at its own level, which may be much louder";
    ui.painter().text(rect.center_top() + Vec2::new(0.0, 16.0), Align2::CENTER_CENTER, "NORMALIZE", FontId::proportional(13.0), THEME.text);
    let mut child =
        ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_center_size(rect.center() + Vec2::new(0.0, 10.0), Vec2::new(124.0, 28.0))));
    on_off(&mut child, setter, &params.normalize, hover);
}

#[cfg(test)]
mod tests {
    use super::*;
    use look::headless::Headless;

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, picture) in [(MIN_SIZE, "convolution-reverb-smallest"), (WINDOW_SIZE, "convolution-reverb")] {
            let plugin = crate::ConvolutionReverb::default();
            let executor = AsyncExecutor::new(Arc::new(|_| ()), Arc::new(|_| ()));
            let mut editor = ConvolutionReverbEditor::new(plugin.params.clone(), plugin.loader.clone(), executor);
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            editor.gui = Some(window.gui());
            window.frame(vec![], |ui| editor.draw(ui));
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            for control in [
                "PRE-DELAY: ",
                "SIZE: ",
                "DECAY: ",
                "DAMPING: ",
                "WIDTH: ",
                "START: ",
                "LENGTH: ",
                "LOW CUT: ",
                "HIGH CUT: ",
                "MIX: ",
                "OUTPUT: ",
            ] {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }

    #[test]
    fn nothing_overlaps_with_a_hall_loaded() {
        let folder = std::env::temp_dir().join(format!("convolution-reverb-window-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("Large hall.wav");
        // Duller towards the end, as a room is, and different in each channel.
        let mut hall = crate::tests::hall(4.5);
        let mut dull = 0.0;
        for (i, x) in hall.iter_mut().enumerate() {
            dull += (0.6 * (-(i as f32) / 95_000.0).exp() + 0.05) * (*x - dull);
            *x = dull;
        }
        let other = hall.iter().enumerate().map(|(i, x)| x * if i / 7 % 2 == 0 { 1.0 } else { -1.0 }).collect();
        crate::tests::write_wav(&path, &[hall, other]);

        let plugin = crate::ConvolutionReverb::default();
        let params = plugin.params.clone();
        *params.ir_path.lock().unwrap() = path.to_string_lossy().into_owned();
        for (param, value) in [(&params.predelay, 20.0), (&params.damping, 0.4), (&params.low_cut, 120.0), (&params.mix, 0.3)] {
            // SAFETY: the parameter outlives the call, and nothing else uses it.
            unsafe { param.as_ptr()._internal_set_normalized_value(param.preview_normalized(value)) };
        }
        plugin.loader.build();
        std::fs::remove_dir_all(&folder).unwrap();
        for (size, picture) in [(MIN_SIZE, "convolution-reverb-hall-smallest"), (WINDOW_SIZE, "convolution-reverb-hall")] {
            let executor = AsyncExecutor::new(Arc::new(|_| ()), Arc::new(|_| ()));
            let mut editor = ConvolutionReverbEditor::new(params.clone(), plugin.loader.clone(), executor);
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            editor.gui = Some(window.gui());
            window.frame(vec![], |ui| editor.draw(ui));
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
            assert_eq!(window.crowded(), Vec::<String>::new(), "at {size:?}");
        }
    }

    /// Choosing a room in the menu loads it, and the arrows step from there. Also draws the README's picture.
    #[test]
    fn a_built_in_room_is_chosen_from_the_menu() {
        let plugin = crate::ConvolutionReverb::default();
        let params = plugin.params.clone();
        for (param, value) in [(&params.predelay, 20.0), (&params.damping, 0.2), (&params.low_cut, 120.0), (&params.mix, 0.3)] {
            // SAFETY: the parameter outlives the call, and nothing else uses it.
            unsafe { param.as_ptr()._internal_set_normalized_value(param.preview_normalized(value)) };
        }
        for (size, picture) in [(MIN_SIZE, "convolution-reverb-room-smallest"), (WINDOW_SIZE, "convolution-reverb-room")] {
            *params.ir_path.lock().unwrap() = String::new();
            plugin.loader.build();
            let executor = AsyncExecutor::new(Arc::new(|_| ()), Arc::new(|_| ()));
            let mut editor = ConvolutionReverbEditor::new(params.clone(), plugin.loader.clone(), executor);
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            editor.gui = Some(window.gui());
            window.frame(vec![], |ui| editor.draw(ui));
            let click = |at: Pos2| {
                let button = |pressed| egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                };
                [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)], vec![], vec![]]
            };
            let act = |window: &mut Headless, editor: &mut ConvolutionReverbEditor, at| {
                for events in click(at) {
                    window.frame(events, |ui| editor.draw(ui));
                }
                // Long enough for the menu to fade.
                for _ in 0..20 {
                    window.frame(vec![], |ui| editor.draw(ui));
                }
            };
            act(&mut window, &mut editor, Pos2::new(90.0, 68.0));
            // The menu covers the window's own texts, so this isn't checked for overlaps.
            if let Some(folder) = std::env::var_os("LOOK_PICTURES") {
                std::fs::write(Path::new(&folder).join(format!("{picture}-menu.png")), window.png()).unwrap();
            }
            act(&mut window, &mut editor, Pos2::new(60.0, 226.0));
            assert_eq!(editor.current_path(), "built-in:concert-hall");
            plugin.loader.build();
            // Away from every control, so no hover text is drawn.
            act(&mut window, &mut editor, Pos2::new(600.0, 5.0));
            window.picture(picture);
            assert_eq!(window.crowded(), Vec::<String>::new(), "at {size:?}");
            editor.act(FileAction::Step(1));
            assert_eq!(editor.current_path(), "built-in:cathedral");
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
            size: 1.0,
            ..Status::default()
        };
        assert_eq!(details(&status), "Stereo · 44.1 kHz · 500 ms, using 200 ms");
        let larger = Status { size: 1.5, ..status };
        assert_eq!(details(&larger), "Stereo · 44.1 kHz · 500 ms at 150% size, using 200 ms");
        assert_eq!(duration(1.5), "1.50 s");
    }
}
