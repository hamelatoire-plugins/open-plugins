use crate::presets::{current, KEPT, PRESETS};
use user_presets::{Factory, PresetMenu};
use crate::scale::{Key, NoteSet, Scale};
use crate::tracker::Range;
use crate::{AutoPitch, AutoPitchParams, Shared, GRAPH_LENGTH, NO_NOTE};
use egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, Vec2};
use look::{at_right, choice, header, keep_arrows, panel, set, title, together, Knob, Theme, BLUE};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState,
    EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use update_notice::{Product, Updates};

/// The family's look, in the family's blue (ADR 0018 at the root).
const THEME: Theme = Theme::new(BLUE);
const HEARD: Color32 = Color32::from_rgb(255, 196, 70);
/// The lit rows of the pitch graph, behind the scale's note names.
const ROW_LIT: Color32 = Color32::from_rgb(30, 38, 48);
/// The rows of the pitch graph's black keys.
const ROW_BLACK: Color32 = Color32::from_rgb(10, 13, 18);
/// The keys of the scale keyboard. Lit and unlit keys differ by 3:1 or more in lightness, not
/// only in colour, and their letters pass 4.5:1 (ADR 0020).
const KEY_WHITE_LIT: Color32 = Color32::from_rgb(175, 225, 250);
const KEY_WHITE: Color32 = Color32::from_gray(120);
const KEY_BLACK_LIT: Color32 = Color32::from_rgb(40, 120, 175);
const KEY_BLACK: Color32 = Color32::from_gray(22);

/// How many semitones the pitch graph shows above and below its centre.
const GRAPH_HALF_SPAN: f32 = 7.0;
/// How far off the note the deviation meter reaches, in cents.
const METER_CENTS: f32 = 50.0;

/// The update menu's width: room for "New version" and the arrow.
const UPDATE_MENU_WIDTH: f32 = update_notice::MENU_WIDTH;

/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-auto-pitch", name: "OpenAutoPitch", version: env!("CARGO_PKG_VERSION") };
const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(920.0, 600.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(820.0, 560.0);

/// Black keys by pitch class.
const IS_BLACK: [bool; 12] = [false, true, false, true, false, false, true, false, true, false, true, false];

/// What the display remembers between frames.
struct State {
    /// The MIDI note at the middle of the pitch graph, following the voice.
    graph_centre: f32,
}

pub type Editor = EguiEditor<AutoPitchEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(
    editor_state: Arc<EguiEditorState>,
    params: Arc<AutoPitchParams>,
    shared: Arc<Shared>,
) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        AutoPitchEditor::new(params, shared),
    )
}

pub struct AutoPitchEditor {
    params: Arc<AutoPitchParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    state: State,
    /// The preset menu, with the user presets (ADR 0014).
    presets: PresetMenu,
    /// The opt-in update check and its notice (ADR 0016).
    updates: Updates,
}

impl NiceEguiApp for AutoPitchEditor {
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

impl AutoPitchEditor {
    fn new(params: Arc<AutoPitchParams>, shared: Arc<Shared>) -> Self {
        Self {
            presets: PresetMenu::new(AutoPitch::NAME, AutoPitch::CLAP_ID, &KEPT, params.user_preset.clone()),
            params,
            shared,
            gui: None,
            state: State { graph_centre: 60.0 },
            updates: Updates::new(PRODUCT),
        }
    }

    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        let setter = &gui.param_setter();
        let (params, shared, state) = (&*self.params, &*self.shared, &mut self.state);
        let advanced = params.advanced_view.load(Ordering::Relaxed);

        ui.ctx().request_repaint();
        let dt = ui.input(|i| i.stable_dt).min(0.1);

