use crate::presets::{KEPT, PRESETS};
use crate::shifter::{ratio_of, MAX_SEMITONES};
use crate::{PitchShifter, PitchShifterParams, Shared, GRAPH_LENGTH, NO_NOTE};
use egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use look::{knob_row, on_off, panel, set, stepper, title, trace, waveform, Axis, Knob, Plot, Theme, BLUE};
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
/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-pitch-shifter", name: "OpenPitchShifter", version: env!("CARGO_PKG_VERSION") };
const WAVE: Color32 = Color32::from_rgb(120, 132, 148);

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(880.0, 520.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(800.0, 480.0);

pub type Editor = EguiEditor<PitchShifterEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<PitchShifterParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        PitchShifterEditor::new(params, shared),
    )
}

pub struct PitchShifterEditor {
    params: Arc<PitchShifterParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    /// The opt-in update notice (ADR 0017 at the repository's root).
    updates: Updates,
    /// The preset menu, with the user presets (ADR 0016).
    presets: PresetMenu,
}

impl NiceEguiApp for PitchShifterEditor {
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

impl PitchShifterEditor {
    fn new(params: Arc<PitchShifterParams>, shared: Arc<Shared>) -> Self {
        Self {
            presets: PresetMenu::new(PitchShifter::NAME, PitchShifter::CLAP_ID, &KEPT, params.user_preset.clone()),
            params,
            shared,
            gui: None,
            updates: Updates::new(PRODUCT),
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
                top_bar(ui, gui, params, shared, presets, &mut self.updates);
                ui.add_space(6.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let gap = 10.0;
                let bottom_height = 142.0;
                let bottom = Rect::from_min_max(Pos2::new(full.left(), full.bottom() - bottom_height), full.max);
                let top = Rect::from_min_max(full.min, Pos2::new(full.right(), bottom.top() - gap));
                let shift_rect = Rect::from_min_max(top.min, Pos2::new(top.left() + 280.0, top.bottom()));
                let graph_rect = Rect::from_min_max(Pos2::new(shift_rect.right() + gap, top.top()), top.max);
                let toggles_rect = Rect::from_min_max(Pos2::new(bottom.right() - 250.0, bottom.top()), bottom.max);
                let knobs_rect = Rect::from_min_max(bottom.min, Pos2::new(toggles_rect.left() - gap, bottom.bottom()));

                shift_display(ui, setter, shift_rect, params, shared);
                history_graph(ui, graph_rect, shared);
                knobs(ui, setter, knobs_rect, params);
                toggles(ui, setter, toggles_rect, params);
            });
        });
    }
}

