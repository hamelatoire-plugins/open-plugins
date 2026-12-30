//! The window: a graph of the low end over one panel per tool, in the order they run. Harmonics from
//! the whole low end get a row of their own between them.

use crate::engine::{Settings, LOSS_FLOOR_DB};
use crate::presets::{KEPT, PRESETS};
use crate::rumble::response_db;
use crate::voice::HARMONICS;
use crate::whole::{band_hz, harmonic_levels, original_db, BANDS};
use crate::{HarmonicsFrom, LowEndParams, LowEndTools, Shared, Slope};
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2};
use look::{choice, header, panel, panel_title, set, title, toggle, Axis, HzLabels, Knob, Plot, Theme, KNOB_SIZE};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use update_notice::{Product, Updates};
use user_presets::PresetMenu;

/// The family's look, in violet (ADR 0018 at the root).
const THEME: Theme = Theme::new(Color32::from_rgb(150, 140, 240));

/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-low-end-tools", name: "OpenLowEndTools", version: env!("CARGO_PKG_VERSION") };

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(720.0, 540.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(680.0, 480.0);
const PANELS_HEIGHT: f32 = 156.0;
/// The row for the harmonics from the whole low end, while they're on.
const WHOLE_HEIGHT: f32 = 112.0;
const GAP: f32 = 8.0;

/// The graph's scales: Hz across, dB up.
const GRAPH_HZ: (f32, f32) = (10.0, 1_000.0);
const GRAPH_DB: (f32, f32) = (-48.0, 6.0);
/// The mono sum's loss turns to the warning colour from here, in dB.
const LOSS_WARN_DB: f32 = -6.0;

pub type Editor = EguiEditor<LowEndEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<LowEndParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        LowEndEditor {
            presets: PresetMenu::new(LowEndTools::NAME, LowEndTools::CLAP_ID, &KEPT, params.user_preset.clone()),
            params,
            shared,
            gui: None,
            updates: Updates::new(PRODUCT),
        },
    )
}

pub struct LowEndEditor {
    params: Arc<LowEndParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    presets: PresetMenu,
    /// The opt-in update notice (ADR 0017 at the repository's root).
    updates: Updates,
}

impl NiceEguiApp for LowEndEditor {
    fn build(
        &mut self,
        ctx: egui::Context,
        gui: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        THEME.apply(&ctx);
        self.gui = Some(gui);
        self.presets.refresh();
        // Only does anything if the user has turned the update check on.
        self.updates.start();
        Ok(())
    }

    fn editor_closed(&mut self) {
        self.gui = None;
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut nice_plug_egui::Frame) {
        self.draw(ui);
    }
}

impl LowEndEditor {
    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut Ui) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        let (params, shared, presets) = (&*self.params, &*self.shared, &mut self.presets);
        let updates = &mut self.updates;
        ui.ctx().request_repaint();

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                header(ui, |ui| {
                    title(ui, &THEME, "OPEN LOW-END TOOLS");
                    ui.add_space(10.0);
                    presets.ui(ui, params, gui, &PRESETS);
                    updates.menu(ui);
                });
                ui.add_space(8.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let panels = Rect::from_min_max(Pos2::new(full.left(), full.bottom() - PANELS_HEIGHT), full.max);
                let mut graph = Rect::from_min_max(full.min, Pos2::new(full.right(), panels.top() - GAP));
                let settings = params.settings();
                if settings.whole_harmonics() {
                    let row = Rect::from_min_max(Pos2::new(full.left(), graph.bottom() - WHOLE_HEIGHT), graph.max);
                    graph.max.y = row.top() - GAP;
                    draw_whole(ui, row, &gui.param_setter(), params, shared);
                }
                draw_graph(ui.painter(), graph, &settings, shared);
                draw_panels(ui, panels, &gui.param_setter(), params, shared);
            });
        });
    }
}

