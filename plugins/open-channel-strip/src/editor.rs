use crate::colour::Character;
use crate::dynamics::FLOOR_DB;
use crate::filter::Coefs;
use crate::presets::{KEPT, PRESETS};
use crate::strip::BANDS;
use crate::{OpenChannelStrip, OrderParam, Shared, StripParams};
use egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};
use look::{choice, mix, set, title, Knob, Theme, BLUE};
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

/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-channel-strip", name: "OpenChannelStrip", version: env!("CARGO_PKG_VERSION") };
const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(1180.0, 640.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(1060.0, 560.0);

/// The level meters' range, in dB.
const METER_MIN: f32 = -60.0;
const METER_MAX: f32 = 6.0;
/// The gate and gain reduction meters' depth, in dB.
const REDUCTION_RANGE: f32 = 24.0;
/// How fast the meters fall, in dB per second.
const FALL_DB_PER_SECOND: f32 = 30.0;
/// The response graph's range, in dB either side of zero.
const GRAPH_DB: f32 = 18.0;
const GRAPH_MIN_HZ: f32 = 20.0;
const GRAPH_MAX_HZ: f32 = 20_000.0;

pub type Editor = EguiEditor<StripEditor>;

/// The family's look, in the family's blue (ADR 0018 at the root).
const THEME: Theme = Theme::new(BLUE);

/// The sections, in the order they appear.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Section {
    Input,
    Filters,
    Gate,
    Eq,
    Compressor,
    Colour,
    Output,
}

impl Section {
    fn title(self) -> &'static str {
        match self {
            Section::Input => "INPUT",
            Section::Filters => "FILTERS",
            Section::Gate => "GATE",
            Section::Eq => "EQ",
            Section::Compressor => "COMPRESSOR",
            Section::Colour => "COLOUR",
            Section::Output => "OUTPUT",
        }
    }
}

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<StripParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        StripEditor::new(params, shared),
    )
}

/// The meters as drawn: they jump up to a new peak and fall back slowly.
struct Meters {
    input: [f32; 2],
    output: [f32; 2],
    gate: f32,
    compressor: f32,
    last: Option<Instant>,
}

impl Default for Meters {
    fn default() -> Self {
        Self { input: [FLOOR_DB; 2], output: [FLOOR_DB; 2], gate: 0.0, compressor: 0.0, last: None }
    }
}

impl Meters {
    fn update(&mut self, shared: &Shared) {
        let now = Instant::now();
        let fall = self.last.map_or(0.0, |t| (now - t).as_secs_f32()) * FALL_DB_PER_SECOND;
        self.last = Some(now);
        let take = |a: &AtomicF32, reset: f32| a.swap(reset, Ordering::Relaxed);
        for c in 0..2 {
            self.input[c] = (self.input[c] - fall).max(take(&shared.input_peak[c], FLOOR_DB));
            self.output[c] = (self.output[c] - fall).max(take(&shared.output_peak[c], FLOOR_DB));
        }
        self.gate = (self.gate + fall).min(take(&shared.gate_db, 0.0)).min(0.0);
        self.compressor = (self.compressor + fall).min(take(&shared.compressor_db, 0.0)).min(0.0);
    }
}

pub struct StripEditor {
    params: Arc<StripParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    meters: Meters,
    /// The preset menu, with the user presets (ADR 0017).
    presets: PresetMenu,
    /// The opt-in update check (ADR 0019).
    updates: Updates,
}

