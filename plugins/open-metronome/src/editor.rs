//! The window: the bar's beats across the top, lit as they play, and the controls under them.

use crate::clock::MAX_BEATS;
use crate::{Beat, Follow, Metronome, MetronomeParams, Output, Shared, SoundChoice, Subdivision, NO_BEAT};
use egui::{self, Align2, Color32, FontId, Pos2, Rect, Role, Sense, Stroke, StrokeKind, Vec2, WidgetInfo};
use look::{at_right, choices, focus_outline, header, mix, panel, panel_title, section, set, title, toggle, Knob, Theme};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use update_notice::{Product, Updates};

/// The family's look (ADR 0018 at the root), in a green of this plugin's own.
const THEME: Theme = Theme::new(Color32::from_rgb(120, 205, 150));

/// What the update notice needs to know about this plugin.
const PRODUCT: Product = Product { repo: "open-metronome", name: "OpenMetronome", version: env!("CARGO_PKG_VERSION") };

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(680.0, 420.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(620.0, 400.0);
const BAR_HEIGHT: f32 = 124.0;

pub type Editor = EguiEditor<MetronomeEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<MetronomeParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        MetronomeEditor { params, shared, gui: None, updates: Updates::new(PRODUCT) },
    )
}

pub struct MetronomeEditor {
    params: Arc<MetronomeParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    /// The opt-in update notice (ADR 0017 at the repository's root).
    updates: Updates,
}

impl NiceEguiApp for MetronomeEditor {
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

impl MetronomeEditor {
    /// The whole window. Apart from `ui`, so a test can draw it without a window.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        let setter = &gui.param_setter();
        let (params, shared) = (&*self.params, &*self.shared);
        let updates = &mut self.updates;
        ui.ctx().request_repaint();

        ResizableWindow::new("resize").min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height)).show(ui, |ui| {
            egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                top_bar(ui, setter, params, shared, updates);
                ui.add_space(8.0);
                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, Sense::hover());
                let bar = Rect::from_min_size(full.min, Vec2::new(full.width(), BAR_HEIGHT));
                beats(ui, setter, params, shared, bar);
                let below = Rect::from_min_max(Pos2::new(full.left(), bar.bottom() + 8.0), full.max);
                controls(ui, setter, params, below);
            });
        });
    }
}

fn top_bar(ui: &mut egui::Ui, setter: &ParamSetter, params: &MetronomeParams, shared: &Shared, updates: &mut Updates) {
    header(ui, |ui| {
        title(ui, &THEME, &Metronome::NAME.to_uppercase());
        ui.add_space(12.0);
        let (beats, unit) = (shared.beats.load(Ordering::Relaxed), shared.unit.load(Ordering::Relaxed));
        let tempo = shared.tempo.load(Ordering::Relaxed);
        ui.label(egui::RichText::new(format!("{tempo:.1} BPM   {beats}/{unit}")).size(14.0).color(THEME.label))
            .on_hover_text("The tempo, in quarter notes a minute, and the time signature it follows");
        at_right(ui, |ui| {
            toggle(ui, setter, &THEME, &params.on, "Click", "Turns the click on and off. The input isn't changed", THEME.accent);
            updates.menu(ui);
        });
    });
}

/// How tall a beat's pad is filled, and its colour before it plays.
fn pad_look(play: Beat) -> (f32, Color32) {
    match play {
        Beat::Accent => (1.0, mix(THEME.panel, THEME.accent, 0.62)),
        Beat::Normal => (0.62, mix(THEME.panel, THEME.accent, 0.42)),
        Beat::Quiet => (0.3, mix(THEME.panel, THEME.accent, 0.3)),
        Beat::Off => (0.0, THEME.graph),
    }
}

fn next(play: Beat) -> Beat {
    match play {
        Beat::Accent => Beat::Normal,
        Beat::Normal => Beat::Quiet,
        Beat::Quiet => Beat::Off,
        Beat::Off => Beat::Accent,
    }
}

