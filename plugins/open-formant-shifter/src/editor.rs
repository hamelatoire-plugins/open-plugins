use crate::engine::{HARMONIES, MAX_FORMANT, MAX_SEMITONES};
use crate::presets::{current, KEPT, PRESETS};
use crate::scale::Scale;
use crate::{FormantShifter, FormantShifterParams, Shared, VoiceParams, GRAPH_LENGTH, NO_NOTE, OFF};
use egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};
use look::{choice, panel, panel_title, set, title, toggle, Knob, Theme, BLUE};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use user_presets::{Factory, PresetMenu};

/// The family's look, in the family's blue (ADR 0018 at the root).
const THEME: Theme = Theme::new(BLUE);
const WAVE: Color32 = Color32::from_rgb(120, 132, 148);

/// Each harmony voice's knobs and its line in the graph.
const VOICE_COLORS: [Color32; HARMONIES] = [Color32::from_rgb(120, 205, 130), Color32::from_rgb(196, 150, 245)];
/// The graph reaches as far as a voice can: the lead's widest shift and the widest interval.
const GRAPH_SEMITONES: f32 = 2.0 * MAX_SEMITONES;

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(900.0, 600.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(860.0, 560.0);

pub type Editor = EguiEditor<FormantShifterEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<FormantShifterParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        FormantShifterEditor::new(params, shared),
    )
}

pub struct FormantShifterEditor {
    params: Arc<FormantShifterParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    /// The preset menu, with the user presets (ADR 0013).
    presets: PresetMenu,
}

impl NiceEguiApp for FormantShifterEditor {
    fn build(
        &mut self,
        ctx: egui::Context,
        gui: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        THEME.apply(&ctx);
        self.gui = Some(gui);
        self.presets.refresh();
        Ok(())
    }

    fn editor_closed(&mut self) {
        self.gui = None;
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut nice_plug_egui::Frame) {
        self.draw(ui);
    }
}

impl FormantShifterEditor {
    fn new(params: Arc<FormantShifterParams>, shared: Arc<Shared>) -> Self {
        Self {
            presets: PresetMenu::new(FormantShifter::NAME, FormantShifter::CLAP_ID, &KEPT, params.user_preset.clone()),
            params,
            shared,
            gui: None,
        }
    }

    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        let setter = &gui.param_setter();
        let (params, shared, presets) = (&*self.params, &*self.shared, &mut self.presets);
        ui.ctx().request_repaint();

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                top_bar(ui, gui, params, shared, presets);
                ui.add_space(6.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let gap = 10.0;
                let row = 116.0;
                let below = |y: f32| Rect::from_min_max(Pos2::new(full.left(), y), Pos2::new(full.right(), y + row));
                let voices_row = below(full.bottom() - row);
                let lead_row = below(voices_row.top() - gap - row);
                let top = Rect::from_min_max(full.min, Pos2::new(full.right(), lead_row.top() - gap));

                let (shift_rect, graph_rect) = split_left(top, 260.0, gap);
                shift_display(ui, setter, shift_rect, params, shared);
                history_graph(ui, graph_rect, shared);

                let side = 214.0;
                let (lead_rect, midi_rect) = split_left(lead_row, lead_row.width() - side - gap, gap);
                let (lead_rect, low_rect) = split_left(lead_rect, lead_rect.width() - 196.0 - gap, gap);
                lead(ui, setter, lead_rect, params);
                low_end(ui, setter, low_rect, params);
                midi(ui, setter, midi_rect, params);

                let (voices_rect, scale_rect) = split_left(voices_row, voices_row.width() - side - gap, gap);
                let (first, second) = split_left(voices_rect, (voices_rect.width() - gap) / 2.0, gap);
                for (v, (rect, voice)) in [first, second].into_iter().zip(params.voices()).enumerate() {
                    harmony(ui, setter, rect, v, voice);
                }
                scale(ui, setter, scale_rect, params);
            });
        });
    }
}

/// The first `width` of `rect`, and the rest after a gap.
fn split_left(rect: Rect, width: f32, gap: f32) -> (Rect, Rect) {
    let x = rect.left() + width;
    (Rect::from_min_max(rect.min, Pos2::new(x, rect.bottom())), Rect::from_min_max(Pos2::new(x + gap, rect.top()), rect.max))
}

