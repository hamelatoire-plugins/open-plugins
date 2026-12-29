use crate::chroma::BINS;
use crate::key::{self, Key, Mode, Profile, NOTE_NAMES};
use crate::{DetectorParams, Shared};
use egui::{self, Align2, Color32, FontId, Mesh, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};
use look::{choice, panel, set, title, Knob, Theme, BLUE};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use update_notice::{Product, Updates};

/// The family's look, in the family's blue (ADR 0018 at the root).
const THEME: Theme = Theme::new(BLUE);
/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-key-detector", name: "OpenKeyDetector", version: env!("CARGO_PKG_VERSION") };
const SEGMENT: Color32 = Color32::from_rgb(36, 44, 55);
const TONIC: Color32 = Color32::from_rgb(255, 196, 70);

/// Seconds of music before the editor names a key at all.
const FIRST_GUESS_SECONDS: f32 = 2.0;
/// Seconds of music before the key counts as more than a first guess.
const SETTLE_SECONDS: f32 = 10.0;
/// How long the best key must stay the same, in seconds of music, to count as settled.
const STABLE_SECONDS: f32 = 5.0;
/// How many runners-up are listed.
const ALTERNATIVES: usize = 3;

/// The window's size when it first opens.
const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(880.0, 500.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(760.0, 440.0);

/// What the display remembers between frames.
struct State {
    generation: u64,
    profile: [f32; BINS],
    frame: [f32; BINS],
    heard: f32,

    cents: f32,
    chroma: [f32; 12],
    /// The latest analysis's pitch classes, smoothed so the markers don't flicker.
    live: [f32; 12],
    ranking: [(Key, f32); 24],
    /// The best key, and how much music had been heard when it last changed.
    best: Option<(Key, f32)>,
    /// When the key was last copied, in egui's seconds.
    copied_at: Option<f64>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            generation: 0,
            profile: [0.0; BINS],
            frame: [0.0; BINS],
            heard: 0.0,
            cents: 0.0,
            chroma: [0.0; 12],
            live: [0.0; 12],
            ranking: [(Key::new(0, Mode::Major), 0.0); 24],
            best: None,
            copied_at: None,
        }
    }
}

impl State {
    /// Copies the latest analysis from the audio thread. Returns true if it's a new one.
    fn take(&mut self, shared: &Shared) -> bool {
        let Ok(chroma) = shared.chroma.lock() else {
            return false;
        };
        if chroma.generation == self.generation {
            return false;
        }
        self.generation = chroma.generation;
        self.profile = chroma.profile;
        self.frame = chroma.frame;
        self.heard = chroma.heard;
        true
    }

    fn update(&mut self, profile: Profile, dt: f32) {
        self.cents = key::tuning_cents(&self.profile);
        self.chroma = key::fold(&self.profile, self.cents);
        self.ranking = key::rank(&self.chroma, profile);
        let frame = key::fold(&self.frame, self.cents);
        let peak = frame.iter().fold(0.0_f32, |a, &b| a.max(b));
        let follow = 1.0 - (-dt * 6.0).exp();
        for (live, &now) in self.live.iter_mut().zip(&frame) {
            let target = if peak > 0.0 { now / peak } else { 0.0 };
            *live += (target - *live) * follow;
        }
        if self.heard < FIRST_GUESS_SECONDS {
            self.best = None;
            return;
        }
        let top = self.ranking[0].0;
        if self.best.is_none_or(|(key, _)| key != top) {
            self.best = Some((top, self.heard));
        }
    }

    /// The key to show, once enough music has been heard.
    fn key(&self) -> Option<Key> {
        self.best.map(|(key, _)| key)
    }

    fn status(&self, holding: bool) -> (&'static str, bool) {
        let settled = self.best.is_some_and(|(_, since)| self.heard >= SETTLE_SECONDS && self.heard - since >= STABLE_SECONDS);
        let text = if holding {
            "Holding"
        } else if self.best.is_none() {
            "Listening…"
        } else if self.heard < SETTLE_SECONDS {
            "First guess, still listening"
        } else if settled {
            "Settled"
        } else {
            "Still weighing it up"
        };
        (text, settled)
    }
}

pub type Editor = EguiEditor<DetectorEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<DetectorParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        DetectorEditor::new(params, shared),
    )
}

pub struct DetectorEditor {
    params: Arc<DetectorParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    /// The opt-in update notice (ADR 0017 at the repository's root).
    updates: Updates,
    state: State,
}

