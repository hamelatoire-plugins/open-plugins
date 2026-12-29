use crate::presets::{KEPT, PRESETS};
use crate::{Column, ShaperParams, Shared, TransientShaperPlugin, COLUMNS_PER_SECOND, HISTORY_COLUMNS};
use egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use look::{at_right, choice, header, panel, set, title, together, Knob, Theme, BLUE};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use update_notice::{Product, Updates};
use user_presets::PresetMenu;

/// The family's look, in the family's blue (ADR 0018 at the root).
const THEME: Theme = Theme::new(BLUE).with_negative(CUT);
/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-transient-shaper", name: "OpenTransientShaper", version: env!("CARGO_PKG_VERSION") };
const INPUT: Color32 = Color32::from_rgb(70, 80, 94);
const BOOST: Color32 = Color32::from_rgb(90, 200, 120);
const CUT: Color32 = Color32::from_rgb(235, 120, 90);

/// The waveform's dB scale runs from this at the centre line to 0 dBFS at the edges.
const WAVE_FLOOR_DB: f32 = -60.0;
/// The gain-change lane runs from +this at the top to −this at the bottom.
const GAIN_SPAN_DB: f32 = 24.0;
/// The level meters run from this to +6 dBFS.
const METER_FLOOR_DB: f32 = -60.0;
const METER_TOP_DB: f32 = 6.0;
/// How many seconds the display shows across its width.
const SPAN_SECONDS: f32 = 4.0;
/// The meters show the highest level of this many recent columns.
const METER_COLUMNS: usize = 10;
const SIDE_WIDTH: f32 = 170.0;

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(1000.0, 580.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(800.0, 500.0);

pub type Editor = EguiEditor<ShaperEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<ShaperParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        ShaperEditor::new(params, shared),
    )
}

pub struct ShaperEditor {
    params: Arc<ShaperParams>,
    presets: PresetMenu,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    /// The opt-in update notice (ADR 0017 at the repository's root).
    updates: Updates,
    /// A copy of the history, oldest first.
    columns: Vec<Column>,
    written: u64,
    paused: bool,
}

impl ShaperEditor {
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

impl NiceEguiApp for ShaperEditor {
    fn build(
        &mut self,
        ctx: egui::Context,
        gui: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        THEME.apply(&ctx);
        self.presets.refresh();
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

impl ShaperEditor {
    fn new(params: Arc<ShaperParams>, shared: Arc<Shared>) -> Self {
        Self {
            presets: PresetMenu::new(TransientShaperPlugin::NAME, TransientShaperPlugin::CLAP_ID, &KEPT, params.user_preset.clone()),
            params,
            shared,
            gui: None,
            updates: Updates::new(PRODUCT),
            columns: vec![Column::default(); HISTORY_COLUMNS],
            written: 0,
            paused: false,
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
                top_bar(ui, &gui, setter, params, &mut self.paused, &mut self.presets, &mut self.updates);
                ui.add_space(6.0);
                knob_row(
                    ui,
                    setter,
                    &[
                        (&params.attack, "ATTACK", Ring::Bipolar),
                        (&params.sustain, "SUSTAIN", Ring::Bipolar),
                        (&params.attack_time, "ATTACK TIME", Ring::Plain),
                        (&params.sustain_time, "SUSTAIN TIME", Ring::Plain),
                        (&params.lookahead, "LOOKAHEAD", Ring::Plain),
                    ],
                );
                ui.add_space(6.0);
                knob_row(
                    ui,
                    setter,
                    &[
                        (&params.input, "INPUT", Ring::Bipolar),
                        (&params.output, "OUTPUT", Ring::Bipolar),
                        (&params.mix, "MIX", Ring::Plain),
                        (&params.link, "LINK", Ring::Plain),
                    ],
                );
                ui.add_space(8.0);

                let full = ui.available_rect_before_wrap();
                let side = Rect::from_min_max(Pos2::new(full.right() - SIDE_WIDTH, full.top()), full.max);
                let graph = Rect::from_min_max(full.min, Pos2::new(side.left() - 10.0, full.bottom()));
                if ui.allocate_rect(graph, Sense::click()).clicked_by(egui::PointerButton::Middle) {
                    self.paused = !self.paused;
                }
                let split = graph.top() + graph.height() * 0.62;
                let wave = Rect::from_min_max(graph.min, Pos2::new(graph.right(), split - 4.0));
                let lane = Rect::from_min_max(Pos2::new(graph.left(), split + 4.0), graph.max);
                let shown = ((SPAN_SECONDS * COLUMNS_PER_SECOND) as usize).min(self.columns.len());
                let recent = &self.columns[self.columns.len() - shown..];
                waveform(ui, wave, recent);
                gain_lane(ui, lane, recent);
                meters(ui, side, &self.columns[self.columns.len() - METER_COLUMNS..], &self.shared);
            });
        });
    }
}