        ResizableWindow::new("resize")
            .min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height))
            .show(ui, |ui| {
                egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                    top_bar(ui, gui, setter, params, shared, advanced, &mut self.presets);
                    ui.add_space(6.0);

                    let full = ui.available_rect_before_wrap();
                    ui.allocate_rect(full, Sense::hover());
                    let knobs_height = 92.0;
                    let scale_height = 150.0;
                    let gap = 10.0;
                    let knobs_rect = Rect::from_min_max(
                        Pos2::new(full.left(), full.bottom() - knobs_height),
                        full.max,
                    );
                    let scale_rect = Rect::from_min_max(
                        Pos2::new(full.left(), knobs_rect.top() - gap - scale_height),
                        Pos2::new(full.right(), knobs_rect.top() - gap),
                    );
                    let top = Rect::from_min_max(full.min, Pos2::new(full.right(), scale_rect.top() - gap));
                    let note_rect = Rect::from_min_max(top.min, Pos2::new(top.left() + 250.0, top.bottom()));
                    let graph_rect = Rect::from_min_max(Pos2::new(note_rect.right() + gap, top.top()), top.max);

                    note_display(ui, note_rect, shared);
                    pitch_graph(ui, graph_rect, params, shared, state, dt);
                    scale_panel(ui, setter, scale_rect, params, shared);
                    // In the scale panel's free corner: the top bar is full (ADR 0016).
                    let corner = Rect::from_min_max(scale_rect.max - Vec2::new(UPDATE_MENU_WIDTH + 24.0, 34.0), scale_rect.max - Vec2::splat(10.0));
                    let layout = egui::Layout::right_to_left(egui::Align::Max);
                    self.updates.menu(&mut ui.new_child(egui::UiBuilder::new().max_rect(corner).layout(layout)));
                    knobs(ui, setter, knobs_rect, params, advanced);
                });
            });
    }
}

fn top_bar(
    ui: &mut egui::Ui,
    gui: &GuiContext,
    setter: &ParamSetter,
    params: &AutoPitchParams,
    shared: &Shared,
    advanced: bool,
    presets: &mut PresetMenu,
) {
    header(ui, |ui| {
        title(ui, &THEME, "OPEN AUTO PITCH");
        ui.add_space(20.0);
        for (text, value, hover) in [
            ("SIMPLE", false, "The main controls only: speed, amount, tolerance and mix. The hidden ones keep working as set"),
            ("ADVANCED", true, "Every control: formant, detune, reference and the voice range"),
        ] {
            if choice(ui, advanced == value, text, hover, 84.0).clicked() {
                params.advanced_view.store(value, Ordering::Relaxed);
            }
        }
        ui.add_space(20.0);
        together(ui, "preset", |ui| {
            ui.label(RichText::new("PRESET").color(THEME.label))
                .on_hover_text("Sets how the voice is corrected. The range, key, scale, reference and mix stay as they are.");
            let factory: Vec<Factory> = PRESETS.iter().map(|p| Factory { name: p.name, description: p.description }).collect();
            let selected = current(params).and_then(|c| PRESETS.iter().position(|p| p.name == c.name));
            if let Some(preset) = presets.ui(ui, params, gui, &factory, selected).and_then(|i| PRESETS.get(i)) {
                preset.apply(params, gui);
            }
        });

        at_right(ui, |ui| {
            let latency_ms = shared.latency_seconds.load(Ordering::Relaxed) * 1000.0;
            ui.label(RichText::new(format!("{latency_ms:.0} ms latency")).color(THEME.label))
                .on_hover_text("Your host delays the other tracks to match. The same for every range.");
            ui.add_space(10.0);
            if advanced {
                let range = params.range.value();
                // Right to left, so add them in reverse.
                for option in Range::ALL.into_iter().rev() {
                    let name = Range::variants()[option.to_index()];
                    if choice(ui, range == option, name, option.describe(), 0.0)
                        .clicked()
                    {
                        set(setter, &params.range, option);
                    }
                }
                ui.label(RichText::new("Range").color(THEME.label));
            } else {
                // The simple view hides the advanced controls, so it says when one of them is
                // shaping the sound, and opens the advanced view when clicked.
                let hidden = params.hidden_changes();
                if !hidden.is_empty() {
                    let text = format!("Also set in Advanced: {}", hidden.join(", "));
                    let label = egui::Label::new(RichText::new(text).size(11.0).color(HEARD)).truncate().sense(Sense::click());
                    if ui
                        .add(label)
                        .on_hover_text("These controls are hidden here but still shape the sound. Click to show them")
                        .clicked()
                    {
                        params.advanced_view.store(true, Ordering::Relaxed);
                    }
                }
            }
        });
    });
}

