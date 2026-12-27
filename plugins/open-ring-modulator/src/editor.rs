use crate::modulator::{MAX_FREQUENCY_HZ, MIN_FREQUENCY_HZ};
use crate::oscillator::waveform_value;
use crate::presets::{current, KEPT, PRESETS};
use crate::{hz_to_string, shift_to_string, ModSourceParam, ModeParam, OpenRingModulator, RingModParams, Shared, WaveformParam};
use egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape as Path, Stroke, Vec2};
use look::{at_right, choice, header, panel, set, title, together, Knob, Theme};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use realfft::num_complex::Complex;
use realfft::{RealFftPlanner, RealToComplex};
use std::f32::consts::TAU;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;
use update_notice::{Product, Updates};
use user_presets::{Factory, PresetMenu};

/// The family's look, in the plugin's own accent (ADR 0018 at the root).
const THEME: Theme = Theme::new(Color32::from_rgb(235, 150, 80)).with_negative(Color32::from_rgb(110, 200, 220));
/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-ring-modulator", name: "OpenRingModulator", version: env!("CARGO_PKG_VERSION") };
const SECOND: Color32 = Color32::from_rgb(110, 200, 220);

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(1000.0, 620.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(960.0, 580.0);

/// The spectrum's FFT size: about 85 ms at 48 kHz, enough to separate sidebands 12 Hz apart.
const FFT_SIZE: usize = 4096;
const SPECTRUM_MIN_HZ: f32 = 20.0;
const SPECTRUM_MAX_HZ: f32 = 20_000.0;
const SPECTRUM_TOP_DB: f32 = 0.0;
const SPECTRUM_BOTTOM_DB: f32 = -90.0;
/// How fast a displayed bin falls after a peak.
const FALL_DB_PER_SECOND: f32 = 60.0;

pub type Editor = EguiEditor<RingModEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<RingModParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        RingModEditor::new(params, shared),
    )
}

/// The input's and output's spectra as drawn, measured on the GUI thread from the samples the
/// audio thread leaves in [`Shared`]. They jump up to a new peak and fall back smoothly.
struct Spectrum {
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    norm: f32,
    samples: Vec<f32>,
    fft_in: Vec<f32>,
    fft_out: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    /// Per bin, in dB.
    input: Vec<f32>,
    output: Vec<f32>,
    last: Option<Instant>,
}

impl Spectrum {
    fn new() -> Self {
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(FFT_SIZE);
        let window: Vec<f32> = (0..FFT_SIZE).map(|i| 0.5 - 0.5 * (TAU * i as f32 / FFT_SIZE as f32).cos()).collect();
        let norm = 2.0 / window.iter().sum::<f32>();
        let bins = FFT_SIZE / 2 + 1;
        Self {
            fft_in: fft.make_input_vec(),
            fft_out: fft.make_output_vec(),
            scratch: fft.make_scratch_vec(),
            fft,
            window,
            norm,
            samples: vec![0.0; FFT_SIZE],
            input: vec![SPECTRUM_BOTTOM_DB; bins],
            output: vec![SPECTRUM_BOTTOM_DB; bins],
            last: None,
        }
    }

    fn update(&mut self, shared: &Shared) {
        let now = Instant::now();
        let fall = self.last.map_or(0.0, |t| (now - t).as_secs_f32()) * FALL_DB_PER_SECOND;
        self.last = Some(now);
        for output in [false, true] {
            if output {
                shared.output.read(&mut self.samples);
            } else {
                shared.input.read(&mut self.samples);
            }
            for ((d, &s), &w) in self.fft_in.iter_mut().zip(&self.samples).zip(&self.window) {
                *d = s * w;
            }
            if self.fft.process_with_scratch(&mut self.fft_in, &mut self.fft_out, &mut self.scratch).is_err() {
                return;
            }
            let shown = if output { &mut self.output } else { &mut self.input };
            for (bin, value) in self.fft_out.iter().zip(shown.iter_mut()) {
                let magnitude = bin.norm() * self.norm;
                let db = 20.0 * magnitude.max(1e-9).log10();
                *value = (*value - fall).max(db).max(SPECTRUM_BOTTOM_DB);
            }
        }
    }
}

