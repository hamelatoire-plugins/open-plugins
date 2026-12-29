//! The rows of steps that play samples, and how they're saved with the host's session (ADR 0016).
//! `row_player.rs` plays them, and `row_sampler.rs` makes their samples heard.
//!
//! What the audio thread reads is in atomics, as the patterns are (ADR 0004), and the samples
//! in a [`Table`]. Only the names and the samples take a lock, off the audio thread.

use crate::pattern::{pitch_to_raw, raw_to_pitch, Lane, PatternData, MAX_STEPS, PATTERNS};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine as _;
use nice_plug::params::persist::PersistentField;
use nice_plug::prelude::AtomicF32;
use samples::{Sample, Slots, Table};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The most rows there can be.
pub const ROWS: usize = 16;
/// The most bytes of sample files in one instance, each file counted once: 32 MB. nice-plug saves
/// a state it then refuses to load, past 256 MiB. Raising this is safe; lowering it isn't.
pub const MAX_FILE_BYTES: usize = 32_000_000;
/// The MIDI note of the first row: the first pad of Open Pad Sampler. The other rows go up by one.
pub const FIRST_NOTE: u8 = 36;
/// Choke groups 1 to 16. 0 is none.
pub const CHOKE_GROUPS: u8 = 16;
/// The range of a row's level, in dB: Open Pad Sampler's.
pub const MIN_LEVEL_DB: f32 = -60.0;
pub const MAX_LEVEL_DB: f32 = 12.0;
/// The key the rows are saved under.
pub const PERSIST_KEY: &str = "rows";
/// The saved format's version, for future changes.
const VERSION: u32 = 1;
const DEFAULT_LENGTH: u8 = 16;

/// What each step of a row holds. The values are stored as the note line's lanes store them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowLane {
    On,
    Velocity,
    /// Semitones from the recorded pitch, stored as [`pitch_to_raw`] does.
    Pitch,
    Chance,
    Ratchet,
}

pub const ROW_LANES: usize = 5;

impl RowLane {
    pub const ALL: [RowLane; ROW_LANES] = [RowLane::On, RowLane::Velocity, RowLane::Pitch, RowLane::Chance, RowLane::Ratchet];

    /// The lane of the note line with the same range, default and text.
    pub fn lane(self) -> Lane {
        match self {
            RowLane::On => Lane::On,
            RowLane::Velocity => Lane::Velocity,
            RowLane::Pitch => Lane::Pitch,
            RowLane::Chance => Lane::Probability,
            RowLane::Ratchet => Lane::Ratchet,
        }
    }
}

/// A row's settings, the same in every pattern. Its name and sample are kept apart from these,
/// since the audio thread reads these.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RowSettings {
    /// Which of the window's row colours it has, from 0 to 15.
    pub colour: u8,
    /// From [`MIN_LEVEL_DB`] to [`MAX_LEVEL_DB`].
    pub level_db: f32,
    pub mute: bool,
    pub solo: bool,
    /// A hit fades out the other rows of its group. From 1 to [`CHOKE_GROUPS`], or 0 for none.
    pub choke: u8,
    /// The MIDI note each hit sends.
    pub note: u8,
}

impl RowSettings {
    /// What a new row in `row` has.
    pub fn for_row(row: usize) -> Self {
        let row = row.min(ROWS - 1) as u8;
        Self { colour: row, level_db: 0.0, mute: false, solo: false, choke: 0, note: FIRST_NOTE + row }
    }
}

/// The atomics of one row.
struct Row {
    exists: AtomicBool,
    colour: AtomicU8,
    level_db: AtomicF32,
    mute: AtomicBool,
    solo: AtomicBool,
    choke: AtomicU8,
    note: AtomicU8,
}

impl Row {
    fn new(settings: RowSettings) -> Self {
        Self {
            exists: AtomicBool::new(false),
            colour: AtomicU8::new(settings.colour),
            level_db: AtomicF32::new(settings.level_db),
            mute: AtomicBool::new(settings.mute),
            solo: AtomicBool::new(settings.solo),
            choke: AtomicU8::new(settings.choke),
            note: AtomicU8::new(settings.note),
        }
    }
}

/// Every row there can be, shared by the window, the audio thread and the host's state calls. A
/// row keeps its place, from 0 to 15, when another is removed, so its chance and note don't change.
///
/// Rows, patterns and steps past the end panic, as in [`PatternBank`](crate::pattern::PatternBank).
pub struct Rows {
    rows: [Row; ROWS],
    names: Mutex<[String; ROWS]>,
    samples: Table<ROWS>,
    steps: Box<[AtomicU8]>,
    lengths: Box<[AtomicU8]>,
    /// Whether the rows send MIDI notes.
    midi: AtomicBool,
    /// Held while rows are added, removed, loaded or restored, so that two samples loading at once
    /// can't pass the limit together, and a save never sees half a change.
    changing: Mutex<()>,
    /// Why each row's last file couldn't be loaded, for the window. Not saved.
    problems: Mutex<[Option<String>; ROWS]>,
}

