use crate::presets::{KEPT, PRESETS};
use crate::utility::{ChannelMode, PanLaw};
use crate::{Shared, UtilityParams, UtilityPlugin};
use egui::{self, Align2, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use look::{choices, level_bar, panel, section, title, toggle, Knob, Theme, BLUE};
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
const PRODUCT: Product = Product { repo: "open-utility", name: "OpenUtility", version: env!("CARGO_PKG_VERSION") };

/// How fast the level meter falls, in dB per second.
const METER_FALL_DB: f32 = 24.0;
/// The bottom of the level meter.
const METER_FLOOR_DB: f32 = -60.0;
const METER_WIDTH: f32 = 110.0;

/// What the display remembers between frames.
struct State {
    /// Out L and Out R in dB, falling at `METER_FALL_DB`.
    meters_db: [f32; 2],
    max_db: [f32; 2],
}

impl Default for State {
    fn default() -> Self {
        Self { meters_db: [METER_FLOOR_DB; 2], max_db: [f32::NEG_INFINITY; 2] }
    }
}

impl State {
    fn update(&mut self, shared: &Shared, dt: f32) {
        for (i, peak) in shared.peaks.iter().enumerate() {
            let gain = peak.swap(0.0, Ordering::Relaxed);
            let db = util::gain_to_db(gain).max(METER_FLOOR_DB);
            self.meters_db[i] = db.max(self.meters_db[i] - METER_FALL_DB * dt);
            if gain > 0.0 {
                self.max_db[i] = self.max_db[i].max(util::gain_to_db(gain));
            }
        }
    }
}

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(720.0, 400.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(680.0, 380.0);

pub type Editor = EguiEditor<UtilityEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<UtilityParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        UtilityEditor {
            presets: PresetMenu::new(UtilityPlugin::NAME, UtilityPlugin::CLAP_ID, &KEPT, params.user_preset.clone()),
            params,
            shared,
            gui: None,
            updates: Updates::new(PRODUCT),
            state: State::default(),
        },
    )
}

pub struct UtilityEditor {
    params: Arc<UtilityParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    /// The opt-in update notice (ADR 0017 at the repository's root).
    updates: Updates,
    state: State,
    presets: PresetMenu,
}

impl NiceEguiApp for UtilityEditor {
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

impl UtilityEditor {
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
                top_bar(ui, gui, setter, params, presets, &mut self.updates);
                ui.add_space(8.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let meter_rect = Rect::from_min_max(Pos2::new(full.right() - METER_WIDTH, full.top()), full.max);
                let controls = Rect::from_min_max(full.min, Pos2::new(meter_rect.left() - 10.0, full.bottom()));
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(controls));
                controls_panel(&mut child, setter, params);
                meter(ui, meter_rect, state);
            });
        });
    }
}

fn top_bar(
    ui: &mut egui::Ui,
    gui: &GuiContext,
    setter: &ParamSetter,
    params: &UtilityParams,
    presets: &mut PresetMenu,
    updates: &mut Updates,
) {
    ui.horizontal(|ui| {
        title(ui, &THEME, "OPEN UTILITY");
        ui.add_space(20.0);
        presets.ui(ui, params, gui, &PRESETS);
        updates.menu(ui);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            toggle(ui, setter, &THEME, &params.mute, "Mute", "Silences the output", THEME.clip);
        });
    });
}