pub struct RingModEditor {
    params: Arc<RingModParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    /// The opt-in update notice (ADR 0017 at the repository's root).
    updates: Updates,
    spectrum: Spectrum,
    /// The preset menu, with the user presets (ADR 0015).
    presets: PresetMenu,
}

impl NiceEguiApp for RingModEditor {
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

impl RingModEditor {
    fn new(params: Arc<RingModParams>, shared: Arc<Shared>) -> Self {
        Self {
            presets: PresetMenu::new(OpenRingModulator::NAME, OpenRingModulator::CLAP_ID, &KEPT, params.user_preset.clone()),
            params,
            shared,
            gui: None,
            updates: Updates::new(PRODUCT),
            spectrum: Spectrum::new(),
        }
    }

    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        let setter = &gui.param_setter();
        let (params, shared) = (&*self.params, &*self.shared);
        self.spectrum.update(shared);
        let spectrum = &self.spectrum;
        let advanced = params.advanced_view.load(Ordering::Relaxed);
        ui.ctx().request_repaint();

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                top_bar(ui, gui, setter, params, shared, &mut self.presets, &mut self.updates);
                ui.add_space(6.0);

                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let gap = 10.0;
                let bottom = Rect::from_min_max(Pos2::new(full.left(), full.bottom() - 150.0), full.max);
                let top = Rect::from_min_max(full.min, Pos2::new(full.right(), bottom.top() - gap));
                let side = Rect::from_min_max(Pos2::new(top.right() - 250.0, top.top()), top.max);
                let spectrum_rect = Rect::from_min_max(top.min, Pos2::new(side.left() - gap, top.bottom()));

                spectrum_view(ui, spectrum_rect, params, shared, spectrum);
                carrier_view(ui, side, params, shared);
                if advanced {
                    controls(ui, setter, bottom, params, shared);
                } else {
                    simple_controls(ui, setter, bottom, params);
                }
            });
        });
    }
}

/// A row of buttons choosing one value of an enum parameter.
fn options<T: Enum + PartialEq + Copy + 'static>(
    ui: &mut egui::Ui,
    setter: &ParamSetter,
    param: &EnumParam<T>,
    options: &[(T, &str, &str)],
    width: f32,
) {
    let current = param.value();
    for &(value, text, hover) in options {
        if choice(ui, current == value, text, hover, width).clicked() && current != value {
            set(setter, param, value);
        }
    }
}

fn top_bar(
    ui: &mut egui::Ui,
    gui: &GuiContext,
    setter: &ParamSetter,
    params: &RingModParams,
    shared: &Shared,
    presets: &mut PresetMenu,
    updates: &mut Updates,
) {
    header(ui, |ui| {
        title(ui, &THEME, "OPEN RING MODULATOR");
        ui.add_space(20.0);
        options(
            ui,
            setter,
            &params.mode,
            &[
                (ModeParam::Ring, "RING", "Multiply the input by the carrier: every frequency splits into a sum and a difference"),
                (
                    ModeParam::Shift,
                    "SHIFT",
                    "Move every frequency by the same number of Hz, up or down, with a Hilbert single-sideband shifter",
                ),
            ],
            70.0,
        );
        ui.add_space(16.0);
        let advanced = params.advanced_view.load(Ordering::Relaxed);
        for (text, value, hover) in [
            ("SIMPLE", false, "The main controls only. The hidden ones keep working as set"),
            ("ADVANCED", true, "Every control: fine shift, stereo, modulation and feedback"),
        ] {
            if choice(ui, advanced == value, text, hover, 80.0).clicked() {
                params.advanced_view.store(value, Ordering::Relaxed);
            }
        }
        ui.add_space(16.0);
        together(ui, "preset", |ui| {
            ui.label(RichText::new("PRESET").color(THEME.label));
            let factory: Vec<Factory> = PRESETS.iter().map(|p| Factory { name: p.name, description: p.description }).collect();
            let selected = current(params).and_then(|c| PRESETS.iter().position(|p| p.name == c.name));
            if let Some(preset) = presets.ui(ui, params, gui, &factory, selected).and_then(|i| PRESETS.get(i)) {
                preset.apply(params, gui);
            }
            updates.menu(ui);
        });
        at_right(ui, |ui| {
            let text = match params.mode.value() {
                ModeParam::Ring => format!("carrier {}", hz_to_string(shared.carrier_hz.load(Ordering::Relaxed))),
                ModeParam::Shift => format!("shift {}", shift_to_string(shared.shift_hz.load(Ordering::Relaxed))),
            };
            ui.label(RichText::new(text).color(THEME.accent).monospace());
        });
    });
}

