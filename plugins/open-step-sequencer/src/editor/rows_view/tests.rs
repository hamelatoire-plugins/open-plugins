use super::*;
use crate::editor::{StepSequencerEditor, MIN_SIZE, WINDOW_SIZE};
use crate::pattern::raw_to_pitch;
use crate::rows::RowSettings;
use crate::StepSequencer;
use egui::{Event, Modifiers, PointerButton, RawInput, Shape};
use look::contrast;
use look::headless::Headless;
use std::time::{Duration, Instant};

/// An editor that shows the rows, and the window it's drawn in.
struct Window {
    editor: StepSequencerEditor,
    window: Headless,
}

impl Window {
    fn new(plugin: &StepSequencer, width: f32, height: f32) -> Self {
        let mut editor = StepSequencerEditor::new(plugin.params.clone(), plugin.shared.clone());
        let window = Headless::new(width, height);
        THEME.apply(window.ctx());
        editor.gui = Some(window.gui());
        editor.show_rows = true;
        let mut shown = Self { editor, window };
        shown.draw(vec![]);
        shown.draw(vec![]);
        shown
    }

    fn smallest(plugin: &StepSequencer) -> Self {
        Self::new(plugin, MIN_SIZE.width, MIN_SIZE.height)
    }

    fn draw(&mut self, events: Vec<Event>) {
        self.window.frame(events, |ui| self.editor.draw(ui));
    }

    fn names(&mut self) -> Vec<String> {
        self.window.tab_through(|ui| self.editor.draw(ui))
    }

    /// Tabs to the control whose name starts with `name`, and presses `key` on it.
    fn press(&mut self, name: &str, key: Key) {
        for _ in 0..300 {
            self.window.press(Key::Tab, Modifiers::NONE, |ui| self.editor.draw(ui));
            if self.window.focused().is_some_and(|focused| focused.starts_with(name)) {
                return self.window.press(key, Modifiers::NONE, |ui| self.editor.draw(ui));
            }
        }
        panic!("Tab doesn't reach {name}");
    }