fn controls_panel(ui: &mut egui::Ui, setter: &ParamSetter, params: &UtilityParams) {
    let rect = ui.max_rect();
    panel(ui.painter(), rect, THEME.panel);

    // The four knobs across the top.
    let knob_row = Rect::from_min_size(rect.min + Vec2::new(0.0, 8.0), Vec2::new(rect.width(), 52.0));
    let cell = knob_row.width() / 4.0;
    let bass_active = params.bass_mono.value();
    let split = params.split_pan.value();
    // Each knob's arc lights from its neutral value: 0 dB, centre, 100% and the bottom.
    let knobs: [(&FloatParam, &str, f32, bool); 4] = [
        (&params.gain, "GAIN", 0.0, true),
        (&params.pan, "PAN", 0.0, !split),
        (&params.width, "WIDTH", 1.0, !params.mono.value()),
        (&params.bass_mono_freq, "BASS MONO", crate::utility::BASS_MONO_MIN_HZ, bass_active),
    ];
    for (i, (param, label, neutral, active)) in knobs.into_iter().enumerate() {
        let area = Rect::from_min_size(Pos2::new(knob_row.left() + cell * i as f32 + 10.0, knob_row.top()), Vec2::new(cell - 14.0, 48.0));
        Knob::new(param, label).origin(neutral).active(active).beside().show(ui, setter, &THEME, area);
    }

    let below =
        Rect::from_min_max(Pos2::new(rect.left() + 14.0, knob_row.bottom() + 16.0), Pos2::new(rect.right() - 14.0, rect.bottom() - 10.0));
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(below));
    ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);

    // The split pan's knobs stand under the last two of the row above, beside the pan law they follow.
    for (i, (param, label, neutral)) in [(&params.pan_left, "PAN L", -1.0), (&params.pan_right, "PAN R", 1.0)].into_iter().enumerate() {
        let left = knob_row.left() + cell * (i + 2) as f32 + 10.0;
        let area = Rect::from_min_size(Pos2::new(left, below.top()), Vec2::new(cell - 14.0, 48.0));
        Knob::new(param, label).origin(neutral).active(split).beside().show(&mut ui, setter, &THEME, area);
    }
    section(&mut ui, &THEME, "PAN LAW (level at the centre)");
    ui.horizontal(|ui| {
        choices(
            ui,
            setter,
            &params.pan_law,
            &[
                (PanLaw::Balance, "Balance: the centre is untouched, panning turns the other side down"),
                (PanLaw::ConstantPower, "Constant power: the loudness stays the same across the field"),
                (PanLaw::Compromise, "Halfway between constant power and linear"),
                (PanLaw::Linear, "Linear: L + R stays the same"),
            ],
        );
        // Apart from the laws, so it doesn't read as one of them.
        ui.add_space(8.0);
        toggle(ui, setter, &THEME, &params.split_pan, "Split", "Pans the left and right channels apart, instead of together", THEME.accent);
    });
    ui.add_space(6.0);

    section(&mut ui, &THEME, "CHANNELS");
    ui.horizontal(|ui| {
        choices(
            ui,
            setter,
            &params.channel_mode,
            &[
                (ChannelMode::Stereo, "Both channels as they are"),
                (ChannelMode::Left, "The left channel on both sides"),
                (ChannelMode::Right, "The right channel on both sides"),
                (ChannelMode::Mid, "The mid, (L + R) / 2, on both sides"),
                (ChannelMode::Side, "The side, (L - R) / 2, on both sides"),
            ],
        );
    });
    ui.add_space(6.0);

    section(&mut ui, &THEME, "PHASE AND ROUTING");
    ui.horizontal(|ui| {
        toggle(ui, setter, &THEME, &params.invert_left, "Ø L", "Inverts the left channel's polarity", THEME.warn);
        toggle(ui, setter, &THEME, &params.invert_right, "Ø R", "Inverts the right channel's polarity", THEME.warn);
        toggle(ui, setter, &THEME, &params.swap, "Swap L/R", "Exchanges the left and right channels", THEME.warn);
        toggle(ui, setter, &THEME, &params.dc_filter, "DC Filter", "Removes a DC offset (5 Hz high pass)", THEME.accent);
    });
    ui.add_space(6.0);

    section(&mut ui, &THEME, "MONO");
    ui.horizontal(|ui| {
        toggle(ui, setter, &THEME, &params.mono, "Mono", "Sums the output to mono", THEME.warn);
        toggle(ui, setter, &THEME, &params.bass_mono, "Bass Mono", "Makes everything below the Bass Mono frequency mono", THEME.accent);
    });
}