fn top_bar(ui: &mut egui::Ui, gui: &GuiContext, params: &FormantShifterParams, shared: &Shared, presets: &mut PresetMenu) {
    ui.horizontal(|ui| {
        title(ui, &THEME, "OPEN FORMANT SHIFTER");
        ui.add_space(20.0);
        ui.label(RichText::new("PRESET").color(THEME.label));
        let factory: Vec<Factory> = PRESETS.iter().map(|p| Factory { name: p.name, description: p.description }).collect();
        let selected = current(params).and_then(|c| PRESETS.iter().position(|p| p.name == c.name));
        if let Some(preset) = presets.ui(ui, params, gui, &factory, selected).and_then(|i| PRESETS.get(i)) {
            preset.apply(params, gui);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let latency_ms = shared.latency_seconds.load(Ordering::Relaxed) * 1000.0;
            ui.label(RichText::new(format!("{latency_ms:.0} ms latency")).color(THEME.label))
                .on_hover_text("Your host delays the other tracks to match. Nothing changes it.");
        });
    });
}

fn shift_color(shift: f32) -> Color32 {
    if shift < -0.005 {
        THEME.negative
    } else {
        THEME.accent
    }
}

/// The shift in big digits, with a bar across the range. Drag it up and down to change the
/// pitch by semitones, or with Shift held to change the cents. Double-click to reset both.
fn shift_display(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &FormantShifterParams, shared: &Shared) {
    let id = ui.scope_id().with("shift");
    let response = ui
        .interact(rect, id, Sense::click_and_drag())
        .on_hover_text("Drag up or down to change the pitch. Hold Shift for cents. Double-click to reset.");
    if response.double_clicked() {
        set(setter, &params.pitch, 0.0);
        set(setter, &params.fine, 0.0);
    } else if response.drag_started() {
        let fine = ui.input(|i| i.modifiers.shift);
        let start = if fine { params.fine.value() } else { params.pitch.value() };
        ui.data_mut(|d| d.insert_temp(id, (fine, start)));
        setter.begin_set_parameter(if fine { &params.fine } else { &params.pitch });
    } else if response.dragged() {
        let (fine, value) = ui.data_mut(|d| {
            let (fine, value) = d.get_temp_mut_or(id, (false, params.pitch.value()));
            *value -= response.drag_delta().y / if *fine { 1.5 } else { 12.0 };
            (*fine, *value)
        });
        if fine {
            setter.set_parameter(&params.fine, value.clamp(-100.0, 100.0).round());
        } else {
            setter.set_parameter(&params.pitch, value.clamp(-MAX_SEMITONES, MAX_SEMITONES).round());
        }
    }
    if response.drag_stopped() {
        let fine = ui.data(|d| d.get_temp::<(bool, f32)>(id)).is_some_and(|(fine, _)| fine);
        setter.end_set_parameter(if fine { &params.fine } else { &params.pitch });
    }

    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.panel);
    let shift = shared.shifts[0].load(Ordering::Relaxed);
    let color = shift_color(shift);
    painter.text(rect.left_top() + Vec2::new(14.0, 12.0), Align2::LEFT_TOP, "SHIFT", FontId::proportional(13.0), THEME.label);

    centre_bar(&painter, rect, 32.0, shift / MAX_SEMITONES, color);
    let digits = if shift.abs() < 0.005 { "±0.00".to_owned() } else { format!("{shift:+.2}") };
    let hovered = response.hovered() || response.dragged();
    let centred = |y: f32, text: String, size: f32, color: Color32| {
        painter.text(Pos2::new(rect.center().x, rect.top() + y), Align2::CENTER_CENTER, text, FontId::proportional(size), color);
    };
    centred(74.0, digits, 46.0, if hovered { color.gamma_multiply(1.2) } else { color });
    centred(110.0, format!("semitones   {}", interval_name(shift)), 13.0, THEME.text);

    let formant = params.formant.value();
    painter.text(rect.left_top() + Vec2::new(14.0, 134.0), Align2::LEFT_TOP, "FORMANTS", FontId::proportional(13.0), THEME.label);
    centre_bar(&painter, rect, 156.0, formant / MAX_FORMANT, shift_color(formant));
    let body = match formant.round() as i32 {
        0 => "the body stays the same".to_owned(),
        f if f > 0 => format!("{f:+}%, a smaller body"),
        f => format!("{f:+}%, a larger body"),
    };
    centred(180.0, body, 13.0, THEME.text);

    let note = shared.midi_note.load(Ordering::Relaxed);
    let caption = if !params.midi.value() {
        "MIDI control off".to_owned()
    } else if note == NO_NOTE {
        format!("Play a note. {} plays the knobs' shift.", notes::note_name(params.root.value()))
    } else {
        format!("MIDI {}  {:+} st", notes::note_name(note), note - params.root.value())
    };
    painter.text(
        Pos2::new(rect.center().x, rect.bottom() - 18.0),
        Align2::CENTER_CENTER,
        caption,
        FontId::proportional(13.0),
        if note != NO_NOTE { THEME.accent } else { THEME.dim },
    );
}

