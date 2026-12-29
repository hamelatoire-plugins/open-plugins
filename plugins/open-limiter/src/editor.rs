use crate::presets::{KEPT, PRESETS};
use crate::{LimiterParams, OpenLimiter, Shared, HISTORY_LEN};
use egui::{self, Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, Vec2};
use look::{knob_row, panel, title, toggle, Knob, Theme, BLUE};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{create_egui_editor, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use update_notice::{Product, Updates};
use user_presets::PresetMenu;

/// The family's look, in the family's blue (ADR 0018 at the root).
const THEME: Theme = Theme::new(BLUE);
/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-limiter", name: "OpenLimiter", version: env!("CARGO_PKG_VERSION") };
const INPUT: Color32 = Color32::from_rgb(92, 104, 122);

/// The level scale of the graph and the bars, in dBFS.
const LEVEL_RANGE: (f32, f32) = (-36.0, 12.0);
/// The gain reduction scale, from the top of the graph down, in dB.
const GR_RANGE: f32 = 24.0;
/// How fast the bars fall, in dB per second.
const FALL_DB: f32 = 30.0;

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(900.0, 540.0);

pub type Editor = EguiEditor<LimiterEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<LimiterParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::non_resizable()),
        LimiterEditor::new(params, shared),
    )
}

/// The bars, which jump up and fall back slowly. All in dB.
struct View {
    input: [f32; 2],
    output: [f32; 2],
    reduction: [f32; 2],
}

impl Default for View {
    fn default() -> Self {
        Self { input: [f32::NEG_INFINITY; 2], output: [f32::NEG_INFINITY; 2], reduction: [0.0; 2] }
    }
}

pub struct LimiterEditor {
    params: Arc<LimiterParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    /// The opt-in update notice (ADR 0017 at the repository's root).
    updates: Updates,
    view: View,
    /// The preset menu, with the user presets (ADR 0016).
    presets: PresetMenu,
}

fn amp_to_db(amp: f32) -> f32 {
    if amp > 0.0 {
        20.0 * amp.log10()
    } else {
        f32::NEG_INFINITY
    }
}