fn x_of_hz(plot: Rect, hz: f32) -> f32 {
    let t = (hz.max(1.0) / SPECTRUM_MIN_HZ).ln() / (SPECTRUM_MAX_HZ / SPECTRUM_MIN_HZ).ln();
    plot.left() + t * plot.width()
}

/// The spectrum as a curve, taking the loudest bin under each pixel column.
fn spectrum_curve(plot: Rect, bins: &[f32], bin_hz: f32) -> Vec<Pos2> {
    let y_of =
        |db: f32| plot.bottom() - ((db - SPECTRUM_BOTTOM_DB) / (SPECTRUM_TOP_DB - SPECTRUM_BOTTOM_DB)).clamp(0.0, 1.0) * plot.height();
    let columns = (plot.width() / 2.0).max(2.0) as usize;
    let ratio = SPECTRUM_MAX_HZ / SPECTRUM_MIN_HZ;
    (0..=columns)
        .map(|i| {
            let lo_hz = SPECTRUM_MIN_HZ * ratio.powf(i as f32 / (columns + 1) as f32);
            let hi_hz = SPECTRUM_MIN_HZ * ratio.powf((i + 1) as f32 / (columns + 1) as f32);
            let centre_hz = lo_hz.sqrt() * hi_hz.sqrt();
            let lo = (lo_hz / bin_hz).ceil() as usize;
            let hi = (hi_hz / bin_hz).floor() as usize;
            let db = if hi >= lo && lo < bins.len() {
                // Several bins under this column: the loudest.
                bins[lo..=hi.min(bins.len() - 1)].iter().copied().fold(SPECTRUM_BOTTOM_DB, f32::max)
            } else {
                // Columns narrower than a bin, at the low end: interpolate, so it isn't a staircase.
                let at = (centre_hz / bin_hz).min((bins.len() - 1) as f32);
                let k = (at.floor() as usize).min(bins.len() - 2);
                let t = at - k as f32;
                bins[k] + (bins[k + 1] - bins[k]) * t
            };
            Pos2::new(x_of_hz(plot, centre_hz), y_of(db))
        })
        .collect()
}