/// The note being corrected to, and how far off the voice is before and after.
fn note_display(ui: &mut egui::Ui, rect: Rect, shared: &Shared) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.panel);
    let heard = shared.input_midi.load(Ordering::Relaxed);
    let target = shared.target.load(Ordering::Relaxed);
    let shift = shared.shift.load(Ordering::Relaxed);
    let pitched = !heard.is_nan();

    painter.text(rect.left_top() + Vec2::new(14.0, 12.0), Align2::LEFT_TOP, "NOTE", FontId::proportional(13.0), THEME.label);

    let centre = Pos2::new(rect.center().x, rect.top() + 82.0);
    if target != NO_NOTE {
        let letter = notes::note_letter(target);
        let galley = painter.layout_no_wrap(letter.to_string(), FontId::proportional(64.0), THEME.accent);
        let size = galley.size();
        let origin = centre - size / 2.0 - Vec2::new(10.0, 0.0);
        painter.galley(origin, galley, THEME.accent);
        painter.text(
            Pos2::new(origin.x + size.x + 4.0, origin.y + size.y - 12.0),
            Align2::LEFT_BOTTOM,
            notes::note_octave(target).to_string(),
            FontId::proportional(22.0),
            THEME.accent.gamma_multiply(0.7),
        );
    } else {
        painter.text(centre, Align2::CENTER_CENTER, "–", FontId::proportional(64.0), THEME.dim);
    }

    let caption = if pitched {
        let nearest = heard.round() as i32;
        format!("Heard {}  {:+.0} cents", notes::note_name(nearest), (heard - nearest as f32) * 100.0)
    } else {
        "Sing or play a note".to_owned()
    };
    painter.text(
        Pos2::new(rect.center().x, rect.top() + 132.0),
        Align2::CENTER_CENTER,
        caption,
        FontId::proportional(14.0),
        if pitched { THEME.text } else { THEME.dim },
    );

    // Deviation from the target note, before and after the correction.
    let (before, after) = if pitched && target != NO_NOTE {
        let before = (heard - target as f32) * 100.0;
        (Some(before), Some(before + shift * 100.0))
    } else {
        (None, None)
    };
    let meter = Rect::from_min_max(
        Pos2::new(rect.left() + 46.0, rect.top() + 160.0),
        Pos2::new(rect.right() - 16.0, (rect.top() + 220.0).min(rect.bottom() - 30.0)),
    );
    deviation_meter(&painter, meter, before, after);

    painter.text(
        Pos2::new(rect.center().x, rect.bottom() - 16.0),
        Align2::CENTER_CENTER,
        format!("Correction {:+.0} cents", shift * 100.0),
        FontId::proportional(13.0),
        if shift.abs() >= 0.005 { THEME.label } else { THEME.dim },
    );
}