impl Default for Rows {
    fn default() -> Self {
        Self {
            rows: std::array::from_fn(|row| Row::new(RowSettings::for_row(row))),
            names: Mutex::default(),
            samples: Table::default(),
            steps: (0..PATTERNS * ROWS)
                .flat_map(|_| RowLane::ALL)
                .flat_map(|lane| (0..MAX_STEPS).map(move |_| AtomicU8::new(lane.lane().default_value())))
                .collect(),
            lengths: (0..PATTERNS * ROWS).map(|_| AtomicU8::new(DEFAULT_LENGTH)).collect(),
            midi: AtomicBool::new(true),
            changing: Mutex::new(()),
            problems: Mutex::default(),
        }
    }
}

/// What a poisoned lock holds is still whole: nothing here leaves it half written.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the audio thread can call: these neither lock nor allocate.
impl Rows {
    fn cell(pattern: usize, row: usize, lane: RowLane, step: usize) -> usize {
        ((pattern * ROWS + row) * ROW_LANES + lane as usize) * MAX_STEPS + step
    }

    pub fn exists(&self, row: usize) -> bool {
        self.rows[row].exists.load(Ordering::Relaxed)
    }

    /// Which rows are heard: those that exist and aren't muted, and only the soloed ones once any is.
    pub fn heard(&self) -> [bool; ROWS] {
        let on = |flag: &AtomicBool| flag.load(Ordering::Relaxed);
        let any_solo = self.rows.iter().any(|row| on(&row.exists) && on(&row.solo));
        std::array::from_fn(|i| {
            let row = &self.rows[i];
            on(&row.exists) && !on(&row.mute) && (!any_solo || on(&row.solo))
        })
    }

    /// A read that races an edit can mix old and new settings for one block.
    pub fn settings(&self, row: usize) -> RowSettings {
        let row = &self.rows[row];
        RowSettings {
            colour: row.colour.load(Ordering::Relaxed),
            level_db: row.level_db.load(Ordering::Relaxed),
            mute: row.mute.load(Ordering::Relaxed),
            solo: row.solo.load(Ordering::Relaxed),
            choke: row.choke.load(Ordering::Relaxed),
            note: row.note.load(Ordering::Relaxed),
        }
    }

    /// Changes a row's settings, each kept in its range.
    pub fn set_settings(&self, row: usize, settings: RowSettings) {
        let row = &self.rows[row];
        // A NaN would be saved as null, and the session's rows would then not load at all.
        let level_db = if settings.level_db.is_nan() { 0.0 } else { settings.level_db.clamp(MIN_LEVEL_DB, MAX_LEVEL_DB) };
        row.colour.store(settings.colour.min(ROWS as u8 - 1), Ordering::Relaxed);
        row.level_db.store(level_db, Ordering::Relaxed);
        row.mute.store(settings.mute, Ordering::Relaxed);
        row.solo.store(settings.solo, Ordering::Relaxed);
        row.choke.store(settings.choke.min(CHOKE_GROUPS), Ordering::Relaxed);
        row.note.store(settings.note.min(127), Ordering::Relaxed);
    }

    pub fn step(&self, pattern: usize, row: usize, lane: RowLane, step: usize) -> u8 {
        self.steps[Self::cell(pattern, row, lane, step)].load(Ordering::Relaxed)
    }

    pub fn set_step(&self, pattern: usize, row: usize, lane: RowLane, step: usize, value: u8) {
        let (min, max) = lane.lane().range();
        self.steps[Self::cell(pattern, row, lane, step)].store(value.clamp(min, max), Ordering::Relaxed);
    }

    /// How many steps the row plays in a pattern, from 1 to [`MAX_STEPS`].
    pub fn length(&self, pattern: usize, row: usize) -> usize {
        self.lengths[pattern * ROWS + row].load(Ordering::Relaxed) as usize
    }

    pub fn set_length(&self, pattern: usize, row: usize, length: usize) {
        self.lengths[pattern * ROWS + row].store(length.clamp(1, MAX_STEPS) as u8, Ordering::Relaxed);
    }

