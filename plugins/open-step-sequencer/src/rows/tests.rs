use super::*;
use crate::pattern::PatternData;
use crate::scale::Scale;
use crate::sequencer::{Direction, Rate};
use crate::{StepSequencer, StepSequencerParams};
use nice_assert_no_alloc::assert_no_alloc;
use nice_plug::params::InternalParamMut;
use nice_plug::plugin::ParamValue;
use nice_plug::prelude::*;
use std::path::PathBuf;

/// Saved by v0.3.0, the last release without rows, built from its tag: every parameter and pattern
/// away from its default. Never regenerate it with newer code.
const SESSION_V0_3_0: &str = include_str!("../testdata/session-v0.3.0.json");

fn tone(name: &str, frames: usize) -> Sample {
    Sample::from_frames(name, 44_100.0, (0..frames).map(|n| (n as f32 * 0.05).sin()).collect(), None)
}

/// A file of exactly `bytes` bytes. They hold no audio that decodes.
fn sized(name: &str, bytes: usize) -> Sample {
    Sample { bytes: vec![0; bytes].into(), ..tone(name, 1) }
}

/// Three rows with a gap, two of them using the same file, and every value away from its default.
fn example() -> Rows {
    let rows = Rows::default();
    for _ in 0..4 {
        rows.add().unwrap();
    }
    rows.remove(1);
    rows.set_midi(false);
    for row in [0, 2, 3] {
        rows.set_name(row, &format!("Row \"{row}\" é"));
        rows.set_settings(
            row,
            RowSettings {
                colour: 15 - row as u8,
                level_db: -3.5 - row as f32,
                mute: row == 0,
                solo: row != 0,
                choke: 7,
                note: 90 + row as u8,
            },
        );
        for pattern in 0..PATTERNS {
            rows.set_length(pattern, row, 1 + pattern * 9);
            for lane in RowLane::ALL {
                let (min, max) = lane.lane().range();
                for step in 0..MAX_STEPS {
                    let value = min as usize + (pattern * 31 + row * 17 + lane as usize * 7 + step * 5) % (max - min + 1) as usize;
                    rows.set_step(pattern, row, lane, step, value as u8);
                }
            }
        }
    }
    rows.set_sample(0, tone("kick.wav", 500)).unwrap();
    rows.set_sample(2, tone("hat.wav", 300)).unwrap();
    // The same file, loaded a second time.
    rows.set_sample(3, tone("kick.wav", 500)).unwrap();
    rows
}

fn json(rows: &Rows) -> String {
    serde_json::to_string(&rows.save()).unwrap()
}

fn restored(json: &str) -> Rows {
    let rows = Rows::default();
    rows.restore(&serde_json::from_str(json).unwrap());
    rows
}

/// Loads a whole state in the order nice-plug's `deserialize_object` does, which is private to it.
fn load_state(params: &StepSequencerParams, json: &str) {
    let mut state: PluginState = serde_json::from_str(json).unwrap();
    StepSequencer::filter_state(&mut state);
    for (id, ptr, _) in params.param_map() {
        // SAFETY: the pointers point into `params`, which outlives them, and no other thread has it.
        unsafe {
            match (ptr, &state.params[&id]) {
                (ParamPtr::FloatParam(p), ParamValue::F32(v)) => _ = (*p)._internal_set_plain_value(*v),
                (ParamPtr::IntParam(p), ParamValue::I32(v)) => _ = (*p)._internal_set_plain_value(*v),
                (ParamPtr::BoolParam(p), ParamValue::Bool(v)) => _ = (*p)._internal_set_plain_value(*v),
                (ParamPtr::EnumParam(p), ParamValue::String(v)) => assert!((*p).set_from_id(v), "{id} has no {v}"),
                (_, value) => panic!("{id} was saved as {value:?}"),
            }
        }
    }
    params.deserialize_fields(&state.fields);
}

