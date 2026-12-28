//! The window: the tone curve and the clipper's curve, drawn from the functions the sound goes
//! through, over the knobs in the order the signal meets them.

use crate::presets::{KEPT, PRESETS};
use crate::{BassDiPreamp, LowCut, PreampParams, Shared, Voicing};
use di_preamp::{Settings, MAX_CHANNELS};
use egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};
use look::{at_right, choice, header, in_out_meters, panel, panel_title, section, set, title, together, toggle, Knob, Theme};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use user_presets::PresetMenu;

/// The family's look, in the green of the pedalboard's DI preamp (ADR 0018 at the root).
const THEME: Theme = Theme::new(Color32::from_rgb(176, 196, 92));

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(900.0, 520.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(820.0, 460.0);

const METER_MIN: f32 = -60.0;
const METER_MAX: f32 = 6.0;
const FALL_DB_PER_SECOND: f32 = 30.0;
/// The tone graph's range, in Hz, and in dB either side of flat.
const GRAPH_HZ: (f32, f32) = (30.0, 12_000.0);
const GRAPH_DB: f32 = 18.0;
/// The clipper graph's range, as gains. The clipper stays inside ±1.3.
const CLIP_IN: f32 = 1.0;
const CLIP_OUT: f32 = 1.4;

pub type Editor = EguiEditor<PreampEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<PreampParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        PreampEditor::new(params, shared),
    )
}

pub struct PreampEditor {
    params: Arc<PreampParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    presets: PresetMenu,
    /// The meters as drawn, in dB: they jump up to a new peak and fall back slowly.
    input_db: [f32; MAX_CHANNELS],
    output_db: [f32; MAX_CHANNELS],
}

impl NiceEguiApp for PreampEditor {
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

impl PreampEditor {
    fn new(params: Arc<PreampParams>, shared: Arc<Shared>) -> Self {
        Self {
            presets: PresetMenu::new(BassDiPreamp::NAME, BassDiPreamp::CLAP_ID, &KEPT, params.user_preset.clone()),
            params,
            shared,
            gui: None,
            input_db: [METER_MIN; MAX_CHANNELS],
            output_db: [METER_MIN; MAX_CHANNELS],
        }
    }

    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        let setter = &gui.param_setter();
        let (params, shared, presets) = (&*self.params, &*self.shared, &mut self.presets);

        // The meters move all the time, so draw every frame.
        ui.ctx().request_repaint();
        let fall = FALL_DB_PER_SECOND * ui.input(|i| i.stable_dt).min(0.1);
        for (shown, peaks) in [(&mut self.input_db, &shared.input_peak), (&mut self.output_db, &shared.output_peak)] {
            for (db, peak) in shown.iter_mut().zip(peaks) {
                *db = (*db - fall).max(util::gain_to_db(peak.swap(0.0, Ordering::Relaxed))).max(METER_MIN);
            }
        }
        let channels = shared.channels.load(Ordering::Relaxed).clamp(1, MAX_CHANNELS);
        let (input, output) = (&self.input_db[..channels], &self.output_db[..channels]);

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                top_bar(ui, gui, setter, params, presets);
                ui.add_space(6.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let gap = 10.0;
                let bottom = Rect::from_min_max(Pos2::new(full.left(), full.bottom() - 130.0), full.max);
                let top = Rect::from_min_max(full.min, Pos2::new(full.right(), bottom.top() - gap));
                let meters = Rect::from_min_max(Pos2::new(top.right() - 120.0, top.top()), top.max);
                // The clipper's graph lines up with the drive under it, and the tone's with the tone.
                let split = full.left() + 0.35 * full.width();
                let clipper = Rect::from_min_max(top.min, Pos2::new(split, top.bottom()));
                let tone = Rect::from_min_max(Pos2::new(split + gap, top.top()), Pos2::new(meters.left() - gap, top.bottom()));

                let settings = params.settings();
                clipper_view(ui, clipper, params, &settings, input);
                tone_view(ui, tone, params, &settings, shared.sample_rate.load(Ordering::Relaxed));
                panel(ui.painter(), meters, THEME.panel);
                let bars = Rect::from_min_max(meters.min + Vec2::new(8.0, 30.0), meters.max - Vec2::new(8.0, 30.0));
                in_out_meters(ui.painter(), &THEME, bars, METER_MIN..=METER_MAX, input, output);
                controls(ui, setter, bottom, split, params);
            });
        });
    }
}

