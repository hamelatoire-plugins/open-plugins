use crate::expander::{band_gain, mono_lows_gain, resonance_to_q, Listen, MOD_RANGE};
use crate::presets::{KEPT, PRESETS};
use crate::{ExpanderParams, ExpanderPlugin, Shared};
use egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};
use look::{at_right, header, lit_choice, panel, set, title, together, toggle, Knob, Theme, BLUE};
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
const PRODUCT: Product = Product { repo: "open-stereo-expander", name: "OpenStereoExpander", version: env!("CARGO_PKG_VERSION") };

/// How fast the level meters fall, in dB per second.
const METER_FALL_DB: f32 = 24.0;
/// The bottom of the level meters.
const METER_FLOOR_DB: f32 = -60.0;
const METERS_WIDTH: f32 = 330.0;
/// The band graph's frequency range, in hertz, and its level range, in dB.
const GRAPH_MIN_HZ: f32 = 20.0;
const GRAPH_MAX_HZ: f32 = 20_000.0;
const GRAPH_TOP_DB: f32 = 12.0;
const GRAPH_BOTTOM_DB: f32 = -36.0;

/// What the display remembers between frames.
struct State {
    /// In L, In R, Out L and Out R in dB, falling at `METER_FALL_DB`.
    meters_db: [f32; 4],
    max_db: [f32; 4],
    width_in: f32,
    width_out: f32,
}

impl Default for State {
    fn default() -> Self {
        Self { meters_db: [METER_FLOOR_DB; 4], max_db: [f32::NEG_INFINITY; 4], width_in: 0.0, width_out: 0.0 }
    }
}

impl State {
    fn update(&mut self, shared: &Shared, dt: f32) {
        let peaks = [&shared.peaks_in[0], &shared.peaks_in[1], &shared.peaks_out[0], &shared.peaks_out[1]];
        for (i, peak) in peaks.into_iter().enumerate() {
            let gain = peak.swap(0.0, Ordering::Relaxed);
            let db = util::gain_to_db(gain).max(METER_FLOOR_DB);
            self.meters_db[i] = db.max(self.meters_db[i] - METER_FALL_DB * dt);
            if gain > 0.0 {
                self.max_db[i] = self.max_db[i].max(util::gain_to_db(gain));
            }
        }
        let smooth = 1.0 - (-dt * 8.0).exp();
        self.width_in += (shared.width_in.load(Ordering::Relaxed).min(4.0) - self.width_in) * smooth;
        self.width_out += (shared.width_out.load(Ordering::Relaxed).min(4.0) - self.width_out) * smooth;
    }
}

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(900.0, 540.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(760.0, 460.0);

pub type Editor = EguiEditor<ExpanderEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<ExpanderParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        ExpanderEditor::new(params, shared),
    )
}

pub struct ExpanderEditor {
    params: Arc<ExpanderParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    /// The opt-in update notice (ADR 0017 at the repository's root).
    updates: Updates,
    state: State,
    /// The preset menu, with the user presets (ADR 0016).
    presets: PresetMenu,
}

impl NiceEguiApp for ExpanderEditor {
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

impl ExpanderEditor {
    fn new(params: Arc<ExpanderParams>, shared: Arc<Shared>) -> Self {
        Self {
            presets: PresetMenu::new(ExpanderPlugin::NAME, ExpanderPlugin::CLAP_ID, &KEPT, params.user_preset.clone()),
            params,
            shared,
            gui: None,
            updates: Updates::new(PRODUCT),
            state: State::default(),
        }
    }

    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        let setter = &gui.param_setter();
        let (params, shared, state, presets) = (&*self.params, &*self.shared, &mut self.state, &mut self.presets);

        ui.ctx().request_repaint();
        let dt = ui.input(|i| i.stable_dt).min(0.1);
        state.update(shared, dt);

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                top_bar(ui, gui, setter, params, state, presets, &mut self.updates);
                ui.add_space(6.0);
                knobs(ui, setter, params);
                ui.add_space(8.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let meters_rect = Rect::from_min_max(Pos2::new(full.right() - METERS_WIDTH, full.top()), full.max);
                let graph_rect = Rect::from_min_max(full.min, Pos2::new(meters_rect.left() - 10.0, full.bottom()));
                band_graph(ui, setter, graph_rect, params);
                meters(ui, meters_rect, state);
            });
        });
    }
}