impl NiceEguiApp for StripEditor {
    fn build(
        &mut self,
        ctx: egui::Context,
        gui: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        THEME.apply(&ctx);
        self.gui = Some(gui);
        self.presets.refresh();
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

impl StripEditor {
    fn new(params: Arc<StripParams>, shared: Arc<Shared>) -> Self {
        Self {
            presets: PresetMenu::new(OpenChannelStrip::NAME, OpenChannelStrip::CLAP_ID, &KEPT, params.user_preset.clone()),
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
        ui.ctx().request_repaint();

        let meters = &self.meters;

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().fill(THEME.background).inner_margin(10.0).show(ui, |ui| {
                top_bar(ui, gui, setter, params, &mut self.presets, &mut self.updates);
                ui.add_space(8.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let gap = 8.0;
                let meters_rect = Rect::from_min_max(Pos2::new(full.right() - 170.0, full.top()), full.max);
                let left = Rect::from_min_max(full.min, Pos2::new(meters_rect.left() - gap, full.bottom()));
                let graph_height = (left.height() * 0.3).clamp(100.0, 170.0);
                let graph_rect = Rect::from_min_max(Pos2::new(left.left(), left.bottom() - graph_height), left.max);
                let sections = Rect::from_min_max(left.min, Pos2::new(left.right(), graph_rect.top() - gap));

                strip_sections(ui, setter, sections, params);
                response_graph(ui, setter, graph_rect, params, shared);
                let match_rect = Rect::from_min_max(Pos2::new(meters_rect.left(), meters_rect.bottom() - 62.0), meters_rect.max);
                let meters_rect = Rect::from_min_max(meters_rect.min, Pos2::new(meters_rect.right(), match_rect.top() - gap));
                meter_bridge(ui, meters_rect, meters, shared);
                level_match(ui, setter, match_rect, params, shared);
            });
        });
    }
}

fn top_bar(
    ui: &mut egui::Ui,
    gui: &GuiContext,
    setter: &ParamSetter,
    params: &StripParams,
    presets: &mut PresetMenu,
    updates: &mut Updates,
) {
    ui.horizontal(|ui| {
        title(ui, &THEME, "OPEN CHANNEL STRIP");
        ui.add_space(20.0);
        ui.label(RichText::new("PRESET").color(THEME.label));
        presets.ui(ui, params, gui, &PRESETS);
        ui.add_space(12.0);
        updates.menu(ui);
    });
    // The colours get their own row: with the preset menu, one row is wider than the window.
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let hover = "The console's character: it sets the colour stage's harmonics and tilt, the EQ's curves and the compressor's knee and detector";
        ui.label(RichText::new("Colour").color(THEME.label)).on_hover_text(hover);
        let current = params.colour.value();
        for character in Character::ALL {
            if choice(ui, current == character, character.name(), character.description(), 76.0)
                .clicked()
            {
                set(setter, &params.colour, character);
            }
        }
    });
}

/// What a section's box holds.
struct Layout {
    section: Section,
    /// Its share of the width.
    weight: f32,
    columns: usize,
    rows: usize,
}

/// The sections in console order. The widths fit the names under their knobs at the smallest size.
const LAYOUT: [Layout; 7] = [
    Layout { section: Section::Input, weight: 1.0, columns: 1, rows: 3 },
    Layout { section: Section::Filters, weight: 1.15, columns: 1, rows: 3 },
    Layout { section: Section::Gate, weight: 1.95, columns: 2, rows: 3 },
    Layout { section: Section::Eq, weight: 2.6, columns: 3, rows: 4 },
    Layout { section: Section::Compressor, weight: 2.9, columns: 3, rows: 3 },
    Layout { section: Section::Colour, weight: 1.2, columns: 1, rows: 3 },
    Layout { section: Section::Output, weight: 1.0, columns: 1, rows: 3 },
];