fn spectrum_view(ui: &mut egui::Ui, rect: Rect, params: &RingModParams, shared: &Shared, spectrum: &Spectrum) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.graph);
    let plot = Rect::from_min_max(rect.min + Vec2::new(40.0, 32.0), rect.max - Vec2::new(14.0, 24.0));
    let y_of = |db: f32| plot.bottom() - ((db - SPECTRUM_BOTTOM_DB) / (SPECTRUM_TOP_DB - SPECTRUM_BOTTOM_DB)) * plot.height();
    let small = FontId::proportional(10.0);

    let mut db = SPECTRUM_TOP_DB;
    while db >= SPECTRUM_BOTTOM_DB {
        let y = y_of(db);
        painter.line_segment([Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], Stroke::new(1.0, THEME.faint));
        painter.text(
            Pos2::new(plot.left() - 6.0, y),
            Align2::RIGHT_CENTER,
            if db == SPECTRUM_TOP_DB { "0 dB".to_owned() } else { format!("{db:.0}") },
            small.clone(),
            THEME.dim,
        );
        db -= 15.0;
    }
    for (hz, label) in [
        (20.0, "20"),
        (50.0, "50"),
        (100.0, "100"),
        (200.0, "200"),
        (500.0, "500"),
        (1_000.0, "1k"),
        (2_000.0, "2k"),
        (5_000.0, "5k"),
        (10_000.0, "10k"),
        (20_000.0, "20k"),
    ] {
        let x = x_of_hz(plot, hz);
        painter.line_segment([Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())], Stroke::new(1.0, THEME.faint));
        painter.text(Pos2::new(x, plot.bottom() + 5.0), Align2::CENTER_TOP, label, small.clone(), THEME.dim);
    }

    // Where the carrier or the shift sits.
    let mode = params.mode.value();
    match mode {
        ModeParam::Ring => {
            let hz = shared.carrier_hz.load(Ordering::Relaxed);
            if hz >= SPECTRUM_MIN_HZ {
                let x = x_of_hz(plot, hz);
                painter.line_segment([Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())], Stroke::new(1.5, SECOND.gamma_multiply(0.5)));
                painter.text(Pos2::new(x + 4.0, plot.top() + 2.0), Align2::LEFT_TOP, "carrier", small.clone(), SECOND);
            }
        }
        ModeParam::Shift => {
            let hz = shared.shift_hz.load(Ordering::Relaxed);
            // An example partial, low enough that a small shift shows as a visible arrow.
            let from = if hz.abs() > 150.0 { 1_000.0 } else { 200.0 };
            let to = (from + hz).max(SPECTRUM_MIN_HZ);
            let y = plot.top() + 10.0;
            let (x0, x1) = (x_of_hz(plot, from), x_of_hz(plot, to));
            painter.line_segment([Pos2::new(x0, y), Pos2::new(x1, y)], Stroke::new(2.0, SECOND));
            painter.circle_filled(Pos2::new(x0, y), 3.0, SECOND);
            let dir = if x1 >= x0 { 1.0 } else { -1.0 };
            painter.add(Path::convex_polygon(
                vec![Pos2::new(x1, y), Pos2::new(x1 - dir * 7.0, y - 4.0), Pos2::new(x1 - dir * 7.0, y + 4.0)],
                SECOND,
                Stroke::NONE,
            ));
            painter.text(
                Pos2::new(x0, y + 8.0),
                Align2::CENTER_TOP,
                format!("{} {}", hz_to_string(from), shift_to_string(hz)),
                small.clone(),
                SECOND,
            );
        }
    }

    let sample_rate = shared.sample_rate.load(Ordering::Relaxed).max(1.0);
    let bin_hz = sample_rate / FFT_SIZE as f32;
    let input = spectrum_curve(plot, &spectrum.input, bin_hz);
    let output = spectrum_curve(plot, &spectrum.output, bin_hz);
    painter.add(Path::line(input, Stroke::new(1.3, THEME.label.gamma_multiply(0.7))));
    // The output, filled down to the floor.
    for pair in output.windows(2) {
        let quad = vec![pair[0], pair[1], Pos2::new(pair[1].x, plot.bottom()), Pos2::new(pair[0].x, plot.bottom())];
        painter.add(Path::convex_polygon(quad, THEME.accent.gamma_multiply(0.12), Stroke::NONE));
    }
    painter.add(Path::line(output, Stroke::new(2.0, THEME.accent)));

    painter.text(rect.left_top() + Vec2::new(12.0, 8.0), Align2::LEFT_TOP, "SPECTRUM", FontId::proportional(12.0), THEME.label);
    let legend_y = rect.top() + 8.0;
    painter.text(Pos2::new(rect.right() - 12.0, legend_y), Align2::RIGHT_TOP, "output", FontId::proportional(12.0), THEME.accent);
    painter.text(Pos2::new(rect.right() - 70.0, legend_y), Align2::RIGHT_TOP, "input", FontId::proportional(12.0), THEME.label);
}