/// Two bars from the note's centre, for the voice heard and the voice played.
fn deviation_meter(painter: &egui::Painter, rect: Rect, before: Option<f32>, after: Option<f32>) {
    let row_height = rect.height() / 2.0;
    let x_of = |cents: f32| rect.center().x + (cents / METER_CENTS).clamp(-1.0, 1.0) * rect.width() / 2.0;
    for (row, (label, value, color)) in [("IN", before, HEARD), ("OUT", after, THEME.accent)].into_iter().enumerate() {
        let track = Rect::from_min_size(
            Pos2::new(rect.left(), rect.top() + row_height * row as f32 + 6.0),
            Vec2::new(rect.width(), row_height - 12.0),
        );
        painter.text(
            Pos2::new(rect.left() - 8.0, track.center().y),
            Align2::RIGHT_CENTER,
            label,
            FontId::proportional(11.0),
            THEME.label,
        );
        painter.rect_filled(track, 3.0, THEME.graph);
        if let Some(cents) = value {
            let x = x_of(cents);
            let bar = Rect::from_x_y_ranges(x.min(rect.center().x)..=x.max(rect.center().x), track.y_range());
            painter.rect_filled(bar, 2.0, color.gamma_multiply(0.7));
            painter.line_segment([Pos2::new(x, track.top()), Pos2::new(x, track.bottom())], Stroke::new(2.0, color));
        }
    }
    for cents in [-METER_CENTS, 0.0, METER_CENTS] {
        let x = x_of(cents);
        painter.line_segment(
            [Pos2::new(x, rect.top() + 2.0), Pos2::new(x, rect.bottom() - 2.0)],
            Stroke::new(1.0, if cents == 0.0 { THEME.label } else { THEME.grid }),
        );
    }
    painter.text(Pos2::new(rect.left(), rect.bottom() + 2.0), Align2::LEFT_TOP, "-50", FontId::proportional(10.0), THEME.dim);
    painter.text(Pos2::new(rect.right(), rect.bottom() + 2.0), Align2::RIGHT_TOP, "+50", FontId::proportional(10.0), THEME.dim);
}

/// The last few seconds of pitch, heard and played, over a piano roll of the scale.
fn pitch_graph(
    ui: &mut egui::Ui,
    rect: Rect,
    params: &AutoPitchParams,
    shared: &Shared,
    state: &mut State,
    dt: f32,
) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.graph);
    let plot = Rect::from_min_max(rect.min + Vec2::new(44.0, 8.0), rect.max - Vec2::new(8.0, 8.0));
    let head = shared.graph_head.load(Ordering::Relaxed);
    let point = |ring: &[AtomicF32], i: usize| ring[(head + i) % GRAPH_LENGTH].load(Ordering::Relaxed);

    // Follow the voice: centre on the average of the last half second heard.
    let recent: Vec<f32> = (GRAPH_LENGTH - 100..GRAPH_LENGTH)
        .map(|i| point(&shared.graph_in, i))
        .filter(|m| !m.is_nan())
        .collect();
    if !recent.is_empty() {
        let mean = recent.iter().sum::<f32>() / recent.len() as f32;
        state.graph_centre += (mean - state.graph_centre) * (dt * 2.0).min(1.0);
    }
    let low = state.graph_centre - GRAPH_HALF_SPAN;
    let high = state.graph_centre + GRAPH_HALF_SPAN;
    let y_of = |midi: f32| plot.bottom() - (midi - low) / (high - low) * plot.height();

    // One row per note: the scale's notes lit, the others dark.
    let notes = params.notes();
    let target = shared.target.load(Ordering::Relaxed);
    let row = plot.height() / (high - low);
    for note in low.floor() as i32..=high.ceil() as i32 {
        let y = y_of(note as f32);
        let band = Rect::from_x_y_ranges(plot.x_range(), (y - row / 2.0)..=(y + row / 2.0)).intersect(plot);
        if band.height() <= 0.0 {
            continue;
        }
        let pc = note.rem_euclid(12) as usize;
        let fill = if note == target {
            THEME.accent.gamma_multiply(0.18)
        } else if notes.contains(note) {
            ROW_LIT
        } else if IS_BLACK[pc] {
            ROW_BLACK
        } else {
            THEME.graph
        };
        painter.rect_filled(band, 0.0, fill);
        painter.line_segment([Pos2::new(plot.left(), band.bottom()), Pos2::new(plot.right(), band.bottom())], Stroke::new(1.0, Color32::from_rgb(24, 30, 38)));
        if (plot.top() + 4.0..=plot.bottom() - 4.0).contains(&y) {
            let name = if pc == 0 { notes::note_name(note) } else { notes::note_letter(note).to_owned() };
            painter.text(
                Pos2::new(rect.left() + 38.0, y),
                Align2::RIGHT_CENTER,
                name,
                FontId::proportional(11.0),
                if notes.contains(note) { THEME.text } else { THEME.dim },
            );
        }
    }

    // The heard pitch under the played one, broken where there's no pitch.
    for (ring, color, width) in [(&shared.graph_in, HEARD.gamma_multiply(0.8), 1.5), (&shared.graph_out, THEME.accent, 2.5)] {
        let mut line: Vec<Pos2> = Vec::new();
        let flush = |line: &mut Vec<Pos2>| {
            if line.len() > 1 {
                painter.add(Shape::line(std::mem::take(line), Stroke::new(width, color)));
            }
            line.clear();
        };
        for i in 0..GRAPH_LENGTH {
            let midi = point(ring, i);
            if midi.is_nan() {
                flush(&mut line);
                continue;
            }
            let x = plot.left() + plot.width() * i as f32 / (GRAPH_LENGTH - 1) as f32;
            line.push(Pos2::new(x, y_of(midi).clamp(plot.top(), plot.bottom())));
        }
        flush(&mut line);
    }

    // A legend in the corner.
    let legend = rect.right_top() + Vec2::new(-12.0, 12.0);
    painter.text(legend, Align2::RIGHT_TOP, "corrected", FontId::proportional(12.0), THEME.accent);
    painter.text(legend + Vec2::new(-72.0, 0.0), Align2::RIGHT_TOP, "heard", FontId::proportional(12.0), HEARD);
}