    /// Brings the audio thread's copy of the samples up to date, as [`Table::sync`] does.
    pub fn sync_samples(&self, local: &mut Slots<ROWS>, seen: &mut u32) {
        self.samples.sync(local, seen);
    }

    /// Whether the rows send MIDI notes.
    pub fn midi(&self) -> bool {
        self.midi.load(Ordering::Relaxed)
    }

    pub fn set_midi(&self, on: bool) {
        self.midi.store(on, Ordering::Relaxed);
    }
}

/// What only the window and the host's threads can call: these lock and allocate.
impl Rows {
    /// Readies the samples for the audio thread, as [`Table::prepare`] does. Call it from `activate`.
    pub fn prepare(&self) {
        self.samples.prepare();
    }

    /// Adds a row in the first free place, and says which. `None` when there are [`ROWS`].
    pub fn add(&self) -> Option<usize> {
        let _changing = lock(&self.changing);
        let row = (0..ROWS).find(|&row| !self.exists(row))?;
        self.rows[row].exists.store(true, Ordering::Relaxed);
        Some(row)
    }

    /// Removes a row, with its sample and its steps in every pattern.
    pub fn remove(&self, row: usize) {
        let _changing = lock(&self.changing);
        self.clear(row);
        self.samples.set(&[(row, None)]);
        lock(&self.problems)[row] = None;
    }

    /// Puts everything but the sample back to what a new row has.
    fn clear(&self, row: usize) {
        self.rows[row].exists.store(false, Ordering::Relaxed);
        self.set_settings(row, RowSettings::for_row(row));
        lock(&self.names)[row].clear();
        for pattern in 0..PATTERNS {
            self.set_length(pattern, row, DEFAULT_LENGTH as usize);
            for lane in RowLane::ALL {
                for step in 0..MAX_STEPS {
                    self.set_step(pattern, row, lane, step, lane.lane().default_value());
                }
            }
        }
    }

    pub fn name(&self, row: usize) -> String {
        lock(&self.names)[row].clone()
    }

    pub fn set_name(&self, row: usize, name: &str) {
        lock(&self.names)[row] = name.to_owned();
    }

    pub fn sample(&self, row: usize) -> Option<Arc<Sample>> {
        self.samples.get(row)
    }

    /// Loads a file into a row, in place of the sample it had. An error leaves the row as it was,
    /// and stays as its [`problem`](Self::problem) for the window to show.
    pub fn load_sample(&self, row: usize, path: &Path) -> Result<(), String> {
        let loaded = self.load_file(row, path);
        if let (Err(problem), true) = (&loaded, self.exists(row)) {
            lock(&self.problems)[row] = Some(problem.clone());
        }
        loaded
    }