fn top_bar(
    ui: &mut egui::Ui,
    gui: &GuiContext,
    params: &PitchShifterParams,
    shared: &Shared,
    presets: &mut PresetMenu,
    updates: &mut Updates,
) {
    ui.horizontal(|ui| {
        title(ui, &THEME, "OPEN PITCH SHIFTER");
        ui.add_space(20.0);
        ui.label(RichText::new("PRESET").color(THEME.label));
        presets.ui(ui, params, gui, &PRESETS);
        updates.menu(ui);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let latency_ms = shared.latency_seconds.load(Ordering::Relaxed) * 1000.0;
            ui.label(RichText::new(format!("{latency_ms:.0} ms latency")).color(THEME.label)).on_hover_text(
                "Your host delays the other tracks to match. Smaller grains have less latency. Following the note always has 80 ms",
            );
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
fn shift_display(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &PitchShifterParams, shared: &Shared) {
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
    let shift = shared.shift.load(Ordering::Relaxed);
    let color = shift_color(shift);
    painter.text(rect.left_top() + Vec2::new(14.0, 12.0), Align2::LEFT_TOP, "SHIFT", FontId::proportional(13.0), THEME.label);

    // The bar: centre is no shift, the ends are two octaves.
    let bar = Rect::from_min_max(Pos2::new(rect.left() + 14.0, rect.top() + 38.0), Pos2::new(rect.right() - 14.0, rect.top() + 42.0));
    painter.rect_filled(bar, 2.0, THEME.graph);
    let x_of = |st: f32| bar.center().x + st / MAX_SEMITONES * bar.width() / 2.0;
    let x = x_of(shift);
    painter.rect_filled(Rect::from_x_y_ranges(x.min(bar.center().x)..=x.max(bar.center().x), bar.y_range()), 2.0, color);
    for st in [-24.0, -12.0, 0.0, 12.0, 24.0] {
        let x = x_of(st);
        painter.line_segment([Pos2::new(x, bar.bottom() + 2.0), Pos2::new(x, bar.bottom() + 6.0)], Stroke::new(1.0, THEME.grid));
    }

    let digits = if shift.abs() < 0.005 { "±0.00".to_owned() } else { format!("{shift:+.2}") };
    let hovered = response.hovered() || response.dragged();
    painter.text(
        Pos2::new(rect.center().x, rect.top() + 104.0),
        Align2::CENTER_CENTER,
        digits,
        FontId::proportional(62.0),
        if hovered { color.gamma_multiply(1.2) } else { color },
    );
    painter.text(
        Pos2::new(rect.center().x, rect.top() + 146.0),
        Align2::CENTER_CENTER,
        "semitones",
        FontId::proportional(14.0),
        THEME.label,
    );

    let ratio = ratio_of(shift);
    let interval = interval_name(shift);
    painter.text(
        Pos2::new(rect.center().x, rect.top() + 178.0),
        Align2::CENTER_CENTER,
        format!("×{ratio:.3}   {interval}"),
        FontId::proportional(14.0),
        THEME.text,
    );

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

/// The last few seconds of the input's waveform, with the shift drawn over it.
fn history_graph(ui: &mut egui::Ui, rect: Rect, shared: &Shared) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.graph);
    let plot = Rect::from_min_max(rect.min + Vec2::new(40.0, 12.0), rect.max - Vec2::new(12.0, 12.0));
    let head = shared.graph_head.load(Ordering::Relaxed);
    let point = |ring: &[AtomicF32], i: usize| ring[(head + i) % GRAPH_LENGTH].load(Ordering::Relaxed);
    let x_of = |i: usize| plot.left() + plot.width() * i as f32 / (GRAPH_LENGTH - 1) as f32;
    let graph = Plot::new(plot, Axis::linear(0.0, 1.0), Axis::linear(-MAX_SEMITONES, MAX_SEMITONES));
    let y_of = |st: f32| graph.y_of(st);
    let name = |st: f32| if st == 0.0 { "0".to_owned() } else { format!("{st:+.0}") };
    graph.y_lines(&painter, &THEME, [-24.0, -12.0, 0.0, 12.0, 24.0], Some(0.0), name);

    // The waveform as a mirrored peak envelope, on a decibel scale so quiet parts still show.
    let level = (0..GRAPH_LENGTH).map(|i| (point(&shared.graph_level, i), WAVE.gamma_multiply(0.7)));
    waveform(&painter, plot.shrink2(Vec2::new(0.0, plot.height() * 0.08)), -60.0, level);

    // The shift, coloured by direction.
    let shift = (0..GRAPH_LENGTH).map(|i| {
        let st = point(&shared.graph_shift, i);
        Some((Pos2::new(x_of(i), y_of(st)), shift_color(st)))
    });
    trace(&painter, 2.5, shift);
    let now = shared.shift.load(Ordering::Relaxed);
    painter.circle_filled(Pos2::new(plot.right(), y_of(now)), 4.5, shift_color(now));

    painter.text(rect.right_top() + Vec2::new(-12.0, 10.0), Align2::RIGHT_TOP, "last 5 seconds", FontId::proportional(12.0), THEME.dim);
}

fn knobs(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &PitchShifterParams) {
    panel(ui.painter(), rect, THEME.panel);
    let knob = |param, name, hover| Knob::new(param, name).hover(hover).from_zero();
    let follow = params.follow.value();
    let grain = "Longer grains are smoother on held notes and pads. Shorter grains keep drums and plucks tight, and lower the latency";
    let jitter = "Moves grains at random, which softens the flutter into a chorus. Turn Correlate off to use it";
    let knobs = [
        knob(&params.pitch, "PITCH", "The shift in semitones, up to two octaves either way"),
        knob(&params.fine, "FINE", "Adds up to a semitone either way, in cents"),
        knob(&params.grain, "GRAIN SIZE", grain).active(!follow),
        knob(&params.jitter, "JITTER", jitter).active(!follow && !params.correlate.value()),
        knob(&params.mix, "MIX", "The shifted sound against the original"),
    ];
    knob_row(ui, setter, &THEME, rect.with_min_y(rect.top() + 27.0), knobs);
}

/// Follow note, Correlate and MIDI control as on/off switches, and the MIDI root note.
fn toggles(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &PitchShifterParams) {
    panel(ui.painter(), rect, THEME.panel);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(12.0)));
    let ui = &mut child;
    ui.spacing_mut().item_spacing = Vec2::new(4.0, 8.0);

    let hover = "Follows one note at a time instead of cutting grains, for a bass, a voice or a lead. Low notes stay in tune. Chords and drums need it off";
    switch(ui, setter, &params.follow, "Follow note", hover, true);
    switch(
        ui,
        setter,
        &params.correlate,
        "Correlate",
        "Lines each grain up with the one before it, so held notes stay smooth. Turn it off for Jitter's chorus",
        !params.follow.value(),
    );
    switch(ui, setter, &params.midi, "MIDI", "Held MIDI notes shift by their distance from the root note, on top of the knobs", true);
    ui.horizontal(|ui| {
        let enabled = params.midi.value();
        ui.add_sized([78.0, 24.0], egui::Label::new(RichText::new("Root").color(if enabled { THEME.text } else { THEME.dim })));
        let steps = ["A semitone lower", "A semitone higher"];
        stepper(ui, setter, &THEME, &params.root, "The MIDI note that shifts by nothing", steps, enabled);
    });
}