/// The key, the scale and a keyboard of its notes. Clicking a key toggles its note, which turns
/// the scale into a custom one.
fn scale_panel(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &AutoPitchParams, shared: &Shared) {
    panel(ui.painter(), rect, THEME.panel);
    let inner = rect.shrink(12.0);
    let keyboard_rect = Rect::from_min_size(inner.min + Vec2::new(0.0, 18.0), Vec2::new(280.0, inner.height() - 18.0));
    ui.painter().text(inner.min, Align2::LEFT_TOP, "SCALE", FontId::proportional(13.0), THEME.label);
    keyboard(ui, setter, keyboard_rect, params, shared);

    let controls = Rect::from_min_max(Pos2::new(keyboard_rect.right() + 24.0, inner.top()), inner.max);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(controls));
    let ui = &mut child;
    let key = params.key.value();
    let scale = params.scale.value();

    ui.horizontal(|ui| {
        ui.add_sized([44.0, 20.0], egui::Label::new(RichText::new("Key").color(THEME.label)));
        ui.spacing_mut().item_spacing.x = 3.0;
        let width = button_width(ui, Key::variants().len(), 34.0);
        for option in Key::variants().iter().enumerate().map(|(i, _)| Key::from_index(i)) {
            let name = Key::variants()[option.to_index()];
            let text = if scale == Scale::Custom { RichText::new(name).color(THEME.dim) } else { RichText::new(name) };
            let response = ui.add_sized([width, 24.0], egui::Button::selectable(key == option, text));
            if response
                .on_hover_text(if scale == Scale::Custom { "A custom scale ignores the key" } else { "The scale's root" })
                .clicked()
            {
                set(setter, &params.key, option);
            }
        }
    });
    // The scales in two rows of four.
    ui.add_space(6.0);
    let count = Scale::variants().len();
    for row in 0..2 {
        ui.horizontal(|ui| {
            let label = if row == 0 { "Scale" } else { "" };
            ui.add_sized([44.0, 20.0], egui::Label::new(RichText::new(label).color(THEME.label)));
            ui.spacing_mut().item_spacing.x = 3.0;
            let width = button_width(ui, count / 2, 128.0);
            for i in (row * count / 2)..((row + 1) * count / 2) {
                let option = Scale::from_index(i);
                let name = Scale::variants()[i];
                if choice(ui, scale == option, name, "", width).clicked() {
                    set(setter, &params.scale, option);
                }
            }
        });
    }
    ui.add_space(4.0);
    let hint = match scale {
        Scale::Custom => "Click the keys to choose the notes. Unlit notes are never targets.",
        Scale::Chromatic => "Every note is a target. Click a key to leave it out.",
        _ => "Click a key to add or remove a note, which makes the scale custom.",
    };
    ui.label(RichText::new(hint).color(THEME.dim).size(12.0));
}