fn top_bar(
    ui: &mut egui::Ui,
    gui: &GuiContext,
    setter: &ParamSetter,
    params: &ShaperParams,
    paused: &mut bool,
    presets: &mut PresetMenu,
    updates: &mut Updates,
) {
    header(ui, |ui| {
        title(ui, &THEME, "OPEN TRANSIENT SHAPER");
        ui.add_space(16.0);
        let clip = params.clip.value();
        if choice(ui, clip, "Clip", "Soft-clips the output so boosted peaks never go over 0 dBFS", 0.0).clicked() {
            set(setter, &params.clip, !clip);
        }
        ui.add_space(20.0);
        together(ui, "preset", |ui| {
            ui.label(RichText::new("PRESET").color(THEME.label));
            presets.ui(ui, params, gui, &PRESETS);
            updates.menu(ui);
        });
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

#[derive(Clone, Copy, PartialEq)]
enum Ring {
    /// Lit from the left.
    Plain,
    /// Lit from zero, in the colours of the gain graph: a boost one way, a cut the other.
    Bipolar,
}

fn knob_row(ui: &mut egui::Ui, setter: &ParamSetter, knobs: &[(&FloatParam, &str, Ring)]) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 58.0), Sense::hover());
    panel(ui.painter(), rect, THEME.panel);
    let cell = rect.width() / knobs.len() as f32;
    for (i, &(param, label, kind)) in knobs.iter().enumerate() {
        let area = Rect::from_min_size(Pos2::new(rect.left() + cell * i as f32 + 10.0, rect.top() + 7.0), Vec2::new(cell - 20.0, 44.0));
        let color = if kind == Ring::Bipolar { BOOST } else { THEME.accent };
        Knob::new(param, label).from_zero().color(color).beside().show(ui, setter, &THEME, area);
    }
}

fn db(gain: f32) -> f32 {
    if gain <= 0.0 {
        -200.0
    } else {
        20.0 * gain.log10()
    }
}

/// How far from the centre line a level sits, from 0 at the floor to 1 at 0 dBFS.
fn wave_height(db: f32) -> f32 {
    ((db - WAVE_FLOOR_DB) / -WAVE_FLOOR_DB).clamp(0.0, 1.0)
}

/// The scrolling waveform: input in grey, output over it, both on a dB scale mirrored about the
/// centre, so a boosted attack sticks out above the input and a cut one sits inside it.
fn waveform(ui: &mut egui::Ui, rect: Rect, columns: &[Column]) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, THEME.graph);
    let plot = rect.shrink2(Vec2::new(38.0, 6.0));
    let mid = plot.center().y;
    let half = plot.height() / 2.0;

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
    let dx = plot.width() / columns.len().max(1) as f32;
    let width = dx.max(1.0);
    for (i, column) in columns.iter().enumerate() {
        let x = plot.left() + (i as f32 + 0.5) * dx;
        let input = wave_height(db(column.input)) * half;
        let output = wave_height(db(column.output)) * half;
        // Draw the bigger one first, so both show.
        let mut bars = [(input, INPUT), (output, THEME.accent)];
        if output > input {
            bars.swap(0, 1);
        }
        for (h, color) in bars {
            if h > 0.0 {
                painter.line_segment([Pos2::new(x, mid - h), Pos2::new(x, mid + h)], Stroke::new(width, color));
            }
        }
    }

    // The legend, over the bars on a backing box.
    let legend = Rect::from_min_max(Pos2::new(plot.right() - 104.0, rect.top() + 4.0), Pos2::new(plot.right(), rect.top() + 22.0));
    painter.rect_filled(legend, 3.0, THEME.graph.gamma_multiply(0.9));
    for (x, text, color) in [(legend.left() + 6.0, "input", INPUT.gamma_multiply(1.8)), (legend.left() + 50.0, "output", THEME.accent)] {
        painter.text(Pos2::new(x, legend.center().y), Align2::LEFT_CENTER, text, FontId::proportional(11.0), color);
    }
}