/// The controls of the harmonics from the whole low end, in the order the sound meets them.
fn draw_whole(ui: &mut Ui, area: Rect, setter: &ParamSetter, params: &LowEndParams, shared: &Shared) {
    let cell = (area.width() - 2.0 * GAP) / 8.0;
    let low: [(&FloatParam, &str, &str); 3] = [
        (&params.harmonics_below, "FROM", "The harmonics are made from everything below this"),
        (&params.low_end_limit, "LIMIT", "Holds the low end's peaks under this level, before the harmonics are made from it"),
        (&params.low_end_level, "LOW END", "The level of the original low end, down to none"),
    ];
    let made: [(&FloatParam, &str, &str); 3] = [
        (&params.harmonics_tone, "TONE", "Turn it down, to tight, for speakers with some bass, and up, to rich, for ones with none"),
        (&params.harmonics_low_cut, "LOW CUT", "Takes the lowest of the harmonics out"),
        (&params.harmonics_expand, "EXPAND", "Lets the harmonics fall faster than the note, so its attack stands out"),
    ];
    let last: [(&FloatParam, &str, &str); 1] =
        [(&params.final_low_cut, "FINAL CUT", "A low cut over everything the plugin puts out. It takes the weight and leaves headroom")];

    let limited = shared.limited_db.load(Ordering::Relaxed);
    let expanded = shared.expanded_db.load(Ordering::Relaxed);
    let mut left = area.left();
    for (name, knobs, cells, change) in
        [("Low end", &low[..], 3.0, limited), ("Its harmonics", &made[..], 4.0, expanded), ("Output", &last[..], 1.0, 0.0)]
    {
        let rect = Rect::from_min_size(Pos2::new(left, area.top()), Vec2::new(cells * cell, area.height()));
        left = rect.right() + GAP;
        panel(ui.painter(), rect, THEME.panel);
        panel_title(ui.painter(), &THEME, rect, name);
        if change < -0.05 {
            let at = rect.right_top() + Vec2::new(-10.0, 8.0);
            ui.painter().text(at, Align2::RIGHT_TOP, format!("{change:.1} dB"), FontId::proportional(12.0), THEME.warn);
        }
        for (i, (param, knob, hover)) in knobs.iter().enumerate() {
            let at = Rect::from_min_size(rect.min + Vec2::new(i as f32 * cell, 26.0), Vec2::new(cell, area.height() - 26.0));
            Knob::new(*param, knob).hover(hover).show(ui, setter, &THEME, at);
        }
        if cells == 4.0 {
            let at = Rect::from_center_size(
                Pos2::new(rect.right() - cell / 2.0, rect.top() + 26.0 + KNOB_SIZE / 2.0),
                Vec2::new(cell - 14.0, 22.0),
            );
            let mut ui = ui.new_child(egui::UiBuilder::new().id_salt("invert").max_rect(at));
            let hover = "Flips the polarity of the harmonics. Try it where they thin the low end they're added to";
            ui.vertical_centered_justified(|ui| toggle(ui, setter, &THEME, &params.harmonics_invert, "Invert", hover, THEME.accent));
        }
    }
}