fn assert_is_the_v0_3_0_session(params: &StepSequencerParams) {
    assert_eq!(params.pattern.value(), 3);
    assert_eq!(params.rate.value(), Rate::EighthTriplet);
    assert_eq!(params.swing.value(), 0.6);
    assert_eq!(params.direction.value(), Direction::PingPong);
    assert_eq!(params.root.value(), 48);
    assert_eq!(params.scale.value(), Scale::Minor);
    assert_eq!(params.channel.value(), 10);
    assert!(params.transpose.value());
    assert!(!params.thru.value());
    assert_eq!(params.seed.value(), 1234);
    assert!(params.bypass.value());

    // Byte for byte what v0.3.0 saved, so the format hasn't changed either.
    let state: PluginState = serde_json::from_str(SESSION_V0_3_0).unwrap();
    assert_eq!(params.serialize_fields()["patterns"], state.fields["patterns"]);
    assert_ne!(params.bank.load(7), PatternData::default());

    assert!((0..ROWS).all(|row| !params.rows.exists(row) && params.rows.sample(row).is_none()));
    assert_eq!(params.rows.save(), SavedRows::default());
}

#[test]
fn a_session_saved_by_v0_3_0_restores_its_patterns_and_parameters() {
    let params = StepSequencerParams::default();
    load_state(&params, SESSION_V0_3_0);
    assert_is_the_v0_3_0_session(&params);
}

#[test]
fn a_session_saved_by_v0_3_0_replaces_one_that_has_rows() {
    let params = StepSequencerParams::default();
    params.rows.restore(&example().save());
    assert!(params.rows.sample(0).is_some());
    load_state(&params, SESSION_V0_3_0);
    assert_is_the_v0_3_0_session(&params);
}

#[test]
fn filtering_a_state_keeps_the_rows_it_has() {
    let params = StepSequencerParams::default();
    params.rows.restore(&example().save());
    let fields = params.serialize_fields();
    let mut state = PluginState { version: String::new(), params: Default::default(), fields: fields.clone() };
    StepSequencer::filter_state(&mut state);
    assert_eq!(state.fields, fields);

    let loaded = StepSequencerParams::default();
    loaded.deserialize_fields(&state.fields);
    assert_eq!(loaded.rows.save(), example().save());
}

#[test]
fn the_rows_round_trip_with_their_samples() {
    let rows = example();
    let saved = json(&rows);
    let restored = restored(&saved);
    assert!((0..ROWS).all(|row| restored.problem(row).is_none()));
    assert_eq!(json(&restored), saved);

    assert!(!restored.midi());
    for row in 0..ROWS {
        assert_eq!(restored.exists(row), [0, 2, 3].contains(&row));
        assert_eq!(restored.name(row), rows.name(row));
        assert_eq!(restored.settings(row), rows.settings(row));
        for pattern in 0..PATTERNS {
            assert_eq!(restored.length(pattern, row), rows.length(pattern, row));
            for lane in RowLane::ALL {
                for step in 0..MAX_STEPS {
                    assert_eq!(restored.step(pattern, row, lane, step), rows.step(pattern, row, lane, step));
                }
            }
        }
    }
    assert_eq!(restored.sample(2).unwrap().name, "hat.wav");
    assert_eq!(restored.sample(2).unwrap().left, rows.sample(2).unwrap().left);
}

#[test]
fn a_file_two_rows_use_is_saved_once() {
    let rows = example();
    assert!(Arc::ptr_eq(&rows.sample(0).unwrap(), &rows.sample(3).unwrap()));
    let saved = rows.save();
    assert_eq!(saved.samples.len(), 2);
    assert_eq!(saved.rows.iter().map(|row| row.sample).collect::<Vec<_>>(), [Some(0), Some(1), Some(0)]);
    let restored = restored(&json(&rows));
    assert!(Arc::ptr_eq(&restored.sample(0).unwrap(), &restored.sample(3).unwrap()));
}

/// The saved names. None may change once a version with rows is released.
#[test]
fn the_saved_format_is_pinned() {
    let steps =
        SavedSteps { length: 2, on: vec![1, 0], velocity: vec![100, 90], pitch: vec![0, -12], chance: vec![100, 50], ratchet: vec![1, 2] };
    let row = SavedRow {
        place: Some(2),
        name: "Kick".into(),
        sample: Some(0),
        colour: Some(3),
        level_db: -6.0,
        mute: true,
        solo: false,
        choke: 1,
        note: Some(38),
        patterns: vec![steps],
    };
    let sample = SavedSample { name: "kick.wav".into(), path: "/kick.wav".into(), data: "UklGRg==".into() };
    let saved = SavedRows { version: 1, midi: true, rows: vec![row], samples: vec![sample] };
    assert!(StepSequencerParams::default().serialize_fields().contains_key("rows"));
    assert_eq!(
        serde_json::to_string(&saved).unwrap(),
        concat!(
            r#"{"version":1,"midi":true,"rows":[{"place":2,"name":"Kick","sample":0,"colour":3,"level_db":-6.0,"mute":true,"#,
            r#""solo":false,"choke":1,"note":38,"patterns":[{"length":2,"on":[1,0],"velocity":[100,90],"pitch":[0,-12],"#,
            r#""chance":[100,50],"ratchet":[1,2]}]}],"samples":[{"name":"kick.wav","path":"/kick.wav","data":"UklGRg=="}]}"#
        )
    );
}

