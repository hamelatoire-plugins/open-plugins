//! Loads a bank and builds its synthesizer away from the audio thread.

use crate::SoundFontParams;
use convolution::engine::Mailbox;
use nice_plug::prelude::AtomicF32;
use rustysynth::{SoundFont, Synthesizer, SynthesizerSettings};
use std::fs::File;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

/// One selectable bank and program in the loaded SoundFont.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preset {
    /// SoundFont bank number.
    pub bank: u16,
    /// MIDI program number.
    pub program: u8,
    /// Name stored in the bank.
    pub name: String,
}

/// The status shown by the editor.
#[derive(Clone, Debug, Default)]
pub struct Status {
    /// The path this is about, empty when nothing is loaded.
    pub path: String,
    /// The value of `Loader::requested` this answers.
    pub request: u32,
    /// File name, or empty when nothing is loaded.
    pub name: String,
    /// Why the most recent load failed.
    pub error: Option<String>,
    /// Presets in file order.
    pub presets: Vec<Preset>,
}

/// A ready-to-play SoundFont synthesizer.
pub struct BankEngine {
    /// RustySynth preallocates its voices and render buffers when the engine is built.
    pub synth: Option<Synthesizer>,
    selected: Option<(u16, u8)>,
}

impl BankEngine {
    /// An empty engine that outputs silence until a bank loads.
    pub fn empty() -> Self {
        Self { synth: None, selected: None }
    }

    /// Stops every note. The synth forgets its instruments too, so the next `select` sets them again.
    pub fn reset(&mut self) {
        if let Some(synth) = self.synth.as_mut() {
            synth.reset();
        }
        self.selected = None;
    }

    /// Starts the selected preset on each MIDI channel without changing the sample data.
    pub fn select(&mut self, bank: u16, program: u8) {
        if self.selected == Some((bank, program)) {
            return;
        }
        let Some(synth) = self.synth.as_mut() else { return };
        for channel in 0..Synthesizer::CHANNEL_COUNT as i32 {
            synth.process_midi_message(channel, 0xB0, 0, (bank & 0x7f) as i32);
            synth.process_midi_message(channel, 0xB0, 32, (bank >> 7) as i32);
            synth.process_midi_message(channel, 0xC0, program as i32, 0);
        }
        self.selected = Some((bank, program));
    }
}

/// Background loader and lock-free audio-thread handover.
pub struct Loader {
    params: Arc<SoundFontParams>,
    /// The engine is retired by the audio thread and freed by `collect` off-thread.
    pub mailbox: Mailbox<BankEngine>,
    /// Editor-only information; the audio thread never locks this.
    pub status: Mutex<Status>,
    /// Set by `activate` so a background load uses the host's rate.
    pub sample_rate: AtomicF32,
    /// Counts the loads asked for, so one for the same path is told from the last.
    pub requested: AtomicU32,
    /// Held during a load, so two don't finish in the wrong order. The audio thread never takes it.
    running: Mutex<()>,
}

impl Loader {
    /// Makes an empty loader for the plugin's saved bank path.
    pub fn new(params: Arc<SoundFontParams>) -> Self {
        Self {
            params,
            mailbox: Mailbox::default(),
            status: Mutex::new(Status::default()),
            sample_rate: AtomicF32::new(48_000.0),
            requested: AtomicU32::new(0),
            running: Mutex::new(()),
        }
    }

    /// Saves the path to load, or an empty one to unload. `run` then does it.
    pub fn request(&self, path: String) {
        *lock(&self.params.path) = path;
        self.requested.fetch_add(1, Ordering::Release);
    }

    /// Reads the saved path, parses the bank and builds the synth on a background thread.
    pub fn run(&self) {
        let _running = lock(&self.running);
        self.mailbox.collect();
        // Before the path, so a path that changes in between has a request still to answer.
        let request = self.requested.load(Ordering::Acquire);
        let path = self.params.path.lock().map(|p| p.clone()).unwrap_or_default();
        if path.is_empty() {
            self.mailbox.post(Box::new(BankEngine::empty()));
            *lock(&self.status) = Status { request, ..Status::default() };
            return;
        }

        match load(&path, self.sample_rate.load(Ordering::Relaxed)) {
            Ok((engine, presets)) => {
                let selected = self.params.preset.load(Ordering::Relaxed);
                let selection_exists = presets.iter().any(|preset| ((preset.bank as u32) << 8) | preset.program as u32 == selected);
                if !selection_exists {
                    if let Some(preset) = presets.first() {
                        self.params.preset.store(((preset.bank as u32) << 8) | preset.program as u32, Ordering::Relaxed);
                    }
                }
                self.mailbox.post(Box::new(engine));
                *lock(&self.status) = Status { name: file_name(Path::new(&path)), path, request, error: None, presets };
            }
            Err(error) => {
                let mut status = lock(&self.status);
                status.name = file_name(Path::new(&path));
                status.error = Some(error);
                status.presets.clear();
                status.path = path;
                status.request = request;
            }
        }
    }
}

fn load(path: &str, sample_rate: f32) -> Result<(BankEngine, Vec<Preset>), String> {
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let sound_font = Arc::new(SoundFont::new(&mut file).map_err(|e| e.to_string())?);
    let presets = sound_font
        .get_presets()
        .iter()
        .map(|preset| Preset {
            bank: preset.get_bank_number().clamp(0, u16::MAX as i32) as u16,
            program: preset.get_patch_number().clamp(0, u8::MAX as i32) as u8,
            name: preset.get_name().trim().to_owned(),
        })
        .collect();
    let mut settings = SynthesizerSettings::new(sample_rate.round() as i32);
    settings.block_size = 64;
    settings.maximum_polyphony = 128;
    settings.enable_reverb_and_chorus = true;
    let synth = Synthesizer::new(&sound_font, &settings).map_err(|e| e.to_string())?;
    Ok((BankEngine { synth: Some(synth), selected: None }, presets))
}

/// The name `Status` gives a file.
pub fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |name| name.to_string_lossy().into_owned())
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}
