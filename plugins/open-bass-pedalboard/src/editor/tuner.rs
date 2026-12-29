//! The tuner's two views (ADR 0026): the small screen in the Input column, and the large one that
//! a click on it opens over the pedals. Both draw one [`Reading`], taken once a frame, through one
//! function, [`draw_reading`], so they can't show different notes.

use super::*;

/// What the tuner shows this frame.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Reading {
    on: bool,
    heard: Option<Heard>,
    /// The last note heard, shown dimmed between notes.
    last: Option<Note>,
}

type Note = (&'static str, i32);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Heard {
    note: Note,
    /// The fast reading (ADR 0026), which moves the needle.
    needle_cents: f32,
    /// The stretch fit's reading (ADR 0049), once the note has held for 0.4 s.
    fit_cents: Option<f32>,
}

impl Heard {
    /// The most exact reading there is so far. It colours the note.
    fn cents(&self) -> f32 {
        self.fit_cents.unwrap_or(self.needle_cents)
    }
}

impl Reading {
    /// `hz` and `fit_hz` are 0 with no note, or no fit yet.
    fn new(on: bool, hz: f32, fit_hz: f32, reference_hz: f32, last: Option<Note>) -> Self {
        let heard = (on && hz > 0.0).then(|| {
            let needle = note_at(hz, reference_hz);
            let fit = (fit_hz > 0.0).then(|| note_at(fit_hz, reference_hz));
            let (name, octave, _) = fit.unwrap_or(needle);
            Heard { note: (name, octave), needle_cents: needle.2, fit_cents: fit.map(|f| f.2) }
        });
        Self { on, heard, last: heard.map(|h| h.note).or(last) }
    }

    /// The line under the note: the cents, or what to do.
    fn readout(&self) -> String {
        match self.heard {
            Some(Heard { fit_cents: Some(cents), .. }) => format!("{cents:+.1} cents"),
            Some(_) => "--".to_owned(),
            None if self.on => "play a note".to_owned(),
            None => "TUNER".to_owned(),
        }
    }

    /// The colour band in words, so it isn't told by colour alone (ADR 0068).
    fn advice(&self) -> &'static str {
        match self.heard.map(|h| h.cents()) {
            Some(cents) if cents.abs() <= IN_TUNE_CENTS => "IN TUNE",
            Some(cents) if cents < 0.0 => "FLAT: TUNE UP",
            Some(_) => "SHARP: TUNE DOWN",
            None => "",
        }
    }

    /// The reading as a screen reader would say it.
    fn spoken(&self) -> String {
        match self.heard {
            Some(Heard { note: (name, octave), .. }) => format!("{name}{octave}, {}, {}", self.readout(), self.advice()),
            None if self.on => "no note".to_owned(),
            None => "off".to_owned(),
        }
    }
}

const IN_TUNE_CENTS: f32 = 0.5;
const CLOSE_CENTS: f32 = 5.0;

/// The tuner's colour bands (ADR 0049): green within half a cent, amber within 5 cents, red past.
fn tune_color(cents: f32) -> Color32 {
    if cents.abs() <= IN_TUNE_CENTS {
        LEVEL
    } else if cents.abs() <= CLOSE_CENTS {
        WARM
    } else {
        HOT
    }
}

/// The tuner as the window shows it. Only the editor holds it: whether the large view is open
/// isn't a parameter and isn't saved with the session.
pub(super) struct TunerView {
    pub(super) reading: Reading,
    open: bool,
    /// Opening the large view turned the tuner on, so closing it turns it off again.
    turned_on: bool,
    /// Escape was pressed this frame, and nothing else in the window was there to take it.
    escape: bool,
    /// What the last frame left: a text being typed, and whether any control had the focus.
    typing: bool,
    focused: bool,
}

impl Default for TunerView {
    fn default() -> Self {
        let reading = Reading { on: false, heard: None, last: None };
        Self { reading, open: false, turned_on: false, escape: false, typing: false, focused: false }
    }
}

impl TunerView {
    /// Takes this frame's reading and its Escape. Before anything is drawn, since an open menu
    /// closes on the same key.
    pub(super) fn begin_frame(&mut self, ctx: &egui::Context, p: &BassPedalboardParams, shared: &Shared) {
        let load = |value: &AtomicF32| value.load(Ordering::Relaxed);
        self.reading = Reading::new(
            p.tuner.on.value(),
            load(&shared.tuner_hz),
            load(&shared.tuner_fit_hz),
            load(&shared.tuner_reference_hz).max(1.0),
            self.reading.last,
        );
        self.escape = ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !self.typing && !ctx.any_popup_open();
    }

