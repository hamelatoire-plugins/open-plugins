use crate::echo::{echo_taps, mix_gains, Mode, MAX_TIME_MS};
use crate::presets::{KEPT, PRESETS};
use crate::{ms_to_string, DelayParams, ModeParam, OpenDelay, Shared, FLOOR_DB};
use egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use look::{choice, duck_meter, header, in_out_meters, mix_bar, panel, panel_title, set, title, together, Knob, Theme};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;
use update_notice::{Product, Updates};
use user_presets::PresetMenu;

/// The family's look, in the plugin's own accent (ADR 0018 at the root).
const THEME: Theme = Theme::new(Color32::from_rgb(110, 200, 220));
/// The left channel's echoes, and the right's.
const SIDE: [Color32; 2] = [Color32::from_rgb(110, 200, 220), Color32::from_rgb(240, 170, 90)];
const DRY: Color32 = Color32::from_gray(150);

/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-delay", name: "OpenDelay", version: env!("CARGO_PKG_VERSION") };
const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(1000.0, 620.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(960.0, 580.0);

/// The main row of knobs along the bottom, and the slim one under it.
const MAIN_HEIGHT: f32 = 124.0;
const SLIM_HEIGHT: f32 = 52.0;

const METER_MIN: f32 = -60.0;
const METER_MAX: f32 = 6.0;
const FALL_DB_PER_SECOND: f32 = 30.0;
/// How fast the drawn ducking recovers, in units of gain per second.
const DUCK_RISE_PER_SECOND: f32 = 3.0;
/// Echoes quieter than this aren't drawn (-40 dB).
const TAP_FLOOR: f32 = 0.01;

pub type Editor = EguiEditor<DelayEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<DelayParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        DelayEditor::new(params, shared),
    )
}

/// The meters as drawn: they jump up to a new peak and fall back slowly, and the ducking jumps
/// down and comes back up slowly.
struct Meters {
    input: [f32; 2],
    output: [f32; 2],
    duck: f32,
    last: Option<Instant>,
}

impl Default for Meters {
    fn default() -> Self {
        Self { input: [FLOOR_DB; 2], output: [FLOOR_DB; 2], duck: 1.0, last: None }
    }
}

impl Meters {
    fn update(&mut self, shared: &Shared) {
        let now = Instant::now();
        let seconds = self.last.map_or(0.0, |t| (now - t).as_secs_f32());
        self.last = Some(now);
        let fall = seconds * FALL_DB_PER_SECOND;
        for c in 0..2 {
            self.input[c] = (self.input[c] - fall).max(shared.input_peak[c].swap(FLOOR_DB, Ordering::Relaxed));
            self.output[c] = (self.output[c] - fall).max(shared.output_peak[c].swap(FLOOR_DB, Ordering::Relaxed));
        }
        let duck = shared.duck_gain.swap(1.0, Ordering::Relaxed);
        self.duck = (self.duck + seconds * DUCK_RISE_PER_SECOND).min(duck).min(1.0);
    }
}

pub struct DelayEditor {
    params: Arc<DelayParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    meters: Meters,
    /// The preset menu, with the user presets (ADR 0016).
    presets: PresetMenu,
    /// The header's update menu and the opt-in check (ADR 0018).
    updates: Updates,
}

impl NiceEguiApp for DelayEditor {
    fn build(
        &mut self,
        ctx: egui::Context,
        gui: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        THEME.apply(&ctx);
        self.gui = Some(gui);
        self.presets.refresh();
        // Only does anything if the user has turned the update check on (ADR 0018).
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

impl DelayEditor {
    fn new(params: Arc<DelayParams>, shared: Arc<Shared>) -> Self {
        Self {
            presets: PresetMenu::new(OpenDelay::NAME, OpenDelay::CLAP_ID, &KEPT, params.user_preset.clone()),
            params,
            shared,
            gui: None,
            meters: Meters::default(),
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
        let meters = &self.meters;
        ui.ctx().request_repaint();

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                top_bar(ui, gui, setter, params, &mut self.presets, &mut self.updates);
                ui.add_space(6.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let gap = 10.0;
                let slim = Rect::from_min_max(Pos2::new(full.left(), full.bottom() - SLIM_HEIGHT), full.max);
                let main =
                    Rect::from_min_max(Pos2::new(full.left(), slim.top() - gap - MAIN_HEIGHT), Pos2::new(full.right(), slim.top() - gap));
                let top = Rect::from_min_max(full.min, Pos2::new(full.right(), main.top() - gap));
                let meters_rect = Rect::from_min_max(Pos2::new(top.right() - 150.0, top.top()), top.max);
                let taps_rect = Rect::from_min_max(top.min, Pos2::new(meters_rect.left() - gap, top.bottom()));

                taps_view(ui, taps_rect, params, shared, meters.duck);
                level_meters(ui, meters_rect, meters, shared, params);
                main_controls(ui, setter, main, params, shared);
                slim_controls(ui, setter, slim, params);
            });
        });
    }
}