fn fraction(value: f32, (low, high): (f32, f32)) -> f32 {
    if value.is_finite() {
        ((value - low) / (high - low)).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn lufs_text(lufs: f32) -> String {
    if lufs.is_finite() {
        format!("{lufs:.1} LUFS")
    } else {
        "– LUFS".to_owned()
    }
}

impl NiceEguiApp for LimiterEditor {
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

impl LimiterEditor {
    fn new(params: Arc<LimiterParams>, shared: Arc<Shared>) -> Self {
        Self {
            presets: PresetMenu::new(OpenLimiter::NAME, OpenLimiter::CLAP_ID, &KEPT, params.user_preset.clone()),
            params,
            shared,
            gui: None,
            updates: Updates::new(PRODUCT),
            view: View::default(),
        }
    }

    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        let setter = &gui.param_setter();
        let (params, shared, view, presets) = (&*self.params, &*self.shared, &mut self.view, &mut self.presets);

        ui.ctx().request_repaint();
        let dt = ui.input(|i| i.stable_dt).min(0.1);
        let fall = FALL_DB * dt;
        for ch in 0..2 {
            let input = amp_to_db(shared.recent_input[ch].swap(0.0, Ordering::Relaxed));
            view.input[ch] = input.max(view.input[ch] - fall);
            let output = amp_to_db(shared.recent_output[ch].swap(0.0, Ordering::Relaxed));
            view.output[ch] = output.max(view.output[ch] - fall);
            let gr = -amp_to_db(shared.recent_gain[ch].swap(1.0, Ordering::Relaxed));
            view.reduction[ch] = gr.max(view.reduction[ch] - fall).max(0.0);
        }

        egui::CentralPanel::default().frame(egui::Frame::default().fill(THEME.background).inner_margin(14.0)).show(ui, |ui| {
            header(ui, gui, setter, params, shared, presets, &mut self.updates);
            ui.add_space(8.0);
            let body = ui.available_rect_before_wrap();
            let knobs_h = 104.0;
            let top = Rect::from_min_max(body.min, Pos2::new(body.right(), body.bottom() - knobs_h - 10.0));
            let graph_rect = Rect::from_min_max(top.min, Pos2::new(top.right() - 250.0, top.bottom()));
            let meter_rect = Rect::from_min_max(Pos2::new(graph_rect.right() + 10.0, top.top()), top.max);
            let knob_rect = Rect::from_min_max(Pos2::new(body.left(), body.bottom() - knobs_h), body.max);
            ui.allocate_rect(top, Sense::hover());
            graph(ui, graph_rect, params, shared);
            meters(ui, meter_rect, view, shared, params);
            knobs(ui, setter, knob_rect, params);
        });
    }
}

fn header(
    ui: &mut egui::Ui,
    gui: &GuiContext,
    setter: &ParamSetter,
    params: &LimiterParams,
    shared: &Shared,
    presets: &mut PresetMenu,
    updates: &mut Updates,
) {
    ui.horizontal(|ui| {
        title(ui, &THEME, "OPEN LIMITER");
        ui.add_space(12.0);
        top_bar_presets(ui, gui, params, presets);
        updates.menu(ui);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            toggle(
                ui,
                setter,
                &THEME,
                &params.true_peak,
                "True peak",
                "Also limit the peaks between samples, found by oversampling 4x, so the output \
                 never passes the ceiling in dBTP. Adds half a millisecond of latency.",
                THEME.accent,
            );
            toggle(
                ui,
                setter,
                &THEME,
                &params.auto_release,
                "Auto release",
                "Release quickly after short peaks and slowly after long stretches of limiting. \
                 The Release knob is ignored.",
                THEME.accent,
            );
            let latency = shared.latency_samples.load(Ordering::Relaxed);
            let rate = shared.sample_rate.load(Ordering::Relaxed).max(1.0);
            if latency != u32::MAX {
                ui.label(RichText::new(format!("{:.1} ms latency", latency as f32 * 1000.0 / rate)).color(THEME.label))
                    .on_hover_text(format!("{latency} samples, reported to the host, which delays the other tracks to match"));
            }
        });
    });
}

/// The preset menu (ADR 0016): the user presets and the factory presets (ADR 0012). Shows the
/// name of the preset the settings match, or "Custom".
fn top_bar_presets(ui: &mut egui::Ui, gui: &GuiContext, params: &LimiterParams, presets: &mut PresetMenu) {
    presets.ui(ui, params, gui, &PRESETS);
}