    pub(super) fn end_frame(&mut self, ctx: &egui::Context) {
        self.typing = ctx.text_edit_focused();
        self.focused = ctx.memory(|m| m.focused()).is_some();
    }

    pub(super) fn is_open(&self) -> bool {
        self.open
    }

    pub(super) fn escape(&self) -> bool {
        self.escape
    }

    /// Opens the large view, and turns the tuner on if it's off.
    fn open(&mut self, setter: &ParamSetter, p: &BassPedalboardParams) {
        self.open = true;
        self.turned_on = !p.tuner.on.value();
        if self.turned_on {
            set(setter, &p.tuner.on, true);
        }
    }

    /// Closes the large view, and leaves the tuner as opening it found it, so a board that MUTE
    /// silenced plays again. The TUNE switch, pressed meanwhile, has the last word.
    pub(super) fn close(&mut self, ui: &egui::Ui, setter: &ParamSetter, p: &BassPedalboardParams) {
        self.open = false;
        if std::mem::take(&mut self.turned_on) {
            set(setter, &p.tuner.on, false);
        }
        // Someone at the keyboard goes back to where the view was opened from (ADR 0068).
        if self.focused {
            ui.memory_mut(|m| m.request_focus(small_id(ui)));
        }
    }
}

fn small_id(ui: &egui::Ui) -> egui::Id {
    ui.scope_id().with("tuner-display")
}

/// Where each part of a reading goes in a view, and how big it is.
struct Face {
    note: Pos2,
    note_size: f32,
    octave_size: f32,
    readout: Pos2,
    readout_size: f32,
    bar: Rect,
    /// How far the needle reaches past the bar, above and below.
    reach: f32,
    needle_width: f32,
}

impl Face {
    fn small(screen: Rect) -> Self {
        let x = screen.center().x;
        Self {
            note: Pos2::new(x, screen.top() + 24.0),
            note_size: 28.0,
            octave_size: 11.0,
            readout: Pos2::new(x, screen.top() + 46.0),
            readout_size: 10.0,
            bar: Rect::from_min_max(screen.left_bottom() + Vec2::new(8.0, -13.0), screen.right_bottom() + Vec2::new(-8.0, -8.0)),
            reach: 4.0,
            needle_width: 3.0,
        }
    }

    fn large(area: Rect, scale: f32) -> Self {
        let at = |y: f32| Pos2::new(area.center().x, area.top() + y * area.height());
        Self {
            note: at(0.32),
            // Whole points, so dragging the window's corner doesn't fill the font atlas.
            note_size: (190.0 * scale).round(),
            octave_size: (64.0 * scale).round(),
            readout: at(0.59),
            readout_size: (44.0 * scale).round(),
            bar: Rect::from_center_size(at(0.78), Vec2::new(area.width() * 0.88, 22.0 * scale)),
            reach: 9.0 * scale,
            needle_width: 9.0 * scale,
        }
    }

    fn x_of(&self, cents: f32) -> f32 {
        self.bar.center().x + (cents / 50.0).clamp(-1.0, 1.0) * self.bar.width() / 2.0
    }
}

/// Draws the note and its octave, the cents and the needle. Both views come through here.
fn draw_reading(painter: &egui::Painter, face: &Face, reading: &Reading) {
    let color = reading.heard.map_or(DIM, |h| tune_color(h.cents()));
    let (name, octave) = reading.last.map_or(("--", String::new()), |(name, octave)| (name, octave.to_string()));
    let name = painter.layout_no_wrap(name.to_owned(), FontId::proportional(face.note_size), color);
    let octave_color = if reading.heard.is_some() { LABEL } else { DIM };
    let octave = painter.layout_no_wrap(octave, FontId::proportional(face.octave_size), octave_color);
    let left = face.note.x - (name.size().x + octave.size().x) / 2.0;
    let octave_at = Pos2::new(left + name.size().x, face.note.y - face.note_size * 0.21 - octave.size().y / 2.0);
    painter.galley(Pos2::new(left, face.note.y - name.size().y / 2.0), name, color);
    painter.galley(octave_at, octave, octave_color);

    let readout_color = match reading.heard {
        Some(Heard { fit_cents: Some(_), .. }) => color,
        Some(_) => LABEL,
        None => DIM,
    };
    painter.text(face.readout, Align2::CENTER_CENTER, reading.readout(), FontId::proportional(face.readout_size), readout_color);

    let bar = face.bar;
    painter.rect_filled(bar, 2.0, Color32::from_gray(if reading.heard.is_some() { 30 } else { 24 }));
    let mark = |x: f32, reach: f32, stroke: Stroke| {
        painter.line_segment([Pos2::new(x, bar.top() - reach), Pos2::new(x, bar.bottom() + reach)], stroke);
    };
    mark(bar.center().x, face.reach * 0.75, Stroke::new((face.needle_width / 3.0).max(1.0), DIM));
    if let Some(heard) = reading.heard {
        mark(face.x_of(heard.needle_cents), face.reach, Stroke::new(face.needle_width, tune_color(heard.needle_cents)));
    }
}