/// The carrier's waveform (ring) or a rotating phasor (shift), and where the modulation has
/// moved the frequency within its range.
fn carrier_view(ui: &mut egui::Ui, rect: Rect, params: &RingModParams, shared: &Shared) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.graph);
    let mode = params.mode.value();
    let shape_rect = Rect::from_min_max(rect.min + Vec2::new(14.0, 34.0), Pos2::new(rect.right() - 14.0, rect.bottom() - 90.0));
    let small = FontId::proportional(10.0);

    match mode {
        ModeParam::Ring => {
            painter.text(rect.left_top() + Vec2::new(12.0, 8.0), Align2::LEFT_TOP, "CARRIER", FontId::proportional(12.0), THEME.label);
            painter.text(
                rect.right_top() + Vec2::new(-12.0, 8.0),
                Align2::RIGHT_TOP,
                params.waveform.to_string(),
                FontId::proportional(12.0),
                THEME.text,
            );
            let waveform = params.waveform.value().waveform();
            let y_of = |v: f32| shape_rect.center().y - v * shape_rect.height() * 0.42;
            painter.line_segment(
                [Pos2::new(shape_rect.left(), y_of(0.0)), Pos2::new(shape_rect.right(), y_of(0.0))],
                Stroke::new(1.0, THEME.grid),
            );
            let points: Vec<Pos2> = (0..=240)
                .map(|i| {
                    let p = i as f32 / 240.0 * 2.0;
                    Pos2::new(shape_rect.left() + p / 2.0 * shape_rect.width(), y_of(waveform_value(waveform, p as f64, 0.0)))
                })
                .collect();
            painter.add(Path::line(points, Stroke::new(2.0, SECOND)));
            if params.stereo.value() && shared.channels.load(Ordering::Relaxed) > 1 {
                let points: Vec<Pos2> = (0..=240)
                    .map(|i| {
                        let p = i as f32 / 240.0 * 2.0;
                        Pos2::new(shape_rect.left() + p / 2.0 * shape_rect.width(), y_of(waveform_value(waveform, p as f64 + 0.25, 0.0)))
                    })
                    .collect();
                painter.add(Path::line(points, Stroke::new(1.2, SECOND.gamma_multiply(0.4))));
                painter.text(
                    Pos2::new(shape_rect.right(), shape_rect.bottom()),
                    Align2::RIGHT_BOTTOM,
                    "faint: right",
                    small.clone(),
                    THEME.dim,
                );
            }
        }
        ModeParam::Shift => {
            painter.text(rect.left_top() + Vec2::new(12.0, 8.0), Align2::LEFT_TOP, "SHIFTER", FontId::proportional(12.0), THEME.label);
            // A phasor turning at the shift: anticlockwise for up, clockwise for down.
            let hz = shared.shift_hz.load(Ordering::Relaxed);
            let time = ui.input(|i| i.time) as f32;
            let centre = shape_rect.center();
            let radius = shape_rect.height().min(shape_rect.width()) * 0.42;
            painter.circle_stroke(centre, radius, Stroke::new(1.0, THEME.grid));
            // Show the direction at a watchable speed; the real rotation is far too fast.
            let shown = hz.signum() * hz.abs().min(1.0).max(if hz.abs() > 0.004 { 0.25 } else { 0.0 });
            let angle = -TAU * shown * time;
            let tip = centre + Vec2::angled(angle) * radius;
            painter.line_segment([centre, tip], Stroke::new(2.0, SECOND));
            painter.circle_filled(tip, 4.0, SECOND);
            if params.stereo.value() && shared.channels.load(Ordering::Relaxed) > 1 {
                let tip = centre + Vec2::angled(-angle) * radius;
                painter.line_segment([centre, tip], Stroke::new(1.2, SECOND.gamma_multiply(0.4)));
                painter.text(
                    Pos2::new(shape_rect.right(), shape_rect.bottom()),
                    Align2::RIGHT_BOTTOM,
                    "faint: right",
                    small.clone(),
                    THEME.dim,
                );
            }
            let text = if hz > 0.004 {
                "up"
            } else if hz < -0.004 {
                "down"
            } else {
                "still"
            };
            painter.text(rect.right_top() + Vec2::new(-12.0, 8.0), Align2::RIGHT_TOP, text, FontId::proportional(12.0), THEME.text);
        }
    }

    // The modulation: the frequency's sweep range on a log scale, and where it is now.
    let bar = Rect::from_min_max(Pos2::new(rect.left() + 14.0, rect.bottom() - 40.0), Pos2::new(rect.right() - 14.0, rect.bottom() - 32.0));
    painter.text(Pos2::new(bar.left(), bar.top() - 22.0), Align2::LEFT_TOP, "MODULATION", FontId::proportional(12.0), THEME.label);
    painter.text(
        Pos2::new(bar.right(), bar.top() - 22.0),
        Align2::RIGHT_TOP,
        params.mod_source.to_string(),
        FontId::proportional(12.0),
        THEME.text,
    );
    painter.rect_filled(bar, 3.0, THEME.panel);
    let source = params.mod_source.value();
    let depth = params.mod_depth.value();
    let base = match mode {
        ModeParam::Ring => params.frequency.value(),
        ModeParam::Shift => (params.shift.value() + params.fine.value()).abs(),
    };
    let now = match mode {
        ModeParam::Ring => shared.carrier_hz.load(Ordering::Relaxed),
        ModeParam::Shift => shared.shift_hz.load(Ordering::Relaxed).abs(),
    };
    let (lo, hi) = (MIN_FREQUENCY_HZ.ln(), MAX_FREQUENCY_HZ.ln());
    let x_of = |hz: f32| bar.left() + ((hz.max(MIN_FREQUENCY_HZ).ln() - lo) / (hi - lo)).clamp(0.0, 1.0) * bar.width();
    if source != ModSourceParam::Off && base > 0.0 {
        let (low, high) = match source {
            ModSourceParam::Lfo => (base * (-depth.abs()).exp2(), base * depth.abs().exp2()),
            _ => (base.min(base * depth.exp2()), base.max(base * depth.exp2())),
        };
        let range = Rect::from_min_max(Pos2::new(x_of(low), bar.top()), Pos2::new(x_of(high).max(x_of(low) + 2.0), bar.bottom()));
        painter.rect_filled(range, 3.0, SECOND.gamma_multiply(0.3));
    }
    if base > 0.0 {
        painter.line_segment(
            [Pos2::new(x_of(base), bar.top() - 3.0), Pos2::new(x_of(base), bar.bottom() + 3.0)],
            Stroke::new(1.0, THEME.label),
        );
        painter.circle_filled(Pos2::new(x_of(now), bar.center().y), 5.0, THEME.accent);
    }
    painter.text(Pos2::new(bar.left(), bar.bottom() + 6.0), Align2::LEFT_TOP, "0.1 Hz", small.clone(), THEME.dim);
    painter.text(Pos2::new(bar.right(), bar.bottom() + 6.0), Align2::RIGHT_TOP, "5 kHz", small, THEME.dim);
}