fn top_bar(
    ui: &mut egui::Ui,
    gui: &GuiContext,
    setter: &ParamSetter,
    params: &ExpanderParams,
    state: &mut State,
    presets: &mut PresetMenu,
    updates: &mut Updates,
) {
    header(ui, |ui| {
        title(ui, &THEME, "OPEN STEREO EXPANDER");
        ui.add_space(16.0);
        together(ui, "preset", |ui| {
            ui.label(RichText::new("PRESET").color(THEME.label));
            presets.ui(ui, params, gui, &PRESETS);
            updates.menu(ui);
        });
        ui.add_space(4.0);
        if ui.button("⟲ Reset").on_hover_text("Clears the highest levels").clicked() {
            state.max_db = [f32::NEG_INFINITY; 4];
        }

        at_right(ui, |ui| {
            let listen = params.listen.value();
            // Right to left, so add them in reverse.
            for option in [Listen::Side, Listen::Mono, Listen::Stereo] {
                let name = Listen::variants()[option.to_index()];
                let selected = listen == option;
                let color = if option == Listen::Stereo { THEME.accent } else { THEME.warn };
                let hover = match option {
                    Listen::Stereo => "Plays the widened signal",
                    Listen::Mono => "Plays the mono fold-down, to check it's unchanged",
                    Listen::Side => "Plays the side alone, to hear what was added",
                };
                if lit_choice(ui, &THEME, color, selected, name, hover).clicked() {
                    set(setter, &params.listen, option);
                }
            }
            ui.label(RichText::new("Listen").color(THEME.label));
        });
    });
}

fn knobs(ui: &mut egui::Ui, setter: &ParamSetter, params: &ExpanderParams) {
    let row_height = 62.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), row_height * 2.0), Sense::hover());
    panel(ui.painter(), rect, THEME.panel);
    let rows = [
        [(&params.depth, "DEPTH"), (&params.high_pass, "HIGH PASS"), (&params.low_pass, "LOW PASS"), (&params.resonance, "RESONANCE")],
        [(&params.delay, "DELAY"), (&params.delay_depth, "DELAY DEPTH"), (&params.width, "WIDTH"), (&params.output, "OUTPUT")],
    ];
    let cell = rect.width() / 5.0;
    for (row, knobs) in rows.into_iter().enumerate() {
        for (i, (param, label)) in knobs.into_iter().enumerate() {
            let area = Rect::from_min_size(
                Pos2::new(rect.left() + cell * i as f32 + 10.0, rect.top() + row_height * row as f32 + 7.0),
                Vec2::new(cell - 20.0, 48.0),
            );
            Knob::new(param, label).beside().show(ui, setter, &THEME, area);
        }
    }

    // The last column takes the lows out of the side, whichever knobs put them there.
    let left = rect.left() + cell * 4.0;
    ui.painter()
        .line_segment([Pos2::new(left, rect.top() + 10.0), Pos2::new(left, rect.bottom() - 10.0)], Stroke::new(1.0_f32, THEME.grid));
    let switch = Rect::from_min_size(Pos2::new(left + 10.0, rect.top() + 20.0), Vec2::new(cell - 20.0, 22.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(switch));
    let hover = "Makes the lows mono, for a sound that is already stereo. The mono fold-down stays the same. Lows that are out of phase between left and right disappear";
    toggle(&mut child, setter, &THEME, &params.mono_lows, "MONO LOWS", hover, THEME.accent);
    let area = Rect::from_min_size(Pos2::new(left + 10.0, rect.top() + row_height + 7.0), Vec2::new(cell - 20.0, 48.0));
    let hover = "The frequency the lows are mono below. The side fades out under it, by 14 dB an octave down";
    Knob::new(&params.mono_lows_freq, "BELOW").hover(hover).beside().active(params.mono_lows.value()).show(ui, setter, &THEME, area);
}