fn graph(ui: &mut egui::Ui, rect: Rect, params: &LimiterParams, shared: &Shared) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.panel);
    let plot = Rect::from_min_max(rect.min + Vec2::new(40.0, 12.0), rect.max - Vec2::new(40.0, 26.0));
    painter.rect_filled(plot, 2.0, THEME.graph);
    let y_for = |db: f32| plot.bottom() - plot.height() * fraction(db, LEVEL_RANGE);

    // The level scale on the left, the gain reduction scale on the right.
    let mut db = LEVEL_RANGE.0;
    while db <= LEVEL_RANGE.1 + 0.01 {
        let y = y_for(db);
        let zero = db.abs() < 0.01;
        painter.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            Stroke::new(1.0_f32, if zero { THEME.text.gamma_multiply(0.35) } else { THEME.grid }),
        );
        painter.text(Pos2::new(plot.left() - 6.0, y), Align2::RIGHT_CENTER, format!("{db:.0}"), FontId::proportional(10.5), THEME.label);
        db += 6.0;
    }
    for gr in [0.0, 6.0, 12.0, 18.0, 24.0] {
        let y = plot.top() + plot.height() * gr / GR_RANGE;
        painter.text(
            Pos2::new(plot.right() + 6.0, y),
            Align2::LEFT_CENTER,
            format!("-{gr:.0}"),
            FontId::proportional(10.5),
            THEME.negative.gamma_multiply(0.8),
        );
    }
    painter.text(Pos2::new(plot.left(), plot.bottom() + 6.0), Align2::LEFT_TOP, "-8 s", FontId::proportional(10.5), THEME.label);
    painter.text(Pos2::new(plot.right(), plot.bottom() + 6.0), Align2::RIGHT_TOP, "now", FontId::proportional(10.5), THEME.label);

    // One column per pixel: the input behind, the output in front, the reduction from the top.
    let history = &shared.history;
    let written = history.written.load(Ordering::Acquire);
    let available = written.min(HISTORY_LEN);
    let columns = plot.width().floor().max(1.0) as usize;
    let mut reduction_line = Vec::with_capacity(columns);
    for col in 0..columns {
        let age_hi = HISTORY_LEN * (columns - col) / columns;
        let age_lo = HISTORY_LEN * (columns - col - 1) / columns;
        let (mut input, mut output, mut gain) = (0.0f32, 0.0f32, 1.0f32);
        let mut any = false;
        for age in age_lo..age_hi.max(age_lo + 1) {
            if age >= available {
                break;
            }
            let slot = (written - 1 - age) % HISTORY_LEN;
            input = input.max(history.input[slot].load(Ordering::Relaxed));
            output = output.max(history.output[slot].load(Ordering::Relaxed));
            gain = gain.min(history.gain[slot].load(Ordering::Relaxed));
            any = true;
        }
        let x = plot.left() + col as f32 + 0.5;
        if !any {
            continue;
        }
        for (level, color) in [(input, INPUT), (output, THEME.accent)] {
            let db = amp_to_db(level);
            if db > LEVEL_RANGE.0 {
                painter.line_segment([Pos2::new(x, plot.bottom()), Pos2::new(x, y_for(db))], Stroke::new(1.0_f32, color));
            }
        }
        let gr = (-amp_to_db(gain)).clamp(0.0, GR_RANGE);
        let y = plot.top() + plot.height() * gr / GR_RANGE;
        if gr > 0.05 {
            painter.line_segment([Pos2::new(x, plot.top()), Pos2::new(x, y)], Stroke::new(1.0_f32, THEME.negative.gamma_multiply(0.25)));
        }
        reduction_line.push(Pos2::new(x, y));
    }
    if reduction_line.len() > 1 {
        painter.add(Shape::line(reduction_line, Stroke::new(1.5_f32, THEME.negative)));
    }

    // The ceiling.
    let ceiling = params.ceiling.value();
    let y = y_for(ceiling);
    painter.add(Shape::dashed_line(&[Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], Stroke::new(1.5_f32, THEME.warn), 6.0, 4.0));
    painter.text(
        Pos2::new(plot.left() + 6.0, y - 3.0),
        Align2::LEFT_BOTTOM,
        format!("Ceiling {ceiling:.1} {}", if params.true_peak.value() { "dBTP" } else { "dB" }),
        FontId::proportional(11.0),
        THEME.warn,
    );
    painter.rect_stroke(plot, CornerRadius::same(2), Stroke::new(1.0_f32, THEME.grid), StrokeKind::Inside);

    // A legend in the bottom left.
    let font = FontId::proportional(11.0);
    let mut x = plot.left() + 8.0;
    let y = plot.bottom() - 12.0;
    for (name, color) in [("input", INPUT), ("output", THEME.accent), ("gain reduction", THEME.negative)] {
        let swatch = Rect::from_center_size(Pos2::new(x + 4.0, y), Vec2::new(8.0, 8.0));
        painter.rect_filled(swatch, 1.0, color);
        let text =
            painter.text(Pos2::new(swatch.right() + 5.0, y), Align2::LEFT_CENTER, name, font.clone(), THEME.text.gamma_multiply(0.8));
        x = text.right() + 14.0;
    }
}