fn switch(ui: &mut egui::Ui, setter: &ParamSetter, param: &BoolParam, label: &str, hover: &str, active: bool) {
    ui.horizontal(|ui| {
        ui.add_sized([78.0, 24.0], egui::Label::new(RichText::new(label).color(if active { THEME.text } else { THEME.dim })))
            .on_hover_text(hover);
        on_off(ui, setter, param, hover);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use conformance::{sound, Host};
    use look::headless::Headless;

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        let windows = [
            (MIN_SIZE, false, "pitch-shifter-smallest"),
            (WINDOW_SIZE, false, "pitch-shifter"),
            (WINDOW_SIZE, true, "pitch-shifter-follow-note"),
        ];
        for (size, follow, picture) in windows {
            let plugin = crate::PitchShifter::default();
            if follow {
                let param = &plugin.params.follow;
                // SAFETY: the parameter outlives the call, and nothing else reads it meanwhile.
                unsafe { param.as_ptr()._internal_set_normalized_value(1.0) };
                plugin.shared.shift.store(-12.0, Ordering::Relaxed);
                plugin.shared.latency_seconds.store(0.08, Ordering::Relaxed);
            }
            let mut editor = PitchShifterEditor::new(plugin.params.clone(), plugin.shared.clone());
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            editor.gui = Some(window.gui());
            window.frame(vec![], |ui| editor.draw(ui));
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            for control in ["PITCH: ", "FINE: ", "GRAIN SIZE: ", "JITTER: ", "MIX: ", "Follow note: "] {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }

    #[test]
    fn names_intervals() {
        assert_eq!(interval_name(0.2), "unison");
        assert_eq!(interval_name(7.0), "fifth up");
        assert_eq!(interval_name(-12.0), "octave down");
        assert_eq!(interval_name(19.0), "octave + fifth up");
        assert_eq!(interval_name(-24.0), "two octaves down");
    }

    /// The README's and the website's picture: a plucked note, its shift stepping between intervals.
    #[test]
    fn the_window_shows_a_plucked_note() {
        if std::env::var_os("LOOK_PICTURES").is_none() {
            return;
        }
        let mut host = Host::<crate::PitchShifter>::new(crate::PitchShifter::AUDIO_IO_LAYOUTS[0], 48_000.0);
        let (params, shared) = (host.plugin.params.clone(), host.plugin.shared.clone());
        host.set_plain(&params.pitch, 7.0);
        assert!(host.activate());
        let plucks = |t: f64| [0.9 * sound::note(110.0, t, t % 0.4, 3.0); 2];
        for (pitch, seconds) in [(7.0, 1.6), (12.0, 1.4), (-5.0, 1.4), (7.0, 1.0)] {
            host.set_plain(&params.pitch, pitch);
            host.perform(seconds, plucks);
        }
        let mut editor = PitchShifterEditor::new(params.clone(), shared.clone());
        let mut window = Headless::new(WINDOW_SIZE.width, WINDOW_SIZE.height);
        THEME.apply(window.ctx());
        editor.gui = Some(window.gui());
        for _ in 0..2 {
            host.perform(1.0 / 60.0, plucks);
            window.frame(vec![], |ui| editor.draw(ui));
        }
        window.picture("pitch-shifter-playing");
    }
}