/// How wide each of a row's `count` buttons is: `widest`, or less when the row has no room.
fn button_width(ui: &egui::Ui, count: usize, widest: f32) -> f32 {
    let gaps = (count - 1) as f32 * ui.spacing().item_spacing.x;
    ((ui.available_width() - gaps) / count as f32).min(widest)
}

/// One octave, with the scale's notes lit and the note being corrected to outlined.
fn keyboard(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &AutoPitchParams, shared: &Shared) {
    let notes = params.notes();
    let target = shared.target.load(Ordering::Relaxed);
    let root = (params.scale.value() != Scale::Custom).then(|| params.key.value().pitch_class() as usize);

    let white_width = rect.width() / 7.0;
    let black_size = Vec2::new(white_width * 0.62, rect.height() * 0.6);
    let mut keys: Vec<(usize, Rect)> = Vec::with_capacity(12);
    let mut white = 0;
    for (pc, &black) in IS_BLACK.iter().enumerate() {
        if black {
            let x = rect.left() + white as f32 * white_width;
            keys.push((pc, Rect::from_center_size(Pos2::new(x, rect.top() + black_size.y / 2.0), black_size)));
        } else {
            keys.push((pc, Rect::from_min_size(
                Pos2::new(rect.left() + white as f32 * white_width, rect.top()),
                Vec2::new(white_width, rect.height()),
            )));
            white += 1;
        }
    }

    // Black keys sit on top, so they're hit first and drawn last.
    let hit = |pos: Pos2| {
        keys.iter()
            .filter(|(pc, _)| IS_BLACK[*pc])
            .chain(keys.iter().filter(|(pc, _)| !IS_BLACK[*pc]))
            .find(|(_, r)| r.contains(pos))
            .map(|(pc, _)| *pc)
    };
    let id = ui.scope_id().with("keyboard");
    let response = ui.interact(rect, id, Sense::click());
    // From the keyboard (ADR 0020): with focus, the arrows move a cursor over the keys and Space
    // or Enter switches the note under it.
    let cursor = ui.data(|d| d.get_temp::<usize>(id)).unwrap_or(0);
    let cursor = if response.has_focus() {
        keep_arrows(ui, response.id);
        let step = ui.input(|i| {
            i.key_pressed(egui::Key::ArrowRight) as i32 + i.key_pressed(egui::Key::ArrowUp) as i32
                - i.key_pressed(egui::Key::ArrowLeft) as i32
                - i.key_pressed(egui::Key::ArrowDown) as i32
        });
        let moved = (cursor as i32 + step).rem_euclid(12) as usize;
        ui.data_mut(|d| d.insert_temp(id, moved));
        Some(moved)
    } else {
        None
    };
    let hovered = response.hover_pos().and_then(hit);
    if response.clicked() {
        // A click from the keyboard has no pointer position: it switches the cursor's note.
        let pc = match response.interact_pointer_pos() {
            Some(pos) => hit(pos),
            None => cursor,
        };
        if let Some(pc) = pc {
            toggle_note(setter, params, notes, pc);
        }
    }
    let focused_key = cursor.unwrap_or(0);
    let on = notes.0 >> focused_key & 1 == 1;
    response.widget_info(|| {
        let state = if on { "in the scale" } else { "not in the scale" };
        egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Scale keyboard: {}, {state}", notes::note_letter(focused_key as i32)))
    });

    let painter = ui.painter();
    let draw = |pc: usize, key: Rect| {
        let lit = notes.0 >> pc & 1 == 1;
        let black = IS_BLACK[pc];
        let mut fill = match (lit, black) {
            (true, false) => KEY_WHITE_LIT,
            (true, true) => KEY_BLACK_LIT,
            (false, false) => KEY_WHITE,
            (false, true) => KEY_BLACK,
        };
        if hovered == Some(pc) {
            fill = fill.gamma_multiply(1.15);
        }
        let key = if black { key } else { key.shrink2(Vec2::new(1.0, 0.0)) };
        painter.rect_filled(key, 3.0, fill);
        if target != NO_NOTE && target.rem_euclid(12) as usize == pc {
            painter.rect_stroke(key.shrink(1.5), 3.0, Stroke::new(3.0, Color32::WHITE), StrokeKind::Inside);
        }
        if cursor == Some(pc) {
            painter.rect_stroke(key.shrink(4.0), 2.0, Stroke::new(2.0, Color32::WHITE), StrokeKind::Inside);
        }
        let label_color = match (lit, black) {
            (_, false) => Color32::BLACK,
            (true, true) => Color32::WHITE,
            (false, true) => Color32::from_gray(200),
        };
        let bottom = Pos2::new(key.center().x, key.bottom() - 8.0);
        if root == Some(pc) {
            painter.circle_filled(bottom - Vec2::new(0.0, 18.0), 3.5, if black { Color32::WHITE } else { THEME.background });
        }
        painter.text(bottom, Align2::CENTER_BOTTOM, notes::note_letter(pc as i32), FontId::proportional(11.0), label_color);
    };
    for &(pc, key) in keys.iter().filter(|(pc, _)| !IS_BLACK[*pc]) {
        draw(pc, key);
    }
    for &(pc, key) in keys.iter().filter(|(pc, _)| IS_BLACK[*pc]) {
        draw(pc, key);
    }
}