/// A bar across `rect` at `y`, lit from the middle to `value`, -1 to 1.
fn centre_bar(painter: &egui::Painter, rect: Rect, y: f32, value: f32, color: Color32) {
    let bar = Rect::from_min_max(rect.left_top() + Vec2::new(14.0, y), Pos2::new(rect.right() - 14.0, rect.top() + y + 4.0));
    painter.rect_filled(bar, 2.0, THEME.graph);
    let x_of = |v: f32| bar.center().x + v.clamp(-1.0, 1.0) * bar.width() / 2.0;
    let x = x_of(value);
    painter.rect_filled(Rect::from_x_y_ranges(x.min(bar.center().x)..=x.max(bar.center().x), bar.y_range()), 2.0, color);
    for v in [-1.0, -0.5, 0.0, 0.5, 1.0] {
        painter
            .line_segment([Pos2::new(x_of(v), bar.bottom() + 2.0), Pos2::new(x_of(v), bar.bottom() + 6.0)], Stroke::new(1.0, THEME.grid));
    }
}

/// The interval nearest a shift, such as "fifth up".
fn interval_name(shift: f32) -> String {
    const NAMES: [&str; 12] = [
        "unison",
        "minor second",
        "major second",
        "minor third",
        "major third",
        "fourth",
        "tritone",
        "fifth",
        "minor sixth",
        "major sixth",
        "minor seventh",
        "major seventh",
    ];
    let semitones = shift.round() as i32;
    if semitones == 0 {
        return "unison".to_owned();
    }
    let size = semitones.unsigned_abs() as usize;
    let direction = if semitones > 0 { "up" } else { "down" };
    let name = match (size / 12, size % 12) {
        (1, 0) => "octave".to_owned(),
        (2, 0) => "two octaves".to_owned(),
        (0, n) => NAMES[n].to_owned(),
        (_, n) => format!("octave + {}", NAMES[n]),
    };
    format!("{name} {direction}")
}