/// The current bar: a pad for each beat, as tall as it is loud, with the playing one outlined.
fn beats(ui: &mut egui::Ui, setter: &ParamSetter, params: &MetronomeParams, shared: &Shared, rect: Rect) {
    panel(ui.painter(), rect, THEME.panel);
    let count = shared.beats.load(Ordering::Relaxed).max(1) as usize;
    let playing = shared.beat.load(Ordering::Relaxed);
    let note = if count > MAX_BEATS { format!("BEATS (17 TO {count} PLAY AS NORMAL)") } else { "BEATS".to_owned() };
    panel_title(ui.painter(), &THEME, rect, &note);

    let shown = count.min(MAX_BEATS);
    let area = Rect::from_min_max(rect.min + Vec2::new(12.0, 28.0), rect.max - Vec2::new(12.0, 10.0));
    let gap = 6.0;
    let width = (area.width() - gap * (shown - 1) as f32) / shown as f32;
    for (i, beat) in params.bar.iter().take(shown).enumerate() {
        let pad = Rect::from_min_size(Pos2::new(area.left() + (width + gap) * i as f32, area.top()), Vec2::new(width, area.height()));
        let play = beat.play.value();
        let response = ui
            .interact(pad, ui.scope_id().with(("beat", i)), Sense::click())
            .on_hover_text("Click for an accent, a normal beat, a quiet one or a rest. Right-click goes back");
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Beat {}: {}", i + 1, beat.play)));
        if response.clicked() {
            set(setter, &beat.play, next(play));
        } else if response.secondary_clicked() {
            set(setter, &beat.play, next(next(next(play))));
        }

        let painter = ui.painter();
        let (height, color) = pad_look(play);
        painter.rect_filled(pad, 4.0, THEME.graph);
        let lit = playing != NO_BEAT && playing as usize == i;
        if height > 0.0 {
            let fill = Rect::from_min_max(Pos2::new(pad.left(), pad.bottom() - height * pad.height()), pad.max);
            painter.rect_filled(fill, 4.0, if lit { mix(color, Color32::WHITE, 0.25) } else { color });
        }
        if lit || response.hovered() {
            let color = if lit { Color32::WHITE } else { THEME.grid };
            painter.rect_stroke(pad, 4.0, Stroke::new(1.5, color), StrokeKind::Inside);
        }
        focus_outline(ui, &response, pad, 4.0);
        // Dark behind the number, whatever the pad's height.
        let number = Rect::from_center_size(Pos2::new(pad.center().x, pad.bottom() - 13.0), Vec2::new(20.0, 16.0));
        painter.rect_filled(number, 3.0, THEME.graph);
        painter.text(number.center(), Align2::CENTER_CENTER, format!("{}", i + 1), FontId::proportional(12.0), THEME.text);
    }
}

fn controls(ui: &mut egui::Ui, setter: &ParamSetter, params: &MetronomeParams, rect: Rect) {
    panel(ui.painter(), rect, THEME.panel);
    let inner = Rect::from_min_max(rect.min + Vec2::new(14.0, 10.0), rect.max - Vec2::new(14.0, 10.0));
    let half = inner.width() * 0.47;

    let mut left = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(inner.min, Vec2::new(half, 130.0))));
    left.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
    section(&mut left, &THEME, "FOLLOW");
    let follow = [
        (Follow::Host, "Clicks with the host, and is silent while it's stopped"),
        (Follow::HostThenOwn, "Clicks with the host, and at its own tempo while the host is stopped"),
        (Follow::Own, "Always clicks at its own tempo, whatever the host does"),
    ];
    left.horizontal(|ui| choices(ui, setter, &params.follow, &follow));
    left.add_space(6.0);
    section(&mut left, &THEME, "CLICKS PER BEAT");
    let subdivision = [
        (Subdivision::One, "The beats alone"),
        (Subdivision::Two, "Two clicks in each beat"),
        (Subdivision::Three, "Three clicks in each beat"),
        (Subdivision::Four, "Four clicks in each beat"),
    ];
    left.horizontal(|ui| choices(ui, setter, &params.subdivision, &subdivision));

    let right = Rect::from_min_size(Pos2::new(inner.left() + half + 14.0, inner.top()), Vec2::new(inner.width() - half - 14.0, 130.0));
    let mut right = ui.new_child(egui::UiBuilder::new().id_salt("right").max_rect(right));
    right.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
    section(&mut right, &THEME, "SOUND");
    let sound = [
        (SoundChoice::Click, "A short, bright tick"),
        (SoundChoice::Beep, "A plain tone"),
        (SoundChoice::Wood, "A wood block"),
        (SoundChoice::Noise, "A burst of noise"),
    ];
    right.horizontal(|ui| choices(ui, setter, &params.sound, &sound));
    right.add_space(6.0);
    section(&mut right, &THEME, "OUTPUT");
    let output = [(Output::Mix, "The input with the click on top"), (Output::ClickOnly, "The click without the input")];
    right.horizontal(|ui| choices(ui, setter, &params.output, &output));

    let subdivided = params.subdivision.value() != Subdivision::One;
    // The own beats do nothing while it only follows the host. The tempo does if the host gives none.
    let own = params.follow.value() != Follow::Host;
    let row = Rect::from_min_max(Pos2::new(inner.left(), inner.bottom() - 82.0), inner.max);
    let cell = row.width() / 5.0;
    let area = |i: usize| Rect::from_min_size(Pos2::new(row.left() + cell * i as f32, row.top()), Vec2::new(cell, row.height()));
    Knob::new(&params.level, "LEVEL").hover("An accent's peak level").show(ui, setter, &THEME, area(0));
    Knob::new(&params.pan, "PAN").origin(0.0).hover("Turns the other side down. The input isn't panned").show(ui, setter, &THEME, area(1));
    Knob::new(&params.sub_level, "SUBDIVISION").hover("The level of the clicks between the beats, under Level").active(subdivided).show(
        ui,
        setter,
        &THEME,
        area(2),
    );
    Knob::new(&params.tempo, "OWN TEMPO").hover("The tempo of its own clock").active(own).show(ui, setter, &THEME, area(3));
    Knob::new(&params.beats, "OWN BEATS").hover("Beats in a bar of its own clock").active(own).show(ui, setter, &THEME, area(4));
}

