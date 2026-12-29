use crate::dsp::wear::DROPOUT_DB;
use crate::dsp::wobble::MAX_EXCURSION_MS;
use crate::presets::{KEPT, PRESETS};
use crate::{DistortionParam, LofiParams, MainsParam, NoiseKindParam, OpenLofi, OversamplingParam, Shared, FLOOR_DB};
use egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Role, Sense, Shape as Path, Stroke, Vec2, WidgetInfo};
use look::{choice, in_out_meters, mix, panel, set, title, Knob, Theme};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::f32::consts::PI;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;
use update_notice::{Product, Updates};
use user_presets::PresetMenu;

/// The family's look, in the plugin's own accent (ADR 0018 at the root).
const THEME: Theme = Theme::new(Color32::from_rgb(232, 168, 92)).with_negative(Color32::from_rgb(120, 180, 200));
/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-lofi", name: "OpenLofi", version: env!("CARGO_PKG_VERSION") };

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(1040.0, 600.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(1000.0, 580.0);

const METER_MIN: f32 = -60.0;
const METER_MAX: f32 = 6.0;
const FALL_DB_PER_SECOND: f32 = 30.0;

pub type Editor = EguiEditor<LofiEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<LofiParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        LofiEditor::new(params, shared),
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

pub struct LofiEditor {
    params: Arc<LofiParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    /// The opt-in update notice (ADR 0017 at the repository's root).
    updates: Updates,
    meters: Meters,
    /// The preset menu, with the user presets (ADR 0016).
    presets: PresetMenu,
}

impl NiceEguiApp for LofiEditor {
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

impl LofiEditor {
    fn new(params: Arc<LofiParams>, shared: Arc<Shared>) -> Self {
        Self {
            presets: PresetMenu::new(OpenLofi::NAME, OpenLofi::CLAP_ID, &KEPT, params.user_preset.clone()),
            params,
            shared,
            gui: None,
            updates: Updates::new(PRODUCT),
            meters: Meters::default(),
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
                top_bar(ui, gui, params, shared, &mut self.presets, &mut self.updates);
                ui.add_space(6.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let gap = 10.0;
                let w = (full.width() - 3.0 * gap) / 4.0;
                let h = (full.height() - gap) / 2.0;
                let cell = |col: usize, row: usize| {
                    Rect::from_min_size(
                        Pos2::new(full.left() + col as f32 * (w + gap), full.top() + row as f32 * (h + gap)),
                        Vec2::new(w, h),
                    )
                };
                wobble_panel(ui, setter, cell(0, 0), params, shared);
                saturate_panel(ui, setter, cell(1, 0), params, shared);
                wear_panel(ui, setter, cell(2, 0), params, shared);
                degrade_panel(ui, setter, cell(3, 0), params, shared);
                // Noise has the most knobs, so it takes some of its row's width from the others.
                let mut left = full.left();
                let [noise, tone, space, global] = [1.27, 1.02, 0.82, 0.89].map(|share| {
                    let rect = Rect::from_min_size(Pos2::new(left, full.top() + h + gap), Vec2::new(w * share, h));
                    left = rect.right() + gap;
                    rect
                });
                noise_panel(ui, setter, noise, params, shared);
                tone_panel(ui, setter, tone, params, shared);
                space_panel(ui, setter, space, params, shared);
                global_panel(ui, setter, global, params, shared, meters);
            });
        });
    }
}

fn top_bar(ui: &mut egui::Ui, gui: &GuiContext, params: &LofiParams, shared: &Shared, presets: &mut PresetMenu, updates: &mut Updates) {
    ui.horizontal(|ui| {
        title(ui, &THEME, "OPEN LO-FI");
        ui.add_space(20.0);
        ui.label(RichText::new("PRESET").color(THEME.label));
        presets.ui(ui, params, gui, &PRESETS);
        updates.menu(ui);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let latency = shared.latency.load(Ordering::Relaxed);
            let sr = shared.sample_rate.load(Ordering::Relaxed).max(1.0);
            ui.label(RichText::new(format!("latency {:.1} ms", latency as f32 * 1000.0 / sr)).color(THEME.dim)).on_hover_text(
                "The wobble's still delay plus the oversampling. The host makes up for it, and the dry signal is delayed to match",
            );
        });
    });
}