/// The last few seconds of the input's waveform, with the lead's and the voices' shifts over it.
fn history_graph(ui: &mut egui::Ui, rect: Rect, shared: &Shared) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.graph);
    let plot = Rect::from_min_max(rect.min + Vec2::new(40.0, 12.0), rect.max - Vec2::new(12.0, 12.0));
    let head = shared.graph_head.load(Ordering::Relaxed);
    let point = |ring: &[AtomicF32], i: usize| ring[(head + i) % GRAPH_LENGTH].load(Ordering::Relaxed);
    let x_of = |i: usize| plot.left() + plot.width() * i as f32 / (GRAPH_LENGTH - 1) as f32;
    let y_of = |st: f32| plot.center().y - st / GRAPH_SEMITONES * plot.height() / 2.0;

    for st in [-24.0f32, -12.0, 0.0, 12.0, 24.0] {
        let y = y_of(st);
        painter.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            Stroke::new(1.0, if st == 0.0 { Color32::from_rgb(40, 48, 60) } else { Color32::from_rgb(26, 32, 41) }),
        );
        let label = if st == 0.0 { "0".to_owned() } else { format!("{st:+.0}") };
        painter.text(Pos2::new(plot.left() - 8.0, y), Align2::RIGHT_CENTER, label, FontId::proportional(11.0), THEME.dim);
    }

    // The waveform as a mirrored peak envelope, on a decibel scale so quiet parts still show.
    let half = plot.height() * 0.42;
    for i in 0..GRAPH_LENGTH {
        let peak = point(&shared.graph_level, i);
        if peak <= 1e-4 {
            continue;
        }
        let db = 20.0 * peak.log10();
        let height = ((db + 60.0) / 60.0).clamp(0.0, 1.0) * half;
        let x = x_of(i);
        painter.line_segment(
            [Pos2::new(x, plot.center().y - height), Pos2::new(x, plot.center().y + height)],
            Stroke::new(1.5, WAVE.gamma_multiply(0.55)),
        );
    }

    // The voices under the lead, which is coloured by its direction.
    for (v, ring) in shared.graph_shifts.iter().enumerate().rev() {
        let color_of = |st: f32| if v == 0 { shift_color(st) } else { VOICE_COLORS[v - 1] };
        let width = if v == 0 { 2.5 } else { 1.8 };
        let mut line: Vec<Pos2> = Vec::with_capacity(GRAPH_LENGTH);
        let mut last_color = THEME.accent;
        let draw = |line: &mut Vec<Pos2>, color| {
            if line.len() > 1 {
                painter.add(Shape::line(std::mem::take(line), Stroke::new(width, color)));
            }
            line.clear();
        };
        for i in 0..GRAPH_LENGTH {
            let st = point(ring, i);
            if st <= OFF {
                draw(&mut line, last_color);
                continue;
            }
            let color = color_of(st);
            let p = Pos2::new(x_of(i), y_of(st));
            if color != last_color {
                if !line.is_empty() {
                    line.push(p);
                }
                draw(&mut line, last_color);
            }
            line.push(p);
            last_color = color;
        }
        draw(&mut line, last_color);
        let now = shared.shifts[v].load(Ordering::Relaxed);
        if now > OFF {
            painter.circle_filled(Pos2::new(plot.right(), y_of(now)), 4.5, color_of(now));
        }
    }

    let freq = shared.freq.load(Ordering::Relaxed);
    let (heard, color) = if freq > 0.0 {
        let pitch = 69.0 + 12.0 * (freq / 440.0).log2();
        (format!("Hearing {}", notes::note_name(pitch.round() as i32)), THEME.text)
    } else {
        ("Listening for one clear note".to_owned(), THEME.dim)
    };
    painter.text(plot.left_top() + Vec2::new(4.0, 2.0), Align2::LEFT_TOP, heard, FontId::proportional(13.0), color);
    painter.text(rect.right_top() + Vec2::new(-12.0, 14.0), Align2::RIGHT_TOP, "last 5 seconds", FontId::proportional(12.0), THEME.dim);
}

/// The `i`th of `count` equal places for a knob under a panel's title.
fn place(rect: Rect, i: usize, count: usize) -> Rect {
    let width = rect.width() / count as f32;
    Rect::from_min_size(Pos2::new(rect.left() + width * i as f32, rect.top() + 30.0), Vec2::new(width, rect.height() - 34.0))
}

/// A panel with its title, and room for a switch at the right of the title.
fn titled(ui: &mut egui::Ui, rect: Rect, text: &str, color: Color32) {
    panel(ui.painter(), rect, THEME.panel);
    ui.painter().text(rect.left_top() + Vec2::new(12.0, 8.0), Align2::LEFT_TOP, text, FontId::proportional(12.0), color);
}

/// What switches a panel on, at its top right.
fn corner_switch(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, param: &BoolParam, text: &str, hover: &str, color: Color32) {
    let corner = Rect::from_min_max(rect.left_top() + Vec2::new(60.0, 5.0), Pos2::new(rect.right() - 8.0, rect.top() + 29.0));
    let mut child = ui
        .new_child(egui::UiBuilder::new().id_salt(param.name()).max_rect(corner).layout(egui::Layout::right_to_left(egui::Align::Center)));
    toggle(&mut child, setter, &THEME, param, text, hover, color);
}

fn lead(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &FormantShifterParams) {
    panel(ui.painter(), rect, THEME.panel);
    panel_title(ui.painter(), &THEME, rect, "LEAD");
    ui.painter().text(
        rect.right_top() + Vec2::new(-12.0, 8.0),
        Align2::RIGHT_TOP,
        "For single notes: chords and drums turn rough",
        FontId::proportional(12.0),
        THEME.dim,
    );
    let knobs = [
        (&params.pitch, "PITCH", "The shift in semitones, up to an octave either way. The formants stay where they are"),
        (&params.fine, "FINE", "Adds up to a semitone either way, in cents"),
        (
            &params.formant,
            "FORMANT",
            "Moves the body of the note without its pitch, on the lead and the voices. Left is larger and heavier, right is smaller and lighter",
        ),
        (&params.mix, "MIX", "The shifted sound and its voices against the original"),
    ];
    let count = knobs.len();
    for (i, (param, label, hover)) in knobs.into_iter().enumerate() {
        Knob::new(param, label).hover(hover).from_zero().show(ui, setter, &THEME, place(rect, i, count));
    }
}