#[cfg(test)]
mod tests {
    use super::*;
    use look::headless::Headless;

    fn window(size: LogicalSize<f32>, beats: u32) -> (Headless, MetronomeEditor) {
        let window = Headless::new(size.width, size.height);
        THEME.apply(window.ctx());
        let shared = Shared::default();
        shared.beats.store(beats, Ordering::Relaxed);
        shared.beat.store(1, Ordering::Relaxed);
        let editor = MetronomeEditor {
            params: Arc::new(MetronomeParams::default()),
            shared: Arc::new(shared),
            gui: Some(window.gui()),
            updates: Updates::new(PRODUCT),
        };
        (window, editor)
    }

    #[test]
    fn every_control_is_reached_from_the_keyboard_at_the_smallest_size() {
        for (size, beats, picture) in [(MIN_SIZE, 4, "metronome-smallest"), (WINDOW_SIZE, 4, "metronome"), (MIN_SIZE, 21, "metronome-long")]
        {
            let (mut window, mut editor) = window(size, beats);
            for (beat, play) in editor.params.bar.iter().zip([Beat::Accent, Beat::Normal, Beat::Quiet, Beat::Off]) {
                // SAFETY: the parameter outlives the pointer, and nothing else uses it meanwhile.
                unsafe { beat.play.as_ptr()._internal_set_normalized_value(beat.play.preview_normalized(play)) };
            }
            window.frame(vec![], |ui| editor.draw(ui));
            window.frame(vec![], |ui| editor.draw(ui));
            window.picture(picture);
            let names = window.tab_through(|ui| editor.draw(ui));
            let mut controls: Vec<String> = [
                "Update menu",
                "Click",
                "Host",
                "Host, then own",
                "Own",
                "1",
                "4",
                "Beep",
                "Noise",
                "Input and click",
                "Click only",
                "LEVEL: ",
                "PAN: ",
                "SUBDIVISION: ",
                "OWN TEMPO: ",
                "OWN BEATS: ",
            ]
            .map(String::from)
            .into();
            controls.extend((1..=beats.min(16)).map(|i| format!("Beat {i}: ")));
            for control in controls {
                assert!(names.iter().any(|name| name.starts_with(&control)), "{control} isn't among {names:?}");
            }
        }
    }

    #[test]
    fn a_beat_goes_round_its_four_levels_from_the_keyboard() {
        let (mut window, mut editor) = window(WINDOW_SIZE, 4);
        let params = editor.params.clone();
        while !window.focused().is_some_and(|name| name.starts_with("Beat 1")) {
            window.press(egui::Key::Tab, egui::Modifiers::NONE, |ui| editor.draw(ui));
        }
        for expected in [Beat::Normal, Beat::Quiet, Beat::Off, Beat::Accent] {
            window.press(egui::Key::Enter, egui::Modifiers::NONE, |ui| editor.draw(ui));
            assert_eq!(params.bar[0].play.value(), expected);
        }
    }
}