#[test]
fn every_saved_field_has_a_default() {
    let rows = restored(r#"{"rows":[{},{"patterns":[{}]}],"samples":[{}],"added_later":1}"#);
    let fresh = Rows::default();
    fresh.add();
    fresh.add();
    assert_eq!(rows.save(), fresh.save());
    assert!(rows.midi());
    assert_eq!(rows.settings(1).note, 37);
}

#[test]
fn restoring_values_out_of_range_clamps_them() {
    let rows = restored(
        r#"{"rows":[{"place":99},{"place":5,"sample":9,"colour":200,"level_db":1e9,"choke":255,"note":255,
            "patterns":[{"length":0,"on":[9],"velocity":[0],"pitch":[-2000000000],"chance":[255],"ratchet":[0]},{"length":255}]}]}"#,
    );
    assert_eq!((0..ROWS).filter(|&row| rows.exists(row)).collect::<Vec<_>>(), [5]);
    assert_eq!(rows.settings(5), RowSettings { colour: 15, level_db: MAX_LEVEL_DB, mute: false, solo: false, choke: 16, note: 127 });
    assert!(rows.sample(5).is_none());
    assert_eq!((rows.length(0, 5), rows.length(1, 5)), (1, MAX_STEPS));
    assert_eq!(RowLane::ALL.map(|lane| rows.step(0, 5, lane, 0)), [1, 1, pitch_to_raw(-24), 100, 1]);
}

#[test]
fn a_level_that_is_not_a_number_still_saves_rows_that_load() {
    let rows = Rows::default();
    rows.add();
    rows.set_settings(0, RowSettings { level_db: f32::NAN, ..RowSettings::for_row(0) });
    assert_eq!(restored(&json(&rows)).save(), rows.save());
}

#[test]
fn a_damaged_sample_is_a_problem_of_its_rows_and_they_stay() {
    let mut saved = example().save();
    saved.samples[0].data = "not base64".into();
    let rows = Rows::default();
    rows.restore(&saved);
    assert!(rows.exists(0) && rows.sample(0).is_none() && rows.sample(2).is_some());
    // Rows 0 and 3 use the damaged file, and row 2 another.
    for (row, damaged) in [(0, true), (2, false), (3, true)] {
        let problem = rows.problem(row);
        assert_eq!(problem.as_ref().is_some_and(|p| p.starts_with("kick.wav: ")), damaged, "row {row}: {problem:?}");
    }
    rows.set_sample(0, tone("new.wav", 10)).unwrap();
    rows.clear_sample(3);
    assert!((0..ROWS).all(|row| rows.problem(row).is_none()), "a problem outlived its file");
}

#[test]
fn a_file_past_the_limit_is_refused_with_a_message() {
    let rows = Rows::default();
    for _ in 0..3 {
        rows.add();
    }
    rows.set_sample(0, sized("a.wav", MAX_FILE_BYTES - 1_000_000)).unwrap();
    // The same file again takes no room, and exactly the limit is allowed.
    rows.set_sample(1, sized("a.wav", MAX_FILE_BYTES - 1_000_000)).unwrap();
    rows.set_sample(2, sized("b.wav", 1_000_000)).unwrap();

    let error = rows.set_sample(2, sized("c.wav", 1_000_001)).unwrap_err();
    assert_eq!(error, "c.wav is 1.1 MB, and 1.0 MB is left of the 32 MB for samples");
    assert_eq!(rows.sample(2).unwrap().name, "b.wav", "the row keeps its sample");

    // Replacing a file only makes room once no other row uses it.
    assert!(rows.set_sample(0, sized("d.wav", 2_000_000)).is_err());
    rows.clear_sample(1);
    rows.set_sample(0, sized("d.wav", 2_000_000)).unwrap();
}