fn draw_panels(ui: &mut Ui, area: Rect, setter: &ParamSetter, params: &LowEndParams, shared: &Shared) {
    let gap = GAP;
    let width = (area.width() - 3.0 * gap) / 4.0;
    let tools: [(&BoolParam, &str, &str, &FloatParam, &str, &str); 4] = [
        (
            &params.rumble_on,
            "Rumble Filter",
            "Takes out what's below the notes, first of all",
            &params.rumble_freq,
            "CUTOFF",
            "Where the filter is 3 dB down. 20 Hz leaves a bass's low B alone",
        ),
        (
            &params.sub_on,
            "Sub",
            "Adds a sine an octave below the note. For one note at a time",
            &params.sub_level,
            "SUB LEVEL",
            "At 0 dB the sub is as loud as the note's low end",
        ),
        (
            &params.harmonics_on,
            "Harmonics",
            "Adds harmonics of the note or of the whole low end, so a small speaker carries the bass line",
            &params.harmonics_level,
            "LEVEL",
            "Check it on a phone or a laptop. It also makes the sound louder",
        ),
        (
            &params.mono_on,
            "Mono Low End",
            "Sums the low end to mono. Channels that are out of phase cancel",
            &params.mono_freq,
            "BELOW",
            "Below this the sound is mono, and above it the stereo stays",
        ),
    ];
    for (i, (switch, name, about, param, knob, hover)) in tools.into_iter().enumerate() {
        let rect = Rect::from_min_size(area.min + Vec2::new(i as f32 * (width + gap), 0.0), Vec2::new(width, area.height()));
        panel(ui.painter(), rect, THEME.panel);
        let on = switch.value();
        let mut top = ui.new_child(egui::UiBuilder::new().id_salt(name).max_rect(rect.shrink(10.0)));
        top.vertical_centered_justified(|ui| toggle(ui, setter, &THEME, switch, name, about, THEME.accent));
        let area = Rect::from_min_size(rect.min + Vec2::new(0.0, 42.0), Vec2::new(width, KNOB_SIZE + 36.0));
        Knob::new(param, knob).from_zero().active(on).hover(hover).show(ui, setter, &THEME, area);
    }

    let foot = |i: usize| Pos2::new(area.left() + i as f32 * (width + gap) + width / 2.0, area.bottom() - 18.0);
    // The rumble filter's slope.
    let row = Rect::from_center_size(foot(0), Vec2::new(width - 12.0, 22.0));
    let mut ui_slope =
        ui.new_child(egui::UiBuilder::new().id_salt("slope").max_rect(row).layout(egui::Layout::left_to_right(egui::Align::Center)));
    ui_slope.spacing_mut().item_spacing.x = 4.0;
    for (slope, name, hover) in
        [(Slope::Db12, "12 dB", "12 dB per octave, the gentler on the lowest notes"), (Slope::Db24, "24 dB", "24 dB per octave")]
    {
        if choice(&mut ui_slope, params.rumble_slope.value() == slope, name, hover, (row.width() - 4.0) / 2.0).clicked() {
            set(setter, &params.rumble_slope, slope);
        }
    }

    // What the harmonics are made from.
    let row = Rect::from_center_size(foot(2), Vec2::new(width - 12.0, 22.0));
    let mut ui_from =
        ui.new_child(egui::UiBuilder::new().id_salt("from").max_rect(row).layout(egui::Layout::left_to_right(egui::Align::Center)));
    ui_from.spacing_mut().item_spacing.x = 4.0;
    for (from, name, hover) in [
        (HarmonicsFrom::Note, "Note", "Harmonics 2, 3 and 4 of the lowest note. For held notes, one at a time"),
        (HarmonicsFrom::LowEnd, "Low End", "Harmonics of everything below a frequency. For fast lines, chords, kicks and mixes"),
    ] {
        if choice(&mut ui_from, params.harmonics_from.value() == from, name, hover, (row.width() - 4.0) / 2.0).clicked() {
            set(setter, &params.harmonics_from, from);
        }
    }

    // What the sub plays, and what the mono sum costs.
    let text = |at: Pos2, text: String, color: Color32| {
        ui.painter().text(at, Align2::CENTER_CENTER, text, FontId::proportional(12.0), color);
    };
    let note = shared.note_hz.load(Ordering::Relaxed);
    if params.sub_on.value() {
        let said = if note == 0.0 { "no note".to_owned() } else { format!("playing {:.1} Hz", note / 2.0) };
        text(foot(1), said, THEME.label);
    }
    if params.mono_on.value() {
        let loss = shared.mono_loss_db.load(Ordering::Relaxed);
        let said = if loss <= LOSS_FLOOR_DB {
            "loses all of it".to_owned()
        } else if loss > -0.05 {
            "loses nothing".to_owned()
        } else {
            format!("loses {:.1} dB", -loss)
        };
        text(foot(3), said, if loss < LOSS_WARN_DB { THEME.warn } else { THEME.label });
    }
}

