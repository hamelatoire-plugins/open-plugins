//! The window: the voice's bands and what they make of the carrier, over the controls.

use crate::view::{Bands, Shared};
use crate::vocoder::centres_hz;
use crate::{CarrierWave, VocoderParams};
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Role, Sense, Stroke, Ui, Vec2, WidgetInfo};
use look::{
    at_right, choice, header, knob_row, legend, mix, panel, panel_title, set, title, Axis, HzLabels, InOutMeters, Knob, Plot, Theme, BLUE,
};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::Arc;

/// The family's look, in the plugin's own accent (ADR 0018 at the root), with the family's blue below a
/// knob's origin because amber is close to it.
const THEME: Theme = Theme::new(Color32::from_rgb(240, 130, 165)).with_negative(BLUE);

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(760.0, 490.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(660.0, 410.0);
const CONTROLS_HEIGHT: f32 = 118.0;
const METERS_WIDTH: f32 = 116.0;
const GAP: f32 = 8.0;
const FALL_DB_PER_SECOND: f32 = 30.0;
/// The levels the graph shows, in dB.
const FLOOR_DB: f32 = -60.0;
const TOP_DB: f32 = 6.0;
/// The graph's ends, in Hz. The bass has its own column, so nothing below its lowest octaves is drawn.
const LEFT_HZ: f32 = 30.0;
const RIGHT_HZ: f32 = 10_000.0;
/// A band quieter than this has no voice in it, in dB.
const VOICE_DB: f32 = -54.0;
/// When every band is this much quieter than the lows, all that's heard of the carrier is what a low note
/// leaves in the bands beside it, in dB.
const LOWS_ALONE_DB: f32 = 30.0;

const WAVES: [(CarrierWave, &str); 3] = [
    (CarrierWave::Saw, "A bright, steady note"),
    (CarrierWave::Noise, "Sounds like a whisper, and has no pitch"),
    (CarrierWave::SawAndNoise, "Half of each"),
];

pub type Editor = EguiEditor<VocoderEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<VocoderParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        VocoderEditor::new(params, shared),
    )
}

pub struct VocoderEditor {
    params: Arc<VocoderParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    levels: InOutMeters,
    bands: Bands,
}

impl NiceEguiApp for VocoderEditor {
    fn build(
        &mut self,
        ctx: egui::Context,
        gui: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        THEME.apply(&ctx);
        self.gui = Some(gui);
        Ok(())
    }

    fn editor_closed(&mut self) {
        self.gui = None;
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut nice_plug_egui::Frame) {
        self.draw(ui);
    }
}

impl VocoderEditor {
    fn new(params: Arc<VocoderParams>, shared: Arc<Shared>) -> Self {
        Self { params, shared, gui: None, levels: InOutMeters::default(), bands: Bands::default() }
    }

    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut Ui) {
        let Some(gui) = self.gui.clone() else {
            return;
        };
        let (params, shared) = (self.params.clone(), self.shared.clone());
        let seconds = self.levels.follow(&shared.levels, FALL_DB_PER_SECOND);
        self.bands.follow(&shared, seconds * FALL_DB_PER_SECOND);
        ui.ctx().request_repaint();
        let hearing = Hearing::of(&self.bands, params.clean_lows.value());

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                header(ui, |ui| {
                    title(ui, &THEME, "OPEN VOCODER");
                    at_right(ui, |ui| {
                        let text = "Your input is the voice. The carrier is built in";
                        ui.label(egui::RichText::new(text).size(12.0).color(THEME.label));
                    });
                });
                ui.add_space(8.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let (top, controls) = full.split_top_bottom_at_y(full.bottom() - CONTROLS_HEIGHT);
                let (graph, meters) = top.with_max_y(top.bottom() - GAP).split_left_right_at_x(top.right() - METERS_WIDTH);

                draw_bands(ui.painter(), graph.with_max_x(graph.right() - GAP), &params, &self.bands, hearing);
                self.levels.show(ui.painter(), &THEME, meters, -60.0..=6.0, &shared.levels);
                draw_controls(ui, controls, &gui.param_setter(), &params);
            });
        });
    }
}