fn top_bar(ui: &mut egui::Ui, gui: &GuiContext, setter: &ParamSetter, params: &PreampParams, presets: &mut PresetMenu) {
    header(ui, |ui| {
        title(ui, &THEME, "OPEN BASS DI PREAMP");
        ui.add_space(14.0);
        together(ui, "preset", |ui| {
            ui.label(RichText::new("PRESET").color(THEME.label));
            presets.ui(ui, params, gui, &PRESETS);
        });
        at_right(ui, |ui| {
            toggle(ui, setter, &THEME, &params.bypass, "BYPASS", "Passes the bass through untouched", THEME.warn);
        });
    });
}

/// What the clipper does to a level, from silence outwards: input across, output up.
fn clipper_view(ui: &mut egui::Ui, rect: Rect, params: &PreampParams, s: &Settings, input_db: &[f32]) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.graph);
    let plot = Rect::from_min_max(rect.min + Vec2::new(14.0, 32.0), rect.max - Vec2::splat(14.0));
    let at = |x: f32, y: f32| {
        plot.center() + Vec2::new(x / CLIP_IN * plot.width() * 0.5, -(y / CLIP_OUT).clamp(-1.0, 1.0) * plot.height() * 0.5)
    };
    for (a, b) in [(at(-CLIP_IN, 0.0), at(CLIP_IN, 0.0)), (at(0.0, -CLIP_OUT), at(0.0, CLIP_OUT))] {
        painter.line_segment([a, b], Stroke::new(1.0, THEME.grid));
    }
    for y in [-1.0, 1.0] {
        painter.line_segment([at(-CLIP_IN, y), at(CLIP_IN, y)], Stroke::new(1.0, THEME.faint));
    }
    // The input's peak now, before the low cut.
    let peak = input_db.iter().copied().fold(METER_MIN, f32::max);
    if s.on && peak > METER_MIN {
        let reach = util::db_to_gain(peak).min(CLIP_IN);
        painter.rect_filled(Rect::from_two_pos(at(-reach, -CLIP_OUT), at(reach, CLIP_OUT)), 0.0, THEME.accent.gamma_multiply(0.10));
    }
    let (gain, bias) = (di_preamp::drive_gain(s.drive), di_preamp::bias(s.valve));
    let curve = (0..=300)
        .map(|i| {
            let x = CLIP_IN * (i as f32 / 150.0 - 1.0);
            at(x, di_preamp::curve(gain * x, bias))
        })
        .collect();
    painter.add(Shape::line(curve, Stroke::new(2.0, curve_color(s))));
    panel_title(&painter, &THEME, rect, "CLIPPER");
    let text = format!("{}  {:.0}x", params.voicing, gain);
    painter.text(rect.right_top() + Vec2::new(-12.0, 8.0), Align2::RIGHT_TOP, text, FontId::proportional(12.0), THEME.text);
}

/// The curves go grey while bypassed.
fn curve_color(s: &Settings) -> Color32 {
    if s.on {
        THEME.accent
    } else {
        THEME.dim
    }
}

/// The gain of the four tone bands at `hz`, in dB: the curve as drawn.
fn tone_db(s: &Settings, sample_rate: f32, hz: f32) -> f32 {
    di_preamp::tone_stack(sample_rate, s).iter().map(|c| c.magnitude_db(sample_rate, hz)).sum()
}