/// A module's panel: its background, its switch and name in the header, and the knob cells.
/// Returns whether the module is on.
fn module_panel(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, title: &str, hover: &str, on: &BoolParam, fade: f32) -> bool {
    let enabled = on.value();
    ui.painter().rect_filled(rect, 6.0, if enabled { THEME.panel } else { mix(THEME.background, THEME.panel, 0.4) });
    // As wide as its name, so it leaves the rest of the header to a choice beside it.
    let name = ui.painter().layout_no_wrap(title.to_owned(), FontId::proportional(13.0), THEME.text).size().x;
    let switch = Rect::from_min_size(rect.left_top() + Vec2::new(10.0, 8.0), Vec2::new(21.0 + name + 5.0, 20.0));
    let id = ui.scope_id().with(title);
    let response = ui.interact(switch, id, Sense::click()).on_hover_text(hover);
    if response.clicked() {
        set(setter, on, !enabled);
    }
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, enabled, title));
    if response.has_focus() {
        ui.painter().rect_stroke(switch, 4.0, Stroke::new(1.5, Color32::WHITE), egui::StrokeKind::Inside);
    }
    let led = switch.left_center() + Vec2::new(7.0, 0.0);
    ui.painter().circle_filled(led, 6.0, THEME.graph);
    ui.painter().circle_filled(led, 4.5, mix(THEME.off, THEME.accent, fade));
    ui.painter().text(
        led + Vec2::new(14.0, 0.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(13.0),
        if enabled { THEME.text } else { THEME.label },
    );
    enabled
}

/// The rect of knob `i` of `n` across a panel.
fn knob_area(rect: Rect, i: usize, n: usize, row: usize) -> Rect {
    let w = (rect.width() - 12.0) / n as f32;
    Rect::from_min_size(Pos2::new(rect.left() + 6.0 + w * i as f32, rect.top() + 40.0 + row as f32 * 96.0), Vec2::new(w, 84.0))
}

/// The area of a display beside the Drift knob at the end of the second row.
fn beside_drift(rect: Rect) -> Rect {
    knob_area(rect, 0, 3, 1).union(knob_area(rect, 1, 3, 1)).shrink2(Vec2::new(10.0, 8.0))
}

/// Where the drift has a module's settings while it's on. Off, they rest at the knobs.
fn wander<const N: usize>(on: bool, atomics: &[AtomicF32; N]) -> [f32; N] {
    atomics.each_ref().map(|a| if on { a.load(Ordering::Relaxed) } else { 0.0 })
}

fn fade(shared: &Shared, module: usize) -> f32 {
    shared.module_fade[module].load(Ordering::Relaxed)
}

fn wobble_panel(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &LofiParams, shared: &Shared) {
    let on =
        module_panel(ui, setter, rect, "WOBBLE", "Tape wow and flutter: the pitch drifts and warbles", &params.wobble_on, fade(shared, 0));
    Knob::new(&params.wobble_amount, "AMOUNT").hover("How far the wobble moves the pitch. Scaled by the Lo-fi macro").active(on).show(
        ui,
        setter,
        &THEME,
        knob_area(rect, 0, 3, 0),
    );
    Knob::new(&params.wow, "WOW").hover("A slow, wide pitch sway, like an off-centre reel").active(on).show(
        ui,
        setter,
        &THEME,
        knob_area(rect, 1, 3, 0),
    );
    Knob::new(&params.flutter, "FLUTTER").hover("A fast, fine warble, like a worn capstan").active(on).show(
        ui,
        setter,
        &THEME,
        knob_area(rect, 2, 3, 0),
    );
    Knob::new(&params.drift, "DRIFT").hover("A random wander on top, which also makes the wow's speed unsteady").active(on).show(
        ui,
        setter,
        &THEME,
        knob_area(rect, 0, 3, 1),
    );
    let stereo = shared.channels.load(Ordering::Relaxed) > 1;
    Knob::new(&params.wobble_stereo, "STEREO")
        .hover("How differently the left and right channels wobble. 0% moves them together")
        .active(on && stereo)
        .show(ui, setter, &THEME, knob_area(rect, 1, 3, 1));

    // Where each channel's pitch sits in the wobble's range.
    let area = knob_area(rect, 2, 3, 1).shrink2(Vec2::new(10.0, 6.0));
    let painter = ui.painter();
    painter.rect_filled(area, 4.0, THEME.graph);
    painter.line_segment([area.center_top(), area.center_bottom()], Stroke::new(1.0, THEME.grid));
    let ms = shared.wobble_ms.each_ref().map(|a| a.load(Ordering::Relaxed));
    for (c, ms) in ms.iter().enumerate().take(if stereo { 2 } else { 1 }) {
        let x = area.center().x + (ms / MAX_EXCURSION_MS).clamp(-1.0, 1.0) * area.width() * 0.5;
        let y = area.top() + area.height() * (0.35 + 0.3 * c as f32);
        painter.circle_filled(Pos2::new(x, y), 4.0, if on { THEME.accent.gamma_multiply(1.0 - 0.4 * c as f32) } else { THEME.dim });
    }
    painter.text(area.center_bottom() + Vec2::new(0.0, -2.0), Align2::CENTER_BOTTOM, "delay", FontId::proportional(10.0), THEME.dim);
}