fn low_end(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &FormantShifterParams) {
    titled(ui, rect, "LOW END", THEME.label);
    corner_switch(
        ui,
        setter,
        rect,
        &params.keep_low,
        "Keep dry",
        "Leaves everything below the crossover as it is, so a bass keeps its bottom. Turn it off to shift the whole sound, as for a voice",
        THEME.accent,
    );
    Knob::new(&params.crossover, "CROSSOVER")
        .hover("Below this the sound stays dry, and the shifted sound stays out of the way")
        .active(params.keep_low.value())
        .show(ui, setter, &THEME, place(rect, 0, 1));
}

fn harmony(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, v: usize, voice: &VoiceParams) {
    let on = voice.on.value();
    let color = VOICE_COLORS[v];
    let name = format!("VOICE {}", v + 1);
    titled(ui, rect, &name, if on { color } else { THEME.label });
    corner_switch(ui, setter, rect, &voice.on, if on { "On" } else { "Off" }, "Adds this harmony voice", color);
    let spoken = ["INTERVAL", "CENTS", "LEVEL", "PAN"].map(|control| format!("{name} {control}"));
    Knob::new(&voice.interval, "INTERVAL")
        .hover("The voice's distance from the lead, in semitones. With Snap on, it moves to the nearest note of the scale")
        .origin(0)
        .color(color)
        .active(on)
        .spoken(&spoken[0])
        .show(ui, setter, &THEME, place(rect, 0, 4));
    let knobs = [
        (&voice.cents, "CENTS", "Detunes the voice by up to a semitone"),
        (&voice.level, "LEVEL", "The voice's level. In the middle of the pan, 0 dB is as loud as the lead"),
        (&voice.pan, "PAN", "Where the voice sits, left to right"),
    ];
    for (i, (param, label, hover)) in knobs.into_iter().enumerate() {
        let knob = Knob::new(param, label).hover(hover).color(color).active(on).spoken(&spoken[i + 1]);
        let knob = if label == "LEVEL" { knob } else { knob.from_zero() };
        knob.show(ui, setter, &THEME, place(rect, i + 1, 4));
    }
}

/// The rows under a side panel's title.
fn rows(ui: &mut egui::Ui, rect: Rect, name: &str, add: impl FnOnce(&mut egui::Ui)) {
    let area = Rect::from_min_max(rect.left_top() + Vec2::new(12.0, 40.0), rect.max - Vec2::splat(8.0));
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt(name).max_rect(area));
    child.spacing_mut().item_spacing = Vec2::new(4.0, 8.0);
    add(&mut child);
}

/// A note between a − and a + button.
fn stepper(ui: &mut egui::Ui, setter: &ParamSetter, param: &IntParam, label: &str, hover: &str, max: i32, active: bool) {
    let value = param.value();
    ui.horizontal(|ui| {
        ui.add_sized([42.0, 24.0], egui::Label::new(RichText::new(label).color(if active { THEME.text } else { THEME.dim })));
        if ui.add_sized([28.0, 24.0], egui::Button::new("−")).on_hover_text("A semitone lower").clicked() && value > 0 {
            set(setter, param, value - 1);
        }
        let shown = RichText::new(param.to_string()).size(15.0).color(if active { THEME.accent } else { THEME.dim });
        ui.add_sized([48.0, 24.0], egui::Label::new(shown)).on_hover_text(hover);
        if ui.add_sized([28.0, 24.0], egui::Button::new("+")).on_hover_text("A semitone higher").clicked() && value < max {
            set(setter, param, value + 1);
        }
    });
}

fn midi(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &FormantShifterParams) {
    titled(ui, rect, "MIDI", THEME.label);
    let on = params.midi.value();
    let hover = "Held MIDI notes shift by their distance from the root note, on top of the knobs";
    corner_switch(ui, setter, rect, &params.midi, "Shift by note", hover, THEME.accent);
    rows(ui, rect, "midi", |ui| stepper(ui, setter, &params.root, "Root", "The MIDI note that shifts by nothing", 127, on));
}