/// The section panels along the bottom: a row of `cells` knob widths with gaps between, so
/// both views have knobs of the same size.
struct Sections {
    rect: Rect,
    cell: f32,
    left: f32,
}

impl Sections {
    const GAP: f32 = 10.0;

    fn new(rect: Rect) -> Self {
        Self { rect, cell: (rect.width() - 3.0 * Self::GAP) / 12.0, left: rect.left() }
    }

    /// The next panel, `cells` knobs wide, or to the right edge when `None`.
    fn next(&mut self, cells: Option<f32>) -> Rect {
        let right = cells.map_or(self.rect.right(), |c| self.left + c * self.cell);
        let r = Rect::from_min_max(Pos2::new(self.left, self.rect.top()), Pos2::new(right, self.rect.bottom()));
        self.left = r.right() + Self::GAP;
        r
    }

    /// Where knob `i` (counting from 0, fractions allowed) of a panel goes.
    fn knob(&self, r: Rect, i: f32) -> Rect {
        Rect::from_min_size(Pos2::new(r.left() + self.cell * i, r.top() + 30.0), Vec2::new(self.cell, 84.0))
    }
}

fn titled_panel(ui: &egui::Ui, r: Rect, title: &str, active: bool) {
    panel(ui.painter(), r, THEME.panel);
    ui.painter().text(
        r.left_top() + Vec2::new(12.0, 8.0),
        Align2::LEFT_TOP,
        title,
        FontId::proportional(12.0),
        if active { THEME.label } else { THEME.dim },
    );
}

fn frequency_knob(ui: &mut egui::Ui, setter: &ParamSetter, params: &RingModParams, ring: bool, area: Rect) {
    Knob::new(&params.frequency, "FREQUENCY")
        .hover("The carrier's frequency. Below about 20 Hz it's a tremolo, above it a clangy, metallic ring")
        .active(ring)
        .show(ui, setter, &THEME, area);
}

fn waveform_buttons(ui: &mut egui::Ui, setter: &ParamSetter, params: &RingModParams, area: Rect) {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
    child.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
    let w = area.width();
    options(
        &mut child,
        setter,
        &params.waveform,
        &[
            (WaveformParam::Sine, "SINE", "A pure carrier: just the sum and the difference"),
            (WaveformParam::Triangle, "TRIANGLE", "Adds faint odd-harmonic sidebands"),
            (WaveformParam::Square, "SQUARE", "Strong odd-harmonic sidebands, band-limited"),
            (WaveformParam::Saw, "SAW", "Every harmonic's sidebands, band-limited"),
        ],
        w,
    );
}