/// What's arriving for the bands to listen to.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hearing {
    Nothing,
    /// Something, but all of it is below the bands.
    LowsOnly,
    Voice,
}

impl Hearing {
    fn of(bands: &Bands, crossover_hz: f32) -> Self {
        let loudest = bands.loudest_db(crossover_hz);
        if loudest > VOICE_DB.max(bands.lows_db() - LOWS_ALONE_DB) {
            Self::Voice
        } else if bands.lows_db() > VOICE_DB {
            Self::LowsOnly
        } else {
            Self::Nothing
        }
    }

    /// Its name, its colour, and what follows from it.
    fn says(self, mix: f32) -> (&'static str, Color32, &'static str) {
        match self {
            Self::Voice if mix <= 0.0 => ("VOICE ARRIVING", THEME.level, "Mix is at 0%: you hear only the input"),
            Self::Voice => ("VOICE ARRIVING", THEME.level, ""),
            Self::LowsOnly => ("ONLY LOWS", THEME.warn, "Quiet: little reaches the bands"),
            Self::Nothing => ("NO VOICE", THEME.label, "Silent until there's an input"),
        }
    }
}

/// How far a level is drawn from the bottom, in dB above it.
fn shown(db: f32) -> f32 {
    db.clamp(FLOOR_DB, TOP_DB)
}

/// The bands along the frequencies: the carrier, the voice over it, and what comes out. Below the crossover
/// is the input's own sound.
fn draw_bands(painter: &Painter, rect: Rect, params: &VocoderParams, bands: &Bands, hearing: Hearing) {
    panel(painter, rect, THEME.graph);
    let (name, color, detail) = hearing.says(params.mix.value());
    let said = painter.text(rect.min + Vec2::new(12.0, 6.0), Align2::LEFT_TOP, name, FontId::proportional(15.0), color);
    let names = [("Voice", Color32::WHITE), ("Carrier, shaped by it", THEME.accent), ("Carrier alone", THEME.off), ("Your lows", BLUE)];
    legend(painter, &THEME, rect.with_min_x(said.right()), 18.0, names);

    let area = Rect::from_min_max(rect.min + Vec2::new(40.0, 36.0), rect.max - Vec2::new(12.0, 40.0));
    let plot = Plot::new(area, Axis::log(LEFT_HZ, RIGHT_HZ), Axis::linear(FLOOR_DB, TOP_DB));
    let crossover = params.clean_lows.value();
    let edge = plot.x_of(crossover);
    painter.rect_filled(area.with_max_x(edge), 0.0, mix(THEME.graph, BLUE, 0.08));
    plot.y_lines(painter, &THEME, [0.0, -20.0, -40.0, -60.0], Some(0.0), |db| format!("{db:.0} dB"));
    plot.hz_lines(painter, &THEME, HzLabels::Every);

    // The input's own lows have no bands: one level for all of them.
    let lows = Rect::from_x_y_ranges(area.left()..=edge, plot.y_of(shown(bands.lows_db()))..=area.bottom());
    painter.rect_filled(lows, 0.0, BLUE.gamma_multiply(0.35));
    painter.hline(lows.x_range(), lows.top(), Stroke::new(2.0, BLUE));

    let centres = centres_hz();
    let half = (centres[1] / centres[0]).sqrt();
    for (band, &centre) in centres.iter().enumerate() {
        let column = plot.x_of(centre / half) + 1.5..=plot.x_of(centre * half) - 1.5;
        // The crossover takes these out again, and the input's lows are there instead.
        if centre <= crossover {
            continue;
        }
        let bar = |db: f32| Rect::from_x_y_ranges(column.clone(), plot.y_of(shown(db))..=area.bottom());
        let carrier = bar(bands.carrier_db(band));
        painter.rect_filled(carrier, 1.0, THEME.faint);
        painter.hline(carrier.x_range(), carrier.top(), Stroke::new(1.0, THEME.off));
        let shaped = bar(bands.shaped_db(band));
        painter.rect_filled(shaped, 1.0, THEME.accent.gamma_multiply(0.85));
        if bands.voice_db(band) > FLOOR_DB {
            let y = plot.y_of(shown(bands.voice_db(band)));
            painter.hline(column, y, Stroke::new(2.5, Color32::WHITE));
        }
    }

    let line = Stroke::new(1.5, BLUE);
    painter.vline(edge, area.top()..=area.bottom() + 20.0, line);
    let below = area.bottom() + 20.0;
    painter.text(Pos2::new(edge - 6.0, below), Align2::RIGHT_TOP, "YOUR INPUT", FontId::proportional(11.0), BLUE);
    painter.text(Pos2::new(edge + 6.0, below), Align2::LEFT_TOP, "CARRIER", FontId::proportional(11.0), THEME.accent);
    let end = Pos2::new(area.right(), below);
    painter.text(end, Align2::RIGHT_TOP, detail, FontId::proportional(12.0), THEME.text);
}