fn scale(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &FormantShifterParams) {
    titled(ui, rect, "SCALE", THEME.label);
    let on = params.snap.value();
    let hover = "Moves each voice to the nearest note of the scale, so an interval stays in the key";
    corner_switch(ui, setter, rect, &params.snap, "Snap voices", hover, THEME.accent);
    rows(ui, rect, "scale", |ui| {
        stepper(ui, setter, &params.key, "Key", "The key of the song", 11, on);
        let current = params.scale.value();
        egui::ComboBox::from_id_salt("scale").selected_text(Scale::variants()[current.to_index()]).width(158.0).show_ui(ui, |ui| {
            for (i, name) in Scale::variants().iter().enumerate() {
                let option = Scale::from_index(i);
                if choice(ui, option == current, name, "", 0.0).clicked() {
                    set(setter, &params.scale, option);
                }
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use look::headless::Headless;

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, picture) in [(MIN_SIZE, "formant-shifter-smallest"), (WINDOW_SIZE, "formant-shifter")] {
            let plugin = crate::FormantShifter::default();
            let mut editor = FormantShifterEditor::new(plugin.params.clone(), plugin.shared.clone());
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            editor.gui = Some(window.gui());
            window.frame(vec![], |ui| editor.draw(ui));
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            let controls = ["PITCH: ", "FINE: ", "FORMANT: ", "MIX: ", "CROSSOVER: ", "Keep dry", "Snap voices", "Shift by note"];
            let voices = ["VOICE 1 INTERVAL: ", "VOICE 1 PAN: ", "VOICE 2 INTERVAL: ", "VOICE 2 LEVEL: "];
            for control in controls.into_iter().chain(voices) {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }

    /// The picture for the README and the website: a bass line through the engine, with a third
    /// and a fifth above it. Only drawn when it's asked for, since it plays for five seconds.
    #[test]
    fn draws_a_bass_line_when_pictures_are_asked_for() {
        if std::env::var_os("LOOK_PICTURES").is_none() {
            return;
        }
        const SR: usize = 48_000;
        let plugin = crate::FormantShifter::default();
        let (params, shared) = (plugin.params.clone(), plugin.shared.clone());
        let mut editor = FormantShifterEditor::new(params.clone(), shared.clone());
        let mut window = Headless::new(WINDOW_SIZE.width, WINDOW_SIZE.height);
        THEME.apply(window.ctx());
        let gui = window.gui();
        PRESETS.iter().find(|p| p.name == "Triad In Key").unwrap().apply(&*params, &gui);
        set(&gui.param_setter(), &params.formant, -12.0);
        set(&gui.param_setter(), &params.key, 7);

        // A line in G major: G B C D, B A G.
        let mut engine = crate::engine::Engine::new(SR as f32);
        let settings = params.settings();
        let line = [31, 35, 36, 38, 35, 33, 31];
        let (mut phase, mut peak) = (0.0f32, 0.0f32);
        for i in 0..5 * SR {
            let t = i as f32 / SR as f32 / 0.72;
            let hz = 440.0 * 2f32.powf((line[(t as usize).min(6)] - 69) as f32 / 12.0);
            phase = (phase + hz / SR as f32).fract();
            let level = 0.5 * (-2.5 * t.fract()).exp() * (t.fract() * 60.0).min(1.0);
            let x = level * (1..=8).map(|h| (std::f32::consts::TAU * phase * h as f32).sin() / h as f32).sum::<f32>();
            engine.process([x, x], &settings);
            peak = peak.max(x.abs());
            if i % (SR / 100) == 0 {
                let head = shared.graph_head.load(Ordering::Relaxed);
                shared.graph_level[head].store(std::mem::take(&mut peak), Ordering::Relaxed);
                for (v, shift) in engine.shifts().into_iter().enumerate() {
                    shared.graph_shifts[v][head].store(shift.unwrap_or(OFF), Ordering::Relaxed);
                    shared.shifts[v].store(shift.unwrap_or(OFF), Ordering::Relaxed);
                }
                shared.graph_head.store((head + 1) % GRAPH_LENGTH, Ordering::Relaxed);
            }
        }
        shared.freq.store(engine.freq().unwrap_or(0.0), Ordering::Relaxed);
        shared.latency_seconds.store(engine.latency() as f32 / SR as f32, Ordering::Relaxed);

        editor.gui = Some(gui);
        window.frame(vec![], |ui| editor.draw(ui));
        window.frame(vec![], |ui| editor.draw(ui));
        window.picture("formant-shifter-playing");
    }

    #[test]
    fn names_intervals() {
        assert_eq!(interval_name(0.2), "unison");
        assert_eq!(interval_name(7.0), "fifth up");
        assert_eq!(interval_name(-12.0), "octave down");
        assert_eq!(interval_name(19.0), "octave + fifth up");
        assert_eq!(interval_name(-24.0), "two octaves down");
    }
}