/// A cell's contents.
enum Cell<'a> {
    Knob(&'a FloatParam, &'a str, &'a str),
    Toggle(&'a BoolParam, &'a str, &'a str),
    Empty,
}

fn strip_sections(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &StripParams) {
    let gap = 6.0;
    let total: f32 = LAYOUT.iter().map(|l| l.weight).sum();
    let unit = (rect.width() - gap * (LAYOUT.len() - 1) as f32) / total;
    let mut x = rect.left();
    let b = params.bands();
    let auto_makeup = params.auto_makeup.value();
    for layout in &LAYOUT {
        let width = unit * layout.weight;
        let area = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(width, rect.height()));
        x += width + gap;
        let (bypass, cells): (Option<&BoolParam>, Vec<Cell>) = match layout.section {
            Section::Input => (
                None,
                vec![
                    Cell::Knob(&params.trim, "TRIM", "Gain before everything else, to set the level the strip works at"),
                    Cell::Toggle(&params.invert, "Ø PHASE", "Flips the polarity, for a mic that fights another one"),
                    Cell::Empty,
                ],
            ),
            Section::Filters => (
                Some(&params.filters_on),
                vec![
                    Cell::Knob(&params.high_pass_freq, "HIGH-PASS", "Cuts the rumble below this frequency, 12 dB per octave"),
                    Cell::Knob(&params.low_pass_freq, "LOW-PASS", "Cuts the hiss above this frequency, 12 dB per octave"),
                    // The HP and LP switches, drawn side by side below.
                    Cell::Empty,
                ],
            ),
            Section::Gate => (
                Some(&params.gate_on),
                vec![
                    Cell::Knob(&params.gate_threshold, "THRESHOLD", "Under this level the gate turns the sound down"),
                    Cell::Knob(&params.gate_range, "RANGE", "How far down it turns the sound at most"),
                    Cell::Knob(
                        &params.gate_ratio,
                        "RATIO",
                        "How hard it turns the sound down under the threshold: low is a gentle expander, ∞ a gate",
                    ),
                    Cell::Knob(&params.gate_hold, "HOLD", "How long it stays open after the sound drops"),
                    Cell::Knob(&params.gate_attack, "ATTACK", "How fast it opens"),
                    Cell::Knob(&params.gate_release, "RELEASE", "How fast it closes"),
                ],
            ),
            Section::Eq => (
                Some(&params.eq_on),
                vec![
                    Cell::Knob(&b[0].freq, "LF FREQ", "The low shelf's corner"),
                    Cell::Knob(&b[0].gain, "LF GAIN", "Lifts or cuts everything below the corner"),
                    Cell::Empty,
                    Cell::Knob(&b[1].freq, "LMF FREQ", "The low mid bell's centre"),
                    Cell::Knob(&b[1].gain, "LMF GAIN", "Lifts or cuts around the centre"),
                    Cell::Knob(&b[1].q, "LMF Q", "How narrow the bell is"),
                    Cell::Knob(&b[2].freq, "HMF FREQ", "The high mid bell's centre"),
                    Cell::Knob(&b[2].gain, "HMF GAIN", "Lifts or cuts around the centre"),
                    Cell::Knob(&b[2].q, "HMF Q", "How narrow the bell is"),
                    Cell::Knob(&b[3].freq, "HF FREQ", "The high shelf's corner"),
                    Cell::Knob(&b[3].gain, "HF GAIN", "Lifts or cuts everything above the corner"),
                    Cell::Empty,
                ],
            ),
            Section::Compressor => (
                Some(&params.compressor_on),
                vec![
                    Cell::Knob(&params.threshold, "THRESHOLD", "The level where compression starts. The colour sets the knee"),
                    Cell::Knob(&params.ratio, "RATIO", "How much the level over the threshold is turned down"),
                    Cell::Knob(
                        &params.blend,
                        "BLEND",
                        "How much of the compression you hear: below 100 % the uncompressed sound is mixed back in",
                    ),
                    Cell::Knob(&params.attack, "ATTACK", "How fast the gain reduction starts"),
                    Cell::Knob(&params.release, "RELEASE", "How fast it lets go"),
                    Cell::Knob(
                        &params.makeup,
                        "MAKEUP",
                        if auto_makeup { "Auto makeup is on: half the gain reduction at 0 dBFS" } else { "Gain after compression" },
                    ),
                    // Each switch is under the knob it goes with.
                    Cell::Toggle(&params.rms, "RMS", "Follows loudness rather than peaks, whatever the colour does"),
                    Cell::Toggle(&params.two_stage, "2-STAGE", "Short peaks let go fast, and longer squeezes at the release time"),
                    Cell::Toggle(&params.auto_makeup, "AUTO", "Sets the makeup gain from the threshold and ratio"),
                ],
            ),
            Section::Colour => (
                Some(&params.colour_on),
                vec![
                    Cell::Knob(
                        &params.colour_amount,
                        "AMOUNT",
                        "How hard the colour stage drives: its harmonics, low bump and top. At 0 % it is untouched",
                    ),
                    // The character's name, drawn below.
                    Cell::Empty,
                    Cell::Empty,
                ],
            ),
            Section::Output => (
                None,
                vec![
                    Cell::Knob(&params.output, "OUTPUT", "The level out of the strip"),
                    Cell::Knob(&params.pan, "BALANCE", "Turns the other side down"),
                    Cell::Knob(&params.width, "WIDTH", "0 % is mono, 100 % leaves the stereo image alone, 200 % widens it"),
                ],
            ),
        };
        section_box(ui, setter, area, layout, bypass, &cells, params);
    }
}