fn draw_controls(ui: &mut Ui, area: Rect, setter: &ParamSetter, params: &VocoderParams) {
    let unit = (area.width() - 2.0 * GAP) / 100.0;
    let (carrier, rest) = area.split_left_right_at_x(area.left() + 36.0 * unit);
    let rest = rest.with_min_x(rest.left() + GAP);
    let (voice, sound) = rest.split_left_right_at_x(rest.left() + 25.0 * unit);
    let sound = sound.with_min_x(sound.left() + GAP);
    for (rect, name) in [(carrier, "CARRIER"), (voice, "BANDS"), (sound, "SOUND")] {
        panel(ui.painter(), rect, THEME.panel);
        panel_title(ui.painter(), &THEME, rect, name);
    }
    let knobs = |rect: Rect| rect.with_min_y(rect.top() + 30.0);

    let (waves, pitch) = carrier.split_left_right_at_x(carrier.right() - 84.0);
    let current = params.carrier_wave.value();
    for (i, (wave, hover)) in WAVES.into_iter().enumerate() {
        let at = waves.min + Vec2::new(12.0, 30.0 + i as f32 * 26.0);
        let size = Vec2::new(waves.width() - 16.0, 22.0);
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt(("wave", i)).max_rect(Rect::from_min_size(at, size)));
        let name = CarrierWave::variants()[wave.to_index()];
        let response = choice(&mut child, wave == current, name, hover, size.x);
        response.widget_info(|| WidgetInfo::selected(Role::Button, true, wave == current, format!("Carrier: {name}")));
        if response.clicked() && wave != current {
            set(setter, &params.carrier_wave, wave);
        }
    }
    Knob::new(&params.carrier_pitch, "PITCH")
        .spoken("Carrier pitch")
        .hover("The saw's pitch. Noise has none")
        .active(current != CarrierWave::Noise)
        .show(ui, setter, &THEME, knobs(pitch));

    let row = [
        Knob::new(&params.attack, "ATTACK").hover("How fast each band opens. Slower softens the start of a note"),
        Knob::new(&params.release, "RELEASE").hover("How fast each band closes. Shorter is clearer, longer runs the sounds together"),
    ];
    knob_row(ui, setter, &THEME, knobs(voice), row);

    let row = [
        Knob::new(&params.clean_lows, "CLEAN LOWS").hover("Below this you hear the input, not the carrier").color(BLUE),
        Knob::new(&params.mix, "MIX").hover("The vocoder against the input, above the clean lows. The lows stay in at every mix"),
        Knob::new(&params.output, "OUTPUT").hover("The output level").origin(1.0),
    ];
    knob_row(ui, setter, &THEME, knobs(sound), row);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vocoder::{Settings, Vocoder};
    use look::headless::Headless;
    use nice_plug::params::InternalParamMut;
    use std::f32::consts::{PI, TAU};

    const SR: f32 = 48_000.0;

    /// A sung vowel over a bass note: pulses through a resonance at each formant, in Hz.
    fn vowel(formants: [(f32, f32); 3]) -> Vec<f32> {
        let mut out: Vec<f32> = (0..24_000).map(|i| 0.25 * (TAU * 55.0 * i as f32 / SR).sin()).collect();
        for (hz, level) in formants {
            let (r, w) = ((-PI * 110.0 / SR).exp(), TAU * hz / SR);
            let (mut y1, mut y2) = (0.0, 0.0);
            for (i, out) in out.iter_mut().enumerate() {
                let pulse = if i % 436 == 0 { level * w.sin() } else { 0.0 };
                let y = pulse + 2.0 * r * w.cos() * y1 - r * r * y2;
                (y2, y1) = (y1, y);
                *out += y;
            }
        }
        out
    }

    fn set_to<P: InternalParamMut>(param: &P, value: P::Plain) {
        // SAFETY: nothing else uses the parameters while a test sets one.
        unsafe { param._internal_set_plain_value(value) };
    }

    /// Also draws the README's picture.
    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        let ah = vowel([(700.0, 0.5), (1_150.0, 0.4), (2_600.0, 0.2)]);
        let bass: Vec<f32> = (0..24_000).map(|i| 0.4 * (TAU * 31.0 * i as f32 / SR).sin()).collect();
        type Turn = fn(&VocoderParams);
        let cases: [(&str, &[f32], Turn, Hearing); 7] = [
            ("", &ah, |_| {}, Hearing::Voice),
            ("-silent", &[0.0; 24_000], |_| {}, Hearing::Nothing),
            ("-lows-only", &bass, |p| set_to(&p.clean_lows, 80.0), Hearing::LowsOnly),
            ("-noise", &ah, |p| set_to(&p.carrier_wave, CarrierWave::Noise), Hearing::Voice),
            ("-high-saw", &ah, |p| set_to(&p.carrier_pitch, 400.0), Hearing::Voice),
            ("-high-crossover", &ah, |p| set_to(&p.clean_lows, 250.0), Hearing::Voice),
            ("-dry", &ah, |p| set_to(&p.mix, 0.0), Hearing::Voice),
        ];
        let controls = [
            "Carrier: Saw",
            "Carrier: Noise",
            "Carrier: Saw and noise",
            "Carrier pitch: ",
            "ATTACK: ",
            "RELEASE: ",
            "CLEAN LOWS: ",
            "MIX: ",
            "OUTPUT: ",
        ];
        // At the same time, since drawing takes a while.
        std::thread::scope(|scope| {
            for (size, suffix) in [(WINDOW_SIZE, ""), (MIN_SIZE, "-smallest")] {
                for (name, input, turn, hearing) in cases {
                    scope.spawn(move || {
                        let plugin = crate::OpenVocoder::default();
                        let (params, shared) = (plugin.params.clone(), plugin.shared.clone());
                        turn(&params);
                        let settings = Settings {
                            wave: params.carrier_wave.value().into(),
                            pitch_hz: params.carrier_pitch.value(),
                            clean_lows_hz: params.clean_lows.value(),
                            ..Settings::default()
                        };
                        let mut engine = Vocoder::new(SR);
                        for &x in input {
                            engine.process(&settings, &mut [x; 2]);
                        }
                        let mut editor = VocoderEditor::new(params, shared.clone());
                        let mut window = Headless::new(size.width, size.height);
                        THEME.apply(window.ctx());
                        editor.gui = Some(window.gui());
                        for _ in 0..2 {
                            // As if no time had passed, so a slow machine draws the same picture.
                            editor.levels = InOutMeters::default();
                            shared.tell(&mut engine);
                            if hearing != Hearing::Nothing {
                                shared.levels.store([0.5, 0.47], [0.42, 0.4]);
                            }
                            window.frame(vec![], |ui| editor.draw(ui));
                        }
                        assert_eq!(Hearing::of(&editor.bands, editor.params.clean_lows.value()), hearing, "{name}: {:?}", editor.bands);
                        window.picture(&format!("vocoder{name}{suffix}"));
                        if size.width > MIN_SIZE.width {
                            return;
                        }
                        let names = window.tab_through(|ui| editor.draw(ui));
                        for control in controls {
                            assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
                        }
                    });
                }
            }
        });
    }
}
