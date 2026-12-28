use crate::chorus::{voice_delay_ms, MAX_VOICES};
use crate::presets::{KEPT, PRESETS};
use crate::{CharacterParam, ChorusParams, ModeParam, OpenChorus, Shared, FLOOR_DB};
use egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape as Path, Stroke, Vec2};
use lfo::shape_value;
use look::{choice, header, in_out_meters, mix_bar, panel, panel_title, set, title, together, Knob, Theme};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;
use update_notice::{Product, Updates};
use user_presets::PresetMenu;

/// The family's look, in the plugin's own accent (ADR 0018 at the root).
const THEME: Theme = Theme::new(Color32::from_rgb(110, 200, 220));
/// One colour per voice.
const VOICE: [Color32; MAX_VOICES] =
    [Color32::from_rgb(110, 200, 220), Color32::from_rgb(190, 130, 240), Color32::from_rgb(240, 170, 90), Color32::from_rgb(120, 220, 140)];

/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-chorus", name: "OpenChorus", version: env!("CARGO_PKG_VERSION") };
const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(1000.0, 620.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(960.0, 580.0);

/// The row of knobs along the bottom.
const CONTROLS_HEIGHT: f32 = 124.0;

const METER_MIN: f32 = -60.0;
const METER_MAX: f32 = 6.0;
const FALL_DB_PER_SECOND: f32 = 30.0;
/// How many frames of voice motion the trace keeps.
const HISTORY: usize = 300;

pub type Editor = EguiEditor<ChorusEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<ChorusParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        ChorusEditor::new(params, shared),
    )
}

/// The meters as drawn: they jump up to a new peak and fall back slowly.
struct Meters {
    input: [f32; 2],
    output: [f32; 2],
    last: Option<Instant>,
}

impl Default for Meters {
    fn default() -> Self {
        Self { input: [FLOOR_DB; 2], output: [FLOOR_DB; 2], last: None }
    }
}

impl Meters {
    fn update(&mut self, shared: &Shared) {
        let now = Instant::now();
        let fall = self.last.map_or(0.0, |t| (now - t).as_secs_f32()) * FALL_DB_PER_SECOND;
        self.last = Some(now);
        for c in 0..2 {
            self.input[c] = (self.input[c] - fall).max(shared.input_peak[c].swap(FLOOR_DB, Ordering::Relaxed));
            self.output[c] = (self.output[c] - fall).max(shared.output_peak[c].swap(FLOOR_DB, Ordering::Relaxed));
        }
    }
}

/// Where the voices were at one editor frame.
#[derive(Clone, Copy)]
struct Snapshot {
    delay: [[f32; 2]; MAX_VOICES],
    gain: [f32; MAX_VOICES],
}

impl Snapshot {
    fn read(shared: &Shared) -> Self {
        Self {
            delay: std::array::from_fn(|v| std::array::from_fn(|c| shared.voice_delay[v][c].load(Ordering::Relaxed))),
            gain: std::array::from_fn(|v| shared.voice_gain[v].load(Ordering::Relaxed)),
        }
    }
}

pub struct ChorusEditor {
    params: Arc<ChorusParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    meters: Meters,
    /// The newest snapshot is at the back.
    history: VecDeque<Snapshot>,
    /// The preset menu, with the user presets (ADR 0014).
    presets: PresetMenu,
    /// The opt-in update notice (ADR 0016).
    updates: Updates,
}

impl NiceEguiApp for ChorusEditor {
    fn build(
        &mut self,
        ctx: egui::Context,
        gui: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        THEME.apply(&ctx);
        self.gui = Some(gui);
        self.presets.refresh();
        // Only does anything if the user has turned the update check on (ADR 0016).
        self.updates.start();
        Ok(())
    }

    fn editor_closed(&mut self) {
        self.gui = None;
        self.history.clear();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut nice_plug_egui::Frame) {
        self.draw(ui);
    }
}

