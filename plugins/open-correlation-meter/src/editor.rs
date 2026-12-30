//! The window: the correlation over the true peaks of both channels.

use crate::meter::Shared;
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Stroke, Vec2};
use look::{at_right, header, panel, title, Axis, Theme, BLUE};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use update_notice::{Product, Updates};

/// The family's look, in the family's blue (ADR 0018 at the root).
const THEME: Theme = Theme::new(BLUE);

/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-correlation-meter", name: "OpenCorrelationMeter", version: env!("CARGO_PKG_VERSION") };

/// True peaks above this many dBTP are flagged, after EBU R128's ceiling.
const CEILING_DBTP: f32 = -1.0;
/// The scale of the true-peak bars, in dBTP.
const PEAK_AXIS: Axis = Axis::linear(-60.0, 3.0);
const PEAK_FLOOR_DB: f32 = -60.0;
/// How fast the true-peak bars fall, in dB per second.
const PEAK_FALL_DB: f32 = 24.0;
/// Under this, the correlation is low enough to notice.
const LOW_CORRELATION: f32 = 0.3;

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(640.0, 400.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(480.0, 320.0);

pub type Editor = EguiEditor<CorrelationEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        CorrelationEditor::new(shared),
    )
}

pub struct CorrelationEditor {
    shared: Arc<Shared>,
    /// The true-peak bars of left and right in dBTP, falling at [`PEAK_FALL_DB`].
    bars_db: [f32; 2],
    /// The opt-in update notice (ADR 0017 at the repository's root).
    updates: Updates,
}

/// What the window shows in one frame.
struct Readings {
    /// `None` while both channels are silent.
    correlation: Option<f32>,
    /// The true peaks now and the highest ones, in dBTP, for left and right.
    now_db: [f32; 2],
    max_db: [f32; 2],
}

impl NiceEguiApp for CorrelationEditor {
    fn build(
        &mut self,
        ctx: egui::Context,
        _gui: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        THEME.apply(&ctx);
        // Only does anything if the user has turned the update check on.
        self.updates.start();
        Ok(())
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut nice_plug_egui::Frame) {
        self.draw(ui);
    }
}

impl CorrelationEditor {
    fn new(shared: Arc<Shared>) -> Self {
        Self { shared, bars_db: [PEAK_FLOOR_DB; 2], updates: Updates::new(PRODUCT) }
    }

    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut egui::Ui) {
        ui.ctx().request_repaint();
        let dt = ui.input(|i| i.stable_dt).min(0.1);
        let readings = self.read(dt);

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(12.0).show(ui, |ui| {
                header(ui, |ui| {
                    title(ui, &THEME, "OPEN CORRELATION METER");
                    at_right(ui, |ui| {
                        if ui.button("Reset peaks").on_hover_text("Forgets the highest true peaks").clicked() {
                            self.shared.reset_max();
                        }
                        self.updates.menu(ui);
                    });
                });
                ui.add_space(8.0);
                let (body, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
                let (top, bottom) = body.split_top_bottom_at_fraction(0.44);
                correlation_panel(ui.painter(), top.with_max_y(top.bottom() - 5.0), readings.correlation);
                peak_panel(ui.painter(), bottom.with_min_y(bottom.top() + 5.0), &readings);
            });
        });
    }

    /// Takes the readings, `dt` seconds after the last ones. The bars jump up to a new peak and fall
    /// back slowly.
    fn read(&mut self, dt: f32) -> Readings {
        let shared = &*self.shared;
        for (bar, recent) in self.bars_db.iter_mut().zip(&shared.recent_peak) {
            let peak = util::gain_to_db(recent.swap(0.0, Ordering::Relaxed));
            *bar = peak.max(*bar - PEAK_FALL_DB * dt).max(PEAK_FLOOR_DB);
        }
        let silent = shared.silent.load(Ordering::Relaxed);
        Readings {
            correlation: (!silent).then(|| shared.correlation.load(Ordering::Relaxed)),
            now_db: self.bars_db,
            max_db: shared.max_peak.each_ref().map(|peak| {
                let gain = peak.load(Ordering::Relaxed);
                if gain > 0.0 {
                    20.0 * gain.log10()
                } else {
                    f32::NEG_INFINITY
                }
            }),
        }
    }
}