/// The output's peak meter for L and R, with the highest level so far below each bar.
fn meter(ui: &mut egui::Ui, rect: Rect, state: &mut State) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.panel);
    let inner = rect.shrink(10.0);
    painter.text(Pos2::new(inner.center().x, inner.top()), Align2::CENTER_TOP, "Output", FontId::proportional(14.0), THEME.text);
    let top = inner.top() + 40.0;
    let bottom = inner.bottom() - 28.0;
    let y_for = |db: f32| top + (db / METER_FLOOR_DB).clamp(0.0, 1.0) * (bottom - top);

    let scale_x = inner.left() + 22.0;
    for db in (0..=60).step_by(12) {
        let text = if db == 0 { "0".to_owned() } else { format!("-{db}") };
        painter.text(Pos2::new(scale_x, y_for(-(db as f32))), Align2::RIGHT_CENTER, text, FontId::proportional(11.0), THEME.label);
    }

    let gap = 6.0;
    let bar_width = ((inner.right() - scale_x - 6.0) - gap) / 2.0;
    let mut x = scale_x + 6.0;
    for side in 0..2 {
        let bar = Rect::from_min_max(Pos2::new(x, top), Pos2::new(x + bar_width, bottom));
        painter.text(
            Pos2::new(bar.center().x, top - 4.0),
            Align2::CENTER_BOTTOM,
            ["L", "R"][side],
            FontId::proportional(12.0),
            THEME.label,
        );
        level_bar(&painter, &THEME, bar, METER_FLOOR_DB..=0.0, state.meters_db[side]);

        let max = state.max_db[side];
        if max.is_finite() {
            let y = y_for(max.min(0.0));
            painter.line_segment(
                [Pos2::new(bar.left(), y), Pos2::new(bar.right(), y)],
                Stroke::new(1.5_f32, if max > -0.1 { THEME.clip } else { THEME.text }),
            );
        }
        let max_rect = Rect::from_center_size(Pos2::new(bar.center().x, inner.bottom() - 8.0), Vec2::new(bar_width + gap, 18.0));
        let response = ui.interact(max_rect, ui.scope_id().with(("max", side)), Sense::click());
        painter.text(
            max_rect.center(),
            Align2::CENTER_CENTER,
            if max.is_finite() { format!("{max:.1}") } else { "-inf".to_owned() },
            FontId::monospace(11.0),
            if max > -0.1 { THEME.clip } else { THEME.text },
        );
        if response.on_hover_text("Highest level so far. Click to reset.").clicked() {
            state.max_db[side] = f32::NEG_INFINITY;
        }
        x += bar_width + gap;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use conformance::{sound, Host};
    use look::headless::Headless;

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, picture) in [(MIN_SIZE, "utility-smallest"), (WINDOW_SIZE, "utility")] {
            let params = Arc::new(UtilityParams::default());
            let shared = Arc::new(Shared { peaks: [0.4, 0.6].map(AtomicF32::new) });
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            let mut editor = UtilityEditor {
                presets: PresetMenu::with_store(None, &KEPT, params.user_preset.clone()),
                params,
                shared,
                gui: Some(window.gui()),
                updates: Updates::new(PRODUCT),
                state: State::default(),
            };
            window.frame(vec![], |ui| editor.draw(ui));
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            for control in
                ["GAIN: ", "PAN: ", "PAN L: ", "PAN R: ", "Split", "WIDTH: ", "BASS MONO: ", "Mute", "0 dB", "Stereo", "Swap L/R", "Mono"]
            {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }

    /// The README's and the website's picture: a loop panned a little left and widened.
    #[test]
    fn the_window_shows_a_loop() {
        if std::env::var_os("LOOK_PICTURES").is_none() {
            return;
        }
        let mut host = Host::<crate::UtilityPlugin>::new(crate::UtilityPlugin::AUDIO_IO_LAYOUTS[0], 48_000.0);
        let (params, shared) = (host.plugin.params.clone(), host.plugin.shared.clone());
        host.set_plain(&params.gain, -3.5);
        host.set_plain(&params.pan, -0.2);
        host.set_plain(&params.width, 1.35);
        host.set_plain(&params.pan_law, PanLaw::ConstantPower);
        host.set_plain(&params.bass_mono, true);
        host.set_plain(&params.bass_mono_freq, 120.0);
        host.set_plain(&params.dc_filter, true);
        assert!(host.activate());
        let song = |t| [1.0, 0.9].map(|level| 0.4 * level * (sound::drums(t) + sound::bass(t)));
        host.perform(2.0, song);
        let mut window = Headless::new(WINDOW_SIZE.width, WINDOW_SIZE.height);
        THEME.apply(window.ctx());
        let mut editor = UtilityEditor {
            presets: PresetMenu::new(crate::UtilityPlugin::NAME, crate::UtilityPlugin::CLAP_ID, &KEPT, params.user_preset.clone()),
            params,
            shared,
            gui: Some(window.gui()),
            updates: Updates::new(PRODUCT),
            state: State::default(),
        };
        for _ in 0..20 {
            host.perform(1.0 / 60.0, song);
            window.frame(vec![], |ui| editor.draw(ui));
        }
        window.picture("utility-playing");
    }
}