/// The gain change over time: boosts up in green, cuts down in orange, about a 0 dB line.
fn gain_lane(ui: &mut egui::Ui, rect: Rect, columns: &[Column]) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, THEME.graph);
    let plot = rect.shrink2(Vec2::new(38.0, 6.0));
    let mid = plot.center().y;
    let half = plot.height() / 2.0;
    let y_of = |gain_db: f32| mid - (gain_db / GAIN_SPAN_DB).clamp(-1.0, 1.0) * half;

    for level in [-GAIN_SPAN_DB, -12.0, 0.0, 12.0, GAIN_SPAN_DB] {
        let y = y_of(level);
        painter.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            Stroke::new(1.0, if level == 0.0 { THEME.label.gamma_multiply(0.6) } else { THEME.grid }),
        );
        painter.text(
            Pos2::new(rect.left() + 4.0, y),
            Align2::LEFT_CENTER,
            if level > 0.0 { format!("+{level:.0}") } else { format!("{level:.0}") },
            FontId::proportional(11.0),
            THEME.label,
        );
    }
    painter.text(Pos2::new(plot.right(), rect.top() + 4.0), Align2::RIGHT_TOP, "gain change (dB)", FontId::proportional(11.0), THEME.label);

    let dx = plot.width() / columns.len().max(1) as f32;
    let width = dx.max(1.0);
    for (i, column) in columns.iter().enumerate() {
        let x = plot.left() + (i as f32 + 0.5) * dx;
        if column.boost_db > 0.01 {
            painter.line_segment([Pos2::new(x, mid), Pos2::new(x, y_of(column.boost_db))], Stroke::new(width, BOOST));
        }
        if column.cut_db < -0.01 {
            painter.line_segment([Pos2::new(x, mid), Pos2::new(x, y_of(column.cut_db))], Stroke::new(width, CUT));
        }
    }
}