/// The filters' curve, the part of the spectrum that's mono, and the notes with what's added to them,
/// each at its own frequency and level.
fn draw_graph(painter: &Painter, rect: Rect, s: &Settings, shared: &Shared) {
    panel(painter, rect, THEME.graph);
    let inner = Rect::from_min_max(rect.min + Vec2::new(34.0, 8.0), rect.max - Vec2::new(10.0, 22.0));
    let graph = Plot::new(inner, Axis::log(GRAPH_HZ.0, GRAPH_HZ.1), Axis::linear(GRAPH_DB.0, GRAPH_DB.1));

    if s.mono {
        let mono = Rect::from_min_max(inner.min, Pos2::new(graph.x_of(s.mono_hz), inner.bottom()));
        painter.rect_filled(mono, 0.0, THEME.accent.gamma_multiply(0.14));
        painter.line_segment([mono.right_top(), mono.right_bottom()], Stroke::new(1.0, THEME.accent));
        painter.text(
            Pos2::new(mono.right() - 6.0, graph.y_of(0.0) + 5.0),
            Align2::RIGHT_TOP,
            "mono",
            FontId::proportional(11.0),
            THEME.label,
        );
    }
    graph.y_lines(painter, &THEME, [0.0, -12.0, -24.0, -36.0, -48.0], Some(0.0), |db| format!("{db:.0}"));
    graph.hz_lines(painter, &THEME, HzLabels::Every);
    // The ends say the unit, and stay inside the graph.
    for (at, align, name) in [(inner.left_bottom(), Align2::LEFT_TOP, "10 Hz"), (inner.right_bottom(), Align2::RIGHT_TOP, "1 kHz")] {
        painter.text(at + Vec2::new(0.0, 4.0), align, name, FontId::proportional(10.0), THEME.dim);
    }

    let whole = s.whole_harmonics();
    if s.rumble || whole {
        let sample_rate = shared.sample_rate.load(Ordering::Relaxed).max(8_000.0);
        // Everything that filters the original sound.
        let curve = graph.curve(200, |hz| {
            let rumble = if s.rumble { response_db(s.rumble_hz, s.rumble_steep, hz, sample_rate) } else { 0.0 };
            let cut = if whole && s.whole.final_cut() { response_db(s.whole.final_cut_hz, false, hz, sample_rate) } else { 0.0 };
            rumble + cut + if whole { original_db(&s.whole, hz) } else { 0.0 }
        });
        painter.add(Shape::line(curve, Stroke::new(2.0, THEME.accent)));
    }

    let bar = |hz: f32, db: f32, color: Color32| {
        if (GRAPH_HZ.0..=GRAPH_HZ.1).contains(&hz) && db > GRAPH_DB.0 {
            let (x, y) = (graph.x_of(hz), graph.y_of(db.min(GRAPH_DB.1)));
            painter.line_segment([Pos2::new(x, inner.bottom()), Pos2::new(x, y)], Stroke::new(3.0, color));
            painter.circle_filled(Pos2::new(x, y), 4.0, color);
        }
    };
    if whole {
        let below = graph.x_of(s.whole.below_hz);
        let mark = Stroke::new(1.0, THEME.negative);
        painter.extend(Shape::dashed_line(&[Pos2::new(below, inner.top()), Pos2::new(below, inner.bottom())], mark, 4.0, 4.0));
        // Each band that stands out from the two beside it is a note.
        let bands: [f32; BANDS] = std::array::from_fn(|b| shared.bands[b].load(Ordering::Relaxed));
        let expanded = shared.expanded_db.load(Ordering::Relaxed);
        for (b, &level) in bands.iter().enumerate() {
            let beside = |b: Option<usize>| b.and_then(|b| bands.get(b)).copied().unwrap_or(0.0);
            if level > 0.0 && level >= beside(b.checked_sub(1)) && level > beside(Some(b + 1)) {
                let db = 20.0 * level.log10();
                bar(band_hz(b), db, THEME.label);
                for (n, harmonic) in harmonic_levels(s.whole.tone).into_iter().enumerate() {
                    let hz = band_hz(b) * (n + 2) as f32;
                    let cut = response_db(s.whole.cut_hz, true, hz, shared.sample_rate.load(Ordering::Relaxed).max(8_000.0));
                    bar(hz, db + s.harmonics_db + expanded + cut + 20.0 * harmonic.log10(), THEME.negative);
                }
            }
        }
    }

    let note_hz = shared.note_hz.load(Ordering::Relaxed);
    let note_harmonics = s.harmonics && !whole;
    if note_hz == 0.0 || !(s.sub || note_harmonics) {
        return;
    }
    let note_db = shared.note_db.load(Ordering::Relaxed);
    bar(note_hz, note_db, THEME.label);
    if s.sub {
        bar(note_hz / 2.0, note_db + s.sub_db, THEME.level);
    }
    if note_harmonics {
        let at = Pos2::new(graph.x_of(note_hz), graph.y_of(note_db.clamp(GRAPH_DB.0, GRAPH_DB.1)) - 6.0);
        painter.text(at, Align2::CENTER_BOTTOM, format!("{note_hz:.1} Hz"), FontId::proportional(11.0), THEME.label);
        for (n, level) in HARMONICS {
            bar(note_hz * n, note_db + s.harmonics_db + 20.0 * level.log10(), THEME.negative);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use look::headless::Headless;

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        let tools = ["Rumble Filter", "CUTOFF: ", "12 dB", "24 dB", "Sub", "SUB LEVEL: ", "Harmonics", "LEVEL: ", "Note", "Low End"];
        let whole = ["FROM: ", "LIMIT: ", "LOW END: ", "TONE: ", "LOW CUT: ", "EXPAND: ", "Invert", "FINAL CUT: "];
        for (size, picture, from) in [
            (MIN_SIZE, "low-end-tools-smallest", HarmonicsFrom::Note),
            (WINDOW_SIZE, "low-end-tools", HarmonicsFrom::Note),
            (MIN_SIZE, "whole-low-end-smallest", HarmonicsFrom::LowEnd),
            (WINDOW_SIZE, "whole-low-end", HarmonicsFrom::LowEnd),
        ] {
            let params = Arc::new(LowEndParams::default());
            let from_whole = from == HarmonicsFrom::LowEnd;
            // An E and the B over it, as the bands hear them.
            let mut bands = [0.0; BANDS];
            if from_whole {
                (bands[2], bands[3], bands[5]) = (0.32, 0.02, 0.22);
            }
            let shared = Arc::new(Shared {
                sample_rate: AtomicF32::new(48_000.0),
                note_hz: AtomicF32::new(if from_whole { 0.0 } else { 55.0 }),
                note_db: AtomicF32::new(-9.0),
                bands: bands.map(AtomicF32::new),
                limited_db: AtomicF32::new(if from_whole { -2.6 } else { 0.0 }),
                expanded_db: AtomicF32::new(if from_whole { -1.8 } else { 0.0 }),
                mono_loss_db: AtomicF32::new(-1.4),
            });
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            let gui = window.gui();
            let setter = gui.param_setter();
            for on in [&params.rumble_on, &params.sub_on, &params.harmonics_on, &params.mono_on] {
                setter.set_parameter(on, !(from_whole && std::ptr::eq(on, &params.sub_on)));
            }
            setter.set_parameter(&params.harmonics_from, from);
            if from_whole {
                for (param, value) in [
                    (&params.low_end_level, -9.0),
                    (&params.low_end_limit, -9.0),
                    (&params.harmonics_expand, 0.3),
                    (&params.harmonics_low_cut, 60.0),
                    (&params.final_low_cut, 35.0),
                ] {
                    setter.set_parameter(param, value);
                }
            }
            let mut editor = LowEndEditor {
                presets: PresetMenu::with_store(None, &KEPT, params.user_preset.clone()),
                params,
                shared,
                gui: Some(gui),
                updates: Updates::new(PRODUCT),
            };
            window.frame(vec![], |ui| editor.draw(ui));
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            let has = |control: &str| names.iter().any(|name| name.starts_with(control));
            for control in tools.into_iter().chain(["Mono Low End", "BELOW: ", "Update menu"]) {
                assert!(has(control), "{control} isn't among {names:?}");
            }
            for control in whole {
                assert_eq!(has(control), from_whole, "{control} with {from:?}: {names:?}");
            }
        }
    }
}