fn saturate_panel(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &LofiParams, shared: &Shared) {
    let on = module_panel(
        ui,
        setter,
        rect,
        "SATURATE",
        "Distortion: soft tape, a broken speaker or a cassette four-track, oversampled to keep it clean of aliasing",
        &params.saturate_on,
        fade(shared, 1),
    );
    Knob::new(&params.saturate_amount, "AMOUNT").hover("How much of the saturated sound. Scaled by the Lo-fi macro").active(on).show(
        ui,
        setter,
        &THEME,
        knob_area(rect, 0, 3, 0),
    );
    Knob::new(&params.drive, "DRIVE")
        .hover("How hard the signal is pushed into the distortion. The level is kept about the same")
        .active(on)
        .show(ui, setter, &THEME, knob_area(rect, 1, 3, 0));

    Knob::new(&params.saturate_drift, "DRIFT")
        .spoken("Saturate drift")
        .hover("How far the drive wanders by itself, slowly and at random: up to 9 dB either way")
        .active(on)
        .show(ui, setter, &THEME, knob_area(rect, 2, 3, 1));

    // The curve at the current drive.
    let area = knob_area(rect, 2, 3, 0).shrink2(Vec2::new(8.0, 4.0));
    let painter = ui.painter();
    painter.rect_filled(area, 4.0, THEME.graph);
    let s = params.settings().saturate.drifted(wander(on, &shared.saturate_wander));
    let drive = 10f32.powf(s.drive_db / 20.0);
    let amount = s.amount;
    let points: Vec<Pos2> = (0..=60)
        .map(|i| {
            let x = -1.0 + 2.0 * i as f32 / 60.0;
            let y = x + amount * (s.kind.curve(x, drive) - x);
            Pos2::new(area.center().x + x * area.width() * 0.45, area.center().y - y.clamp(-1.0, 1.0) * area.height() * 0.45)
        })
        .collect();
    painter.line_segment([area.left_bottom(), area.right_top()], Stroke::new(1.0, THEME.grid));
    painter.add(Path::line(points, Stroke::new(2.0, if on { THEME.accent } else { THEME.dim })));

    let row = knob_area(rect, 0, 3, 1).union(knob_area(rect, 1, 3, 1));
    let mut child = ui.new_child(
        egui::UiBuilder::new().max_rect(Rect::from_min_size(row.min + Vec2::new(10.0, 10.0), Vec2::new(row.width() - 10.0, 60.0))),
    );
    child.label(RichText::new("OVERSAMPLING").size(11.0).color(THEME.label));
    child.spacing_mut().item_spacing.x = 4.0;
    child.horizontal(|ui| {
        let current = params.oversampling.value();
        for (value, text) in [(OversamplingParam::X1, "OFF"), (OversamplingParam::X2, "2x"), (OversamplingParam::X4, "4x")] {
            if choice(
                ui,
                current == value,
                text,
                "Runs the saturation at a higher rate so its harmonics don't fold back. Higher is cleaner but adds latency and CPU",
                (row.width() - 18.0) / 3.0,
            )
            .clicked()
                && current != value
            {
                set(setter, &params.oversampling, value);
            }
        }
    });
    distortion_choice(ui, setter, rect, params);
}