/// Input and output level meters, the gain change now, and the latency.
fn meters(ui: &mut egui::Ui, rect: Rect, recent: &[Column], shared: &Shared) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, THEME.panel);
    let input = recent.iter().fold(0.0f32, |a, c| a.max(c.input));
    let output = recent.iter().fold(0.0f32, |a, c| a.max(c.output));
    let boost = recent.iter().fold(0.0f32, |a, c| a.max(c.boost_db));
    let cut = recent.iter().fold(0.0f32, |a, c| a.min(c.cut_db));

    let top = rect.top() + 28.0;
    let bottom = rect.bottom() - 64.0;
    if bottom - top < 40.0 {
        return;
    }
    let level_y = |db: f32| {
        let t = ((db - METER_FLOOR_DB) / (METER_TOP_DB - METER_FLOOR_DB)).clamp(0.0, 1.0);
        bottom - t * (bottom - top)
    };
    let gain_mid = (top + bottom) / 2.0;
    let gain_y = |db: f32| gain_mid - (db / GAIN_SPAN_DB).clamp(-1.0, 1.0) * (bottom - top) / 2.0;

    let x0 = rect.left() + 34.0;
    let bar = 22.0;
    let gap = 14.0;
    let columns = [("IN", x0), ("OUT", x0 + bar + gap), ("GAIN", x0 + 2.0 * (bar + gap))];
    for &(name, x) in &columns {
        let r = Rect::from_min_max(Pos2::new(x, top), Pos2::new(x + bar, bottom));
        painter.rect_filled(r, 2.0, THEME.graph);
        painter.text(Pos2::new(r.center().x, top - 6.0), Align2::CENTER_BOTTOM, name, FontId::proportional(11.0), THEME.label);
    }
    // The dB scale for the level meters.
    for level in [6.0, 0.0, -12.0, -24.0, -36.0, -48.0, -60.0] {
        let y = level_y(level);
        painter.text(Pos2::new(x0 - 6.0, y), Align2::RIGHT_CENTER, format!("{level:.0}"), FontId::proportional(10.0), THEME.label);
    }
    for (level, x) in [(input, columns[0].1), (output, columns[1].1)] {
        let level_db = db(level);
        if level_db > METER_FLOOR_DB {
            let zero = level_y(0.0);
            let y = level_y(level_db);
            painter.rect_filled(Rect::from_min_max(Pos2::new(x, y.max(zero)), Pos2::new(x + bar, bottom)), 1.0, THEME.accent);
            if y < zero {
                painter.rect_filled(Rect::from_min_max(Pos2::new(x, y), Pos2::new(x + bar, zero)), 1.0, THEME.clip);
            }
        }
    }
    // The gain meter, both ways from 0 dB.
    let x = columns[2].1;
    painter.line_segment([Pos2::new(x - 2.0, gain_mid), Pos2::new(x + bar + 2.0, gain_mid)], Stroke::new(1.0, THEME.label));
    if boost > 0.01 {
        painter.rect_filled(Rect::from_min_max(Pos2::new(x, gain_y(boost)), Pos2::new(x + bar, gain_mid)), 1.0, BOOST);
    }
    if cut < -0.01 {
        painter.rect_filled(Rect::from_min_max(Pos2::new(x, gain_mid), Pos2::new(x + bar, gain_y(cut))), 1.0, CUT);
    }
    for level in [GAIN_SPAN_DB, 0.0, -GAIN_SPAN_DB] {
        painter.text(
            Pos2::new(x + bar + 4.0, gain_y(level)),
            Align2::LEFT_CENTER,
            if level > 0.0 { format!("+{level:.0}") } else { format!("{level:.0}") },
            FontId::proportional(10.0),
            THEME.label,
        );
    }

    let shown = if boost >= -cut { boost } else { cut };
    painter.text(
        Pos2::new(rect.center().x, rect.bottom() - 42.0),
        Align2::CENTER_CENTER,
        format!("Gain {}{shown:.1} dB", if shown > 0.0 { "+" } else { "" }),
        FontId::proportional(13.0),
        THEME.text,
    );
    let latency = shared.latency.load(Ordering::Relaxed);
    let ms = latency as f32 / shared.sample_rate.load(Ordering::Relaxed) * 1000.0;
    painter.text(
        Pos2::new(rect.center().x, rect.bottom() - 18.0),
        Align2::CENTER_CENTER,
        format!("Latency {ms:.1} ms ({latency} smp)"),
        FontId::proportional(12.0),
        THEME.label,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use conformance::{sound, Host};
    use look::headless::Headless;

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, picture) in [(MIN_SIZE, "transient-shaper-smallest"), (WINDOW_SIZE, "transient-shaper")] {
            let plugin = crate::TransientShaperPlugin::default();
            let mut editor = ShaperEditor::new(plugin.params.clone(), plugin.shared.clone());
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            editor.gui = Some(window.gui());
            window.frame(vec![], |ui| editor.draw(ui));
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            for control in
                ["ATTACK: ", "SUSTAIN: ", "ATTACK TIME: ", "SUSTAIN TIME: ", "LOOKAHEAD: ", "INPUT: ", "OUTPUT: ", "MIX: ", "LINK: "]
            {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }

    /// The README's and the website's pictures: a drum loop with its hits sharpened, then softened.
    #[test]
    fn the_window_shows_a_drum_loop() {
        if std::env::var_os("LOOK_PICTURES").is_none() {
            return;
        }
        for (attack, sustain, picture) in [(70.0, -45.0, "transient-shaper-punch"), (-70.0, 60.0, "transient-shaper-soften")] {
            let mut host = Host::<crate::TransientShaperPlugin>::new(crate::TransientShaperPlugin::AUDIO_IO_LAYOUTS[0], 48_000.0);
            let (params, shared) = (host.plugin.params.clone(), host.plugin.shared.clone());
            host.set_plain(&params.attack, attack);
            host.set_plain(&params.sustain, sustain);
            assert!(host.activate());
            let drums = |t| [0.6 * sound::drums(t); 2];
            host.perform(8.0, drums);
            let mut editor = ShaperEditor::new(params.clone(), shared.clone());
            let mut window = Headless::new(WINDOW_SIZE.width, WINDOW_SIZE.height);
            THEME.apply(window.ctx());
            editor.gui = Some(window.gui());
            for _ in 0..20 {
                host.perform(1.0 / 60.0, drums);
                window.frame(vec![], |ui| editor.draw(ui));
            }
            window.picture(picture);
        }
    }
}