impl ChorusEditor {
    fn new(params: Arc<ChorusParams>, shared: Arc<Shared>) -> Self {
        Self {
            presets: PresetMenu::new(OpenChorus::NAME, OpenChorus::CLAP_ID, &KEPT, params.user_preset.clone()),
            params,
            shared,
            gui: None,
            meters: Meters::default(),
            history: VecDeque::with_capacity(HISTORY),
            updates: Updates::new(PRODUCT),
        }
    }

    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        let setter = &gui.param_setter();
        let (params, shared) = (&*self.params, &*self.shared);
        self.meters.update(shared);
        if self.history.len() == HISTORY {
            self.history.pop_front();
        }
        self.history.push_back(Snapshot::read(shared));
        let (meters, history) = (&self.meters, &self.history);
        ui.ctx().request_repaint();

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                top_bar(ui, gui, setter, params, &mut self.presets, &mut self.updates);
                ui.add_space(6.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let gap = 10.0;
                let bottom = Rect::from_min_max(Pos2::new(full.left(), full.bottom() - CONTROLS_HEIGHT), full.max);
                let top = Rect::from_min_max(full.min, Pos2::new(full.right(), bottom.top() - gap));
                let meters_rect = Rect::from_min_max(Pos2::new(top.right() - 120.0, top.top()), top.max);
                let lfo_rect = Rect::from_min_max(
                    Pos2::new(meters_rect.left() - gap - 250.0, top.top()),
                    Pos2::new(meters_rect.left() - gap, top.bottom()),
                );
                let motion_rect = Rect::from_min_max(top.min, Pos2::new(lfo_rect.left() - gap, top.bottom()));

                motion_view(ui, motion_rect, params, shared, history);
                lfo_view(ui, lfo_rect, params, shared, history.back());
                level_meters(ui, meters_rect, meters, shared, params);
                controls(ui, setter, bottom, params, shared);
            });
        });
    }
}

fn top_bar(
    ui: &mut egui::Ui,
    gui: &GuiContext,
    setter: &ParamSetter,
    params: &ChorusParams,
    presets: &mut PresetMenu,
    updates: &mut Updates,
) {
    header(ui, |ui| {
        title(ui, &THEME, "OPEN CHORUS");
        ui.add_space(14.0);
        let mode = params.mode.value();
        for (m, text, hover) in [
            (ModeParam::Classic, "CLASSIC", "A sine LFO with every voice around the same delay"),
            (ModeParam::Ensemble, "ENSEMBLE", "Subtle and wide: a triangle LFO with a faster shimmer on top, and a darker wet sound"),
            (ModeParam::Lush, "LUSH", "Thick: each voice sits at a longer delay than the one before"),
        ] {
            if choice(ui, mode == m, text, hover, 76.0).clicked() && mode != m {
                set(setter, &params.mode, m);
            }
        }
        ui.add_space(14.0);
        together(ui, "preset", |ui| {
            ui.label(RichText::new("PRESET").color(THEME.label));
            presets.ui(ui, params, gui, &PRESETS);
            updates.menu(ui);
        });
    });
}

/// Two switches, one above the other, as wide as `area`. Returns the one just picked.
fn stacked_choice(ui: &mut egui::Ui, area: Rect, options: [(&str, &str, bool); 2]) -> Option<usize> {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
    child.spacing_mut().item_spacing = Vec2::new(4.0, 8.0);
    let mut picked = None;
    for (i, (text, hover, selected)) in options.into_iter().enumerate() {
        if choice(&mut child, selected, text, hover, area.width()).clicked() && !selected {
            picked = Some(i);
        }
    }
    picked
}

/// The range of delays the trace shows, in ms, and its grid step: from a little under the
/// shortest delay any active voice can reach to a little over the longest. The bucket brigade
/// puts the left voices below the knob's delay and the right ones above it.
fn scale(params: &ChorusParams, channels: usize) -> (f32, f32, f32) {
    let mode = params.mode.value().mode();
    let voices = params.voices.value().max(1) as usize;
    let character = params.character.value().character();
    let [least, longest] = [0, channels - 1].map(|c| character.channel_delay_ms(params.delay.value(), c, channels));
    let most = voice_delay_ms(mode, voices - 1, voices, longest, params.depth.value(), 1.0, 1.0);
    let span = most - least;
    let step = if span > 12.0 {
        5.0
    } else if span > 5.0 {
        2.0
    } else if span > 2.0 {
        1.0
    } else {
        0.5
    };
    let bottom = (((least - step) / step).floor() * step).max(0.0);
    let top = ((most + step * 0.5) / step).ceil() * step;
    (bottom, top, step)
}