#[allow(clippy::too_many_arguments)]
fn section_box(
    ui: &mut egui::Ui,
    setter: &ParamSetter,
    rect: Rect,
    layout: &Layout,
    bypass: Option<&BoolParam>,
    cells: &[Cell],
    params: &StripParams,
) {
    let section = layout.section;
    let colour = THEME.accent;
    let on = bypass.is_none_or(|b| b.value());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, THEME.panel);
    // The colour tag: a stripe along the top.
    painter.rect_filled(
        Rect::from_min_size(rect.min, Vec2::new(rect.width(), 4.0)),
        egui::CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 },
        if on { colour } else { colour.gamma_multiply(0.35) },
    );

    let header = Rect::from_min_size(rect.min + Vec2::new(0.0, 4.0), Vec2::new(rect.width(), 28.0));
    painter.text(
        Pos2::new(header.left() + 10.0, header.center().y),
        Align2::LEFT_CENTER,
        section.title(),
        FontId::proportional(11.5),
        if on { THEME.text } else { THEME.dim },
    );
    if let Some(bypass) = bypass {
        let centre = Pos2::new(header.right() - 13.0, header.center().y);
        let response = ui
            .interact(Rect::from_center_size(centre, Vec2::splat(20.0)), ui.scope_id().with(bypass.name()), Sense::click())
            .on_hover_text(if on { "On. Click to bypass this section" } else { "Bypassed. Click to turn this section on" });
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, format!("{} section", section.title())));
        if response.clicked() {
            set(setter, bypass, !on);
        }
        power_button(&painter, centre, on, response.hovered(), colour);
        if response.has_focus() {
            focus_ring(&painter, centre, 9.0);
        }
    }

    let body = Rect::from_min_max(Pos2::new(rect.left(), header.bottom() + 4.0), rect.max - Vec2::new(0.0, 6.0));
    let cell_w = body.width() / layout.columns as f32;
    let cell_h = body.height() / layout.rows as f32;
    for (i, cell) in cells.iter().enumerate() {
        let (col, row) = (i % layout.columns, i / layout.columns);
        let area =
            Rect::from_min_size(Pos2::new(body.left() + cell_w * col as f32, body.top() + cell_h * row as f32), Vec2::new(cell_w, cell_h));
        match cell {
            Cell::Knob(param, label, hover) => {
                let active = on && knob_active(params, param);
                Knob::new(*param, label)
                    .spoken(param.name())
                    .hover(hover)
                    .from_zero()
                    .active(active)
                    .compact()
                    .show(ui, setter, &THEME, area);
            }
            Cell::Toggle(param, label, hover) => {
                switch(ui, setter, param, label, hover, on, area);
            }
            Cell::Empty => {}
        }
    }
    // The filters' second switch sits beside the first.
    if section == Section::Filters {
        let area = Rect::from_min_size(Pos2::new(body.left(), body.top() + cell_h * 2.0), Vec2::new(cell_w, cell_h));
        let (left, right) = (
            Rect::from_min_max(area.min, Pos2::new(area.center().x, area.bottom())),
            Rect::from_min_max(Pos2::new(area.center().x, area.top()), area.max),
        );
        switch(ui, setter, &params.high_pass_on, "HP", "Turns the high-pass filter on or off", on, left);
        switch(ui, setter, &params.low_pass_on, "LP", "Turns the low-pass filter on or off", on, right);
    }
    // The colour section names its character, which the top bar picks.
    if section == Section::Colour {
        let character = params.colour.value();
        let centre = Pos2::new(body.center().x, body.top() + cell_h * 1.25);
        painter.text(
            centre,
            Align2::CENTER_CENTER,
            character.name().to_uppercase(),
            FontId::proportional(14.0),
            if on { colour } else { THEME.dim },
        );
        let active = on && params.colour_amount.value() > 0.0;
        let note = if active {
            "active"
        } else if on {
            "turn it up"
        } else {
            "bypassed"
        };
        painter.text(centre + Vec2::new(0.0, 18.0), Align2::CENTER_CENTER, note, FontId::proportional(10.5), THEME.label);
    }
}