/// A vertical bar on a scale, filled from the bottom (or from the top for gain reduction).
fn bar(painter: &Painter, rect: Rect, amount: f32, color: Color32, from_top: bool) {
    painter.rect_filled(rect, 2.0, THEME.graph);
    if amount > 0.0 {
        let h = rect.height() * amount;
        let filled = if from_top {
            Rect::from_min_size(rect.min, Vec2::new(rect.width(), h))
        } else {
            Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - h), rect.max)
        };
        painter.rect_filled(filled, 2.0, color);
    }
}

fn meters(ui: &mut egui::Ui, rect: Rect, view: &View, shared: &Shared, params: &LimiterParams) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.panel);
    let channels = shared.channels.load(Ordering::Relaxed).clamp(1, 2);
    let ceiling = params.ceiling.value();

    // Three groups of bars: in, gain reduction, out.
    let bars_top = rect.top() + 28.0;
    let bars = Rect::from_min_max(Pos2::new(rect.left() + 34.0, bars_top), Pos2::new(rect.right() - 12.0, rect.top() + 220.0));
    let group_w = bars.width() / 3.0;
    let y_for = |db: f32| bars.bottom() - bars.height() * fraction(db, LEVEL_RANGE);
    for db in [12.0, 6.0, 0.0, -6.0, -12.0, -18.0, -24.0, -30.0, -36.0] {
        painter.text(
            Pos2::new(bars.left() - 6.0, y_for(db)),
            Align2::RIGHT_CENTER,
            format!("{db:.0}"),
            FontId::proportional(10.0),
            THEME.label,
        );
    }
    let groups: [(&str, [f32; 2], bool); 3] = [("IN", view.input, false), ("GR", view.reduction, true), ("OUT", view.output, false)];
    for (g, (name, values, is_gr)) in groups.into_iter().enumerate() {
        let left = bars.left() + group_w * g as f32 + 6.0;
        let w = group_w - 12.0;
        painter.text(
            Pos2::new(left + w / 2.0, rect.top() + 10.0),
            Align2::CENTER_TOP,
            name,
            FontId::proportional(11.0),
            if is_gr { THEME.negative } else { THEME.label },
        );
        let lane_w = (w - 3.0 * (channels - 1) as f32) / channels as f32;
        for (ch, value) in values.into_iter().enumerate().take(channels) {
            let lane = Rect::from_min_size(Pos2::new(left + ch as f32 * (lane_w + 3.0), bars.top()), Vec2::new(lane_w, bars.height()));
            if is_gr {
                bar(&painter, lane, (value / GR_RANGE).clamp(0.0, 1.0), THEME.negative, true);
            } else {
                let color = if value > ceiling + 0.05 {
                    THEME.warn
                } else if g == 2 {
                    THEME.accent
                } else {
                    THEME.level.gamma_multiply(0.8)
                };
                bar(&painter, lane, fraction(value, LEVEL_RANGE), color, false);
            }
        }
        if !is_gr {
            let y = y_for(ceiling);
            painter.line_segment([Pos2::new(left - 2.0, y), Pos2::new(left + w + 2.0, y)], Stroke::new(1.0_f32, THEME.warn));
        }
    }

    // Readings underneath.
    let gr_now = view.reduction[0].max(view.reduction[1]);
    let gr_max = -amp_to_db(shared.min_gain.load(Ordering::Relaxed));
    let tp_max = amp_to_db(shared.max_true_peak.load(Ordering::Relaxed));
    let short_term = shared.short_term.load(Ordering::Relaxed);
    let integrated = shared.integrated.load(Ordering::Relaxed);
    let rows = [
        ("Gain reduction", format!("{:.1} dB", gr_now), THEME.negative),
        ("Max reduction", format!("{:.1} dB", gr_max.max(0.0)), THEME.text),
        (
            "Output true peak",
            if tp_max.is_finite() { format!("{tp_max:.1} dBTP") } else { "–∞ dBTP".to_owned() },
            if tp_max > ceiling + 0.05 { THEME.warn } else { THEME.text },
        ),
        ("Short-term", lufs_text(short_term), THEME.text),
        ("Integrated", lufs_text(integrated), THEME.level),
    ];
    let mut y = bars.bottom() + 14.0;
    for (name, value, color) in rows {
        painter.text(Pos2::new(rect.left() + 12.0, y), Align2::LEFT_CENTER, name, FontId::proportional(12.0), THEME.label);
        painter.text(Pos2::new(rect.right() - 12.0, y), Align2::RIGHT_CENTER, value, FontId::monospace(13.0), color);
        y += 19.0;
    }
    let button = Rect::from_min_size(Pos2::new(rect.right() - 82.0, rect.bottom() - 32.0), Vec2::new(70.0, 24.0));
    if ui
        .put(button, egui::Button::new("Reset"))
        .on_hover_text("Start the loudness, the true peak and the maximum reduction again")
        .clicked()
    {
        shared.reset_requested.store(true, Ordering::Relaxed);
    }
}