    /// Presses a button of the mouse at the first place, and lets go at the last.
    fn drag(&mut self, button: PointerButton, places: &[Pos2]) {
        let event = |pos, pressed| Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE };
        self.draw(vec![Event::PointerMoved(places[0])]);
        self.draw(vec![event(places[0], true)]);
        for place in places {
            self.draw(vec![Event::PointerMoved(*place)]);
        }
        self.draw(vec![event(places[places.len() - 1], false)]);
        self.draw(vec![]);
    }

    /// A place in a step of a row of 16, `up` from its bottom, from 0 to 1.
    fn step(&self, row: usize, step: usize, up: f32) -> Pos2 {
        let cells = self.editor.rows.cells[row];
        Pos2::new(cells.left() + cells.width() * (step as f32 + 0.5) / 16.0, cells.bottom() - cells.height() * up)
    }

    /// Every text in the window, whole even where the window cuts it short.
    fn texts(&mut self) -> Vec<String> {
        fn collect(shape: &Shape, texts: &mut Vec<String>) {
            match shape {
                Shape::Vec(shapes) => shapes.iter().for_each(|shape| collect(shape, texts)),
                Shape::Text(text) => texts.push(text.galley.text().to_owned()),
                _ => {}
            }
        }
        let size = Vec2::new(WINDOW_SIZE.width, WINDOW_SIZE.height);
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), ..Default::default() };
        let mut output = egui::Context::default().run_ui(input, |ui| self.editor.draw(ui));
        output.textures_delta.clear();
        let mut texts = Vec::new();
        output.shapes.iter().for_each(|shape| collect(&shape.shape, &mut texts));
        texts
    }

    fn shows(&mut self, text: &str) -> bool {
        self.texts().iter().any(|shown| shown.contains(text))
    }

    fn finish_loading(&self) {
        let start = Instant::now();
        while (0..ROWS).any(|row| self.editor.rows.is_loading(row)) {
            assert!(start.elapsed() < Duration::from_secs(20), "a file is still loading");
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

fn hit(name: &str) -> Sample {
    Sample::from_frames(name, 44_100.0, (0..4410).map(|n| (n as f32 * 0.05).sin()).collect(), None)
}

/// The mock-up's seven rows (ADR 0016), playing.
fn kit() -> StepSequencer {
    let plugin = StepSequencer::default();
    let rows = &plugin.params.rows;
    let kit: [(&str, &str, &[usize]); 7] = [
        ("Kick", "kick.wav", &[0, 3, 6, 10, 13]),
        ("Snare", "snare.wav", &[4, 12]),
        ("Hi-hat", "hat closed.wav", &[0, 2, 4, 6, 8, 10, 12]),
        ("Hi-hat open", "hat open.wav", &[14]),
        ("", "tom high.wav", &[7]),
        ("", "tom mid.wav", &[9]),
        ("Shaker", "shaker.wav", &[1, 3, 5]),
    ];
    for (name, file, on) in kit {
        let row = rows.add().unwrap();
        rows.set_name(row, name);
        rows.set_sample(row, Sample { path: format!("/samples/{file}"), ..hit(file) }).unwrap();
        for &step in on {
            rows.set_step(0, row, RowLane::On, step, 1);
        }
        for step in 0..16 {
            rows.set_step(0, row, RowLane::Pitch, step, pitch_to_raw((step as i32 * 5) % 13 - 6));
        }
    }
    rows.set_length(0, 6, 7);
    for row in [2, 3] {
        rows.set_settings(row, RowSettings { choke: 1, ..rows.settings(row) });
    }
    rows.set_settings(1, RowSettings { mute: true, ..rows.settings(1) });
    plugin.shared.step.store(9, Ordering::Relaxed);
    plugin.shared.playing.store(true, Ordering::Relaxed);
    plugin
}

#[test]
fn nothing_is_cut_off_and_tab_reaches_every_control_at_the_smallest_size() {
    for (size, picture) in [(MIN_SIZE, "rows-smallest"), (WINDOW_SIZE, "rows")] {
        let plugin = kit();
        let mut window = Window::new(&plugin, size.width, size.height);
        window.window.picture(picture);
        (window.editor.rows.selected, window.editor.rows.lane) = (3, RowLane::Pitch);
        window.draw(vec![]);
        window.window.picture(&format!("{picture}-pitch"));
        if size != MIN_SIZE {
            continue;
        }
        let names = window.names();
        for control in [
            "Note line",
            "Sample rows",
            "On/Off",
            "Velocity",
            "Pitch",
            "Chance",
            "Ratchet",
            "+ Add row",
            "Send MIDI",
            "Kick, row",
            "Kick: mute",
            "Kick: solo",
            "Kick: Pitch",
            "tom high, row",
            "Load sample",
            "◀",
            "▶",
            "Play",
            "Unload",
            "Remove",
            "Clear",
            "Kick: length",
            "All rows: length",
            "Row name",
            "Level",
            "Choke group",
            "MIDI note",
            "Colour",
            "◀ Shift",
            "Shift ▶",
        ] {
            assert!(names.iter().any(|name| name.starts_with(control)), "{control} isn't among {names:?}");
        }
    }
}

#[test]
fn nothing_is_cut_off_without_rows_or_with_sixteen_long_ones() {
    let plugin = StepSequencer::default();
    Window::smallest(&plugin).window.picture("rows-none");

    let rows = &plugin.params.rows;
    plugin.shared.audible.store(false, Ordering::Relaxed);
    while let Some(row) = rows.add() {
        rows.set_name(row, "Twenty-four letters here");
        rows.set_sample(row, hit(&format!("a file with a name that is far too long for its place {row}.wav"))).unwrap();
        rows.set_length(0, row, MAX_STEPS);
        rows.set_settings(row, RowSettings { level_db: -48.5, choke: 16, note: 1, ..rows.settings(row) });
    }
    let _ = rows.load_sample(0, Path::new("/nowhere/a missing file with a name that is far too long for its place.wav"));
    let mut window = Window::smallest(&plugin);
    window.window.picture("rows-sixteen");
    window.editor.rows.lane = RowLane::Velocity;
    window.draw(vec![]);
    window.window.picture("rows-sixteen-velocity");
}

#[test]
fn a_row_is_added_named_and_removed_from_the_window() {
    let plugin = StepSequencer::default();
    let rows = &plugin.params.rows;
    let mut window = Window::smallest(&plugin);
    assert!(window.shows("No rows yet"));
    window.press("+ Add row", Key::Enter);
    window.press("+ Add row", Key::Enter);
    assert!(rows.exists(0) && rows.exists(1) && !rows.exists(2));
    assert_eq!(window.editor.rows.selected, 1, "the new row is selected");
    assert!(window.shows("Row 2") && window.shows("No sample"));

    rows.set_sample(1, hit("snare.wav")).unwrap();
    assert!(window.shows("snare"), "a row without a name takes its file's");
    rows.set_name(1, "Clap");
    assert!(window.shows("Clap"));

    window.press("Remove…", Key::Enter);
    assert!(rows.exists(1), "it asks first");
    window.press("Remove the row", Key::Enter);
    assert!(rows.exists(0) && !rows.exists(1));
    window.draw(vec![]);
    assert_eq!(window.editor.rows.selected, 0);
}

#[test]
fn seven_rows_fit_in_the_smallest_window_and_a_new_one_scrolls_into_view() {
    // The note about Logic takes some of the list's height.
    for macos in [true, false] {
        let plugin = kit();
        let mut window = Window::smallest(&plugin);
        window.editor.rows.macos = macos;
        window.draw(vec![]);
        let inside = |window: &Window, row: usize| {
            let (cells, view) = (window.editor.rows.cells[row], window.editor.rows.view);
            assert_eq!(cells.height(), ROW_HEIGHT);
            assert!(
                view.y_range().contains(cells.top()) && cells.bottom() <= view.bottom(),
                "row {row} at {cells:?} isn't inside {view:?}"
            );
        };
        inside(&window, 0);
        inside(&window, 6);
        window.press("+ Add row", Key::Enter);
        // The list scrolls smoothly.
        (0..60).for_each(|_| window.draw(vec![]));
        inside(&window, 7);
    }
}

#[test]
fn a_drag_over_the_steps_turns_them_all_on_or_all_off() {
    let plugin = kit();
    let rows = &plugin.params.rows;
    let mut window = Window::smallest(&plugin);
    let on = |row: usize| -> Vec<usize> { (0..16).filter(|&step| rows.step(0, row, RowLane::On, step) != 0).collect() };
    let places = [1, 2, 3, 4].map(|step| window.step(1, step, 0.5));
    // Step 5, counted from 1, is on already.
    window.drag(PointerButton::Primary, &places);
    assert_eq!(on(1), [1, 2, 3, 4, 12]);
    assert_eq!(window.editor.rows.selected, 1);
    window.drag(PointerButton::Primary, &places);
    assert_eq!(on(1), [12]);
    window.drag(PointerButton::Secondary, &[window.step(1, 12, 0.5)]);
    assert_eq!(on(1), [0; 0]);
    // The shaker has 7 steps.
    window.drag(PointerButton::Primary, &[window.step(6, 7, 0.5)]);
    assert_eq!(on(6), [1, 3, 5]);
    assert_eq!(on(0), [0, 3, 6, 10, 13], "another row changed");
}

#[test]
fn a_rows_values_are_drawn_once_it_is_open() {
    let plugin = kit();
    let rows = &plugin.params.rows;
    let mut window = Window::smallest(&plugin);
    window.editor.rows.lane = RowLane::Pitch;
    window.draw(vec![]);
    let before = rows.save();

    window.drag(PointerButton::Primary, &[window.step(2, 3, 0.9)]);
    assert_eq!(window.editor.rows.selected, 2);
    assert_eq!(rows.save(), before, "the click that opens a row changed it");

    let pitch = |step| raw_to_pitch(rows.step(0, 2, RowLane::Pitch, step));
    window.drag(PointerButton::Primary, &[window.step(2, 3, 0.0), window.step(2, 4, 1.0)]);
    assert_eq!((pitch(3), pitch(4)), (-24, 24));
    window.drag(PointerButton::Secondary, &[window.step(2, 4, 0.5)]);
    assert_eq!(pitch(4), 0);
}

#[test]
fn the_keyboard_edits_the_steps() {
    let plugin = kit();
    let rows = &plugin.params.rows;
    let mut window = Window::smallest(&plugin);
    window.press("Snare: On/Off", Key::ArrowRight);
    let key = |window: &mut Window, key| window.window.press(key, Modifiers::NONE, |ui| window.editor.draw(ui));
    key(&mut window, Key::Space);
    assert_eq!((0..3).map(|step| rows.step(0, 1, RowLane::On, step)).collect::<Vec<_>>(), [0, 1, 0]);
    window.editor.rows.lane = RowLane::Velocity;
    key(&mut window, Key::ArrowUp);
    key(&mut window, Key::PageDown);
    assert_eq!(rows.step(0, 1, RowLane::Velocity, 1), 91);
    key(&mut window, Key::Delete);
    assert_eq!(rows.step(0, 1, RowLane::Velocity, 1), 100);
}

#[test]
fn a_file_that_cannot_be_loaded_is_named_in_the_window_until_another_is() {
    let folder = std::env::temp_dir().join(format!("step-sequencer-window-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("a.wav"), "not audio").unwrap();
    std::fs::write(folder.join("b.wav"), &hit("").bytes[..]).unwrap();
    let plugin = StepSequencer::default();
    let rows = &plugin.params.rows;
    rows.add();
    let mut window = Window::smallest(&plugin);
    let load = |window: &mut Window, name: &str| {
        window.editor.rows.load(&plugin.params, 0, folder.join(name));
        window.finish_loading();
    };

    load(&mut window, "gone.wav");
    assert!(window.shows("Couldn't load it: gone.wav: the file isn't there any more"));
    load(&mut window, "a.wav");
    assert!(window.shows("Couldn't load it: a.wav: Not a WAV, AIFF or FLAC file"));
    window.draw(vec![]);
    window.window.picture("rows-problem");

    // On to the next file in the folder.
    window.press("▶", Key::Enter);
    window.finish_loading();
    std::fs::remove_dir_all(&folder).unwrap();
    assert_eq!(rows.sample(0).unwrap().name, "b.wav");
    assert!(!window.shows("Couldn't load") && window.shows("b.wav · 0.10 s · mono"));

    load(&mut window, "gone.wav");
    assert!(window.shows("gone.wav: the file isn't there any more. The row still plays b.wav"));
}

#[test]
fn a_sample_the_session_lost_is_shown_on_its_row() {
    let plugin = kit();
    let mut saved = plugin.params.rows.save();
    saved.samples[1].data = "not base64".into();
    plugin.params.rows.restore(&saved);
    let mut window = Window::smallest(&plugin);
    assert!(window.shows("snare.wav: damaged embedded audio"));
}

#[test]
fn play_asks_for_the_selected_rows_sample() {
    let plugin = kit();
    let mut window = Window::smallest(&plugin);
    window.press("Snare, row", Key::Enter);
    window.press("Play", Key::Enter);
    assert_eq!(plugin.shared.audition.load(Ordering::Relaxed), 1 << 1);
}

#[test]
fn the_view_says_where_samples_are_not_heard() {
    assert!(notes(true, false).is_empty());
    assert!(notes(true, true)[0].contains("Logic"));
    assert!(notes(false, false)[0].contains("only send MIDI"));
    assert_eq!(notes(false, true).len(), 2);
}

#[test]
fn every_row_colour_reads_on_the_panel_and_is_its_own() {
    for (i, color) in COLOURS.iter().enumerate() {
        assert!(contrast(*color, THEME.panel) >= 4.5, "{} is {:.2}:1", COLOUR_NAMES[i], contrast(*color, THEME.panel));
        assert!(!COLOURS[..i].contains(color) && *color != PLAYHEAD);
    }
}