/// The band the new side is built from, and its level, over frequency. Drag the edges to move
/// the high and low pass, and drag between them to change the depth.
fn band_graph(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &ExpanderParams) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.panel);
    painter.text(Pos2::new(rect.left() + 12.0, rect.top() + 10.0), Align2::LEFT_TOP, "Added side", FontId::proportional(15.0), THEME.text);
    let plot = Rect::from_min_max(Pos2::new(rect.left() + 44.0, rect.top() + 34.0), Pos2::new(rect.right() - 14.0, rect.bottom() - 30.0));
    painter.rect_filled(plot, 4.0, THEME.graph);

    let span = (GRAPH_MAX_HZ / GRAPH_MIN_HZ).ln();
    let x_for = |hz: f32| plot.left() + (hz / GRAPH_MIN_HZ).ln() / span * plot.width();
    let hz_at = |x: f32| GRAPH_MIN_HZ * ((x - plot.left()) / plot.width() * span).exp();
    let y_for = |db: f32| plot.top() + (GRAPH_TOP_DB - db) / (GRAPH_TOP_DB - GRAPH_BOTTOM_DB) * plot.height();
    let grid = Stroke::new(1.0_f32, THEME.grid);
    let small = |pos: Pos2, align: Align2, text: &str| {
        painter.text(pos, align, text, FontId::proportional(11.0), THEME.label);
    };

    for hz in [50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10_000.0] {
        let x = x_for(hz);
        painter.line_segment([Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())], grid);
        let text = if hz >= 1000.0 { format!("{}k", hz / 1000.0) } else { format!("{hz}") };
        small(Pos2::new(x, plot.bottom() + 4.0), Align2::CENTER_TOP, &text);
    }
    for db in [12.0, 0.0, -12.0, -24.0, -36.0] {
        let y = y_for(db);
        painter.line_segment([Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], grid);
        let text = if db > 0.0 { format!("+{db}") } else { format!("{db}") };
        small(Pos2::new(plot.left() - 6.0, y), Align2::RIGHT_CENTER, &text);
    }

    let high_pass = params.high_pass.value();
    let low_pass = params.low_pass.value();
    let q = resonance_to_q(params.resonance.value());
    let depth = params.depth.value();

    // Where the lows are mono, whichever side they came from.
    let mono_hz = params.mono_lows.value().then(|| params.mono_lows_freq.value());
    if let Some(hz) = mono_hz {
        let lows = Rect::from_min_max(plot.min, Pos2::new(x_for(hz), plot.bottom()));
        painter.rect_filled(lows, 4.0, THEME.accent.gamma_multiply(0.14));
        painter.line_segment([lows.right_top(), lows.right_bottom()], Stroke::new(1.0_f32, THEME.accent));
        small(lows.left_top() + Vec2::new(6.0, 5.0), Align2::LEFT_TOP, "mono");
    }

    // The new side's level: the band's gain times the depth, relative to the mid.
    let steps = (plot.width() as usize).max(2);
    let curve: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let x = plot.left() + plot.width() * i as f32 / steps as f32;
            let hz = hz_at(x);
            let left = mono_hz.map_or(1.0, |mono_hz| mono_lows_gain(hz, mono_hz));
            let db = util::gain_to_db(depth * band_gain(hz, high_pass, low_pass, q) * left);
            Pos2::new(x, y_for(db.clamp(GRAPH_BOTTOM_DB - 6.0, GRAPH_TOP_DB)).min(plot.bottom()))
        })
        .collect();
    let fill: Vec<Shape> = curve
        .windows(2)
        .map(|w| {
            Shape::convex_polygon(
                vec![w[0], w[1], Pos2::new(w[1].x, plot.bottom()), Pos2::new(w[0].x, plot.bottom())],
                THEME.accent.gamma_multiply(0.18),
                Stroke::NONE,
            )
        })
        .collect();
    painter.extend(fill);
    painter.add(Shape::line(curve, Stroke::new(2.0_f32, THEME.accent)));

    // The edges: a handle at each cutoff, dragged sideways.
    for (param, hz, name) in [(&params.high_pass, high_pass, "HP"), (&params.low_pass, low_pass, "LP")] {
        let x = x_for(hz);
        let handle = Rect::from_center_size(Pos2::new(x, plot.center().y), Vec2::new(14.0, plot.height()));
        let response = ui.interact(handle, ui.scope_id().with(("edge", name)), Sense::click_and_drag());
        if response.drag_started() {
            setter.begin_set_parameter(param);
        }
        if response.dragged() {
            if let Some(pointer) = response.interact_pointer_pos() {
                let hz = hz_at(pointer.x.clamp(plot.left(), plot.right()));
                setter.set_parameter_normalized(param, param.preview_normalized(hz));
            }
        }
        if response.drag_stopped() {
            setter.end_set_parameter(param);
        }
        if response.double_clicked() {
            set(setter, param, param.default_plain_value());
        }
        let active = response.hovered() || response.dragged();
        if active {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        let color = if active { Color32::WHITE } else { THEME.text.gamma_multiply(0.7) };
        painter
            .line_segment([Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())], Stroke::new(if active { 2.0_f32 } else { 1.0 }, color));
        painter.circle_filled(Pos2::new(x, plot.top() + 10.0), 5.0, color);
        painter.text(
            Pos2::new(x + if name == "HP" { 8.0 } else { -8.0 }, plot.top() + 10.0),
            if name == "HP" { Align2::LEFT_CENTER } else { Align2::RIGHT_CENTER },
            name,
            FontId::proportional(12.0),
            color,
        );
    }

    // Between the edges, a vertical drag sets the depth.
    let (left, right) = (x_for(high_pass) + 8.0, x_for(low_pass) - 8.0);
    if right > left {
        let body = Rect::from_min_max(Pos2::new(left, plot.top()), Pos2::new(right, plot.bottom()));
        let id = ui.scope_id().with("depth-drag");
        let response = ui.interact(body, id, Sense::click_and_drag());
        let param = &params.depth;
        if response.drag_started() {
            setter.begin_set_parameter(param);
        } else if response.dragged() {
            let delta = -response.drag_delta().y / plot.height();
            let value = ui.data_mut(|d| {
                let value = d.get_temp_mut_or(id, param.unmodulated_normalized_value());
                *value = (*value + delta).clamp(0.0, 1.0);
                *value
            });
            setter.set_parameter_normalized(param, value);
        }
        if response.drag_stopped() {
            setter.end_set_parameter(param);
            ui.data_mut(|d| d.remove::<f32>(id));
        }
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
        }
    }

    let delay = params.delay.value();
    let sweep = params.delay_depth.value() * MOD_RANGE * 100.0;
    let delay_text = if sweep > 0.05 { format!("Delay {delay:.1} ms ± {sweep:.0}%") } else { format!("Delay {delay:.1} ms") };
    painter.text(Pos2::new(rect.right() - 14.0, rect.top() + 10.0), Align2::RIGHT_TOP, delay_text, FontId::proportional(13.0), THEME.label);
}