fn shift_knob(ui: &mut egui::Ui, setter: &ParamSetter, params: &RingModParams, ring: bool, area: Rect) {
    Knob::new(&params.shift, "SHIFT")
        .hover("How far every frequency moves, in Hz. Positive shifts up, negative down")
        .origin(0.0)
        .active(!ring)
        .show(ui, setter, &THEME, area);
}

fn mix_and_output(ui: &mut egui::Ui, setter: &ParamSetter, params: &RingModParams, mix: Rect, output: Rect) {
    Knob::new(&params.mix, "MIX").hover("The effect against the dry signal. 0% is the input untouched").show(ui, setter, &THEME, mix);
    Knob::new(&params.output, "OUTPUT").hover("The level after the mix").origin(0.0).show(ui, setter, &THEME, output);
}

/// The simple view's knobs: the carrier or the shift, the mix and the output, and a note
/// naming any control it hides that's shaping the sound (ADR 0013).
fn simple_controls(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &RingModParams) {
    let mut sections = Sections::new(rect);
    let ring_rect = sections.next(Some(3.0));
    let shift_rect = sections.next(Some(2.0));
    let out_rect = sections.next(Some(3.0));
    let note_rect = sections.next(None);
    let cell = sections.cell;
    let ring = params.mode.value() == ModeParam::Ring;

    titled_panel(ui, ring_rect, "RING", ring);
    titled_panel(ui, shift_rect, "SHIFT", !ring);
    titled_panel(ui, out_rect, "OUTPUT", true);
    titled_panel(ui, note_rect, "ADVANCED", false);

    frequency_knob(ui, setter, params, ring, sections.knob(ring_rect, 0.25));
    waveform_buttons(
        ui,
        setter,
        params,
        Rect::from_min_max(
            Pos2::new(ring_rect.left() + cell * 1.5 + 4.0, ring_rect.top() + 28.0),
            Pos2::new(ring_rect.right() - 10.0, ring_rect.bottom() - 10.0),
        ),
    );
    shift_knob(ui, setter, params, ring, sections.knob(shift_rect, 0.5));
    mix_and_output(ui, setter, params, sections.knob(out_rect, 0.5), sections.knob(out_rect, 1.5));

    let mut child = ui.new_child(
        egui::UiBuilder::new().max_rect(Rect::from_min_max(note_rect.min + Vec2::new(12.0, 34.0), note_rect.max - Vec2::new(12.0, 10.0))),
    );
    let ui = &mut child;
    ui.spacing_mut().item_spacing = Vec2::new(4.0, 8.0);
    let hidden = params.hidden_changes();
    if hidden.is_empty() {
        ui.add(
            egui::Label::new(
                RichText::new("Fine shift, stereo, modulation and feedback are in Advanced. Nothing there is set.")
                    .size(12.0)
                    .color(THEME.dim),
            )
            .wrap(),
        );
    } else {
        let text = format!("Also set in Advanced: {}", hidden.join(", "));
        let label = egui::Label::new(RichText::new(text).size(12.0).color(THEME.accent)).wrap().sense(Sense::click());
        if ui.add(label).on_hover_text("These controls are hidden here but still shape the sound. Click to show them").clicked() {
            params.advanced_view.store(true, Ordering::Relaxed);
        }
    }
}