    fn load_file(&self, row: usize, path: &Path) -> Result<(), String> {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        // Before reading it, since a wrongly chosen file can be larger than the memory.
        let size = match std::fs::metadata(path) {
            Ok(file) => file.len(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(format!("{name}: the file isn't there any more")),
            Err(e) => return Err(format!("{name}: {e}")),
        };
        if size > MAX_FILE_BYTES as u64 {
            return Err(over_the_limit(&name, size, self.room(row)));
        }
        self.set_sample(row, Sample::load(path).map_err(|e| format!("{name}: {e}"))?)
    }

    /// Why the last file for this row couldn't be loaded, whether chosen or saved with the session.
    pub fn problem(&self, row: usize) -> Option<String> {
        lock(&self.problems)[row].clone()
    }

    /// Puts a sample in a row if its file fits in [`MAX_FILE_BYTES`] with those of the other rows.
    pub fn set_sample(&self, row: usize, sample: Sample) -> Result<(), String> {
        let _changing = lock(&self.changing);
        if !self.exists(row) {
            return Err("The row was removed while the sample was loading".into());
        }
        let sample = match self.files_of_others(row).iter().find(|file| same_file(file, &sample)) {
            Some(file) => file.clone(),
            None => {
                let left = self.room(row);
                if sample.bytes.len() > left {
                    return Err(over_the_limit(&sample.name, sample.bytes.len() as u64, left));
                }
                Arc::new(sample)
            }
        };
        self.samples.set(&[(row, Some(sample))]);
        lock(&self.problems)[row] = None;
        Ok(())
    }

    /// The files of every row but this one, whose sample is about to be replaced.
    fn files_of_others(&self, row: usize) -> Vec<Arc<Sample>> {
        let mut samples = self.samples.all();
        samples[row] = None;
        distinct(&samples)
    }

    /// How many bytes a new file for this row can have.
    fn room(&self, row: usize) -> usize {
        let used: usize = self.files_of_others(row).iter().map(|file| file.bytes.len()).sum();
        // A session can hold more than the limit, if a later version raises it.
        MAX_FILE_BYTES.saturating_sub(used)
    }

    /// Takes a row's sample out, and leaves the row.
    pub fn clear_sample(&self, row: usize) {
        let _changing = lock(&self.changing);
        self.samples.set(&[(row, None)]);
        lock(&self.problems)[row] = None;
    }

    /// Runs one of the note line's [`tools`](crate::pattern::tools) on a lane of a row.
    pub fn edit_lane(&self, pattern: usize, row: usize, lane: RowLane, edit: impl FnOnce(&mut PatternData, Lane)) {
        let mut data = PatternData::default();
        data.set_length(lane.lane(), self.length(pattern, row));
        for step in 0..MAX_STEPS {
            data.set(lane.lane(), step, self.step(pattern, row, lane, step));
        }
        edit(&mut data, lane.lane());
        for step in 0..MAX_STEPS {
            self.set_step(pattern, row, lane, step, data.get(lane.lane(), step));
        }
    }

    pub fn save(&self) -> SavedRows {
        let _changing = lock(&self.changing);
        let samples = self.samples.all();
        let files = distinct(&samples);
        SavedRows {
            version: VERSION,
            midi: self.midi(),
            rows: (0..ROWS)
                .filter(|&row| self.exists(row))
                .map(|row| {
                    let settings = self.settings(row);
                    SavedRow {
                        place: Some(row),
                        name: self.name(row),
                        sample: samples[row].as_ref().and_then(|s| files.iter().position(|file| same_file(file, s))),
                        colour: Some(settings.colour),
                        level_db: settings.level_db,
                        mute: settings.mute,
                        solo: settings.solo,
                        choke: settings.choke,
                        note: Some(settings.note),
                        patterns: (0..PATTERNS).map(|pattern| self.save_steps(pattern, row)).collect(),
                    }
                })
                .collect(),
            samples: files
                .iter()
                .map(|file| SavedSample { name: file.name.clone(), path: file.path.clone(), data: BASE64.encode(&file.bytes) })
                .collect(),
        }
    }

    fn save_steps(&self, pattern: usize, row: usize) -> SavedSteps {
        let lane = |lane| (0..MAX_STEPS).map(|step| self.step(pattern, row, lane, step)).collect::<Vec<u8>>();
        SavedSteps {
            length: self.length(pattern, row) as u8,
            on: lane(RowLane::On),
            velocity: lane(RowLane::Velocity),
            pitch: lane(RowLane::Pitch).into_iter().map(raw_to_pitch).collect(),
            chance: lane(RowLane::Chance),
            ratchet: lane(RowLane::Ratchet),
        }
    }

    /// Replaces every row with the saved ones. Files are never refused for their size here, so a
    /// session always opens with all its samples.
    pub fn restore(&self, saved: &SavedRows) {
        // Decoding is slow, so it comes before the lock.
        let samples: Vec<Result<Arc<Sample>, String>> =
            saved.samples.iter().map(|file| file.decode().map(Arc::new).map_err(|e| format!("{}: {e}", file.name))).collect();
        let mut problems: [Option<String>; ROWS] = Default::default();

        let _changing = lock(&self.changing);
        self.set_midi(saved.midi);
        let mut changes: [(usize, Option<Arc<Sample>>); ROWS] = std::array::from_fn(|row| (row, None));
        for row in 0..ROWS {
            self.clear(row);
        }
        for (position, saved) in saved.rows.iter().enumerate() {
            let row = saved.place.unwrap_or(position);
            if row >= ROWS {
                continue;
            }
            let default = RowSettings::for_row(row);
            self.set_settings(
                row,
                RowSettings {
                    colour: saved.colour.unwrap_or(default.colour),
                    level_db: saved.level_db,
                    mute: saved.mute,
                    solo: saved.solo,
                    choke: saved.choke,
                    note: saved.note.unwrap_or(default.note),
                },
            );
            self.set_name(row, &saved.name);
            (changes[row].1, problems[row]) = match saved.sample.map(|i| samples.get(i)) {
                None => (None, None),
                Some(Some(Ok(sample))) => (Some(sample.clone()), None),
                Some(Some(Err(problem))) => (None, Some(problem.clone())),
                Some(None) => (None, Some("The session doesn't hold this row's sample".to_owned())),
            };
            for (pattern, steps) in saved.patterns.iter().take(PATTERNS).enumerate() {
                self.restore_steps(pattern, row, steps);
            }
            self.rows[row].exists.store(true, Ordering::Relaxed);
        }
        self.samples.set(&changes);
        *lock(&self.problems) = problems;
    }

    /// Restores a row's steps in one pattern, which hold their defaults. Steps it doesn't have keep them.
    fn restore_steps(&self, pattern: usize, row: usize, saved: &SavedSteps) {
        self.set_length(pattern, row, saved.length as usize);
        let pitch: Vec<u8> = saved.pitch.iter().map(|&pitch| pitch_to_raw(pitch)).collect();
        for (lane, values) in [
            (RowLane::On, &saved.on),
            (RowLane::Velocity, &saved.velocity),
            (RowLane::Pitch, &pitch),
            (RowLane::Chance, &saved.chance),
            (RowLane::Ratchet, &saved.ratchet),
        ] {
            for (step, &value) in values.iter().take(MAX_STEPS).enumerate() {
                self.set_step(pattern, row, lane, step, value);
            }
        }
    }
}

/// Whether two samples came from the same file: its place and its contents. A file edited since it
/// was loaded, or a copy under another name, is another file.
fn same_file(a: &Sample, b: &Sample) -> bool {
    a.name == b.name && a.path == b.path && (Arc::ptr_eq(&a.bytes, &b.bytes) || a.bytes == b.bytes)
}

/// Each file once, in the order of the rows that use them.
fn distinct(samples: &[Option<Arc<Sample>>]) -> Vec<Arc<Sample>> {
    let mut files: Vec<Arc<Sample>> = Vec::new();
    for sample in samples.iter().flatten() {
        if !files.iter().any(|file| same_file(file, sample)) {
            files.push(sample.clone());
        }
    }
    files
}

/// Sizes in tenths of a MB, the file's rounded up and the room rounded down, so the message never
/// says that a file fits.
fn over_the_limit(name: &str, size: u64, left: usize) -> String {
    let size = size.div_ceil(100_000) as f64 / 10.0;
    let left = (left / 100_000) as f64 / 10.0;
    let limit = MAX_FILE_BYTES / 1_000_000;
    format!("{name} is {size:.1} MB, and {left:.1} MB is left of the {limit} MB for samples")
}

/// The rows as they're saved. Every field has a default, so a field added later doesn't stop an
/// older session from loading. Fields are never renamed or given another meaning.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedRows {
    pub version: u32,
    pub midi: bool,
    /// Only the rows that exist.
    pub rows: Vec<SavedRow>,
    /// Each file once, however many rows use it.
    pub samples: Vec<SavedSample>,
}