/// A folder of its own for a test's files, deleted after it.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("open-step-sequencer-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn loading_a_file_embeds_it_and_a_huge_one_is_refused_unread() {
    let folder = Folder::new("load");
    let rows = Rows::default();
    rows.add();
    let kick = folder.0.join("kick.wav");
    std::fs::write(&kick, &tone("", 200).bytes[..]).unwrap();
    rows.load_sample(0, &kick).unwrap();
    std::fs::remove_file(&kick).unwrap();
    assert_eq!(restored(&json(&rows)).sample(0).unwrap().frames(), 200);

    // Reading this would give another error, since it holds no audio.
    let huge = folder.0.join("huge.wav");
    std::fs::File::create(&huge).unwrap().set_len(MAX_FILE_BYTES as u64 + 1).unwrap();
    assert_eq!(rows.load_sample(0, &huge).unwrap_err(), "huge.wav is 32.1 MB, and 32.0 MB is left of the 32 MB for samples");
    let gone = rows.load_sample(0, &folder.0.join("gone.wav")).unwrap_err();
    assert_eq!(gone, "gone.wav: the file isn't there any more");
    let text = folder.0.join("notes.wav");
    std::fs::write(&text, "not audio").unwrap();
    assert!(rows.load_sample(0, &text).unwrap_err().starts_with("notes.wav: "));
    // Each stays as the row's problem, over the sample it had.
    assert!(rows.problem(0).unwrap().starts_with("notes.wav: "));
    assert_eq!(rows.sample(0).unwrap().name, "kick.wav");
}

#[test]
fn a_tool_changes_one_lane_of_one_row_in_one_pattern() {
    let rows = example();
    let before = rows.save();
    rows.edit_lane(2, 3, RowLane::Pitch, |data, lane| crate::pattern::tools::shift(data, lane, 1));
    let mut expected = before.clone();
    let steps = &mut expected.rows[2].patterns[2];
    steps.pitch[..steps.length as usize].rotate_right(1);
    assert_ne!(expected, before);
    assert_eq!(rows.save(), expected);
}

#[test]
fn a_session_over_the_limit_opens_with_all_its_samples() {
    // Just over 16 MB each, so the two together pass the limit.
    let frames = MAX_FILE_BYTES / 2 / 4 + 1;
    let samples = ["a.wav", "b.wav"]
        .map(|name| Sample::from_frames(name, 48_000.0, vec![0.0; frames], None))
        .iter()
        .map(|file| SavedSample { name: file.name.clone(), path: String::new(), data: BASE64.encode(&file.bytes) })
        .collect();
    let row = |sample| SavedRow { sample, ..Default::default() };
    let rows = Rows::default();
    rows.restore(&SavedRows { rows: vec![row(Some(0)), row(Some(1)), row(None)], samples, ..Default::default() });
    assert!((0..ROWS).all(|row| rows.problem(row).is_none()));
    assert_eq!(rows.sample(0).unwrap().frames(), frames);
    assert_eq!(rows.sample(1).unwrap().frames(), frames);
    // Loading another file into it is still refused.
    assert!(rows.set_sample(2, tone("c.wav", 1)).unwrap_err().contains(" 0.0 MB is left"));
}

#[test]
fn a_row_that_is_removed_leaves_nothing_and_moves_no_other() {
    let rows = example();
    rows.remove(0);
    assert_eq!((rows.name(2).as_str(), rows.settings(2).note), ("Row \"2\" é", 92));
    assert_eq!(rows.add(), Some(0));
    let fresh = Rows::default();
    fresh.add();
    assert_eq!(rows.save().rows[0], fresh.save().rows[0]);

    rows.remove(0);
    let error = rows.set_sample(0, tone("late.wav", 10)).unwrap_err();
    assert!(error.contains("removed"), "{error}");
}

#[test]
fn there_are_at_most_sixteen_rows() {
    let rows = Rows::default();
    assert_eq!((0..ROWS).map(|_| rows.add()).collect::<Vec<_>>(), (0..ROWS).map(Some).collect::<Vec<_>>());
    assert_eq!(rows.add(), None);
    assert_eq!(rows.settings(15).note, 51);
}

#[test]
fn reading_the_rows_never_allocates() {
    let rows = example();
    assert_no_alloc(|| {
        let mut sum = rows.midi() as usize;
        for row in 0..ROWS {
            sum += rows.exists(row) as usize + rows.settings(row).note as usize;
            for pattern in 0..PATTERNS {
                sum += rows.length(pattern, row);
                for lane in RowLane::ALL {
                    sum += rows.step(pattern, row, lane, MAX_STEPS - 1) as usize;
                }
            }
        }
        std::hint::black_box(sum);
    });
}