/// Switches one note on or off. A built-in scale is first copied into the custom one.
fn toggle_note(setter: &ParamSetter, params: &AutoPitchParams, notes: NoteSet, pitch_class: usize) {
    let new = notes.toggled(pitch_class);
    for (i, note) in params.custom.iter().enumerate() {
        let on = new.0 >> i & 1 == 1;
        if note.on.value() != on {
            set(setter, &note.on, on);
        }
    }
    if params.scale.value() != Scale::Custom {
        set(setter, &params.scale, Scale::Custom);
    }
}

/// The knobs of the simple view, and the advanced view's tuning knobs too.
fn knobs(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &AutoPitchParams, advanced: bool) {
    panel(ui.painter(), rect, THEME.panel);
    let mut knobs: Vec<(&FloatParam, &str, &str)> = vec![
        (&params.speed, "SPEED", "How long the voice takes to reach the note. 0 ms snaps at once, for the robotic effect"),
        (&params.amount, "AMOUNT", "How much of the correction is applied"),
        (&params.tolerance, "TOLERANCE", "Leaves the voice alone while it's this close to the note, so it keeps its vibrato"),
    ];
    if advanced {
        knobs.extend([
            (&params.detune, "DETUNE", "Moves every target note up or down"),
            (&params.reference, "REFERENCE", "The frequency of A4"),
            (&params.formant, "FORMANT", "Moves the voice's character up or down without changing its pitch"),
        ]);
    }
    knobs.push((&params.mix, "MIX", "The corrected voice against the original"));
    let cell = rect.width() / knobs.len() as f32;
    for (i, (param, label, hover)) in knobs.into_iter().enumerate() {
        let area = Rect::from_min_size(
            Pos2::new(rect.left() + cell * i as f32, rect.top() + 8.0),
            Vec2::new(cell, rect.height() - 16.0),
        );
        Knob::new(param, label).hover(hover).from_zero().show(ui, setter, &THEME, area);
    }
}

