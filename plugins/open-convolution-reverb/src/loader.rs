//! Loads the chosen file, shapes it with Size, Decay, Damping, Start, Length and Normalize, and posts a new engine to
//! the audio thread. Runs on the background thread, or on the host's thread in `activate()`
//! (ADR 0004).

use crate::damping::damp;
use crate::decay::{self, faster_decay};
use crate::rooms;
use crate::{ConvolutionReverbParams, MAX_LENGTH_MS, SIZE_RANGE};
use convolution::engine::{block_for, Engine, Mailbox};
use convolution::ir::{self, Ir, MAX_START_MS};
use nice_plug::prelude::AtomicF32;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// The most of a response Start and Length can use, and a little more, so long files load quickly.
const LONGEST_SECONDS: f32 = (MAX_START_MS + MAX_LENGTH_MS) / 1000.0 + 0.05;
/// The session rate at which Normalize gives a response an energy of 1. At any other, the response
/// is as loud as it is at this one.
const NORMALIZE_RATE: f32 = 48_000.0;
/// Points per second in the waveform display's peaks, enough to zoom into a short cabinet.
const PEAKS_PER_SECOND: f32 = 10_000.0;
/// The most points in the display's peaks, since the editor goes through them for every frame.
const MAX_PEAKS: f32 = 20_000.0;
/// Points in the frequency response display.
pub const RESPONSE_POINTS: usize = 240;

/// What the editor shows about the loaded file. Only the loader and the editor lock it, never
/// the audio thread.
#[derive(Clone, Debug, Default)]
pub struct Status {
    /// The file's name, or empty when none is loaded.
    pub name: String,
    /// Whether it's a built-in room rather than a file.
    pub built_in: bool,
    /// Why the last file couldn't be loaded.
    pub error: Option<String>,
    pub file_channels: usize,
    pub file_sample_rate: f32,
    /// How much of the file was read, at most what Start and Length can use at the smallest Size.
    pub file_seconds: f32,
    /// Whether the file is longer than what was read.
    pub file_truncated: bool,
    /// How much of it the engine convolves, after Size, Start and Length.
    pub used_seconds: f32,
    /// The Size it was stretched by.
    pub size: f32,
    /// How long the whole response is, after Size.
    pub seconds: f32,
    /// Its peaks as Decay and Damping leave it, evenly spaced over all of it.
    pub peaks: Vec<f32>,
    /// The shaped response's magnitude in dB at [`ir::response_frequency`]'s points.
    pub response: Vec<f32>,
}

/// The file, and what the last build made of it, so the controls can change without reading it again.
struct Cached {
    path: PathBuf,
    /// As read, at the file's own rate.
    file: Ir,
    truncated: bool,
    built_in: bool,
    /// The file at the size and the rate it was last played at.
    room: Room,
}

/// The response at one Size and sample rate.
struct Room {
    size: f32,
    ir: Ir,
    /// How long it takes to fade by 60 dB.
    reverb_seconds: f32,
}

impl Room {
    /// Stretches `file` by `size` and brings it to `sample_rate`, both in one resampling, so that a
    /// file with a higher rate keeps its highs when it's stretched.
    fn new(file: &Ir, size: f32, sample_rate: f32) -> Self {
        let keep = ((LONGEST_SECONDS / size * file.sample_rate) as usize).min(file.len());
        // Twice as long is twice the energy, which would make it louder. And at twice the rate twice as
        // many samples add up, which would make it 6 dB louder than at the file's own.
        let gain = file.sample_rate / sample_rate / size.sqrt();
        let stretch = |c: &Vec<f32>| {
            let mut out = ir::resample(&c[..keep], file.sample_rate / size, sample_rate);
            out.iter_mut().for_each(|v| *v *= gain);
            out
        };
        let ir = Ir { channels: file.channels.iter().map(stretch).collect(), sample_rate };
        Self { size, reverb_seconds: decay::reverb_seconds(&ir), ir }
    }
}

pub struct Loader {
    params: Arc<ConvolutionReverbParams>,
    pub mailbox: Mailbox<Engine>,
    pub status: Mutex<Status>,
    pub sample_rate: AtomicF32,
    pub bus_channels: AtomicUsize,
    cache: Mutex<Option<Cached>>,
    /// Bumped by every request, so a load that started before a change runs again.
    requested: AtomicU32,
    /// A load is queued or running.
    busy: AtomicBool,
}

impl Loader {
    pub fn new(params: Arc<ConvolutionReverbParams>) -> Self {
        Self {
            params,
            mailbox: Mailbox::default(),
            status: Mutex::new(Status::default()),
            sample_rate: AtomicF32::new(48_000.0),
            bus_channels: AtomicUsize::new(2),
            cache: Mutex::new(None),
            requested: AtomicU32::new(0),
            busy: AtomicBool::new(false),
        }
    }