/// A panel's name, its main reading in large figures at the right, and what that means beside it, so
/// it isn't told by colour alone. Returns the room left under them.
fn heading(painter: &Painter, rect: Rect, name: &str, reading: &str, meaning: &str, color: Color32) -> Rect {
    panel(painter, rect, THEME.panel);
    let inner = rect.shrink2(Vec2::new(16.0, 10.0));
    let middle = inner.top() + 14.0;
    painter.text(Pos2::new(inner.left(), middle), Align2::LEFT_CENTER, name, FontId::proportional(15.0), THEME.text);
    let shown = painter.text(Pos2::new(inner.right(), middle), Align2::RIGHT_CENTER, reading, FontId::monospace(26.0), color);
    painter.text(Pos2::new(shown.left() - 12.0, middle), Align2::RIGHT_CENTER, meaning, FontId::proportional(13.0), color);
    inner.with_min_y(inner.top() + 34.0)
}

/// The correlation from -1 to +1, as a bar from the centre line.
fn correlation_panel(painter: &Painter, rect: Rect, correlation: Option<f32>) {
    let (meaning, color) = match correlation {
        None => ("No signal", THEME.label),
        Some(c) if c < 0.0 => ("Cancels in mono", THEME.clip),
        Some(c) if c < LOW_CORRELATION => ("Very wide", THEME.warn),
        Some(_) => ("", THEME.level),
    };
    let c = correlation.unwrap_or(0.0);
    let room = heading(painter, rect, "Correlation", &correlation_text(c), meaning, if meaning.is_empty() { THEME.text } else { color });

    let axis = Axis::linear(-1.0, 1.0);
    let bar = room.with_min_y(room.top() + 18.0);
    let x_of = |value: f32| bar.left() + axis.position(value).clamp(0.0, 1.0) * bar.width();
    painter.rect_filled(bar, 2.0, THEME.graph);
    for (value, text, align) in [
        (-1.0, "−1 inverted", Align2::LEFT_BOTTOM),
        (-0.5, "−0.5", Align2::CENTER_BOTTOM),
        (0.0, "0 unrelated", Align2::CENTER_BOTTOM),
        (0.5, "+0.5", Align2::CENTER_BOTTOM),
        (1.0, "+1 mono", Align2::RIGHT_BOTTOM),
    ] {
        painter.vline(x_of(value), bar.y_range(), Stroke::new(1.0, THEME.grid));
        painter.text(Pos2::new(x_of(value), bar.top() - 4.0), align, text, FontId::proportional(11.0), THEME.label);
    }
    let (centre, end) = (x_of(0.0), x_of(c));
    painter.rect_filled(bar.with_min_x(centre.min(end)).with_max_x(centre.max(end)), 2.0, color.gamma_multiply(0.85));
    // Drawn over the bar, so where it starts always shows.
    painter.vline(centre, bar.y_range(), Stroke::new(1.5, THEME.text));
}

/// The true peaks of left and right: a bar for now, a line and a number for the highest.
fn peak_panel(painter: &Painter, rect: Rect, readings: &Readings) {
    let highest = readings.max_db[0].max(readings.max_db[1]);
    let over = highest > CEILING_DBTP;
    let meaning = if over { "Over −1 dBTP" } else { "Highest" };
    let color = if over { THEME.clip } else { THEME.text };
    let room = heading(painter, rect, "True peak", &format!("{} dBTP", peak_text(highest)), meaning, color);

    let bars = Rect::from_min_max(room.min + Vec2::new(22.0, 0.0), room.max - Vec2::new(52.0, 18.0));
    let x_of = |db: f32| bars.left() + PEAK_AXIS.position(db).clamp(0.0, 1.0) * bars.width();
    let height = (bars.height() - 6.0) / 2.0;
    for (channel, name) in ["L", "R"].into_iter().enumerate() {
        let top = bars.top() + channel as f32 * (height + 6.0);
        let bar = Rect::from_min_size(Pos2::new(bars.left(), top), Vec2::new(bars.width(), height));
        let (now, max) = (readings.now_db[channel], readings.max_db[channel]);
        painter.text(Pos2::new(room.left(), bar.center().y), Align2::LEFT_CENTER, name, FontId::proportional(14.0), THEME.text);
        painter.rect_filled(bar, 2.0, THEME.graph);
        painter.rect_filled(bar.with_max_x(x_of(now)), 2.0, peak_color(now).gamma_multiply(0.85));
        if max > PEAK_FLOOR_DB {
            painter.vline(x_of(max), bar.y_range(), Stroke::new(2.0, if max > CEILING_DBTP { THEME.clip } else { THEME.text }));
        }
        let color = if max > CEILING_DBTP { THEME.clip } else { THEME.text };
        painter.text(Pos2::new(room.right(), bar.center().y), Align2::RIGHT_CENTER, peak_text(max), FontId::monospace(14.0), color);
    }
    for db in [-60.0, -48.0, -36.0, -24.0, -12.0, CEILING_DBTP] {
        let color = if db == CEILING_DBTP { THEME.warn } else { THEME.grid };
        painter.vline(x_of(db), bars.y_range(), Stroke::new(1.0, color));
        let text = format!("−{:.0}", -db);
        painter.text(Pos2::new(x_of(db), bars.bottom() + 5.0), Align2::CENTER_TOP, text, FontId::proportional(11.0), THEME.label);
    }
}