/// Whether a knob does anything with the switches as they are.
fn knob_active(params: &StripParams, param: &FloatParam) -> bool {
    if std::ptr::eq(param, &params.high_pass_freq) {
        params.high_pass_on.value()
    } else if std::ptr::eq(param, &params.low_pass_freq) {
        params.low_pass_on.value()
    } else if std::ptr::eq(param, &params.makeup) {
        !params.auto_makeup.value()
    } else {
        true
    }
}

fn power_button(painter: &egui::Painter, centre: Pos2, on: bool, hovered: bool, colour: Color32) {
    let ring = if on {
        colour
    } else if hovered {
        THEME.label
    } else {
        THEME.dim
    };
    if on {
        painter.circle_filled(centre, 9.0, colour.gamma_multiply(0.25));
    }
    // A power symbol: an open ring with a bar through the gap.
    let points: Vec<Pos2> = (0..=24)
        .map(|i| {
            let a = -PI / 2.0 + 0.6 + (2.0 * PI - 1.2) * i as f32 / 24.0;
            centre + Vec2::angled(a) * 6.0
        })
        .collect();
    painter.add(Shape::line(points, Stroke::new(1.8, ring)));
    painter.line_segment([centre - Vec2::new(0.0, 8.0), centre - Vec2::new(0.0, 1.5)], Stroke::new(1.8, ring));
}

/// A section's on or off control, centred in its cell. It fades with the section.
fn switch(ui: &mut egui::Ui, setter: &ParamSetter, param: &BoolParam, label: &str, hover: &str, enabled: bool, area: Rect) {
    let width = (area.width() - 6.0).min(84.0);
    let rect = Rect::from_center_size(Pos2::new(area.center().x, area.top() + 22.0), Vec2::new(width, 24.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    child.spacing_mut().button_padding.x = 2.0;
    if !enabled {
        child.visuals_mut().selection.bg_fill = mix(THEME.panel, THEME.accent, 0.2);
    }
    let lit = param.value();
    let response = choice(&mut child, lit, label, hover, width);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, lit, param.name()));
    if response.clicked() {
        set(setter, param, !lit);
    }
}

/// The outline a focused control draws, so a keyboard user can see where focus is (ADR 0022).
fn focus_ring(painter: &egui::Painter, centre: Pos2, radius: f32) {
    painter.circle_stroke(centre, radius + 2.0, Stroke::new(1.5, Color32::WHITE));
}