/// The host's tempo, if it gives one.
fn host_tempo(shared: &Shared) -> Option<f64> {
    let tempo = shared.tempo.load(Ordering::Relaxed);
    (tempo > 0.0).then_some(tempo as f64)
}

fn top_bar(
    ui: &mut egui::Ui,
    gui: &GuiContext,
    setter: &ParamSetter,
    params: &DelayParams,
    presets: &mut PresetMenu,
    updates: &mut Updates,
) {
    header(ui, |ui| {
        title(ui, &THEME, "OPEN DELAY");
        ui.add_space(14.0);
        let mode = params.mode.value();
        for (m, text, hover) in [
            (ModeParam::Stereo, "STEREO", "Each side echoes itself, both at the same time"),
            (ModeParam::PingPong, "PING-PONG", "The input, summed to mono, echoes left, then right, then left..."),
            (ModeParam::Dual, "DUAL", "Each side echoes itself at its own time"),
        ] {
            if choice(ui, mode == m, text, hover, 80.0).clicked() && mode != m {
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

/// A grid step in ms that gives about `lines` lines across `span` ms.
fn nice_step(span: f32, lines: f32) -> f32 {
    let raw = span / lines;
    let power = 10f32.powf(raw.log10().floor());
    let m = raw / power;
    power
        * if m < 1.5 {
            1.0
        } else if m < 3.5 {
            2.0
        } else if m < 7.5 {
            5.0
        } else {
            10.0
        }
}

/// The echoes of one hit: the dry hit at 0, then each echo, left above the line and right
/// below, as tall as it is loud. Ghosts show how loud the echoes would be without ducking.
fn taps_view(ui: &mut egui::Ui, rect: Rect, params: &DelayParams, shared: &Shared, duck: f32) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.graph);
    let plot = Rect::from_min_max(rect.min + Vec2::new(16.0, 34.0), rect.max - Vec2::new(16.0, 26.0));
    let stereo = shared.channels.load(Ordering::Relaxed) > 1;
    let tempo = host_tempo(shared);
    let block = params.block_settings(tempo);
    let times = block.line_times_ms();
    let feedback = params.feedback.value();
    let longest = if block.mode == Mode::Dual && stereo { times[0].max(times[1]) } else { times[0] };

    // Show up to where the echoes fade out, but at least two and a half echoes.
    let mut last = 0.0f32;
    echo_taps(&block, feedback, if stereo { 2 } else { 1 }, longest * 24.0, TAP_FLOOR, |t| last = last.max(t.time_ms));
    let span = (last * 1.08).max(longest * 2.5).min(MAX_TIME_MS * 24.0);
    let x_of = |ms: f32| plot.left() + ms / span * plot.width();
    let mid = plot.center().y;
    let half = plot.height() * 0.5 - 4.0;

    // The grid: beats when synced, round ms otherwise.
    if params.sync.value() {
        let beat = 60_000.0 / crate::sync::tempo_or_default(tempo) as f32;
        let every = if span / beat > 48.0 { 4 } else { 1 };
        let mut i = 0;
        while i as f32 * beat <= span {
            let x = x_of(i as f32 * beat);
            let bar = i % 4 == 0;
            painter.line_segment(
                [Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())],
                Stroke::new(1.0, if bar { THEME.grid } else { THEME.faint }),
            );
            if bar && i > 0 {
                painter.text(
                    Pos2::new(x + 3.0, plot.bottom() + 4.0),
                    Align2::LEFT_TOP,
                    format!("bar {}", i / 4 + 1),
                    FontId::proportional(10.0),
                    THEME.dim,
                );
            }
            i += every;
        }
    } else {
        let step = nice_step(span, 8.0);
        let mut ms = 0.0;
        while ms <= span {
            let x = x_of(ms);
            painter.line_segment([Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())], Stroke::new(1.0, THEME.faint));
            if ms > 0.0 {
                let text = if step >= 1000.0 { format!("{} s", ms / 1000.0) } else { format!("{ms:.0}") };
                painter.text(Pos2::new(x + 3.0, plot.bottom() + 4.0), Align2::LEFT_TOP, text, FontId::proportional(10.0), THEME.dim);
            }
            ms += step;
        }
        painter.text(Pos2::new(plot.left() + 3.0, plot.bottom() + 4.0), Align2::LEFT_TOP, "ms", FontId::proportional(10.0), THEME.dim);
    }
    painter.line_segment([Pos2::new(plot.left(), mid), Pos2::new(plot.right(), mid)], Stroke::new(1.0, THEME.grid));
    if stereo {
        painter.text(Pos2::new(plot.right(), plot.top()), Align2::RIGHT_TOP, "L", FontId::proportional(11.0), SIDE[0]);
        painter.text(Pos2::new(plot.right(), plot.bottom()), Align2::RIGHT_BOTTOM, "R", FontId::proportional(11.0), SIDE[1]);
    }

    // The dry hit, then the echoes, scaled by the mix.
    let (dry_gain, wet_gain) = mix_gains(params.mix.value());
    let width = (plot.width() / span * longest * 0.25).clamp(2.0, 6.0);
    let stem = |x: f32, gain: f32, channel: usize, color: Color32, filled: bool| {
        let h = gain.clamp(0.0, 1.0) * half;
        let r = if channel == 0 {
            Rect::from_min_max(Pos2::new(x - width * 0.5, mid - h), Pos2::new(x + width * 0.5, mid))
        } else {
            Rect::from_min_max(Pos2::new(x - width * 0.5, mid), Pos2::new(x + width * 0.5, mid + h))
        };
        if filled {
            painter.rect_filled(r, 1.0, color);
        } else {
            painter.rect_stroke(r, 1.0, Stroke::new(1.0, color), egui::StrokeKind::Inside);
        }
    };
    for c in 0..if stereo { 2 } else { 1 } {
        if dry_gain > 0.0 {
            stem(x_of(0.0), dry_gain, c, DRY, true);
        }
    }
    echo_taps(&block, feedback, if stereo { 2 } else { 1 }, span, TAP_FLOOR, |t| {
        let x = x_of(t.time_ms);
        let color = SIDE[t.channel];
        if duck < 0.999 {
            stem(x, t.gain * wet_gain, t.channel, color.gamma_multiply(0.5), false);
        }
        stem(x, t.gain * wet_gain * duck, t.channel, color, true);
    });

    painter.text(rect.left_top() + Vec2::new(12.0, 8.0), Align2::LEFT_TOP, "ECHOES", FontId::proportional(12.0), THEME.label);
    let describe = |c: usize| {
        let ms = ms_to_string(times[c]);
        if params.sync.value() {
            let note = if c == 0 { params.division.to_string() } else { params.division_right.to_string() };
            format!("{note}  ({ms})")
        } else {
            ms
        }
    };
    let summary = if block.mode == Mode::Dual && stereo { format!("L {}    R {}", describe(0), describe(1)) } else { describe(0) };
    // The tempo sits with the time it sets; a host that gives none means 120 BPM (ADR 0004).
    let summary = match tempo {
        Some(tempo) => format!("{summary}  ·  {tempo:.1} BPM"),
        None => format!("{summary}  ·  120 BPM (no host)"),
    };
    let color = if shared.playing.load(Ordering::Relaxed) { THEME.accent } else { THEME.text };
    painter.text(rect.right_top() + Vec2::new(-12.0, 8.0), Align2::RIGHT_TOP, summary, FontId::proportional(12.0), color);
    let mut tags = Vec::new();
    if params.wobble.value() > 0.0 {
        tags.push("wow & flutter");
    }
    if params.drive.value() > 0.0 {
        tags.push("tape drive");
    }
    if params.bbd.value() {
        tags.push("BBD");
    }
    if params.mod_depth.value() > 0.0 {
        tags.push("modulation");
    }
    if duck < 0.999 {
        tags.push("ducking");
    }
    if !tags.is_empty() {
        painter.text(rect.left_top() + Vec2::new(80.0, 8.0), Align2::LEFT_TOP, tags.join("  ·  "), FontId::proportional(12.0), THEME.dim);
    }
}

fn level_meters(ui: &mut egui::Ui, rect: Rect, meters: &Meters, shared: &Shared, params: &DelayParams) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.panel);
    let channels = shared.channels.load(Ordering::Relaxed).clamp(1, 2);
    // The mix as a dry/wet bar along the bottom.
    let mix_area =
        Rect::from_min_max(Pos2::new(rect.left() + 10.0, rect.bottom() - 18.0), Pos2::new(rect.right() - 10.0, rect.bottom() - 12.0));
    let bars = Rect::from_min_max(rect.min + Vec2::new(8.0, 30.0), Pos2::new(rect.right() - 8.0, mix_area.top() - 44.0));
    let (levels, duck) = bars.split_left_right_at_fraction(2.0 / 3.0);
    in_out_meters(&painter, &THEME, levels, METER_MIN..=METER_MAX, &meters.input[..channels], &meters.output[..channels]);
    // The ducking: how far the echoes are pushed down.
    duck_meter(&painter, &THEME, duck, 1.0 - meters.duck);
    mix_bar(&painter, &THEME, mix_area, params.mix.value(), "DRY", "WET");
}