/// The advanced view: the four sections of knobs along the bottom.
fn controls(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &RingModParams, shared: &Shared) {
    let mut sections = Sections::new(rect);
    let ring_rect = sections.next(Some(2.5));
    let shift_rect = sections.next(Some(3.0));
    let mod_rect = sections.next(Some(3.5));
    let out_rect = sections.next(Some(3.0));
    let cell = sections.cell;
    let knob_area = |r: Rect, i: f32| sections.knob(r, i);
    let mode = params.mode.value();
    let ring = mode == ModeParam::Ring;
    let stereo_available = shared.channels.load(Ordering::Relaxed) > 1;

    for (r, title, active) in
        [(ring_rect, "RING", ring), (shift_rect, "SHIFT", !ring), (mod_rect, "MODULATION", true), (out_rect, "OUTPUT", true)]
    {
        titled_panel(ui, r, title, active);
    }

    // Ring: frequency and waveform.
    frequency_knob(ui, setter, params, ring, knob_area(ring_rect, 0.0));
    waveform_buttons(
        ui,
        setter,
        params,
        Rect::from_min_max(
            Pos2::new(ring_rect.left() + cell + 4.0, ring_rect.top() + 28.0),
            Pos2::new(ring_rect.right() - 10.0, ring_rect.bottom() - 10.0),
        ),
    );

    // Shift: coarse, fine and stereo.
    shift_knob(ui, setter, params, ring, knob_area(shift_rect, 0.0));
    Knob::new(&params.fine, "FINE").hover("Added to the shift, for slow beating and phasing effects").origin(0.0).active(!ring).show(
        ui,
        setter,
        &THEME,
        knob_area(shift_rect, 1.0),
    );
    {
        let area = Rect::from_min_max(
            Pos2::new(shift_rect.left() + cell * 2.0 + 4.0, shift_rect.top() + 40.0),
            Pos2::new(shift_rect.right() - 10.0, shift_rect.top() + 66.0),
        );
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
        let on = params.stereo.value();
        let hover = if ring {
            "Stereo: the right channel's carrier runs a quarter cycle ahead of the left's"
        } else {
            "Stereo: the right channel shifts the other way, for a wide, swirling sound"
        };
        if child
            .add_enabled(stereo_available, egui::Button::selectable(on, "STEREO").min_size(Vec2::new(area.width(), 24.0)))
            .on_hover_text(hover)
            .clicked()
        {
            set(setter, &params.stereo, !on);
        }
    }

    // Modulation: source, depth and LFO rate.
    {
        let area = Rect::from_min_max(
            Pos2::new(mod_rect.left() + 10.0, mod_rect.top() + 28.0),
            Pos2::new(mod_rect.left() + cell * 1.5 - 4.0, mod_rect.bottom() - 10.0),
        );
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
        child.spacing_mut().item_spacing = Vec2::new(4.0, 6.0);
        let w = area.width();
        options(
            &mut child,
            setter,
            &params.mod_source,
            &[
                (ModSourceParam::Off, "OFF", "A steady frequency"),
                (ModSourceParam::Lfo, "LFO", "A sine LFO sweeps the frequency up and down by the depth"),
                (ModSourceParam::Envelope, "ENVELOPE", "The input's level moves the frequency: louder goes further by the depth"),
            ],
            w,
        );
    }
    let source = params.mod_source.value();
    Knob::new(&params.mod_depth, "DEPTH")
        .hover("How far the modulation moves the frequency, in octaves. Negative moves the other way")
        .origin(0.0)
        .active(source != ModSourceParam::Off)
        .show(ui, setter, &THEME, knob_area(mod_rect, 1.5));
    Knob::new(&params.lfo_rate, "LFO RATE").hover("The LFO's speed in cycles per second").active(source == ModSourceParam::Lfo).show(
        ui,
        setter,
        &THEME,
        knob_area(mod_rect, 2.5),
    );

    Knob::new(&params.feedback, "FEEDBACK")
        .hover("Feeds the effect's output back into its input, through a soft limiter. In shift mode it makes rising or falling spirals")
        .show(ui, setter, &THEME, knob_area(out_rect, 0.0));
    mix_and_output(ui, setter, params, knob_area(out_rect, 1.0), knob_area(out_rect, 2.0));
}

#[cfg(test)]
mod tests {
    use super::*;
    use look::headless::Headless;

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, advanced, picture) in
            [(MIN_SIZE, false, "ring-modulator-simple"), (MIN_SIZE, true, "ring-modulator-smallest"), (WINDOW_SIZE, true, "ring-modulator")]
        {
            let plugin = crate::OpenRingModulator::default();
            plugin.params.advanced_view.store(advanced, Ordering::Relaxed);
            let mut editor = RingModEditor::new(plugin.params.clone(), plugin.shared.clone());
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            editor.gui = Some(window.gui());
            window.frame(vec![], |ui| editor.draw(ui));
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            let hidden = ["FINE: ", "DEPTH: ", "LFO RATE: ", "FEEDBACK: "].into_iter().filter(|_| advanced);
            for control in ["FREQUENCY: ", "SHIFT: ", "MIX: ", "OUTPUT: "].into_iter().chain(hidden) {
                assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
            }
        }
    }
}