/// The filters and the EQ's combined frequency response, in the EQ's colour.
fn response_graph(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &StripParams, shared: &Shared) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, THEME.graph);
    let plot = Rect::from_min_max(rect.min + Vec2::new(40.0, 24.0), rect.max - Vec2::new(12.0, 20.0));
    let span = (GRAPH_MAX_HZ / GRAPH_MIN_HZ).ln();
    let x_of = |hz: f32| plot.left() + (hz / GRAPH_MIN_HZ).ln() / span * plot.width();
    let hz_of = |x: f32| GRAPH_MIN_HZ * ((x - plot.left()) / plot.width() * span).exp();
    let y_of = |db: f32| plot.center().y - db.clamp(-GRAPH_DB, GRAPH_DB) / GRAPH_DB * plot.height() / 2.0;
    let faint = Stroke::new(1.0, THEME.grid.gamma_multiply(0.6));
    for hz in [50.0, 100.0, 200.0, 500.0, 1_000.0, 2_000.0, 5_000.0, 10_000.0] {
        let x = x_of(hz);
        painter.line_segment([Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())], faint);
        let text = if hz >= 1_000.0 { format!("{}k", hz / 1_000.0) } else { format!("{hz}") };
        painter.text(Pos2::new(x, plot.bottom() + 3.0), Align2::CENTER_TOP, text, FontId::proportional(10.0), THEME.dim);
    }
    for db in [-12.0, -6.0, 0.0, 6.0, 12.0] {
        let y = y_of(db);
        painter.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            if db == 0.0 { Stroke::new(1.0, THEME.grid) } else { faint },
        );
        painter.text(
            Pos2::new(plot.left() - 6.0, y),
            Align2::RIGHT_CENTER,
            format!("{db:+.0}").replace("+0", "0"),
            FontId::proportional(10.0),
            THEME.dim,
        );
    }

    let sample_rate = shared.sample_rate.load(Ordering::Relaxed);
    let settings = params.target_settings();
    let mut stages: Vec<Coefs> = Vec::with_capacity(6);
    if settings.filters_on {
        if settings.high_pass_on {
            stages.push(Coefs::design(&settings.high_pass(), sample_rate));
        }
        if settings.low_pass_on {
            stages.push(Coefs::design(&settings.low_pass(), sample_rate));
        }
    }
    if settings.eq_on {
        stages.extend((0..BANDS).map(|i| Coefs::design(&settings.band(i), sample_rate)));
    }
    let colour = THEME.accent;
    let points: Vec<Pos2> = (0..=(plot.width() as usize / 2))
        .map(|i| {
            let x = plot.left() + i as f32 * 2.0;
            let hz = hz_of(x);
            let db: f32 = stages.iter().map(|c| c.magnitude_db(hz, sample_rate)).sum();
            Pos2::new(x, y_of(db))
        })
        .collect();
    let zero = y_of(0.0);
    for pair in points.windows(2) {
        let mesh = vec![pair[0], pair[1], Pos2::new(pair[1].x, zero), Pos2::new(pair[0].x, zero)];
        painter.add(Shape::convex_polygon(mesh, colour.gamma_multiply(0.12), Stroke::NONE));
    }
    painter.add(Shape::line(points, Stroke::new(2.0, if stages.is_empty() { THEME.dim } else { colour })));
    if settings.eq_on {
        for band in &settings.bands {
            painter.circle_filled(Pos2::new(x_of(band.freq), y_of(band.gain_db)), 4.0, colour);
        }
    }

    painter.text(rect.left_top() + Vec2::new(12.0, 6.0), Align2::LEFT_TOP, "FILTERS + EQ", FontId::proportional(12.0), THEME.label);
    // The order switch, at the right of the header.
    let header = Rect::from_min_max(rect.left_top() + Vec2::new(120.0, 3.0), Pos2::new(rect.right() - 12.0, rect.top() + 23.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(header).layout(egui::Layout::right_to_left(egui::Align::Center)));
    let ui = &mut child;
    let order = params.order.value();
    let hover = "Whether the EQ shapes the sound before the compressor hears it, or after";
    for (value, text) in [(OrderParam::CompressorThenEq, "COMP > EQ"), (OrderParam::EqThenCompressor, "EQ > COMP")] {
        if choice(ui, order == value, text, hover, 84.0).clicked() {
            set(setter, &params.order, value);
        }
    }
    ui.label(RichText::new("ORDER").size(12.0).color(THEME.label)).on_hover_text(hover);
}