/// Two arrows at the ends of a diagonal: pointing apart to open the large view, together to close it.
fn size_icon(painter: &egui::Painter, rect: Rect, open: bool, color: Color32) {
    let stroke = Stroke::new((rect.width() / 7.0).max(1.2), color);
    let arm = rect.width() * 0.45;
    for (corner, inward) in [(rect.right_top(), Vec2::new(-1.0, 1.0)), (rect.left_bottom(), Vec2::new(1.0, -1.0))] {
        let near_centre = corner + inward * arm;
        let (tip, arms) = if open { (near_centre, -inward) } else { (corner, inward) };
        painter.line_segment([corner, near_centre], stroke);
        painter.line_segment([tip, tip + Vec2::new(arms.x * arm, 0.0)], stroke);
        painter.line_segment([tip, tip + Vec2::new(0.0, arms.y * arm)], stroke);
    }
}

/// The small screen, 70 points high: a button that opens and closes the large view.
pub(super) fn small(ui: &mut egui::Ui, setter: &ParamSetter, screen: Rect, p: &BassPedalboardParams, view: &mut TunerView) {
    let does = if view.open { "Close the large tuner" } else { "Open the large tuner" };
    let response = ui.interact(screen, small_id(ui), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!(
        "{does}. The tuner is always first in the chain: it hears your bass before any pedal, down to a five-string's low B. The needle is -50 to +50 cents: green within half a cent, amber within 5, red past that",
    ));
    let label = format!("Tuner: {}. {does}", view.reading.spoken());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, view.open, label.clone()));

    let painter = ui.painter();
    painter.rect_filled(screen, 6.0, SCREEN);
    let hovered = response.hovered();
    if response.has_focus() {
        painter.rect_stroke(screen, 6.0, Stroke::new(2.0, LABEL), StrokeKind::Inside);
    } else if hovered || view.reading.on {
        painter.rect_stroke(screen, 6.0, Stroke::new(1.0, TUNER.gamma_multiply(if hovered { 1.0 } else { 0.6 })), StrokeKind::Inside);
    }
    draw_reading(painter, &Face::small(screen), &view.reading);
    let icon = Rect::from_min_size(screen.right_top() + Vec2::new(-11.0, 4.0), Vec2::splat(7.0));
    size_icon(painter, icon, view.open, if hovered { TEXT } else { LABEL });

    if response.clicked() {
        if view.open {
            view.close(ui, setter, p);
        } else {
            view.open(setter, p);
        }
    }
}