/// Peak meters for the input's and the output's L and R, and the width before and after.
fn meters(ui: &mut egui::Ui, rect: Rect, state: &mut State) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.panel);
    let inner = rect.shrink(12.0);
    let top = inner.top() + 44.0;
    let bottom = inner.bottom() - 30.0;
    let y_for = |db: f32| top + (db / METER_FLOOR_DB).clamp(0.0, 1.0) * (bottom - top);

    // The dB scale on the left.
    let scale_x = inner.left() + 22.0;
    for db in (0..=60).step_by(6) {
        let text = if db == 0 { "0".to_owned() } else { format!("-{db}") };
        painter.text(Pos2::new(scale_x, y_for(-(db as f32))), Align2::RIGHT_CENTER, text, FontId::proportional(11.0), THEME.label);
    }

    let bar_width = 26.0;
    let gap = 6.0;
    let group_gap = 16.0;
    let mut x = scale_x + 8.0;
    for (group, name) in ["In", "Out"].into_iter().enumerate() {
        let group_left = x;
        for side in 0..2 {
            let i = group * 2 + side;
            let bar = Rect::from_min_max(Pos2::new(x, top), Pos2::new(x + bar_width, bottom));
            painter.text(
                Pos2::new(bar.center().x, top - 4.0),
                Align2::CENTER_BOTTOM,
                ["L", "R"][side],
                FontId::proportional(12.0),
                THEME.label,
            );
            painter.rect_filled(bar, 2.0, THEME.graph);
            let db = state.meters_db[i];
            let color = if db > -0.1 {
                THEME.clip
            } else if group == 0 {
                THEME.level
            } else {
                THEME.accent
            };
            painter.rect_filled(Rect::from_min_max(Pos2::new(bar.left(), y_for(db)), bar.max), 2.0, color.gamma_multiply(0.9));

            // The highest level so far, as a line and a number. Click the number to reset it.
            let max = state.max_db[i];
            if max.is_finite() {
                let y = y_for(max.min(0.0));
                painter.line_segment(
                    [Pos2::new(bar.left(), y), Pos2::new(bar.right(), y)],
                    Stroke::new(1.5_f32, if max > -0.1 { THEME.clip } else { THEME.text }),
                );
            }
            let max_rect = Rect::from_center_size(Pos2::new(bar.center().x, inner.bottom() - 10.0), Vec2::new(bar_width + gap, 20.0));
            let response = ui.interact(max_rect, ui.scope_id().with(("max", i)), Sense::click());
            painter.text(
                max_rect.center(),
                Align2::CENTER_CENTER,
                if max.is_finite() { format!("{max:.1}") } else { "-inf".to_owned() },
                FontId::monospace(11.0),
                if max > -0.1 { THEME.clip } else { THEME.text },
            );
            if response.on_hover_text("Highest level so far. Click to reset.").clicked() {
                state.max_db[i] = f32::NEG_INFINITY;
            }
            x += bar_width + gap;
        }
        painter.text(
            Pos2::new((group_left + x - gap) / 2.0, inner.top()),
            Align2::CENTER_TOP,
            name,
            FontId::proportional(15.0),
            THEME.text,
        );
        x += group_gap - gap;
    }

    // Width: side energy over mid energy, from mono through 100% to more side than mid.
    let width_area = Rect::from_min_max(Pos2::new(inner.right() - 62.0, top), Pos2::new(inner.right(), bottom));
    painter.text(Pos2::new(width_area.center().x, inner.top()), Align2::CENTER_TOP, "Width", FontId::proportional(15.0), THEME.text);
    let y_width = |w: f32| bottom - (w / 2.0).clamp(0.0, 1.0) * (bottom - top);
    let half = (width_area.width() - gap) / 2.0;
    for (i, (name, width)) in [("In", state.width_in), ("Out", state.width_out)].into_iter().enumerate() {
        let left = width_area.left() + i as f32 * (half + gap);
        let bar = Rect::from_min_max(Pos2::new(left, top), Pos2::new(left + half, bottom));
        painter.text(Pos2::new(bar.center().x, top - 4.0), Align2::CENTER_BOTTOM, name, FontId::proportional(12.0), THEME.label);
        painter.rect_filled(bar, 2.0, THEME.graph);
        let width = width.max(0.0);
        let color = if width > 1.0 {
            THEME.clip
        } else if i == 0 {
            THEME.level
        } else {
            THEME.accent
        };
        painter.rect_filled(Rect::from_min_max(Pos2::new(bar.left(), y_width(width)), bar.max), 2.0, color.gamma_multiply(0.85));
        painter.text(
            Pos2::new(bar.center().x, inner.bottom() - 10.0),
            Align2::CENTER_CENTER,
            format!("{:.0}%", width * 100.0),
            FontId::monospace(11.0),
            if width > 1.0 { THEME.clip } else { THEME.text },
        );
    }
    for (w, label) in [(2.0, "200%"), (1.0, "100%"), (0.5, "50%"), (0.0, "mono")] {
        let y = y_width(w);
        painter.line_segment(
            [Pos2::new(width_area.left(), y), Pos2::new(width_area.right(), y)],
            Stroke::new(1.0_f32, Color32::from_white_alpha(40)),
        );
        painter.text(Pos2::new(width_area.left() - 6.0, y), Align2::RIGHT_CENTER, label, FontId::proportional(11.0), THEME.label);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use look::headless::Headless;

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, picture) in [(MIN_SIZE, "stereo-expander-smallest"), (WINDOW_SIZE, "stereo-expander")] {
            let plugin = crate::ExpanderPlugin::default();
            let (params, shared) = (plugin.params.clone(), plugin.shared.clone());
            let mut editor = ExpanderEditor::new(params.clone(), shared.clone());
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            editor.gui = Some(window.gui());
            window.frame(vec![], |ui| editor.draw(ui));
            // A mono sound that comes out wide.
            for (peak, db) in shared.peaks_in.iter().chain(&shared.peaks_out).zip([-5.0, -5.0, -7.4, -2.5]) {
                peak.store(util::db_to_gain(db), Ordering::Relaxed);
            }
            shared.width_out.store(0.22, Ordering::Relaxed);
            for _ in 0..60 {
                window.frame(vec![], |ui| editor.draw(ui));
            }
            window.picture(picture);
            assert!(window.crowded().is_empty(), "{picture}: {}", window.crowded().join(", "));
            // SAFETY: the parameters outlive the call, and nothing else reads them meanwhile.
            unsafe { params.mono_lows.as_ptr()._internal_set_normalized_value(1.0) };
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(&format!("{picture}-mono-lows"));
            assert!(window.crowded().is_empty(), "{picture}: {}", window.crowded().join(", "));
            let names = window.tab_through(|ui| editor.draw(ui));
            for control in [
                "DEPTH: ",
                "HIGH PASS: ",
                "LOW PASS: ",
                "RESONANCE: ",
                "DELAY: ",
                "DELAY DEPTH: ",
                "WIDTH: ",
                "OUTPUT: ",
                "MONO LOWS",
                "BELOW: ",
            ] {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }
}