#[cfg(test)]
mod tests {
    //! The palette's contrast and colour-vision checks (ADR 0020), on the real constants.
    use super::*;
    use look::headless::Headless;
    use crate::accessibility::{contrast, delta_e, linear, simulate, smallest_grey_for};

    fn rgb(c: Color32) -> [u8; 3] {
        [c.r(), c.g(), c.b()]
    }

    /// Every background text is drawn on.
    fn panels() -> [[u8; 3]; 5] {
        [rgb(THEME.background), rgb(THEME.panel), rgb(THEME.graph), rgb(ROW_LIT), rgb(ROW_BLACK)]
    }

    #[test]
    fn text_passes_aa_on_every_panel() {
        for (name, colour) in [("TEXT", THEME.text), ("LABEL", THEME.label), ("DIM", THEME.dim), ("ACCENT", THEME.accent), ("HEARD", HEARD)] {
            for bg in panels() {
                // The graph's lit rows name their notes in THEME.text, never in THEME.dim.
                if colour == THEME.dim && bg == rgb(ROW_LIT) {
                    continue;
                }
                let ratio = contrast(rgb(colour), bg);
                assert!(ratio >= 4.5, "{name} on {bg:?} is {ratio:.2}");
            }
        }
    }

    #[test]
    fn dim_is_the_smallest_grey_that_passes_aa() {
        // Every panel THEME.dim is drawn on: all but the graph's lit rows.
        let backgrounds = [rgb(THEME.background), rgb(THEME.panel), rgb(THEME.graph), rgb(ROW_BLACK)];
        assert_eq!(smallest_grey_for(4.5, &backgrounds), Some(THEME.dim.r()));
    }

    #[test]
    fn the_scale_keys_letters_pass_aa() {
        assert!(contrast([0, 0, 0], rgb(KEY_WHITE_LIT)) >= 4.5);
        assert!(contrast([0, 0, 0], rgb(KEY_WHITE)) >= 4.5);
        assert!(contrast([255, 255, 255], rgb(KEY_BLACK_LIT)) >= 4.5);
        assert!(contrast([200, 200, 200], rgb(KEY_BLACK)) >= 4.5);
    }

    #[test]
    fn lit_keys_differ_from_unlit_ones_by_lightness() {
        // So a note in the scale shows without telling colours apart (WCAG 1.4.11, 3:1).
        assert!(contrast(rgb(KEY_WHITE_LIT), rgb(KEY_WHITE)) >= 3.0);
        assert!(contrast(rgb(KEY_BLACK_LIT), rgb(KEY_BLACK)) >= 3.0);
    }

    #[test]
    fn heard_and_corrected_stay_apart_under_every_colour_vision() {
        // The graph's two lines and the meter's two bars are amber and blue. Each also has its
        // own label (IN and OUT, and the legend), but the colours should still part.
        for kind in ["protan", "deutan", "tritan"] {
            let d = delta_e(simulate(rgb(HEARD), kind), simulate(rgb(THEME.accent), kind));
            assert!(d > 20.0, "{kind}: {d:.1}");
        }
        assert!(delta_e(linear(rgb(HEARD)), linear(rgb(THEME.accent))) > 20.0);
    }

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, advanced, picture) in
            [(MIN_SIZE, false, "auto-pitch-simple"), (MIN_SIZE, true, "auto-pitch-smallest"), (WINDOW_SIZE, true, "auto-pitch")]
        {
            let plugin = crate::AutoPitch::default();
            plugin.params.advanced_view.store(advanced, Ordering::Relaxed);
            let mut editor = AutoPitchEditor::new(plugin.params.clone(), plugin.shared.clone());
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            editor.gui = Some(window.gui());
            window.frame(vec![], |ui| editor.draw(ui));
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            let hidden = ["DETUNE: ", "FORMANT: "].into_iter().filter(|_| advanced);
            for control in ["Scale keyboard", "C", "Major", "SPEED: ", "AMOUNT: ", "TOLERANCE: ", "MIX: "].into_iter().chain(hidden) {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }
}