    /// Asks for the engine to be rebuilt. `schedule` queues [`run`](Self::run) on the
    /// background thread, and is only called when no load is already queued or running, so a
    /// knob being turned doesn't pile loads up. Real-time safe.
    pub fn request(&self, schedule: impl FnOnce()) {
        self.requested.fetch_add(1, Ordering::AcqRel);
        if !self.busy.swap(true, Ordering::AcqRel) {
            schedule();
        }
    }

    /// The background task: rebuilds until no request arrived while it was building.
    pub fn run(&self) {
        loop {
            let seen = self.requested.load(Ordering::Acquire);
            self.build();
            if self.requested.load(Ordering::Acquire) == seen {
                self.busy.store(false, Ordering::Release);
                // A request between the check and the store saw `busy` and scheduled nothing.
                if self.requested.load(Ordering::Acquire) == seen || self.busy.swap(true, Ordering::AcqRel) {
                    return;
                }
            }
        }
    }

    /// Reads the file if it changed, shapes it and posts the engine. Not for the audio thread.
    pub fn build(&self) {
        self.mailbox.collect();
        let path = self.params.ir_path.lock().map(|p| p.clone()).unwrap_or_default();
        let sample_rate = self.sample_rate.load(Ordering::Relaxed);
        let bus_channels = self.bus_channels.load(Ordering::Relaxed);
        let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());

        if path.is_empty() {
            *cache = None;
            *self.status.lock().unwrap_or_else(|e| e.into_inner()) = Status::default();
            self.mailbox.post(Box::new(Engine::empty()));
            return;
        }
        let path = PathBuf::from(path);
        let shape = self.params.response_shape();
        if cache.as_ref().is_none_or(|c| c.path != path) {
            match read(&path, shape.size, sample_rate) {
                Ok(c) => *cache = Some(c),
                Err(error) => {
                    // Keep playing what's loaded, and say why the new file isn't.
                    let mut status = self.status.lock().unwrap_or_else(|e| e.into_inner());
                    status.name = file_name(&path);
                    status.error = Some(error);
                    return;
                }
            }
        }
        let Some(c) = cache.as_mut() else { return };
        if c.room.size != shape.size || c.room.ir.sample_rate != sample_rate {
            c.room = Room::new(&c.file, shape.size, sample_rate);
        }

        let room = &c.room;
        let faster = faster_decay(&room.ir, room.reverb_seconds, shape.start_ms, shape.decay);
        let decayed = faster.as_ref().unwrap_or(&room.ir);
        let damped = damp(decayed, room.reverb_seconds * shape.decay, shape.start_ms, shape.damping);
        let whole = damped.as_ref().unwrap_or(decayed);
        let mut shaped = ir::shape(whole, shape.start_ms, shape.length_ms, shape.normalize);
        if shape.normalize {
            // An energy of 1 is spread over more frequencies at a higher rate, but the response has
            // nothing in the added ones, so what it has would come out louder.
            let gain = (NORMALIZE_RATE / sample_rate).sqrt();
            shaped.iter_mut().flatten().for_each(|v| *v *= gain);
        }
        self.mailbox.post(Box::new(Engine::new(&shaped, bus_channels, block_for(sample_rate))));

        let peaks = (whole.seconds() * PEAKS_PER_SECOND).ceil().clamp(1.0, MAX_PEAKS) as usize;
        let status = Status {
            name: file_name(&path),
            built_in: c.built_in,
            error: None,
            file_channels: c.file.channels.len(),
            file_sample_rate: c.file.sample_rate,
            file_seconds: c.file.seconds(),
            file_truncated: c.truncated,
            size: shape.size,
            seconds: whole.seconds(),
            used_seconds: shaped.first().map_or(0, Vec::len) as f32 / sample_rate,
            peaks: ir::peaks(&whole.channels, peaks),
            response: ir::response(&shaped, sample_rate, RESPONSE_POINTS),
        };
        *self.status.lock().unwrap_or_else(|e| e.into_inner()) = status;
    }
}

/// The file's name, or the built-in room's.
fn file_name(path: &Path) -> String {
    if let Some(room) = rooms::find(&path.to_string_lossy()) {
        return room.name.to_owned();
    }
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

/// Reads the file, or works out the built-in room.
fn read(path: &Path, size: f32, sample_rate: f32) -> Result<Cached, String> {
    let text = path.to_string_lossy();
    if rooms::is_built_in(&text) {
        let file = rooms::find(&text).ok_or("this version doesn't have that built-in room")?.response();
        return Ok(Cached { path: path.to_owned(), room: Room::new(&file, size, sample_rate), file, truncated: false, built_in: true });
    }
    // The smallest Size needs the most of the file.
    let max_seconds = LONGEST_SECONDS / SIZE_RANGE.0;
    let mut file = ir::read_wav(path, max_seconds + 0.01)?;
    let truncated = file.seconds() > max_seconds;
    let keep = (max_seconds * file.sample_rate) as usize;
    file.channels.iter_mut().for_each(|c| c.truncate(keep));
    Ok(Cached { path: path.to_owned(), room: Room::new(&file, size, sample_rate), file, truncated, built_in: false })
}