/// The tone bands' curve, and the low cut's as a thin line, since it only shapes what reaches the
/// clipper.
fn tone_view(ui: &mut egui::Ui, rect: Rect, params: &PreampParams, s: &Settings, sample_rate: f32) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.graph);
    let plot = Rect::from_min_max(rect.min + Vec2::new(36.0, 32.0), rect.max - Vec2::new(14.0, 24.0));
    let (lo, hi) = GRAPH_HZ;
    let x_of = |hz: f32| plot.left() + (hz / lo).ln() / (hi / lo).ln() * plot.width();
    let y_of = |db: f32| plot.center().y - (db / GRAPH_DB).clamp(-1.0, 1.0) * plot.height() * 0.5;
    let small = FontId::proportional(10.0);
    for db in [-12.0, -6.0, 0.0, 6.0, 12.0] {
        let color = if db == 0.0 { THEME.grid } else { THEME.faint };
        painter.line_segment([Pos2::new(plot.left(), y_of(db)), Pos2::new(plot.right(), y_of(db))], Stroke::new(1.0, color));
        let text = if db == 0.0 { "0".to_owned() } else { format!("{db:+.0}") };
        painter.text(Pos2::new(plot.left() - 6.0, y_of(db)), Align2::RIGHT_CENTER, text, small.clone(), THEME.dim);
    }
    for (hz, text) in
        [(50.0, "50"), (100.0, "100"), (200.0, "200"), (500.0, "500"), (1_000.0, "1k"), (2_000.0, "2k"), (5_000.0, "5k"), (10_000.0, "10k")]
    {
        painter.line_segment([Pos2::new(x_of(hz), plot.top()), Pos2::new(x_of(hz), plot.bottom())], Stroke::new(1.0, THEME.faint));
        painter.text(Pos2::new(x_of(hz), plot.bottom() + 6.0), Align2::CENTER_TOP, text, small.clone(), THEME.dim);
    }

    let line = |gain: &dyn Fn(f32) -> f32| -> Vec<Pos2> {
        (0..=240)
            .map(|i| {
                let hz = lo * (hi / lo).powf(i as f32 / 240.0);
                Pos2::new(x_of(hz), y_of(gain(hz)))
            })
            .collect()
    };
    if s.low_cut_hz > 0.0 {
        let cut = di_preamp::low_cut(sample_rate, s.low_cut_hz);
        let mut points = line(&|hz| cut.magnitude_db(sample_rate, hz));
        // Nothing along the bottom, where the curve has left the graph.
        points.retain(|p| p.y < plot.bottom());
        painter.add(Shape::dashed_line(&points, Stroke::new(1.5, THEME.label), 5.0, 4.0));
        let note = "dashed: the low cut, before the clipper";
        painter.text(plot.right_bottom() + Vec2::new(-4.0, -4.0), Align2::RIGHT_BOTTOM, note, small, THEME.dim);
    }
    painter.add(Shape::line(line(&|hz| tone_db(s, sample_rate, hz)), Stroke::new(2.0, curve_color(s))));
    // Where the mid sits, even while it's flat.
    painter.circle_filled(Pos2::new(x_of(s.mid_hz), y_of(tone_db(s, sample_rate, s.mid_hz))), 4.5, curve_color(s));

    panel_title(&painter, &THEME, rect, "TONE");
    let text = format!("Mid {}  {}", params.mid_freq, params.mid);
    painter.text(rect.right_top() + Vec2::new(-12.0, 8.0), Align2::RIGHT_TOP, text, FontId::proportional(12.0), THEME.text);
}