/// Input and output peak meters, with the gate's and the compressor's gain reduction between.
fn meter_bridge(ui: &mut egui::Ui, rect: Rect, meters: &Meters, shared: &Shared) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, THEME.panel);
    let channels = shared.channels.load(Ordering::Relaxed).clamp(1, 2);
    let bars = Rect::from_min_max(rect.min + Vec2::new(10.0, 34.0), rect.max - Vec2::new(10.0, 30.0));
    let column = bars.width() / 4.0;
    let y_of_level = |db: f32| bars.bottom() - ((db - METER_MIN) / (METER_MAX - METER_MIN)).clamp(0.0, 1.0) * bars.height();

    let level_meter = |index: usize, title: &str, values: &[f32; 2]| {
        let area = Rect::from_min_size(Pos2::new(bars.left() + column * index as f32, bars.top()), Vec2::new(column, bars.height()));
        let width = (column - 14.0) / channels as f32;
        for (c, &db) in values[..channels].iter().enumerate() {
            let left = area.left() + 6.0 + c as f32 * (width + 3.0);
            let bar = Rect::from_min_max(Pos2::new(left, area.top()), Pos2::new(left + width - 3.0, area.bottom()));
            painter.rect_filled(bar, 2.0, THEME.graph);
            let fill = Rect::from_min_max(Pos2::new(bar.left(), y_of_level(db)), bar.max);
            painter.rect_filled(fill, 2.0, THEME.level_color(db));
        }
        let y0 = y_of_level(0.0);
        painter.line_segment([Pos2::new(area.left() + 3.0, y0), Pos2::new(area.right() - 3.0, y0)], Stroke::new(1.0, THEME.label));
        painter.text(Pos2::new(area.center().x, rect.top() + 12.0), Align2::CENTER_TOP, title, FontId::proportional(12.0), THEME.label);
        let peak = values[..channels].iter().copied().fold(FLOOR_DB, f32::max);
        let text = if peak <= METER_MIN { "-∞".to_owned() } else { format!("{peak:.1}") };
        painter.text(Pos2::new(area.center().x, rect.bottom() - 10.0), Align2::CENTER_BOTTOM, text, FontId::proportional(12.0), THEME.text);
    };
    level_meter(0, "IN", &meters.input);
    level_meter(3, "OUT", &meters.output);

    // Gain reduction hangs from the top.
    let reduction_meter = |index: usize, title: &str, db: f32, colour: Color32| {
        let area = Rect::from_min_size(Pos2::new(bars.left() + column * index as f32, bars.top()), Vec2::new(column, bars.height()));
        let bar = Rect::from_center_size(area.center(), Vec2::new(column - 22.0, area.height()));
        painter.rect_filled(bar, 2.0, THEME.graph);
        let depth = (-db).clamp(0.0, REDUCTION_RANGE) / REDUCTION_RANGE * bar.height();
        painter.rect_filled(Rect::from_min_max(bar.min, Pos2::new(bar.right(), bar.top() + depth)), 2.0, colour);
        for mark in [6.0, 12.0, 18.0] {
            let y = bar.top() + mark / REDUCTION_RANGE * bar.height();
            painter.line_segment([Pos2::new(bar.left() - 4.0, y), Pos2::new(bar.left(), y)], Stroke::new(1.0, THEME.dim));
        }
        painter.text(Pos2::new(area.center().x, rect.top() + 12.0), Align2::CENTER_TOP, title, FontId::proportional(12.0), THEME.label);
        let text = if db > -0.05 { "0.0".to_owned() } else { format!("{db:.1}") };
        painter.text(Pos2::new(area.center().x, rect.bottom() - 10.0), Align2::CENTER_BOTTOM, text, FontId::proportional(12.0), colour);
    };
    reduction_meter(1, "GATE", meters.gate, THEME.negative);
    reduction_meter(2, "GR", meters.compressor, THEME.negative);
}

/// How much louder or quieter the strip makes the sound, and the button that sets Output to undo
/// it (ADR 0024).
fn level_match(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &StripParams, shared: &Shared) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, THEME.panel);
    let target_db = Some(shared.match_db.load(Ordering::Relaxed)).filter(|db| db.is_finite());
    let change = target_db.map(|db| params.output.value() - db);
    let text = match change {
        None => "Play to compare".to_owned(),
        Some(db) if db.abs() < 0.25 => "As loud as the input".to_owned(),
        Some(db) => format!("{:.1} dB {}", db.abs(), if db > 0.0 { "louder" } else { "quieter" }),
    };
    painter.text(
        Pos2::new(rect.center().x, rect.top() + 8.0),
        Align2::CENTER_TOP,
        text,
        FontId::proportional(12.0),
        if change.is_some() { THEME.text } else { THEME.label },
    );
    let button = Rect::from_min_max(Pos2::new(rect.left() + 10.0, rect.bottom() - 32.0), rect.max - Vec2::new(10.0, 8.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(button));
    let hover = "Sets Output so the strip is as loud as the sound going in, from the last 4 seconds. \
                 Then bypass it in your host to compare the tone alone";
    child.add_enabled_ui(target_db.is_some(), |ui| {
        let response = choice(ui, false, "MATCH LEVEL", hover, button.width());
        if let Some(db) = target_db.filter(|_| response.clicked()) {
            set(setter, &params.output, matched_output(params, db));
        }
    });
}