/// The main row: the time, the feedback with its tone, and the output.
fn main_controls(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &DelayParams, shared: &Shared) {
    let gap = 10.0;
    let width = (rect.width() - 2.0 * gap) / 3.0;
    let cell = width / 3.0;
    let [time_rect, loop_rect, out_rect] = std::array::from_fn(|i| {
        Rect::from_min_size(Pos2::new(rect.left() + i as f32 * (width + gap), rect.top()), Vec2::new(width, rect.height()))
    });
    for (r, title) in [(time_rect, "TIME"), (loop_rect, "FEEDBACK"), (out_rect, "OUTPUT")] {
        panel(ui.painter(), r, THEME.panel);
        panel_title(ui.painter(), &THEME, r, title);
    }
    let knob_area = |r: Rect, i: usize| Rect::from_min_size(Pos2::new(r.left() + cell * i as f32, r.top() + 30.0), Vec2::new(cell, 84.0));
    let stereo = shared.channels.load(Ordering::Relaxed) > 1;
    let dual = params.mode.value() == ModeParam::Dual && stereo;

    // The switch sits beside the time it changes; the right side's time only counts in Dual.
    let sync = params.sync.value();
    let left_label = if dual { "LEFT" } else { "TIME" };
    let (left_area, right_area) = (knob_area(time_rect, 0), knob_area(time_rect, 2));
    if sync {
        let hover = "The delay as a note length at the host's tempo. A bar is four beats";
        Knob::new(&params.division, left_label).hover(hover).show(ui, setter, &THEME, left_area);
    } else {
        Knob::new(&params.time, left_label).hover("The delay time. Type a value like 375 ms or 1.2 s").show(ui, setter, &THEME, left_area);
    }
    {
        let w = 72.0;
        let middle = knob_area(time_rect, 1).center().x;
        let area = Rect::from_min_size(Pos2::new(middle - w / 2.0, time_rect.top() + 34.0), Vec2::new(w, 66.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
        child.spacing_mut().item_spacing = Vec2::new(4.0, 8.0);
        if choice(&mut child, !sync, "MS", "A free time in ms", w).clicked() && sync {
            set(setter, &params.sync, false);
        }
        if choice(&mut child, sync, "SYNC", "A note length at the host's tempo: straight, dotted or triplet", w).clicked() && !sync {
            set(setter, &params.sync, true);
        }
    }
    if sync {
        let hover = "The right side's note length, in Dual mode";
        Knob::new(&params.division_right, "RIGHT").hover(hover).active(dual).show(ui, setter, &THEME, right_area);
    } else {
        let hover = "The right side's delay time, in Dual mode";
        Knob::new(&params.time_right, "RIGHT").hover(hover).active(dual).show(ui, setter, &THEME, right_area);
    }

    let hover = "How much of each echo comes back as the next one";
    Knob::new(&params.feedback, "FEEDBACK").hover(hover).show(ui, setter, &THEME, knob_area(loop_rect, 0));
    let hover = "A high-pass in the loop: each repeat gets thinner";
    Knob::new(&params.low_cut, "LOW CUT").hover(hover).show(ui, setter, &THEME, knob_area(loop_rect, 1));
    let hover = "A low-pass in the loop: each repeat gets darker";
    Knob::new(&params.high_cut, "HIGH CUT").hover(hover).show(ui, setter, &THEME, knob_area(loop_rect, 2));
    let hover =
        "Voices the loop as a bucket-brigade chip: each repeat is sampled at the chip's clock and band-limited, so long delays are darker";
    header_toggle(ui, setter, &params.bbd, "BBD", hover, loop_rect);

    let hover = "Dry against wet: the dry stays full up to 50%, the wet is full from 50%. 0% is the dry signal untouched";
    Knob::new(&params.mix, "MIX").hover(hover).show(ui, setter, &THEME, knob_area(out_rect, 0));
    let hover = "The echoes' stereo width. 0% is mono, 200% twice as wide";
    Knob::new(&params.width, "WIDTH").hover(hover).origin(1.0).active(stereo).show(ui, setter, &THEME, knob_area(out_rect, 1));
    Knob::new(&params.output, "OUTPUT").hover("The level after the mix").origin(0.0).show(ui, setter, &THEME, knob_area(out_rect, 2));
    let hover = "When the host bypasses the plugin, the echoes ring out instead of stopping";
    header_toggle(ui, setter, &params.trails, "TRAILS", hover, out_rect);
}

/// The slim row: what colours the echoes and moves them out of the way, all off by default.
fn slim_controls(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &DelayParams) {
    let areas = slim_row(ui, rect, &[("TAPE", 58.0, 2), ("MODULATION", 96.0, 2), ("DUCKING", 78.0, 2)]);
    let hover = "Wow and flutter: the tape's speed wobbles, bending the echoes' pitch";
    Knob::new(&params.wobble, "WOW").hover(hover).beside().show(ui, setter, &THEME, areas[0]);
    let hover = "Tape saturation in the loop: rounds off loud repeats, more with each pass";
    Knob::new(&params.drive, "DRIVE").hover(hover).beside().show(ui, setter, &THEME, areas[1]);

    let modulated = params.mod_depth.value() > 0.0;
    let hover = "Sweeps the delay time by this much, so the echoes' pitch bends like a chorus";
    Knob::new(&params.mod_depth, "DEPTH").hover(hover).beside().show(ui, setter, &THEME, areas[2]);
    let hover = "How fast the modulation sweeps";
    Knob::new(&params.mod_rate, "RATE").hover(hover).active(modulated).beside().show(ui, setter, &THEME, areas[3]);

    let ducked = params.duck.value() > 0.0;
    let hover = "Pushes the echoes down while you play, and lets them back up in the gaps";
    Knob::new(&params.duck, "DUCK").hover(hover).beside().show(ui, setter, &THEME, areas[4]);
    let hover = "How fast the ducked echoes come back up once you stop";
    Knob::new(&params.duck_release, "RELEASE").hover(hover).active(ducked).beside().show(ui, setter, &THEME, areas[5]);
}

/// The slim row under the main one: sections with their title at the left, `(title, its width,
/// its knobs)`, sharing `rect`'s width. Returns where each knob goes, in order.
fn slim_row(ui: &egui::Ui, rect: Rect, sections: &[(&str, f32, usize)]) -> Vec<Rect> {
    let gap = 10.0;
    let titles: f32 = sections.iter().map(|&(_, width, _)| width).sum();
    let knobs: usize = sections.iter().map(|&(_, _, knobs)| knobs).sum();
    let cell = (rect.width() - (sections.len() - 1) as f32 * gap - titles) / knobs as f32;
    let mut left = rect.left();
    let mut areas = Vec::with_capacity(knobs);
    for &(title, width, knobs) in sections {
        let r = Rect::from_min_size(Pos2::new(left, rect.top()), Vec2::new(width + knobs as f32 * cell, rect.height()));
        left = r.right() + gap;
        panel(ui.painter(), r, THEME.panel);
        let at = Pos2::new(r.left() + 12.0, r.center().y);
        ui.painter().text(at, Align2::LEFT_CENTER, title, FontId::proportional(12.0), THEME.label);
        for i in 0..knobs {
            areas.push(Rect::from_min_size(
                Pos2::new(r.left() + width + i as f32 * cell, r.top() + 6.0),
                Vec2::new(cell, r.height() - 12.0),
            ));
        }
    }
    areas
}

/// A small on/off switch at the right of a section's title row.
fn header_toggle(ui: &mut egui::Ui, setter: &ParamSetter, param: &BoolParam, text: &str, hover: &str, section: Rect) {
    let on = param.value();
    let area = Rect::from_min_size(Pos2::new(section.right() - 68.0, section.top() + 5.0), Vec2::new(60.0, 20.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
    let button = egui::Button::selectable(on, RichText::new(text).size(11.0)).wrap_mode(egui::TextWrapMode::Extend);
    if child.add_sized(area.size(), button).on_hover_text(hover).clicked() {
        set(setter, param, !on);
    }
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
        for (name, colour) in [
            ("LABEL", THEME.label),
            ("DIM", THEME.dim),
            ("TEXT", THEME.text),
            ("ACCENT", THEME.accent),
            ("NEGATIVE", THEME.negative),
            ("DRY", DRY),
        ] {
            for panel in PANELS {
                let ratio = contrast(rgb(colour), rgb(panel));
                assert!(ratio >= 4.5, "{name} on {panel:?}: {ratio:.2}");
            }
        }
    }

    #[test]
    fn dim_is_the_darkest_grey_that_passes() {
        let panels = PANELS.map(rgb);
        assert_eq!(smallest_grey_for(4.5, &panels), Some(THEME.dim.r()));
    }

    #[test]
    fn a_disabled_knob_stays_darker_than_quiet_text() {
        assert!(THEME.off.r() < THEME.dim.r());
    }

    #[test]
    fn the_two_sides_and_the_two_arc_colours_stay_apart_for_colour_blind_eyes() {
        for (a, b) in [(SIDE[0], SIDE[1]), (THEME.accent, THEME.negative)] {
            assert!(delta_e(linear(rgb(a)), linear(rgb(b))) > 30.0);
            for kind in ["protan", "deutan", "tritan"] {
                let d = delta_e(simulate(rgb(a), kind), simulate(rgb(b), kind));
                assert!(d > 20.0, "{a:?} and {b:?} under {kind}: {d:.1}");
            }
        }
    }

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, mode, picture) in [
            (MIN_SIZE, ModeParam::Dual, "delay-smallest"),
            (WINDOW_SIZE, ModeParam::Stereo, "delay"),
            (WINDOW_SIZE, ModeParam::PingPong, "delay-ping-pong"),
        ] {
            let plugin = crate::OpenDelay::default();
            let (params, shared) = (plugin.params.clone(), plugin.shared.clone());
            // SAFETY: the parameter outlives the call, and nothing else reads it meanwhile.
            unsafe { params.mode.as_ptr()._internal_set_normalized_value(params.mode.preview_normalized(mode)) };
            shared.channels.store(2, Ordering::Relaxed);
            shared.tempo.store(120.0, Ordering::Relaxed);
            let mut editor = DelayEditor::new(params, shared.clone());
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            editor.gui = Some(window.gui());
            window.frame(vec![], |ui| editor.draw(ui));
            for (peak, db) in shared.input_peak.iter().chain(&shared.output_peak).zip([-12.0, -9.0, -10.0, -5.0]) {
                peak.store(db, Ordering::Relaxed);
            }
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
            if picture != "delay-smallest" {
                continue;
            }
            let names = window.tab_through(|ui| editor.draw(ui));
            for control in [
                "STEREO",
                "LEFT: ",
                "SYNC",
                "RIGHT: ",
                "FEEDBACK: ",
                "LOW CUT: ",
                "HIGH CUT: ",
                "BBD",
                "MIX: ",
                "WIDTH: ",
                "OUTPUT: ",
                "TRAILS",
                "WOW: ",
                "DRIVE: ",
                "DEPTH: ",
                "RATE: ",
                "DUCK: ",
                "RELEASE: ",
            ] {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }
}