/// The large view, in the pedals' place. A click anywhere but on its switches closes it.
pub(super) fn large(ui: &mut egui::Ui, setter: &ParamSetter, area: Rect, p: &BassPedalboardParams, view: &mut TunerView) {
    // 1 at the smallest window. Past 2.4 times that it only gets more room.
    let scale = (area.width() / 676.0).min(area.height() / 490.0).clamp(0.5, 2.4);
    let response = ui.interact(area, ui.scope_id().with("large-tuner"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let label = format!("Large tuner: {}. Close the large tuner", view.reading.spoken());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.clone()));

    let painter = ui.painter().clone();
    painter.rect_filled(area, 12.0, SCREEN);
    let edge = if response.has_focus() { Stroke::new(2.0, LABEL) } else { Stroke::new(1.0, TUNER.gamma_multiply(0.6)) };
    painter.rect_stroke(area, 12.0, edge, StrokeKind::Inside);

    let small_text = FontId::proportional((13.0 * scale).round());
    let title = format!("TUNER   A4 {:.1} Hz", p.tuner.reference.value());
    painter.text(area.left_top() + Vec2::splat(16.0), Align2::LEFT_TOP, title, small_text.clone(), LABEL);
    let icon = Rect::from_min_size(area.right_top() + Vec2::new(-16.0 - 13.0 * scale, 16.0), Vec2::splat(13.0 * scale));
    let ink = if response.hovered() { TEXT } else { LABEL };
    size_icon(&painter, icon, true, ink);
    painter.text(icon.left_top() - Vec2::new(8.0, 0.0), Align2::RIGHT_TOP, "Click or press Esc to close", small_text.clone(), ink);

    let face = Face::large(area, scale);
    // The scale under the needle.
    let ticks = [-50.0_f32, -25.0, 0.0, 25.0, 50.0];
    for cents in ticks {
        let (x, top) = (face.x_of(cents), face.bar.bottom());
        painter.line_segment([Pos2::new(x, top), Pos2::new(x, top + face.reach)], Stroke::new(1.5, DIM));
        let label = if cents == 0.0 { "0".to_owned() } else { format!("{cents:+.0}") };
        painter.text(Pos2::new(x, top + face.reach + 3.0), Align2::CENTER_TOP, label, small_text.clone(), LABEL);
    }
    draw_reading(&painter, &face, &view.reading);
    if let Some(heard) = view.reading.heard {
        let at = Pos2::new(area.center().x, area.top() + area.height() * 0.68);
        let font = FontId::proportional((20.0 * scale).round());
        painter.text(at, Align2::CENTER_CENTER, view.reading.advice(), font, tune_color(heard.cents()));
    }

    let size = Vec2::new(150.0, 34.0) * scale;
    let bottom = area.bottom() - 12.0 * scale - size.y;
    let gap = 6.0 * scale;
    let tune = Rect::from_min_size(Pos2::new(area.center().x - gap - size.x, bottom), size);
    let mute = Rect::from_min_size(Pos2::new(area.center().x + gap, bottom), size);
    switches(ui, setter, tune, mute, (15.0 * scale).round(), p, view);

    if response.clicked() {
        view.close(ui, setter, p);
    }
}