impl NiceEguiApp for DetectorEditor {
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
        Ok(())
    }

    fn editor_closed(&mut self) {
        self.gui = None;
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut nice_plug_egui::Frame) {
        self.draw(ui);
    }
}

impl DetectorEditor {
    fn new(params: Arc<DetectorParams>, shared: Arc<Shared>) -> Self {
        Self { params, shared, gui: None, updates: Updates::new(PRODUCT), state: State::default() }
    }

    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        let setter = &gui.param_setter();
        let (params, shared, state) = (&*self.params, &*self.shared, &mut self.state);

        // The live markers move all the time, so draw every frame.
        ui.ctx().request_repaint();
        let dt = ui.input(|i| i.stable_dt).min(0.1);
        state.take(shared);
        state.update(params.profile.value(), dt);

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                top_bar(ui, setter, params, shared, state, &mut self.updates);
                ui.add_space(6.0);
                strip(ui, setter, params, state);
                ui.add_space(8.0);

                let full = ui.available_rect_before_wrap();
                let wheel_size = full.height().min(full.width() * 0.45);
                let wheel_rect = Rect::from_min_size(Pos2::new(full.right() - wheel_size, full.top()), Vec2::splat(wheel_size));
                let left = Rect::from_min_max(full.min, Pos2::new(wheel_rect.left() - 10.0, full.bottom()));
                // Leaves the notes heard enough height for their bars in the smallest window.
                let key_height = (left.height() - 100.0).min(226.0);
                let key_rect = Rect::from_min_max(left.min, Pos2::new(left.right(), left.top() + key_height));
                let chroma_rect = Rect::from_min_max(Pos2::new(left.left(), key_rect.bottom() + 10.0), left.max);
                ui.allocate_rect(full, Sense::hover());

                let holding = shared.hold.load(Ordering::Relaxed);
                key_panel(ui, key_rect, state, holding);
                chroma_panel(ui, chroma_rect, state);
                wheel(ui, wheel_rect, state);
            });
        });
    }
}

fn top_bar(ui: &mut egui::Ui, setter: &ParamSetter, params: &DetectorParams, shared: &Shared, state: &mut State, updates: &mut Updates) {
    ui.horizontal(|ui| {
        title(ui, &THEME, "OPEN KEY DETECTOR");
        ui.add_space(16.0);

        let holding = shared.hold.load(Ordering::Relaxed);
        if choice(ui, holding, if holding { "▶ Listen" } else { "⏸ Hold" }, "Stops listening and keeps the key it has", 0.0).clicked() {
            shared.hold.store(!holding, Ordering::Relaxed);
        }
        if ui.button("⟲ Reset").on_hover_text("Forgets everything heard so far. Use it before playing another song.").clicked() {
            shared.reset.store(true, Ordering::Relaxed);
            *state = State::default();
        }
        let now = ui.input(|i| i.time);
        let copied = state.copied_at.is_some_and(|at| now - at < 1.5);
        if let Some(key) = state.key() {
            if ui
                .button(if copied { "✔ Copied" } else { "Copy" })
                .on_hover_text("Copies the key, to paste into a tuner, a track name or notes")
                .clicked()
            {
                ui.ctx().copy_text(format!("{} ({})", key.name(), key.wheel_code()));
                state.copied_at = Some(now);
            }
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            updates.menu(ui);
            let profile = params.profile.value();
            egui::ComboBox::from_id_salt("profile")
                .selected_text(Profile::variants()[profile.to_index()])
                .width(170.0)
                .show_ui(ui, |ui| {
                    for (i, name) in Profile::variants().iter().enumerate() {
                        let option = Profile::from_index(i);
                        if ui.selectable_label(option == profile, *name).clicked() {
                            set(setter, &params.profile, option);
                        }
                    }
                })
                .response
                .on_hover_text(
                    "Which notes are expected in a key. Pop and electronic suits most modern \
                     music; the classical ones were measured on Western art music.",
                );
            ui.label(RichText::new("Profile").color(THEME.label));
        });
    });
}

/// The Window knob and the readouts beside it.
fn strip(ui: &mut egui::Ui, setter: &ParamSetter, params: &DetectorParams, state: &State) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 62.0), Sense::hover());
    panel(ui.painter(), rect, THEME.panel);
    let cell = rect.width() / 3.0;
    let area =
        |i: usize| Rect::from_min_size(Pos2::new(rect.left() + cell * i as f32 + 10.0, rect.top() + 7.0), Vec2::new(cell - 20.0, 48.0));
    Knob::new(&params.window, "WINDOW").beside().show(ui, setter, &THEME, area(0));

    let heard = state.heard as u32;
    readout(ui, area(1), "HEARD", &format!("{}:{:02} of music", heard / 60, heard % 60));
    let tuning = if state.heard > 0.0 {
        format!("A = {:.1} Hz ({:+.0} cents)", key::reference_hz(state.cents), state.cents)
    } else {
        "–".to_owned()
    };
    readout(ui, area(2), "TUNING", &tuning);
}

