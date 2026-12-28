//! The window: a graph of the low end over one panel per tool, in the order they run.

use crate::engine::{Settings, LOSS_FLOOR_DB};
use crate::presets::{KEPT, PRESETS};
use crate::rumble::response_db;
use crate::voice::HARMONICS;
use crate::{LowEndParams, LowEndTools, Shared, Slope};
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2};
use look::{choice, header, panel, set, title, toggle, Knob, Theme, KNOB_SIZE};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use user_presets::PresetMenu;

/// The family's look, in violet (ADR 0018 at the root).
const THEME: Theme = Theme::new(Color32::from_rgb(150, 140, 240));

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(720.0, 440.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(640.0, 380.0);
const PANELS_HEIGHT: f32 = 156.0;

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
        },
    )
}

pub struct LowEndEditor {
    params: Arc<LowEndParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    presets: PresetMenu,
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
        ui.ctx().request_repaint();

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                header(ui, |ui| {
                    title(ui, &THEME, "OPEN LOW-END TOOLS");
                    ui.add_space(20.0);
                    presets.ui(ui, params, gui, &PRESETS);
                });
                ui.add_space(8.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let panels = Rect::from_min_max(Pos2::new(full.left(), full.bottom() - PANELS_HEIGHT), full.max);
                let graph = Rect::from_min_max(full.min, Pos2::new(full.right(), panels.top() - 8.0));
                draw_graph(ui.painter(), graph, &params.settings(), shared);
                draw_panels(ui, panels, &gui.param_setter(), params, shared);
            });
        });
    }
}

fn draw_panels(ui: &mut Ui, area: Rect, setter: &ParamSetter, params: &LowEndParams, shared: &Shared) {
    let gap = 8.0;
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
            "Adds harmonics 2, 3 and 4 of the note, so a small speaker carries the bass line",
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

    // What the sines follow, and what the mono sum costs.
    let text = |at: Pos2, text: String, color: Color32| {
        ui.painter().text(at, Align2::CENTER_CENTER, text, FontId::proportional(12.0), color);
    };
    let note = shared.note_hz.load(Ordering::Relaxed);
    for (i, on, ratio) in [(1, params.sub_on.value(), 0.5), (2, params.harmonics_on.value(), 1.0)] {
        if on {
            let said = if note == 0.0 {
                "no note".to_owned()
            } else if i == 1 {
                format!("playing {:.1} Hz", note * ratio)
            } else {
                format!("of {note:.1} Hz")
            };
            text(foot(i), said, THEME.label);
        }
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

/// The rumble filter's curve, the part of the spectrum that's mono, and the note with what's added
/// to it, each at its own frequency and level.
fn draw_graph(painter: &Painter, rect: Rect, s: &Settings, shared: &Shared) {
    panel(painter, rect, THEME.graph);
    let inner = Rect::from_min_max(rect.min + Vec2::new(34.0, 8.0), rect.max - Vec2::new(10.0, 22.0));
    let octaves = (GRAPH_HZ.1 / GRAPH_HZ.0).ln();
    let x_for = |hz: f32| inner.left() + (hz / GRAPH_HZ.0).ln() / octaves * inner.width();
    let y_for = |db: f32| inner.bottom() - (db.clamp(GRAPH_DB.0, GRAPH_DB.1) - GRAPH_DB.0) / (GRAPH_DB.1 - GRAPH_DB.0) * inner.height();
    let small = FontId::proportional(11.0);

    if s.mono {
        let mono = Rect::from_min_max(inner.min, Pos2::new(x_for(s.mono_hz), inner.bottom()));
        painter.rect_filled(mono, 0.0, THEME.accent.gamma_multiply(0.14));
        painter.line_segment([mono.right_top(), mono.right_bottom()], Stroke::new(1.0, THEME.accent));
        painter.text(Pos2::new(mono.right() - 6.0, y_for(0.0) + 5.0), Align2::RIGHT_TOP, "mono", small.clone(), THEME.label);
    }
    for db in [0.0, -12.0, -24.0, -36.0, -48.0] {
        let color = if db == 0.0 { THEME.grid } else { THEME.faint };
        painter.line_segment([Pos2::new(inner.left(), y_for(db)), Pos2::new(inner.right(), y_for(db))], Stroke::new(1.0, color));
        painter.text(Pos2::new(inner.left() - 6.0, y_for(db)), Align2::RIGHT_CENTER, format!("{db:.0}"), small.clone(), THEME.dim);
    }
    for hz in [10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1_000.0] {
        let x = x_for(hz);
        painter.line_segment([Pos2::new(x, inner.top()), Pos2::new(x, inner.bottom())], Stroke::new(1.0, THEME.faint));
        let (name, align) = match hz as u32 {
            10 => ("10 Hz".to_owned(), Align2::LEFT_TOP),
            1_000 => ("1 kHz".to_owned(), Align2::RIGHT_TOP),
            hz => (hz.to_string(), Align2::CENTER_TOP),
        };
        painter.text(Pos2::new(x, inner.bottom() + 4.0), align, name, small.clone(), THEME.dim);
    }

    if s.rumble {
        let sample_rate = shared.sample_rate.load(Ordering::Relaxed).max(8_000.0);
        let curve = (0..=200).map(|i| {
            let hz = GRAPH_HZ.0 * (octaves * i as f32 / 200.0).exp();
            Pos2::new(x_for(hz), y_for(response_db(s.rumble_hz, s.rumble_steep, hz, sample_rate)))
        });
        painter.add(Shape::line(curve.collect(), Stroke::new(2.0, THEME.accent)));
    }

    let note_hz = shared.note_hz.load(Ordering::Relaxed);
    if note_hz == 0.0 || !(s.sub || s.harmonics) {
        return;
    }
    let note_db = shared.note_db.load(Ordering::Relaxed);
    let bar = |hz: f32, db: f32, color: Color32| {
        if (GRAPH_HZ.0..=GRAPH_HZ.1).contains(&hz) && db > GRAPH_DB.0 {
            let (x, y) = (x_for(hz), y_for(db));
            painter.line_segment([Pos2::new(x, inner.bottom()), Pos2::new(x, y)], Stroke::new(3.0, color));
            painter.circle_filled(Pos2::new(x, y), 4.0, color);
        }
    };
    bar(note_hz, note_db, THEME.label);
    if s.sub {
        bar(note_hz / 2.0, note_db + s.sub_db, THEME.level);
    }
    if s.harmonics {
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
        for (size, picture) in [(MIN_SIZE, "low-end-tools-smallest"), (WINDOW_SIZE, "low-end-tools")] {
            let params = Arc::new(LowEndParams::default());
            let shared = Arc::new(Shared {
                sample_rate: AtomicF32::new(48_000.0),
                note_hz: AtomicF32::new(55.0),
                note_db: AtomicF32::new(-9.0),
                mono_loss_db: AtomicF32::new(-1.4),
            });
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            let gui = window.gui();
            for on in [&params.rumble_on, &params.sub_on, &params.harmonics_on, &params.mono_on] {
                gui.param_setter().set_parameter(on, true);
            }
            let mut editor =
                LowEndEditor { presets: PresetMenu::with_store(None, &KEPT, params.user_preset.clone()), params, shared, gui: Some(gui) };
            window.frame(vec![], |ui| editor.draw(ui));
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            for control in
                ["Rumble Filter", "CUTOFF: ", "12 dB", "24 dB", "Sub", "SUB LEVEL: ", "Harmonics", "LEVEL: ", "Mono Low End", "BELOW: "]
            {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }
}