/// Each voice's delay over the last few seconds: left solid, right faint.
fn motion_view(ui: &mut egui::Ui, rect: Rect, params: &ChorusParams, shared: &Shared, history: &VecDeque<Snapshot>) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.graph);
    let plot = Rect::from_min_max(rect.min + Vec2::new(40.0, 32.0), rect.max - Vec2::new(14.0, 24.0));
    let channels = shared.channels.load(Ordering::Relaxed).clamp(1, 2);
    let (bottom, top, step) = scale(params, channels);
    let y_of = |ms: f32| plot.bottom() - ((ms - bottom) / (top - bottom)).clamp(0.0, 1.0) * plot.height();
    let mut ms = bottom;
    while ms <= top + 0.01 {
        let y = y_of(ms);
        painter.line_segment([Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], Stroke::new(1.0, THEME.faint));
        let text = if step < 1.0 { format!("{ms:.1}") } else { format!("{ms:.0}") };
        painter.text(Pos2::new(plot.left() - 6.0, y), Align2::RIGHT_CENTER, text, FontId::proportional(10.0), THEME.dim);
        ms += step;
    }
    painter.text(Pos2::new(plot.left() - 6.0, plot.bottom() + 6.0), Align2::RIGHT_TOP, "ms", FontId::proportional(10.0), THEME.dim);
    painter.text(Pos2::new(plot.right(), plot.bottom() + 6.0), Align2::RIGHT_TOP, "now", FontId::proportional(10.0), THEME.dim);

    // The sweep of the knobs' delay and depth, shaded.
    let (delay, depth) = (params.delay.value(), params.depth.value());
    painter.rect_filled(Rect::from_x_y_ranges(plot.x_range(), y_of(delay + depth)..=y_of(delay)), 0.0, THEME.accent.gamma_multiply(0.06));

    let stereo = channels > 1;
    let n = history.len();
    if n >= 2 {
        let x_of = |i: usize| plot.right() - (n - 1 - i) as f32 / (HISTORY - 1) as f32 * plot.width();
        for v in (0..MAX_VOICES).rev() {
            for c in (0..if stereo { 2 } else { 1 }).rev() {
                // Break the line where the voice is off.
                let mut run: Vec<Pos2> = Vec::new();
                let flush = |run: &mut Vec<Pos2>, alpha: f32| {
                    if run.len() > 1 {
                        let width = if c == 0 { 2.0 } else { 1.2 };
                        painter.add(Path::line(std::mem::take(run), Stroke::new(width, VOICE[v].gamma_multiply(alpha))));
                    }
                    run.clear();
                };
                let alpha = if c == 0 { 1.0 } else { 0.45 };
                for (i, snap) in history.iter().enumerate() {
                    if snap.gain[v] > 0.0 {
                        run.push(Pos2::new(x_of(i), y_of(snap.delay[v][c])));
                    } else {
                        flush(&mut run, alpha);
                    }
                }
                flush(&mut run, alpha);
            }
        }
        if let Some(last) = history.back() {
            for (v, color) in VOICE.iter().enumerate() {
                if last.gain[v] > 0.0 {
                    painter.circle_filled(Pos2::new(plot.right(), y_of(last.delay[v][0])), 4.5, *color);
                }
            }
        }
    }

    painter.text(rect.left_top() + Vec2::new(12.0, 8.0), Align2::LEFT_TOP, "VOICES", FontId::proportional(12.0), THEME.label);
    painter.text(
        rect.left_top() + Vec2::new(70.0, 8.0),
        Align2::LEFT_TOP,
        if stereo { "delay of each voice over time  (left solid, right faint)" } else { "delay of each voice over time" },
        FontId::proportional(12.0),
        THEME.dim,
    );
    painter.text(
        rect.right_top() + Vec2::new(-12.0, 8.0),
        Align2::RIGHT_TOP,
        format!(
            "{}  {}  {} voice{}",
            params.mode,
            params.character,
            params.voices.value(),
            if params.voices.value() == 1 { "" } else { "s" }
        ),
        FontId::proportional(12.0),
        THEME.text,
    );
}