fn readout(ui: &egui::Ui, area: Rect, label: &str, value: &str) {
    let painter = ui.painter();
    let x = area.left() + 8.0;
    painter.text(Pos2::new(x, area.center().y - 2.0), Align2::LEFT_BOTTOM, label, FontId::proportional(13.0), THEME.text);
    painter.text(Pos2::new(x, area.center().y + 2.0), Align2::LEFT_TOP, value, FontId::proportional(13.0), THEME.label);
}

/// The key in large type, what it's related to, how sure the detector is, and the runners-up.
fn key_panel(ui: &egui::Ui, rect: Rect, state: &State, holding: bool) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.panel);
    let left = rect.left() + 18.0;
    let (status, settled) = state.status(holding);
    let ranking = &state.ranking;

    let Some(key) = state.key() else {
        painter.text(Pos2::new(left, rect.top() + 14.0), Align2::LEFT_TOP, "KEY", FontId::proportional(13.0), THEME.label);
        painter.text(Pos2::new(left, rect.top() + 30.0), Align2::LEFT_TOP, "—", FontId::proportional(60.0), THEME.label);
        painter.text(
            Pos2::new(left, rect.top() + 118.0),
            Align2::LEFT_TOP,
            "Play some music through the plugin.",
            FontId::proportional(15.0),
            THEME.label,
        );
        painter.text(Pos2::new(left, rect.top() + 142.0), Align2::LEFT_TOP, status, FontId::proportional(14.0), THEME.accent);
        return;
    };

    painter.text(Pos2::new(left, rect.top() + 14.0), Align2::LEFT_TOP, "KEY", FontId::proportional(13.0), THEME.label);
    let color = if state.heard < SETTLE_SECONDS { THEME.text.gamma_multiply(0.6) } else { Color32::WHITE };
    let name = painter.text(Pos2::new(left, rect.top() + 30.0), Align2::LEFT_TOP, key.name(), FontId::proportional(56.0), color);
    painter.text(
        Pos2::new(name.right() + 14.0, name.bottom() - 10.0),
        Align2::LEFT_BOTTOM,
        key.wheel_code(),
        FontId::proportional(26.0),
        TONIC,
    );
    painter.text(
        Pos2::new(left, name.bottom() + 6.0),
        Align2::LEFT_TOP,
        format!("Relative {}  ·  {}", key.relative().name(), key.relative().wheel_code()),
        FontId::proportional(15.0),
        THEME.label,
    );

    // How clearly it beats the runner-up.
    let clarity = key::clarity(ranking);
    let bar = Rect::from_min_size(Pos2::new(left, name.bottom() + 36.0), Vec2::new(150.0, 6.0));
    painter.rect_filled(bar, 3.0, THEME.grid);
    painter.rect_filled(
        Rect::from_min_size(bar.min, Vec2::new(bar.width() * clarity, bar.height())),
        3.0,
        if settled { THEME.accent } else { THEME.accent.gamma_multiply(0.6) },
    );
    let clarity_text = match clarity {
        c if c > 0.6 => "Clear",
        c if c > 0.25 => "Fairly clear",
        _ => "Ambiguous",
    };
    painter.text(
        Pos2::new(bar.right() + 10.0, bar.center().y),
        Align2::LEFT_CENTER,
        format!("{clarity_text}  ·  {status}"),
        FontId::proportional(14.0),
        if settled { THEME.accent } else { THEME.label },
    );

    // The runners-up, in a row below.
    let y = bar.bottom() + 22.0;
    painter.text(Pos2::new(left, y), Align2::LEFT_TOP, "ALTERNATIVES", FontId::proportional(13.0), THEME.label);
    let best_score = ranking[0].1.max(1e-6);
    let column = (rect.width() - 36.0) / ALTERNATIVES as f32;
    for (i, &(other, score)) in ranking.iter().skip(1).take(ALTERNATIVES).enumerate() {
        let x = left + column * i as f32;
        let width = column - 18.0;
        painter.text(Pos2::new(x, y + 20.0), Align2::LEFT_TOP, other.name(), FontId::proportional(16.0), THEME.text);
        painter.text(Pos2::new(x + width, y + 21.0), Align2::RIGHT_TOP, other.wheel_code(), FontId::proportional(14.0), THEME.label);
        let bar = Rect::from_min_size(Pos2::new(x, y + 42.0), Vec2::new(width, 4.0));
        painter.rect_filled(bar, 2.0, THEME.grid);
        let fill = (score / best_score).clamp(0.0, 1.0);
        painter.rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width() * fill, 4.0)), 2.0, THEME.label);
    }
}