fn knobs(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &LimiterParams) {
    panel(ui.painter(), rect, THEME.panel);
    let knob = |param, name, hover| Knob::new(param, name).hover(hover).from_zero();
    let release = knob(&params.release, "RELEASE", "How fast the gain recovers after a peak. Ignored while Auto release is on.");
    let knobs = [
        knob(&params.gain, "GAIN", "Gain before the limiter. Turn it up to make the track louder."),
        knob(&params.ceiling, "CEILING", "The level the output never goes past"),
        knob(
            &params.lookahead,
            "LOOKAHEAD",
            "How early the limiter starts turning down before a peak. Longer is smoother on \
             bass, shorter keeps transients punchier. Sets the latency.",
        ),
        if params.auto_release.value() { release.active(false).value("auto") } else { release },
        knob(
            &params.link,
            "STEREO LINK",
            "100% turns both channels down together, which keeps the stereo image. Lower \
             limits each channel more on its own.",
        ),
    ];
    knob_row(ui, setter, &THEME, rect.with_min_y(rect.top() + 10.0), knobs);
}

#[cfg(test)]
mod tests {
    use super::*;
    use conformance::{sound, Host};
    use look::headless::Headless;

    #[test]
    fn every_control_is_reached_from_the_keyboard() {
        let plugin = crate::OpenLimiter::default();
        let mut editor = LimiterEditor::new(plugin.params.clone(), plugin.shared.clone());
        let mut window = Headless::new(WINDOW_SIZE.width, WINDOW_SIZE.height);
        THEME.apply(window.ctx());
        editor.gui = Some(window.gui());
        window.frame(vec![], |ui| editor.draw(ui));
        window.frame(vec![], |ui| editor.draw(ui));
        window.picture("limiter");
        let names = window.tab_through(|ui| editor.draw(ui));
        for control in ["GAIN: ", "CEILING: ", "LOOKAHEAD: ", "RELEASE: ", "STEREO LINK: ", "True peak", "Auto release", "Reset"] {
            assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
        }
    }

    /// The README's and the website's picture: drums and bass held under the ceiling. Only drawn when
    /// it's asked for, like every picture of a window at work.
    #[test]
    fn the_window_shows_a_loop_under_the_ceiling() {
        if std::env::var_os("LOOK_PICTURES").is_none() {
            return;
        }
        let mut host = Host::<crate::OpenLimiter>::new(crate::OpenLimiter::AUDIO_IO_LAYOUTS[0], 48_000.0);
        let (params, shared) = (host.plugin.params.clone(), host.plugin.shared.clone());
        host.set_plain(&params.gain, 4.0);
        assert!(host.activate());
        let song = |t| [1.0, 0.9].map(|level| level * (sound::drums(t) + 0.6 * sound::bass(t)));
        host.perform(8.0, song);
        let mut editor = LimiterEditor::new(params.clone(), shared.clone());
        let mut window = Headless::new(WINDOW_SIZE.width, WINDOW_SIZE.height);
        THEME.apply(window.ctx());
        editor.gui = Some(window.gui());
        for _ in 0..20 {
            host.perform(1.0 / 60.0, song);
            window.frame(vec![], |ui| editor.draw(ui));
        }
        window.picture("limiter-playing");
    }
}