/// TUNE and MUTE: two switches styled like the Output column's AUTO, lit when on. The text says
/// ON as well, so the state isn't colour alone (ADR 0068). Both views have them.
pub(super) fn switches(
    ui: &mut egui::Ui,
    setter: &ParamSetter,
    tune: Rect,
    mute: Rect,
    text_size: f32,
    p: &BassPedalboardParams,
    view: &mut TunerView,
) {
    let mut switch = |rect: Rect, label: &str, lit: bool, color: Color32, name: &str, hover: &str| {
        let text = if lit { format!("{label} ON") } else { label.to_owned() };
        let text = egui::RichText::new(text).size(text_size).strong().color(if lit { Color32::BLACK } else { LABEL });
        let button = egui::Button::new(text)
            .fill(if lit { color } else { Color32::from_gray(40) })
            .stroke(Stroke::new(1.0, GRID))
            .wrap_mode(egui::TextWrapMode::Extend);
        let response = ui.put(rect, button).on_hover_text(hover);
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, lit, name));
        response.clicked()
    };
    let on = view.reading.on;
    if switch(tune, "TUNE", on, TUNER, "Tuner, TUNE", "Turn the tuner on or off. It sits first in the chain, before any pedal") {
        set(setter, &p.tuner.on, !on);
        view.turned_on = false;
    }
    let muting = p.tuner.mute.value();
    if switch(
        mute,
        "MUTE",
        muting,
        // Dimmed while the tuner is off, since it only mutes while tuning.
        if on { WARM } else { mix(Color32::from_gray(40), WARM, 0.45) },
        "Mute while tuning",
        "Mute while tuning: silences the board while the tuner is on, as a tuner pedal does. Turn it off to let the bass through",
    ) {
        set(setter, &p.tuner.mute, !muting);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Key, Modifiers, PointerButton};
    use look::headless::Headless;

    /// A low E, 2.4 cents sharp on the needle and 1.2 on the fit.
    const E_HZ: f32 = 41.2034;

    fn sharp_by(hz: f32, cents: f32) -> f32 {
        hz * 2.0_f32.powf(cents / 1200.0)
    }

    struct Rig {
        editor: PedalboardEditor,
        window: Headless,
        size: Vec2,
    }

    impl Rig {
        fn new(width: f32, height: f32) -> Self {
            let plugin = OpenBassPedalboard::default();
            let files = Files::new(plugin.loader.clone(), AsyncExecutor::new(Arc::new(|_| ()), Arc::new(|_| ())));
            let mut editor = PedalboardEditor::new(plugin.params.clone(), plugin.shared.clone(), files);
            let window = Headless::new(width, height);
            window.ctx().set_visuals(egui::Visuals { panel_fill: BACKGROUND, ..egui::Visuals::dark() });
            editor.gui = Some(window.gui());
            let mut rig = Self { editor, window, size: Vec2::new(width, height) };
            rig.settle();
            rig
        }

        fn settle(&mut self) {
            for _ in 0..2 {
                self.window.frame(vec![], |ui| self.editor.draw(ui));
            }
        }

        fn click(&mut self, pos: Pos2) {
            let button = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
            for events in [vec![Event::PointerMoved(pos)], vec![button(true)], vec![button(false)], vec![Event::PointerGone]] {
                self.window.frame(events, |ui| self.editor.draw(ui));
            }
            self.settle();
        }

        /// The middle of the small screen: 10 points of margin twice, then the column.
        fn click_small(&mut self) {
            self.click(Pos2::new(59.0, 250.0));
        }

        fn click_large(&mut self) {
            self.click(self.size.to_pos2() / 2.0);
        }

        fn press(&mut self, key: Key) {
            self.window.press(key, Modifiers::NONE, |ui| self.editor.draw(ui));
        }

        /// Presses Tab until the control whose name has `name` in it has the focus.
        fn tab_to(&mut self, name: &str) {
            for _ in 0..200 {
                self.press(Key::Tab);
                if self.window.focused().is_some_and(|focused| focused.contains(name)) {
                    return;
                }
            }
            panic!("Tab doesn't reach {name}");
        }

        fn play(&mut self, hz: f32, fit_hz: f32) {
            self.editor.shared.tuner_hz.store(hz, Ordering::Relaxed);
            self.editor.shared.tuner_fit_hz.store(fit_hz, Ordering::Relaxed);
            self.settle();
        }

        fn open(&self) -> bool {
            self.editor.tuner.is_open()
        }

        fn on(&self) -> bool {
            self.editor.params.tuner.on.value()
        }

        /// Every text the window shows, with its colour.
        fn texts(&mut self) -> Vec<(String, Color32)> {
            fn collect(shape: &egui::Shape, out: &mut Vec<(String, Color32)>) {
                match shape {
                    egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| collect(s, out)),
                    egui::Shape::Text(text) => {
                        let color = text.galley.job.sections.first().map_or(text.fallback_color, |s| s.format.color);
                        out.push((text.galley.text().to_owned(), color));
                    }
                    _ => {}
                }
            }
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)), ..Default::default() };
            let mut output = self.window.ctx().clone().run_ui(input, |ui| self.editor.draw(ui));
            output.textures_delta.clear();
            let mut out = Vec::new();
            output.shapes.iter().for_each(|s| collect(&s.shape, &mut out));
            out
        }
    }

    fn smallest() -> Rig {
        Rig::new(MIN_SIZE.width, MIN_SIZE.height)
    }

    #[test]
    fn clicking_either_view_or_escape_closes_the_large_tuner() {
        let mut rig = smallest();
        assert!(!rig.open());
        for close in [Rig::click_small as fn(&mut Rig), Rig::click_large, |rig| rig.press(Key::Escape)] {
            rig.click_small();
            assert!(rig.open());
            close(&mut rig);
            assert!(!rig.open());
        }
        // Closed, a click in the middle of the board or Escape doesn't open it.
        rig.click_large();
        rig.press(Key::Escape);
        assert!(!rig.open());
    }

    #[test]
    fn opening_turns_the_tuner_on_and_closing_puts_it_back() {
        let mut rig = smallest();
        rig.click_small();
        assert!(rig.on(), "opening turns the tuner on");
        rig.click_large();
        assert!(!rig.on(), "closing turns it off again, so MUTE doesn't leave the board silent");

        // On before it opened, it stays on.
        let gui = rig.window.gui();
        set(&gui.param_setter(), &rig.editor.params.tuner.on, true);
        rig.click_small();
        rig.press(Key::Escape);
        assert!(rig.on());
    }

    #[test]
    fn the_tune_switch_has_the_last_word_over_closing() {
        let mut rig = smallest();
        rig.click_small();
        rig.tab_to("Tuner, TUNE");
        rig.press(Key::Space);
        assert!(!rig.on() && rig.open(), "TUNE turns the tuner off and leaves the view open");
        rig.press(Key::Space);
        assert!(rig.on());
        rig.click_large();
        assert!(rig.on() && !rig.open(), "TUNE was asked for, so closing leaves it on");
    }

    #[test]
    fn both_views_show_the_same_reading() {
        let mut rig = smallest();
        rig.click_small();
        let count =
            |rig: &mut Rig, text: &str, color: Color32| rig.texts().iter().filter(|(shown, ink)| shown == text && *ink == color).count();
        // (needle's cents, the fit's, the readout, its colour, the note's colour)
        for (needle, fit, readout, ink, note) in [
            (2.4, Some(1.2), "+1.2 cents", WARM, WARM),
            (0.1, Some(-0.2), "-0.2 cents", LEVEL, LEVEL),
            (-20.0, Some(-19.0), "-19.0 cents", HOT, HOT),
            (3.0, None, "--", LABEL, WARM),
        ] {
            rig.play(sharp_by(E_HZ, needle), fit.map_or(0.0, |cents| sharp_by(E_HZ, cents)));
            assert_eq!(count(&mut rig, "E", note), 2, "{readout}: the note, in both");
            assert_eq!(count(&mut rig, readout, ink), 2, "{readout}: the readout, in both");
        }
        // Between notes both keep the last one, dimmed.
        rig.play(0.0, 0.0);
        assert_eq!(count(&mut rig, "E", DIM), 2);
        assert_eq!(count(&mut rig, "play a note", DIM), 2);
    }

    #[test]
    fn nothing_is_cut_off_at_any_window_size() {
        let sizes = [(MIN_SIZE.width, MIN_SIZE.height), (WINDOW_SIZE.width, WINDOW_SIZE.height), (900.0, 1200.0), (2560.0, 1440.0)];
        for (width, height) in sizes {
            let mut rig = Rig::new(width, height);
            let fits = |rig: &Rig, state: &str| {
                assert!(rig.window.crowded().is_empty(), "{state} at {width} x {height}: {}", rig.window.crowded().join(", "));
            };
            rig.click_small();
            fits(&rig, "no note");
            // The widest note and number: A sharp, 49.9 cents flat, at each end of the range.
            for a_sharp in [29.1352, 466.1638] {
                rig.play(sharp_by(a_sharp, -49.9), sharp_by(a_sharp, -49.9));
                fits(&rig, "the widest note");
            }
            rig.play(sharp_by(E_HZ, 2.4), sharp_by(E_HZ, 1.2));
            // Drawing a picture of a window larger than these takes minutes in a debug build.
            if width <= WINDOW_SIZE.width && height <= WINDOW_SIZE.height {
                rig.window.picture(&format!("bass-pedalboard-tuner-{width}x{height}"));
            }
            fits(&rig, "a note");
        }
    }

    #[test]
    fn the_keyboard_opens_uses_and_closes_the_large_tuner() {
        let mut rig = smallest();
        rig.tab_to("Open the large tuner");
        rig.press(Key::Space);
        assert!(rig.open());
        // The pedals it covers are out of reach while it's open.
        let names = rig.window.tab_through(|ui| rig.editor.draw(ui));
        for control in ["Close the large tuner", "Tuner, TUNE", "Mute while tuning"] {
            assert_eq!(names.iter().filter(|name| name.contains(control)).count(), 2, "{control} in {names:?}");
        }
        assert!(!names.iter().any(|name| name.contains("footswitch")), "{names:?}");
        rig.tab_to("Large tuner: no note");
        rig.press(Key::Escape);
        assert!(!rig.open());
        // The focus is back on the small screen, so the same key opens it again.
        rig.press(Key::Space);
        assert!(rig.open());
    }

    #[test]
    fn the_reading_is_spoken_with_its_colour_band_in_words() {
        let spoken = |cents: f32| Reading::new(true, E_HZ, sharp_by(E_HZ, cents), 440.0, None).spoken();
        assert_eq!(spoken(0.3), "E1, +0.3 cents, IN TUNE");
        assert_eq!(spoken(-4.0), "E1, -4.0 cents, FLAT: TUNE UP");
        assert_eq!(spoken(12.0), "E1, +12.0 cents, SHARP: TUNE DOWN");
        assert_eq!(Reading::new(false, E_HZ, E_HZ, 440.0, None).spoken(), "off");
    }
}