/// How much of each pitch class has been heard, with the key's scale lit up and a marker for
/// what's playing now.
fn chroma_panel(ui: &egui::Ui, rect: Rect, state: &State) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.panel);
    painter.text(
        Pos2::new(rect.left() + 18.0, rect.top() + 12.0),
        Align2::LEFT_TOP,
        "NOTES HEARD",
        FontId::proportional(13.0),
        THEME.label,
    );
    let plot = Rect::from_min_max(Pos2::new(rect.left() + 18.0, rect.top() + 36.0), Pos2::new(rect.right() - 18.0, rect.bottom() - 26.0));
    if plot.height() < 20.0 {
        return;
    }
    let key = state.key();
    let scale = key.map(Key::scale).unwrap_or([false; 12]);
    let peak = state.chroma.iter().fold(0.0_f32, |a, &b| a.max(b));
    let cell = plot.width() / 12.0;
    for pc in 0..12 {
        let x = plot.left() + cell * pc as f32;
        let column = Rect::from_min_max(Pos2::new(x + 4.0, plot.top()), Pos2::new(x + cell - 4.0, plot.bottom()));
        painter.rect_filled(column, 3.0, SEGMENT);
        let level = if peak > 0.0 { state.chroma[pc] / peak } else { 0.0 };
        let color = match key {
            Some(k) if k.tonic == pc => TONIC,
            Some(_) if scale[pc] => THEME.accent,
            Some(_) => THEME.label.gamma_multiply(0.5),
            None => THEME.accent.gamma_multiply(0.7),
        };
        let top = column.bottom() - column.height() * level;
        painter.rect_filled(Rect::from_min_max(Pos2::new(column.left(), top), column.max), 3.0, color);
        let live_y = column.bottom() - column.height() * state.live[pc];
        if state.live[pc] > 0.02 {
            painter
                .line_segment([Pos2::new(column.left(), live_y), Pos2::new(column.right(), live_y)], Stroke::new(2.0_f32, Color32::WHITE));
        }
        painter.text(
            Pos2::new(column.center().x, plot.bottom() + 6.0),
            Align2::CENTER_TOP,
            NOTE_NAMES[pc],
            FontId::proportional(13.0),
            if scale[pc] { THEME.text } else { THEME.label },
        );
    }
}