/// The knobs, in the order the signal meets them: the drive up to `split`, the tone, the output.
fn controls(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, split: f32, params: &PreampParams) {
    let gap = 10.0;
    let drive = Rect::from_min_max(rect.min, Pos2::new(split, rect.bottom()));
    // Seven knobs of the same width: five for the tone and two for the output.
    let cell = (rect.right() - split - 2.0 * gap) / 7.0;
    let tone = Rect::from_min_max(Pos2::new(split + gap, rect.top()), Pos2::new(split + gap + 5.0 * cell, rect.bottom()));
    let output = Rect::from_min_max(Pos2::new(tone.right() + gap, rect.top()), rect.max);
    for (r, name) in [(drive, "DRIVE"), (tone, "TONE"), (output, "OUTPUT")] {
        panel(ui.painter(), r, THEME.panel);
        panel_title(ui.painter(), &THEME, r, name);
    }
    let area = |r: Rect, i: usize| Rect::from_min_size(Pos2::new(r.left() + cell * i as f32, r.top() + 32.0), Vec2::new(cell, 84.0));

    Knob::new(&params.drive, "DRIVE").hover("How hard the bass is pushed into the clipper, from 1 to 60 times").show(
        ui,
        setter,
        &THEME,
        area(drive, 0),
    );
    let switches = Rect::from_min_max(Pos2::new(drive.left() + cell + 4.0, drive.top() + 26.0), drive.max - Vec2::new(8.0, 6.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(switches));
    child.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
    section(&mut child, &THEME, "VOICING");
    child.horizontal(|ui| {
        let width = (ui.available_width() - 4.0) / 2.0;
        for (value, text, hover) in [
            (Voicing::Tight, "TIGHT", "A symmetric clipper: odd harmonics only, harder and more focused"),
            (Voicing::Valve, "VALVE", "A lopsided clipper: it adds even harmonics, rounder and warmer"),
        ] {
            let on = params.voicing.value() == value;
            if choice(ui, on, text, hover, width).clicked() && !on {
                set(setter, &params.voicing, value);
            }
        }
    });
    section(&mut child, &THEME, "LOW CUT, Hz");
    child.horizontal(|ui| {
        let width = (ui.available_width() - 12.0) / 4.0;
        for (value, text) in [(LowCut::Off, "OFF"), (LowCut::Hz90, "90"), (LowCut::Hz120, "120"), (LowCut::Hz160, "160")] {
            let on = params.low_cut.value() == value;
            let hover = "Takes the lows out before the clipper, so low notes stay clear. Blend brings the clean lows back";
            if choice(ui, on, text, hover, width).clicked() && !on {
                set(setter, &params.low_cut, value);
            }
        }
    });

    let bands = [
        (&params.grunt, "GRUNT", "Low shelf at 100 Hz: the body under the note"),
        (&params.mid, "MID", "How far the mid peak is raised or lowered"),
        (&params.mid_freq, "MID FREQ", "Where the mid peak sits, from 250 Hz (body) to 1.5 kHz (bite)"),
        (&params.attack, "ATTACK", "Peak at 1.8 kHz: fingers, pick and definition"),
        (&params.presence, "PRESENCE", "High shelf at 3 kHz: air and string noise"),
    ];
    for (i, (param, name, hover)) in bands.into_iter().enumerate() {
        // Moving the peak changes nothing while it's flat.
        let active = name != "MID FREQ" || params.mid.value() != 0.0;
        Knob::new(param, name).hover(hover).from_zero().active(active).show(ui, setter, &THEME, area(tone, i));
    }
    Knob::new(&params.blend, "BLEND").hover("The clean bass in place of the driven one. At 100% the bass is untouched").show(
        ui,
        setter,
        &THEME,
        area(output, 0),
    );
    Knob::new(&params.level, "LEVEL").hover("The level of the driven sound. Blend's clean bass keeps its own").from_zero().show(
        ui,
        setter,
        &THEME,
        area(output, 1),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use look::contrast;
    use look::headless::Headless;

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, preset, picture) in [(MIN_SIZE, None, "bass-di-preamp-smallest"), (WINDOW_SIZE, Some(2), "bass-di-preamp")] {
            let (params, shared) = (Arc::new(PreampParams::default()), Arc::new(Shared::default()));
            let mut editor = PreampEditor::new(params.clone(), shared.clone());
            // No folder, so the test doesn't depend on the presets saved on this computer.
            editor.presets = PresetMenu::with_store(None, &KEPT, params.user_preset.clone());
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            editor.gui = Some(window.gui());
            if let Some(i) = preset {
                PRESETS[i].apply(&*params, &window.gui(), &KEPT);
            }
            for _ in 0..3 {
                for (peak, gain) in shared.input_peak.iter().chain(&shared.output_peak).zip([0.32, 0.28, 0.36, 0.3]) {
                    peak.store(gain, Ordering::Relaxed);
                }
                window.frame(vec![], |ui| editor.draw(ui));
            }
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            for control in [
                "BYPASS",
                "DRIVE: ",
                "TIGHT",
                "VALVE",
                "OFF",
                "90",
                "120",
                "160",
                "GRUNT: ",
                "MID: ",
                "MID FREQ: ",
                "ATTACK: ",
                "PRESENCE: ",
                "BLEND: ",
                "LEVEL: ",
            ] {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }

    #[test]
    fn the_accent_is_readable() {
        for back in [THEME.background, THEME.panel, THEME.graph] {
            assert!(contrast(THEME.accent, back) >= 4.5);
        }
        assert!(contrast(Color32::WHITE, THEME.lit(THEME.accent)) >= 4.5);
    }
}