/// The Output setting for a match, within the knob's range.
fn matched_output(params: &StripParams, db: f32) -> f32 {
    params.output.preview_plain(params.output.preview_normalized(db))
}

#[cfg(test)]
mod tests {
    use super::*;
    use look::headless::Headless;

    /// One sample of a drum loop at 120 BPM and 48 kHz, over a little noise.
    fn drums(i: usize) -> f32 {
        let t = i as f32 / 48_000.0;
        let since = |every: f32, offset: f32| (t - offset).rem_euclid(every);
        let mut hash = (i as u32).wrapping_mul(0x9E37_79B1);
        hash = (hash ^ (hash >> 15)).wrapping_mul(0x85EB_CA77);
        let noise = (hash ^ (hash >> 13)) as i32 as f32 / 2_147_483_648.0;
        let (kick, snare, hat) = (since(0.5, 0.0), since(1.0, 0.5), since(0.25, 0.0));
        let body = (std::f32::consts::TAU * (50.0 * kick + 4.0 * (1.0 - (-30.0 * kick).exp()))).sin() * (-9.0 * kick).exp();
        0.4 * body + noise * (0.2 * (-18.0 * snare).exp() + 0.12 * (-60.0 * hat).exp() + 0.002)
    }

    /// Applies a factory preset, the way a host does.
    fn load(params: &impl Params, name: &str) {
        let preset = PRESETS.iter().find(|p| p.name == name).unwrap();
        for (ptr, value) in preset.targets(params, &KEPT) {
            // SAFETY: the parameters outlive the call, and nothing else reads them meanwhile.
            unsafe { ptr._internal_set_normalized_value(value) };
        }
        for (_, ptr, _) in params.param_map() {
            // SAFETY: as above.
            unsafe { ptr._internal_update_smoother(48_000.0, true) };
        }
    }

    /// Plays the drum loop until just after a hit.
    fn play(plugin: &mut crate::OpenChannelStrip) {
        plugin.strip = Some(crate::strip::Strip::new(48_000.0, &plugin.params.target_settings()));
        plugin.level_match = Some(crate::level_match::LevelMatch::new(48_000.0));
        let mut audio = [(); 2].map(|()| (0..73_500).map(drums).collect::<Vec<_>>());
        for start in (0..audio[0].len()).step_by(480) {
            let end = (start + 480).min(audio[0].len());
            let mut buffer = Buffer::default();
            // SAFETY: the slices borrow `audio`, which outlives the buffer.
            unsafe {
                buffer.set_slices(end - start, |slices| *slices = audio.iter_mut().map(|channel| &mut channel[start..end]).collect());
            }
            plugin.run(&mut buffer);
        }
    }

    #[test]
    fn a_match_further_than_the_knob_goes_stops_at_its_end() {
        let params = StripParams::default();
        for (db, expected) in [(1.5, 1.5), (40.0, 24.0), (-40.0, -24.0)] {
            assert!((matched_output(&params, db) - expected).abs() < 0.06, "{db}");
        }
    }

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, picture) in [(MIN_SIZE, "channel-strip-smallest"), (WINDOW_SIZE, "channel-strip")] {
            let mut plugin = crate::OpenChannelStrip::default();
            load(&*plugin.params, "Warm Bus");
            let mut editor = StripEditor::new(plugin.params.clone(), plugin.shared.clone());
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            editor.gui = Some(window.gui());
            window.frame(vec![], |ui| editor.draw(ui));
            play(&mut plugin);
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            for control in [
                "EQ section",
                "GATE section",
                "Low shelf gain: ",
                "High-pass on",
                "Threshold: ",
                "Attack: ",
                "Compressor blend",
                "Two-stage",
                "Balance",
                "Width",
                "COMP > EQ",
                "Output: ",
                "MATCH LEVEL",
            ] {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }
}