/// One cycle of the LFO with a dot where each voice is in it.
fn lfo_view(ui: &mut egui::Ui, rect: Rect, params: &ChorusParams, shared: &Shared, last: Option<&Snapshot>) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.graph);
    let plot = Rect::from_min_max(rect.min + Vec2::new(12.0, 34.0), rect.max - Vec2::new(12.0, 40.0));
    let shape = params.mode.value().mode().shape();
    let y_of = |v: f32| plot.center().y - v * plot.height() * 0.5;
    painter.line_segment([Pos2::new(plot.left(), plot.center().y), Pos2::new(plot.right(), plot.center().y)], Stroke::new(1.0, THEME.grid));
    for v in [-1.0, 1.0] {
        painter.line_segment([Pos2::new(plot.left(), y_of(v)), Pos2::new(plot.right(), y_of(v))], Stroke::new(1.0, THEME.faint));
    }
    let points: Vec<Pos2> = (0..=300)
        .map(|i| {
            let p = i as f32 / 300.0;
            Pos2::new(plot.left() + p * plot.width(), y_of(shape_value(shape, p as f64)))
        })
        .collect();
    painter.add(Path::line(points, Stroke::new(2.0, THEME.label.gamma_multiply(0.6))));

    let stereo = shared.channels.load(Ordering::Relaxed) > 1;
    let spread = params.spread.value() / 360.0;
    for v in (0..MAX_VOICES).rev() {
        if last.is_none_or(|s| s.gain[v] <= 0.0) {
            continue;
        }
        let phase = shared.voice_phase[v].load(Ordering::Relaxed);
        if stereo && spread > 0.0 {
            let p = (phase + spread).rem_euclid(1.0);
            let pos = Pos2::new(plot.left() + p * plot.width(), y_of(shape_value(shape, p as f64)));
            painter.circle_stroke(pos, 4.5, Stroke::new(1.5, VOICE[v]));
        }
        let pos = Pos2::new(plot.left() + phase * plot.width(), y_of(shape_value(shape, phase as f64)));
        painter.circle_filled(pos, 5.0, VOICE[v]);
    }

    painter.text(rect.left_top() + Vec2::new(12.0, 8.0), Align2::LEFT_TOP, "LFO", FontId::proportional(12.0), THEME.label);
    // The host's tempo, lit while the transport plays (moved here from the header to make room
    // for the update menu, ADR 0016).
    let tempo = shared.tempo.load(Ordering::Relaxed);
    let playing = shared.playing.load(Ordering::Relaxed);
    let text = if tempo > 0.0 { format!("{tempo:.1} BPM") } else { "no host tempo".to_owned() };
    painter.text(
        rect.left_top() + Vec2::new(46.0, 8.0),
        Align2::LEFT_TOP,
        text,
        FontId::proportional(12.0),
        if playing { THEME.accent } else { THEME.dim },
    );
    let rate = if params.sync.value() { params.division.to_string() } else { params.rate.to_string() };
    painter.text(rect.right_top() + Vec2::new(-12.0, 8.0), Align2::RIGHT_TOP, rate, FontId::proportional(12.0), THEME.text);
    let legend = if stereo { "dots: left   rings: right" } else { "one dot per voice" };
    painter.text(Pos2::new(rect.center().x, rect.bottom() - 12.0), Align2::CENTER_BOTTOM, legend, FontId::proportional(11.0), THEME.dim);
}

fn level_meters(ui: &mut egui::Ui, rect: Rect, meters: &Meters, shared: &Shared, params: &ChorusParams) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.panel);
    let channels = shared.channels.load(Ordering::Relaxed).clamp(1, 2);
    // The mix as a dry/wet bar along the bottom.
    let mix_area =
        Rect::from_min_max(Pos2::new(rect.left() + 10.0, rect.bottom() - 18.0), Pos2::new(rect.right() - 10.0, rect.bottom() - 12.0));
    let bars = Rect::from_min_max(rect.min + Vec2::new(8.0, 30.0), Pos2::new(rect.right() - 8.0, mix_area.top() - 44.0));
    in_out_meters(&painter, &THEME, bars, METER_MIN..=METER_MAX, &meters.input[..channels], &meters.output[..channels]);
    mix_bar(&painter, &THEME, mix_area, params.mix.value(), "DRY", "WET");
}