/// Which distortion Saturate uses, across the bottom of its panel.
fn distortion_choice(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &LofiParams) {
    let row = Rect::from_min_max(Pos2::new(rect.left() + 10.0, knob_area(rect, 0, 1, 1).bottom() + 6.0), rect.max - Vec2::new(10.0, 6.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(row));
    child.spacing_mut().item_spacing.x = 4.0;
    child.horizontal(|ui| {
        let current = params.saturate_kind.value();
        for (value, text, hover) in [
            (DistortionParam::Tape, "TAPE", "Soft tape: it thickens the sound and never quite flattens"),
            (
                DistortionParam::Speaker,
                "SPEAKER",
                "A broken speaker: a torn cone that splutters, with a part that rattles on the low notes",
            ),
            (
                DistortionParam::FourTrack,
                "4-TRACK",
                "A cassette four-track turned up too far: a clipped input, then tape that dulls and crushes loud highs",
            ),
        ] {
            if choice(ui, current == value, text, hover, (row.width() - 8.0) / 3.0).clicked() && current != value {
                set(setter, &params.saturate_kind, value);
            }
        }
    });
}

fn wear_panel(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &LofiParams, shared: &Shared) {
    let on = module_panel(
        ui,
        setter,
        rect,
        "WEAR",
        "Worn tape: the level drifts, flutters and drops out. It only ever turns the sound down",
        &params.wear_on,
        fade(shared, 2),
    );
    for (i, (param, name, hover)) in [
        (&params.wear_amount, "AMOUNT", "How deep all the level changes are. Scaled by the Lo-fi macro"),
        (&params.wear_drift, "DRIFT", "Slow, random changes in level, up to 8 dB down"),
        (&params.wear_flutter, "FLUTTER", "A faster, random tremble in level, up to 5 dB down"),
        (&params.dropouts, "DROPOUTS", "How often the sound drops out for a moment, from never to a few times a second"),
    ]
    .into_iter()
    .enumerate()
    {
        Knob::new(param, name).hover(hover).active(on).show(ui, setter, &THEME, knob_area(rect, i % 3, 3, i / 3));
    }

    let stereo = shared.channels.load(Ordering::Relaxed) > 1;
    let area = knob_area(rect, 1, 3, 1).shrink2(Vec2::new(4.0, 0.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
    let linked = params.wear_link.value();
    let hover = "On: both channels wear together. Off: each wears its own way, so the sound moves from side to side";
    if child.add_enabled_ui(stereo, |ui| choice(ui, linked, "LINK", hover, area.width())).inner.clicked() {
        set(setter, &params.wear_link, !linked);
    }

    // How far down each channel is, on the scale of the deepest dropout.
    let area = knob_area(rect, 2, 3, 1).shrink2(Vec2::new(10.0, 6.0));
    let painter = ui.painter();
    painter.rect_filled(area, 4.0, THEME.graph);
    let channels = if stereo { 2 } else { 1 };
    let bars = Rect::from_min_max(area.min + Vec2::splat(6.0), area.max - Vec2::new(6.0, 18.0));
    let width = bars.width() / channels as f32;
    for (c, db) in shared.wear_db.iter().enumerate().take(channels) {
        let loss = if on { (db.load(Ordering::Relaxed) / DROPOUT_DB).clamp(0.0, 1.0) } else { 0.0 };
        let left = bars.left() + width * c as f32;
        let bar =
            Rect::from_min_max(Pos2::new(left + 1.0, bars.top() + loss * bars.height()), Pos2::new(left + width - 1.0, bars.bottom()));
        painter.rect_filled(bar, 2.0, if on { THEME.accent.gamma_multiply(1.0 - 0.4 * c as f32) } else { THEME.off });
    }
    painter.text(area.center_bottom() + Vec2::new(0.0, -2.0), Align2::CENTER_BOTTOM, "level", FontId::proportional(10.0), THEME.dim);
}

fn degrade_panel(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &LofiParams, shared: &Shared) {
    let on = module_panel(
        ui,
        setter,
        rect,
        "DEGRADE",
        "Lower sample rate and bit depth, like an early digital sampler",
        &params.degrade_on,
        fade(shared, 3),
    );
    Knob::new(&params.degrade_amount, "AMOUNT")
        .hover("Slides from clean (24 bits at the host's rate) to the knobs' settings. Scaled by the Lo-fi macro")
        .active(on)
        .show(ui, setter, &THEME, knob_area(rect, 0, 3, 0));
    Knob::new(&params.bits, "BITS").hover("The bit depth at full amount. Fewer bits, more grit").active(on).show(
        ui,
        setter,
        &THEME,
        knob_area(rect, 1, 3, 0),
    );
    Knob::new(&params.rate, "RATE").hover("The sample rate at full amount. Lower rates alias, folding highs back down").active(on).show(
        ui,
        setter,
        &THEME,
        knob_area(rect, 2, 3, 0),
    );

    Knob::new(&params.degrade_drift, "DRIFT")
        .spoken("Degrade drift")
        .hover("How far the bits and the rate wander by themselves, slowly and at random: up to 2 bits and an octave either way")
        .active(on)
        .show(ui, setter, &THEME, knob_area(rect, 2, 3, 1));

    // A staircase of the effective bits and rate.
    let area = beside_drift(rect);
    let painter = ui.painter();
    painter.rect_filled(area, 4.0, THEME.graph);
    let s = params.settings().degrade.drifted(wander(on, &shared.degrade_wander));
    let sr = shared.sample_rate.load(Ordering::Relaxed).max(1.0);
    let ratio = s.effective_ratio(sr) as f32;
    let bits = s.effective_bits();
    let steps = 2f32.powf(bits.min(8.0) - 1.0);
    let hold = (1.0 / ratio).max(1.0);
    let n = 200;
    let mut points = Vec::with_capacity(2 * n);
    for i in 0..n {
        let t = (i as f32 / hold).floor() * hold / n as f32;
        let v = (t * 2.0 * PI).sin();
        let q = (v * steps).round() / steps;
        points.push(Pos2::new(area.left() + area.width() * i as f32 / n as f32, area.center().y - q * area.height() * 0.4));
    }
    painter.add(Path::line(points, Stroke::new(1.5, if on { THEME.accent } else { THEME.dim })));
    painter.text(
        area.left_bottom() + Vec2::new(0.0, 4.0),
        Align2::LEFT_TOP,
        format!("{bits:.1} bit  {}", crate::hz_to_string(sr * ratio)),
        FontId::proportional(10.0),
        THEME.label,
    );
}

fn noise_panel(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &LofiParams, shared: &Shared) {
    let on = module_panel(
        ui,
        setter,
        rect,
        "NOISE",
        "Crackle, hiss, rumble, scratches and mains hum, as from a worn record or a cheap radio",
        &params.noise_on,
        fade(shared, 4),
    );
    // What the noise comes from, beside the switch.
    let area = Rect::from_min_max(rect.right_top() + Vec2::new(-213.0, 6.0), rect.right_top() + Vec2::new(-10.0, 30.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(egui::Layout::left_to_right(egui::Align::Center)));
    child.spacing_mut().item_spacing = Vec2::new(4.0, 0.0);
    let kind = params.noise_kind.value();
    for (value, text, width, hover) in [
        (NoiseKindParam::Original, "ORIGINAL", 74.0, "Even crackle and pops, and tape hiss"),
        (
            NoiseKindParam::Record,
            "RECORD",
            67.0,
            "A worn record: the crackle is dust, thicker on some parts of each turn, and the hiss is the groove's own noise",
        ),
        (
            NoiseKindParam::Radio,
            "RADIO",
            54.0,
            "A cheap AM radio: the crackle is lightning's static crashes, the hiss is narrow and swells as the reception fades, and the hum is an octave up",
        ),
    ] {
        if choice(&mut child, kind == value, text, hover, width).clicked() && kind != value {
            set(setter, &params.noise_kind, value);
        }
    }

    let knobs = [
        (&params.noise_amount, "AMOUNT", None, "The level of all the noise. Scaled by the Lo-fi macro"),
        (&params.density, "DENSITY", None, "How many crackles there are, or flashes of lightning on the radio"),
        (&params.crackle, "CRACKLE", None, "How loud the crackles are"),
        (&params.scratches, "SCRATCH", Some("Scratches"), "Scratches that come round once per turn of the record, every 1.8 seconds: how many and how loud"),
        (
            &params.noise_drift,
            "DRIFT",
            Some("Noise drift"),
            "How far the density, the hiss and the hum wander by themselves, slowly and at random: from a quarter to four times the crackles, and 6 dB of hiss and hum either way",
        ),
        (&params.hiss, "HISS", None, "Tape hiss, the groove's noise on a record, or a radio's hiss between stations"),
        (&params.rumble, "RUMBLE", None, "The turntable's low rumble. Small speakers can't play most of it"),
        (&params.hum, "HUM", None, "Mains hum, with its buzzing harmonics"),
        (
            &params.noise_duck,
            "DUCK",
            Some("Noise duck"),
            "How far the noise drops while the input plays: up to 24 dB, coming back in the gaps. The opposite of Follow",
        ),
    ];
    for (i, (param, label, spoken, hover)) in knobs.into_iter().enumerate() {
        let area = if i < 5 { knob_area(rect, i, 5, 0) } else { knob_area(rect, i - 5, 4, 1) };
        let mut knob = Knob::new(param, label).hover(hover).active(on);
        if let Some(name) = spoken {
            knob = knob.spoken(name);
        }
        knob.show(ui, setter, &THEME, area);
    }

    // The buttons and the gain the input gives the noise, along the bottom.
    let area = Rect::from_min_max(Pos2::new(rect.left() + 12.0, rect.bottom() - 32.0), rect.right_bottom() - Vec2::new(12.0, 8.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(egui::Layout::left_to_right(egui::Align::Center)));
    child.spacing_mut().item_spacing = Vec2::new(4.0, 0.0);
    let mains = params.mains.value();
    for (value, text) in [(MainsParam::Hz50, "50"), (MainsParam::Hz60, "60")] {
        let hover = "The hum's frequency: 50 Hz mains (Europe, most of the world) or 60 Hz (the Americas)";
        if choice(&mut child, mains == value, text, hover, 34.0).clicked() && mains != value {
            set(setter, &params.mains, value);
        }
    }
    let follow = params.follow.value();
    let hover = "On: the noise rises and falls with the input's level, and stops in the gaps. Off: it plays all the time";
    if choice(&mut child, follow, "FOLLOW", hover, 64.0).clicked() {
        set(setter, &params.follow, !follow);
    }
    if follow || params.noise_duck.value() > 0.0 {
        let gain = shared.noise_input_gain.load(Ordering::Relaxed);
        let bar = child.allocate_space(Vec2::new(child.available_width(), 6.0)).1;
        child.painter().rect_filled(bar, 2.0, THEME.graph);
        child.painter().rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width() * gain, bar.height())), 2.0, THEME.accent);
    }
}

fn tone_panel(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &LofiParams, shared: &Shared) {
    let on = module_panel(
        ui,
        setter,
        rect,
        "TONE",
        "Narrows the bandwidth, from full range down to a telephone or radio band, and tilts it",
        &params.tone_on,
        fade(shared, 5),
    );
    Knob::new(&params.tone_amount, "AMOUNT")
        .hover("Slides the cuts from full range to the knobs, and the tilt from flat. Scaled by the Lo-fi macro")
        .active(on)
        .show(ui, setter, &THEME, knob_area(rect, 0, 4, 0));
    Knob::new(&params.low_cut, "LOW CUT").hover("Takes out the lows below this, at 24 dB per octave").active(on).show(
        ui,
        setter,
        &THEME,
        knob_area(rect, 1, 4, 0),
    );
    Knob::new(&params.high_cut, "HIGH CUT").hover("Takes out the highs above this, at 24 dB per octave").active(on).show(
        ui,
        setter,
        &THEME,
        knob_area(rect, 2, 4, 0),
    );
    Knob::new(&params.tilt, "TILT").hover("Darker (negative) or brighter (positive), pivoting at 1 kHz").origin(0.0).active(on).show(
        ui,
        setter,
        &THEME,
        knob_area(rect, 3, 4, 0),
    );

    Knob::new(&params.tone_drift, "DRIFT")
        .spoken("Tone drift")
        .hover("How far the two cuts wander by themselves, slowly and at random: the high cut by up to an octave either way, the low cut a little less")
        .active(on)
        .show(ui, setter, &THEME, knob_area(rect, 2, 3, 1));

    // The band on a log axis from 20 Hz to 20 kHz.
    let area = beside_drift(rect);
    let painter = ui.painter();
    painter.rect_filled(area, 4.0, THEME.graph);
    let x_of = |hz: f32| area.left() + (hz / 20.0).log10() / 3.0 * area.width();
    for hz in [100.0, 1_000.0, 10_000.0] {
        painter.line_segment([Pos2::new(x_of(hz), area.top()), Pos2::new(x_of(hz), area.bottom())], Stroke::new(1.0, THEME.grid));
    }
    let (low, high, tilt) = params.settings().tone.drifted(wander(on, &shared.tone_wander)).effective();
    let points: Vec<Pos2> = (0..=120)
        .map(|i| {
            let hz = 20.0 * 1000f32.powf(i as f32 / 120.0);
            let hp = 1.0 / (1.0 + (low / hz).powi(8)).sqrt();
            let lp = 1.0 / (1.0 + (hz / high).powi(8)).sqrt();
            let db = 20.0 * (hp * lp).max(1e-4).log10() + tilt * 0.5 * (hz / 1000.0).log10().clamp(-1.0, 1.0);
            Pos2::new(x_of(hz), area.top() + 6.0 + (-db / 30.0).clamp(0.0, 1.0) * (area.height() - 12.0))
        })
        .collect();
    painter.add(Path::line(points, Stroke::new(2.0, if on { THEME.accent } else { THEME.dim })));
}

fn space_panel(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &LofiParams, shared: &Shared) {
    let on = module_panel(ui, setter, rect, "SPACE", "A small, dark room added on top", &params.space_on, fade(shared, 6));
    Knob::new(&params.space_amount, "AMOUNT").hover("The room's level. Scaled by the Lo-fi macro").active(on).show(
        ui,
        setter,
        &THEME,
        knob_area(rect, 0, 3, 0),
    );
    Knob::new(&params.decay, "DECAY").hover("How long the room rings, to 60 dB down").active(on).show(
        ui,
        setter,
        &THEME,
        knob_area(rect, 1, 3, 0),
    );
    Knob::new(&params.space_tone, "TONE").hover("How bright the room is. Its tail darkens as it dies away").active(on).show(
        ui,
        setter,
        &THEME,
        knob_area(rect, 2, 3, 0),
    );

    Knob::new(&params.space_drift, "DRIFT")
        .spoken("Space drift")
        .hover("How far the room wanders by itself, slowly and at random: fuller and fainter, longer and shorter, brighter and darker")
        .active(on)
        .show(ui, setter, &THEME, knob_area(rect, 2, 3, 1));

    let area = beside_drift(rect);
    let painter = ui.painter();
    painter.rect_filled(area, 4.0, THEME.graph);
    let s = params.settings().space.drifted(wander(on, &shared.space_wander));
    let (decay, level) = (s.decay_s, s.amount);
    let points: Vec<Pos2> = (0..=100)
        .map(|i| {
            let t = i as f32 / 100.0 * 3.0;
            let env = 10f32.powf(-3.0 * t / decay) * level;
            Pos2::new(area.left() + area.width() * i as f32 / 100.0, area.bottom() - 4.0 - env * (area.height() - 8.0))
        })
        .collect();
    painter.add(Path::line(points, Stroke::new(2.0, if on { THEME.accent } else { THEME.dim })));
    painter.text(area.right_bottom() + Vec2::new(-6.0, -4.0), Align2::RIGHT_BOTTOM, "3 s", FontId::proportional(10.0), THEME.dim);
}

fn global_panel(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &LofiParams, shared: &Shared, meters: &Meters) {
    panel(ui.painter(), rect, THEME.panel);
    ui.painter().text(rect.left_top() + Vec2::new(12.0, 8.0), Align2::LEFT_TOP, "GLOBAL", FontId::proportional(13.0), THEME.text);
    // The knobs at the left, the meters beside them.
    let knobs = rect.width() - 90.0;
    let big = Rect::from_min_size(Pos2::new(rect.left(), rect.top() + 40.0), Vec2::new(knobs, 84.0));
    Knob::new(&params.lofi, "LO-FI").hover("Scales every module's amount at once. 0% is clean").show(ui, setter, &THEME, big);
    let half =
        |i: usize| Rect::from_min_size(Pos2::new(rect.left() + i as f32 * knobs / 2.0, big.bottom() + 12.0), Vec2::new(knobs / 2.0, 84.0));
    Knob::new(&params.mix, "MIX").hover("The processed sound against the dry one. 0% is the dry signal, delayed to match").show(
        ui,
        setter,
        &THEME,
        half(0),
    );
    Knob::new(&params.output, "OUTPUT").hover("The level after the mix").origin(0.0).show(ui, setter, &THEME, half(1));

    let bars = Rect::from_min_max(Pos2::new(rect.left() + knobs, rect.top() + 28.0), Pos2::new(rect.right() - 10.0, rect.bottom() - 24.0));
    level_meters(ui, bars, meters, shared);
}

fn level_meters(ui: &mut egui::Ui, bars: Rect, meters: &Meters, shared: &Shared) {
    let channels = shared.channels.load(Ordering::Relaxed).clamp(1, 2);
    in_out_meters(ui.painter(), &THEME, bars, METER_MIN..=METER_MAX, &meters.input[..channels], &meters.output[..channels]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use conformance::{sound, Host};
    use look::headless::Headless;

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, picture) in [(MIN_SIZE, "lofi-smallest"), (WINDOW_SIZE, "lofi")] {
            let plugin = crate::OpenLofi::default();
            let mut editor = LofiEditor::new(plugin.params.clone(), plugin.shared.clone());
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            editor.gui = Some(window.gui());
            window.frame(vec![], |ui| editor.draw(ui));
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            for control in [
                "WOBBLE",
                "WEAR",
                "DROPOUTS: ",
                "LINK",
                "SPACE",
                "WOW: ",
                "LO-FI: ",
                "MIX: ",
                "OUTPUT: ",
                "FOLLOW",
                "TAPE",
                "SPEAKER",
                "4-TRACK",
                "DRIFT: ",
                "Saturate drift: ",
                "Degrade drift: ",
                "Noise drift: ",
                "Noise duck: ",
                "RUMBLE: ",
                "Scratches: ",
                "RECORD",
                "RADIO",
                "Tone drift: ",
                "Space drift: ",
            ] {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }

    /// The README's and the website's picture: a loop through a chewed-up tape.
    #[test]
    fn the_window_shows_a_loop() {
        if std::env::var_os("LOOK_PICTURES").is_none() {
            return;
        }
        let mut host = Host::<crate::OpenLofi>::new(crate::OpenLofi::AUDIO_IO_LAYOUTS[0], 48_000.0);
        let (params, shared) = (host.plugin.params.clone(), host.plugin.shared.clone());
        let mut window = Headless::new(WINDOW_SIZE.width, WINDOW_SIZE.height);
        THEME.apply(window.ctx());
        PRESETS.iter().find(|p| p.name == "Broken Tape").unwrap().apply(&*params, &window.gui(), &KEPT);
        assert!(host.activate());
        let song = |t| [0.4 * (sound::drums(t) + sound::bass(t)); 2];
        host.perform(3.0, song);
        let mut editor = LofiEditor::new(params, shared);
        editor.gui = Some(window.gui());
        for _ in 0..20 {
            host.perform(1.0 / 60.0, song);
            window.frame(vec![], |ui| editor.draw(ui));
        }
        window.picture("lofi-playing");
    }
}