fn peak_color(db: f32) -> Color32 {
    if db > CEILING_DBTP {
        THEME.clip
    } else if db > -6.0 {
        THEME.warn
    } else {
        THEME.level
    }
}

/// `"+0.71"`, and `"0.00"` with no sign, even for a reading just under 0.
fn correlation_text(correlation: f32) -> String {
    let text = format!("{correlation:+.2}").replace('-', "−");
    if text.ends_with("0.00") {
        "0.00".to_owned()
    } else {
        text
    }
}

fn peak_text(db: f32) -> String {
    if db.is_finite() {
        format!("{db:.1}").replace('-', "−")
    } else {
        "−∞".to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meter::Meter;
    use egui::{Key, Modifiers};
    use look::headless::Headless;
    use std::f32::consts::TAU;

    /// A second of a bass note on both channels, with a second sound that's opposite on each. The
    /// levels are of the note, the sound, and the right channel.
    fn play(meter: &mut Meter, shared: &Shared, note: f32, side: f32, right: f32) {
        for n in 0..48_000 {
            let tone = |hz: f32| (TAU * hz * n as f32 / 48_000.0).sin();
            let (middle, side) = (note * (0.7 * tone(55.0) + 0.3 * tone(110.0)), side * tone(415.0));
            meter.push(middle + side, right * (middle - side));
        }
        meter.publish(shared);
    }

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, name) in [(MIN_SIZE, "-smallest"), (WINDOW_SIZE, ""), (LogicalSize::new(900.0, 600.0), "-large")] {
            for (signal, levels) in
                [("silent", None), ("bass", Some((0.6, 0.1, 0.8))), ("wide", Some((0.3, 0.45, 1.0))), ("over", Some((0.2, 0.9, 1.0)))]
            {
                let shared = Arc::new(Shared::default());
                let mut editor = CorrelationEditor::new(shared.clone());
                let mut window = Headless::new(size.width, size.height);
                THEME.apply(window.ctx());
                if let Some((note, side, right)) = levels {
                    play(&mut Meter::new(48_000.0), &shared, note, side, right);
                }
                for _ in 0..3 {
                    window.frame(vec![], |ui| editor.draw(ui));
                }
                window.picture(&format!("correlation-{signal}{name}"));
                // The other one is the window's corner, which egui gives no name.
                assert_eq!(window.tab_through(|ui| editor.draw(ui)), ["Reset peaks", "Update menu", ""]);
            }
        }
    }

    #[test]
    fn the_window_shows_what_was_played() {
        let shared = Arc::new(Shared::default());
        let mut editor = CorrelationEditor::new(shared.clone());
        assert_eq!(editor.read(0.0).correlation, None);
        play(&mut Meter::new(48_000.0), &shared, 0.0, 0.5, 0.5);
        let shown = editor.read(0.0);
        assert_eq!(correlation_text(shown.correlation.unwrap()), "−1.00");
        assert_eq!(shown.max_db.map(peak_text), ["−6.0", "−12.0"]);
        // The bars fall and the highest stay.
        let shown = editor.read(0.5);
        assert!((shown.now_db[0] + 18.0).abs() < 0.1, "{:?}", shown.now_db);
        assert_eq!(shown.max_db.map(peak_text), ["−6.0", "−12.0"]);
    }

    #[test]
    fn the_button_resets_the_highest_peaks() {
        let shared = Arc::new(Shared::default());
        let mut editor = CorrelationEditor::new(shared.clone());
        play(&mut Meter::new(48_000.0), &shared, 0.5, 0.0, 1.0);
        let mut window = Headless::new(MIN_SIZE.width, MIN_SIZE.height);
        window.frame(vec![], |ui| editor.draw(ui));
        window.press(Key::Tab, Modifiers::NONE, |ui| editor.draw(ui));
        window.press(Key::Space, Modifiers::NONE, |ui| editor.draw(ui));
        assert_eq!(editor.read(0.0).max_db, [f32::NEG_INFINITY; 2]);
    }

    #[test]
    fn a_correlation_of_nothing_has_no_sign() {
        assert_eq!([0.0, -0.001, 0.004, 0.71, -1.0].map(correlation_text), ["0.00", "0.00", "0.00", "+0.71", "−1.00"]);
    }
}