/// The three sections of knobs along the bottom.
fn controls(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &ChorusParams, shared: &Shared) {
    let gap = 10.0;
    let cell = (rect.width() - 2.0 * gap) / 12.0;
    let mut left = rect.left();
    let mut section = |cells: f32, title: &str| {
        let r = Rect::from_min_max(Pos2::new(left, rect.top()), Pos2::new(left + cells * cell, rect.bottom()));
        left = r.right() + gap;
        panel(ui.painter(), r, THEME.panel);
        panel_title(ui.painter(), &THEME, r, title);
        r
    };
    let mod_rect = section(5.0, "MODULATION");
    let delay_rect = section(4.0, "DELAY");
    let out_rect = section(3.0, "OUTPUT");
    let knob_area = |r: Rect, i: usize| Rect::from_min_size(Pos2::new(r.left() + cell * i as f32, r.top() + 30.0), Vec2::new(cell, 84.0));
    let switch_area =
        |r: Rect, i: usize| Rect::from_min_size(Pos2::new(r.left() + cell * i as f32 + 4.0, r.top() + 34.0), Vec2::new(cell - 8.0, 66.0));
    let stereo = shared.channels.load(Ordering::Relaxed) > 1;

    let sync = params.sync.value();
    if sync {
        let hover = "The LFO's cycle as a note length at the host's tempo. A bar is four beats";
        Knob::new(&params.division, "RATE").hover(hover).show(ui, setter, &THEME, knob_area(mod_rect, 0));
    } else {
        Knob::new(&params.rate, "RATE").hover("The LFO's speed in cycles per second").show(ui, setter, &THEME, knob_area(mod_rect, 0));
    }
    // What the rate counts in, beside the knob it changes.
    let picked = stacked_choice(
        ui,
        switch_area(mod_rect, 1),
        [
            ("Hz", "A free rate in Hz", !sync),
            ("SYNC", "Lock the rate to the host's tempo, and the LFO to the song position while it plays", sync),
        ],
    );
    if let Some(i) = picked {
        set(setter, &params.sync, i == 1);
    }
    let hover = "How far the LFO sweeps each voice's delay, in ms. 0 is a plain delayed copy";
    Knob::new(&params.depth, "DEPTH").hover(hover).show(ui, setter, &THEME, knob_area(mod_rect, 2));
    let hover = "How many delayed copies, spread evenly through the LFO's cycle";
    Knob::new(&params.voices, "VOICES").hover(hover).show(ui, setter, &THEME, knob_area(mod_rect, 3));
    let hover = "How far ahead the right channel's LFO runs of the left's. 180° moves them in opposite directions";
    Knob::new(&params.spread, "SPREAD").hover(hover).active(stereo).show(ui, setter, &THEME, knob_area(mod_rect, 4));

    let hover = "The shortest delay the voices sweep up from, in ms";
    Knob::new(&params.delay, "DELAY").hover(hover).show(ui, setter, &THEME, knob_area(delay_rect, 0));
    let hover = "Feeds the voices back into the delay, through a high-cut. Negative flips the polarity";
    Knob::new(&params.feedback, "FEEDBACK").hover(hover).origin(0.0).show(ui, setter, &THEME, knob_area(delay_rect, 1));
    let hover = "A high-pass on the chorused sound only, so the low end stays tight and mono. 12 dB/octave, 24 with BBD";
    Knob::new(&params.low_cut, "LOW CUT").hover(hover).show(ui, setter, &THEME, knob_area(delay_rect, 2));
    // What carries the delay (ADR 0020).
    let character = params.character.value();
    let picked = stacked_choice(
        ui,
        switch_area(delay_rect, 3),
        [
            ("CLEAN", "A clean, interpolated delay line: every harmonic, and the stereo as set", character == CharacterParam::Clean),
            (
                "BBD",
                "Bucket brigade, like an analogue chorus pedal: a darker top, a steeper low cut, and the left and right voices a little apart",
                character == CharacterParam::BucketBrigade,
            ),
        ],
    );
    if let Some(i) = picked {
        set(setter, &params.character, if i == 0 { CharacterParam::Clean } else { CharacterParam::BucketBrigade });
    }

    let hover = "The chorused sound against the dry one. 0% is the dry signal untouched";
    Knob::new(&params.mix, "MIX").hover(hover).show(ui, setter, &THEME, knob_area(out_rect, 0));
    let hover = "The chorused sound's stereo width. 0% is mono, 200% twice as wide";
    Knob::new(&params.width, "WIDTH").hover(hover).origin(1.0).active(stereo).show(ui, setter, &THEME, knob_area(out_rect, 1));
    Knob::new(&params.output, "OUTPUT").hover("The level after the mix").origin(0.0).show(ui, setter, &THEME, knob_area(out_rect, 2));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accessibility::{contrast, delta_e, linear, simulate, smallest_grey_for};
    use look::headless::Headless;

    fn rgb(c: Color32) -> [u8; 3] {
        [c.r(), c.g(), c.b()]
    }

    const PANELS: [Color32; 3] = [THEME.background, THEME.panel, THEME.graph];

    #[test]
    fn text_passes_aa_on_every_panel() {
        for (name, fg) in
            [("DIM", THEME.dim), ("LABEL", THEME.label), ("TEXT", THEME.text), ("ACCENT", THEME.accent), ("NEGATIVE", THEME.negative)]
        {
            for bg in PANELS {
                let ratio = contrast(rgb(fg), rgb(bg));
                assert!(ratio >= 4.5, "{name} on {bg:?}: {ratio:.2}");
            }
        }
    }

    #[test]
    fn dim_is_the_smallest_grey_that_passes_aa() {
        // Any lighter and secondary text starts to look like the labels (ADR 0019).
        assert_eq!(smallest_grey_for(4.5, &PANELS.map(rgb)), Some(THEME.dim.r()));
    }

    #[test]
    fn the_voice_colours_stay_apart_under_colour_vision_deficiency() {
        // CIE76 difference of at least 10 for every pair, for normal vision and under full
        // protanopia, deuteranopia and tritanopia. The closest is cyan and green for a
        // tritanope, at about 10.3.
        let voices = VOICE.map(rgb);
        for (i, &a) in voices.iter().enumerate() {
            for (j, &b) in voices.iter().enumerate().skip(i + 1) {
                assert!(delta_e(linear(a), linear(b)) >= 10.0, "voices {i} and {j}");
                for kind in ["protan", "deutan", "tritan"] {
                    let d = delta_e(simulate(a, kind), simulate(b, kind));
                    assert!(d >= 10.0, "voices {i} and {j}, {kind}: {d:.1}");
                }
            }
        }
    }

    #[test]
    fn the_voices_stay_inside_the_graph() {
        for character in [CharacterParam::Clean, CharacterParam::BucketBrigade] {
            for channels in [1, 2] {
                let params = ChorusParams::default();
                // SAFETY: the parameter outlives the call, and nothing else reads it meanwhile.
                unsafe { params.character.as_ptr()._internal_set_normalized_value(params.character.preview_normalized(character)) };
                let (bottom, top, _) = scale(&params, channels);
                for c in 0..channels {
                    let base = character.character().channel_delay_ms(params.delay.value(), c, channels);
                    assert!(base > bottom, "{character:?}, channel {c}: {base} ms is under {bottom} ms");
                    assert!(base + params.depth.value() < top, "{character:?}, channel {c}: over {top} ms");
                }
            }
        }
    }

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, picture) in [(MIN_SIZE, "chorus-smallest"), (WINDOW_SIZE, "chorus")] {
            let plugin = crate::OpenChorus::default();
            let (params, shared) = (plugin.params.clone(), plugin.shared.clone());
            shared.channels.store(2, Ordering::Relaxed);
            shared.tempo.store(120.0, Ordering::Relaxed);
            let mut editor = ChorusEditor::new(params.clone(), shared.clone());
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            editor.gui = Some(window.gui());
            let mode = params.mode.value().mode();
            let voices = params.voices.value() as usize;
            window.frame(vec![], |ui| editor.draw(ui));
            editor.history.clear();
            for i in 0..HISTORY {
                for v in 0..voices {
                    let phase = i as f32 / 60.0 * params.rate.value() + v as f32 / voices as f32;
                    shared.voice_gain[v].store(1.0, Ordering::Relaxed);
                    shared.voice_phase[v].store(phase.fract(), Ordering::Relaxed);
                    for (c, delay) in shared.voice_delay[v].iter().enumerate() {
                        let lfo = shape_value(mode.shape(), (phase + c as f32 * params.spread.value() / 360.0).fract() as f64);
                        let ms = voice_delay_ms(mode, v, voices, params.delay.value(), params.depth.value(), lfo, 0.0);
                        delay.store(ms, Ordering::Relaxed);
                    }
                }
                editor.history.push_back(Snapshot::read(&shared));
            }
            for (peak, db) in shared.input_peak.iter().chain(&shared.output_peak).zip([-12.0, -9.0, -10.0, -5.0]) {
                peak.store(db, Ordering::Relaxed);
            }
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            for control in [
                "CLASSIC",
                "RATE: ",
                "SYNC",
                "DEPTH: ",
                "VOICES: ",
                "SPREAD: ",
                "DELAY: ",
                "FEEDBACK: ",
                "LOW CUT: ",
                "BBD",
                "MIX: ",
                "WIDTH: ",
                "OUTPUT: ",
            ] {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }
}