/// The 24 keys around a circle of fifths, majors outside and their relative minors inside,
/// each lit by how well it matches.
fn wheel(ui: &egui::Ui, rect: Rect, state: &State) {
    let painter = ui.painter_at(rect);
    panel(&painter, rect, THEME.panel);
    let center = rect.center();
    let outer = rect.width() / 2.0 - 12.0;
    let middle = outer * 0.68;
    let inner = outer * 0.38;

    let mut score = [[0.0_f32; 2]; 12];
    for &(key, s) in &state.ranking {
        score[key.tonic][(key.mode == Mode::Minor) as usize] = s;
    }
    let best = state.key();
    let top = state.ranking[0].1;
    let low = state.ranking[23].1;
    let lit = |s: f32| {
        if best.is_none() || top - low < 1e-6 {
            0.0
        } else {
            ((s - low) / (top - low)).clamp(0.0, 1.0).powi(3)
        }
    };

    for step in 0..12 {
        let major = Key::new(step * 7, Mode::Major);
        let minor = major.relative();
        let angle = -std::f32::consts::FRAC_PI_2 + step as f32 * std::f32::consts::TAU / 12.0;
        for (key, r0, r1) in [(major, middle, outer), (minor, inner, middle)] {
            let s = lit(score[key.tonic][(key.mode == Mode::Minor) as usize]);
            let color = lerp(SEGMENT, THEME.accent, s);
            sector(&painter, center, r0 + 1.5, r1 - 1.5, angle, color);
            let is_best = best == Some(key);
            if is_best {
                sector_outline(&painter, center, r0 + 1.5, r1 - 1.5, angle, TONIC);
            }
            let label_at = center + Vec2::angled(angle) * (r0 + r1) / 2.0;
            let size = if key.mode == Mode::Major { 16.0 } else { 13.0 };
            painter.text(
                label_at,
                Align2::CENTER_CENTER,
                key.short_name(),
                FontId::proportional(size),
                if is_best || s > 0.5 { Color32::WHITE } else { THEME.label },
            );
        }
    }
    let (text, color) = match best {
        Some(key) => (key.wheel_code(), TONIC),
        None => ("–".to_owned(), THEME.label),
    };
    painter.text(center, Align2::CENTER_CENTER, text, FontId::proportional(22.0), color);
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

/// The points along an annular sector 30° wide centred on `angle`, outer edge then inner.
fn sector_points(center: Pos2, r0: f32, r1: f32, angle: f32) -> (Vec<Pos2>, Vec<Pos2>) {
    let half = std::f32::consts::PI / 12.0 - 0.012;
    let steps = 12;
    let at = |r: f32, i: usize| center + Vec2::angled(angle - half + 2.0 * half * i as f32 / steps as f32) * r;
    ((0..=steps).map(|i| at(r1, i)).collect(), (0..=steps).map(|i| at(r0, i)).collect())
}

fn sector(painter: &egui::Painter, center: Pos2, r0: f32, r1: f32, angle: f32, color: Color32) {
    let (outer, inner) = sector_points(center, r0, r1, angle);
    let mut mesh = Mesh::default();
    for (o, i) in outer.iter().zip(&inner) {
        mesh.colored_vertex(*o, color);
        mesh.colored_vertex(*i, color);
    }
    for k in 0..outer.len() as u32 - 1 {
        let base = 2 * k;
        mesh.add_triangle(base, base + 1, base + 2);
        mesh.add_triangle(base + 1, base + 3, base + 2);
    }
    painter.add(Shape::mesh(mesh));
}

fn sector_outline(painter: &egui::Painter, center: Pos2, r0: f32, r1: f32, angle: f32, color: Color32) {
    let (outer, mut inner) = sector_points(center, r0, r1, angle);
    inner.reverse();
    let mut points = outer;
    points.extend(inner);
    painter.add(Shape::closed_line(points, Stroke::new(2.0_f32, color)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use conformance::{sound, Host};
    use look::headless::Headless;

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, picture) in [(MIN_SIZE, "key-detector-smallest"), (WINDOW_SIZE, "key-detector")] {
            let plugin = crate::KeyDetector::default();
            let mut editor = DetectorEditor::new(plugin.params.clone(), plugin.shared.clone());
            let mut window = Headless::new(size.width, size.height);
            THEME.apply(window.ctx());
            editor.gui = Some(window.gui());
            window.frame(vec![], |ui| editor.draw(ui));
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            assert!(names.iter().any(|name| name.starts_with("WINDOW: ")), "the knob isn\'t among {names:?}");
        }
    }

    /// The README's and the website's picture: a minute and a half of chords in A minor.
    #[test]
    fn the_window_shows_a_key() {
        if std::env::var_os("LOOK_PICTURES").is_none() {
            return;
        }
        let mut host = Host::<crate::KeyDetector>::new(crate::KeyDetector::AUDIO_IO_LAYOUTS[0], 22_050.0);
        let (params, shared) = (host.plugin.params.clone(), host.plugin.shared.clone());
        assert!(host.activate());
        // A minor, F, D minor and E minor, two seconds each, from the bass up.
        const CHORDS: [[i32; 4]; 4] = [[45, 57, 60, 64], [41, 57, 60, 65], [50, 57, 62, 65], [40, 55, 59, 64]];
        let song = |t: f64| {
            let chord = CHORDS[(t / 2.0) as usize % CHORDS.len()];
            let hz = |midi: i32| 440.0 * 2f64.powf((midi - 69) as f64 / 12.0);
            [0.3 * chord.map(|midi| sound::note(hz(midi), t, t % 2.0, 0.8)).iter().sum::<f32>(); 2]
        };
        let mut editor = DetectorEditor::new(params.clone(), shared.clone());
        let mut window = Headless::new(WINDOW_SIZE.width, WINDOW_SIZE.height);
        THEME.apply(window.ctx());
        editor.gui = Some(window.gui());
        // The editor calls a key settled once it has stayed the best for a while.
        host.perform(8.0, song);
        window.frame(vec![], |ui| editor.draw(ui));
        host.perform(81.0, song);
        for _ in 0..60 {
            host.perform(1.0 / 60.0, song);
            window.frame(vec![], |ui| editor.draw(ui));
        }
        window.picture("key-detector-playing");
    }
}