impl Default for SavedRows {
    fn default() -> Self {
        Self { version: VERSION, midi: true, rows: Vec::new(), samples: Vec::new() }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedRow {
    /// Which of the [`ROWS`] places it has. Without one, its position in the list.
    pub place: Option<usize>,
    pub name: String,
    /// Its file's index in [`SavedRows::samples`].
    pub sample: Option<usize>,
    /// Without one, the colour of its place.
    pub colour: Option<u8>,
    pub level_db: f32,
    pub mute: bool,
    pub solo: bool,
    pub choke: u8,
    /// Without one, the note of its place.
    pub note: Option<u8>,
    /// Its steps in each pattern, in order.
    pub patterns: Vec<SavedSteps>,
}

/// A row's steps in one pattern: a list for each [`RowLane`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedSteps {
    pub length: u8,
    pub on: Vec<u8>,
    pub velocity: Vec<u8>,
    /// In semitones.
    pub pitch: Vec<i32>,
    pub chance: Vec<u8>,
    pub ratchet: Vec<u8>,
}

impl Default for SavedSteps {
    fn default() -> Self {
        Self { length: DEFAULT_LENGTH, on: Vec::new(), velocity: Vec::new(), pitch: Vec::new(), chance: Vec::new(), ratchet: Vec::new() }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedSample {
    pub name: String,
    /// Where it was loaded from, only to show it.
    pub path: String,
    /// The original file, as base64.
    pub data: String,
}

impl SavedSample {
    fn decode(&self) -> Result<Sample, String> {
        let bytes = BASE64.decode(&self.data).map_err(|e| format!("damaged embedded audio ({e})"))?;
        let extension = Path::new(&self.name).extension().map(|e| e.to_string_lossy().to_lowercase());
        Sample::decode(self.name.clone(), self.path.clone(), bytes.into(), extension.as_deref())
    }
}

impl<'a> PersistentField<'a, SavedRows> for Rows {
    fn set(&self, new_value: SavedRows) {
        self.restore(&new_value);
    }

    fn map<F, R>(&self, f: F) -> R
    where
        F: Fn(&SavedRows) -> R,
    {
        f(&self.save())
    }
}

#[cfg(test)]
mod tests;
