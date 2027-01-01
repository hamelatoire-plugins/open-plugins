//! Measuring exported files without playing them (ADR 0015). It all runs on a thread of its own and
//! never touches the audio thread or the measurement of what is playing.

use crate::meter::Meter;
use samples::stream_file;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;

/// Silence after the end of a file, so the true-peak filter sees its last samples. Longer than half
/// the filter, which is its delay.
const TAIL_FRAMES: usize = 16;

/// What a file measures. Loudness is in LUFS and the peak is linear, as in [`crate::Shared`].
#[derive(Clone, Debug, PartialEq)]
pub struct FileReadings {
    /// Negative infinity for a file too short or quiet to have one.
    pub integrated: f32,
    /// In LU.
    pub range: Option<f32>,
    /// The highest of the channels.
    pub true_peak: f32,
    pub seconds: f64,
    pub mono: bool,
    /// Some of the file couldn't be decoded, so the readings leave it out.
    pub damaged: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Waiting,
    /// How much is done, from 0 to 1.
    Measuring(f32),
    Done(FileReadings),
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct CheckedFile {
    pub path: PathBuf,
    pub state: State,
    /// Which request this answers, so a measurement that was cleared or asked for again is dropped.
    request: u64,
}

impl CheckedFile {
    pub fn name(&self) -> String {
        self.path.file_name().unwrap_or(self.path.as_os_str()).to_string_lossy().into_owned()
    }
}

#[derive(Default)]
struct Queue {
    files: Vec<CheckedFile>,
    requests: u64,
    /// Whether a worker is there to take what is waiting.
    working: bool,
}

impl Queue {
    fn next_request(&mut self) -> u64 {
        self.requests += 1;
        self.requests
    }

    /// Updates the file of a request. Returns false if nobody waits for it any more.
    fn update(&mut self, request: u64, state: State) -> bool {
        let file = self.files.iter_mut().find(|file| file.request == request);
        file.map(|file| file.state = state).is_some()
    }
}

/// The files the editor lists, and the thread that measures them, one at a time.
#[derive(Default)]
pub struct FileChecks {
    queue: Arc<Mutex<Queue>>,
    worker: Option<JoinHandle<()>>,
}

fn lock(queue: &Mutex<Queue>) -> MutexGuard<'_, Queue> {
    queue.lock().unwrap_or_else(PoisonError::into_inner)
}

impl FileChecks {
    pub fn list(&self) -> Vec<CheckedFile> {
        lock(&self.queue).files.clone()
    }

    /// Measures files, at the end of the list, or again where they are if they're in it.
    pub fn add(&mut self, paths: Vec<PathBuf>) {
        {
            let mut queue = lock(&self.queue);
            for path in paths {
                let request = queue.next_request();
                let file = CheckedFile { path, state: State::Waiting, request };
                match queue.files.iter_mut().find(|listed| listed.path == file.path) {
                    Some(listed) => *listed = file,
                    None => queue.files.push(file),
                }
            }
        }
        self.work();
    }

    /// Measures every file again.
    pub fn recheck(&mut self) {
        let paths = self.list().into_iter().map(|file| file.path).collect();
        self.add(paths);
    }

    /// Empties the list, which also stops the measurement under way.
    pub fn clear(&mut self) {
        lock(&self.queue).files.clear();
    }

    /// Starts a worker if something waits and there is none.
    fn work(&mut self) {
        {
            let mut queue = lock(&self.queue);
            if queue.working || !queue.files.iter().any(|file| file.state == State::Waiting) {
                return;
            }
            queue.working = true;
        }
        // The last worker has nothing left to do but return.
        self.join();
        let queue = self.queue.clone();
        self.worker = Some(std::thread::spawn(move || measure_waiting(&queue)));
    }

    fn join(&mut self) {
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Drop for FileChecks {
    /// The host may unload the plugin's code next, so the worker has to be gone.
    fn drop(&mut self) {
        self.clear();
        self.join();
    }
}

fn measure_waiting(queue: &Mutex<Queue>) {
    loop {
        let (request, path) = {
            let mut queue = lock(queue);
            let Some(file) = queue.files.iter_mut().find(|file| file.state == State::Waiting) else {
                queue.working = false;
                return;
            };
            file.state = State::Measuring(0.0);
            (file.request, file.path.clone())
        };
        let state = match measure(&path, |done| lock(queue).update(request, State::Measuring(done))) {
            Ok(readings) => State::Done(readings),
            Err(error) => State::Failed(error),
        };
        // Cleared or asked for again in the meantime, this changes nothing.
        lock(queue).update(request, state);
    }
}

/// Measures a whole file as the plugin would measure it playing. `progress` is told how much is done,
/// from 0 to 1, and returns false to stop, after which the result means nothing.
fn measure(path: &Path, mut progress: impl FnMut(f32) -> bool) -> Result<FileReadings, String> {
    let mut meter: Option<Meter> = None;
    let (mut frames, mut told, mut rate) = (0_u64, 0_u64, 0_u32);
    let mut surround = false;
    let damaged = stream_file(path, |chunk| {
        rate = chunk.sample_rate;
        surround = chunk.channels > 2;
        if surround {
            return ControlFlow::Break(());
        }
        let meter = meter.get_or_insert_with(|| Meter::new(rate as f32, chunk.channels));
        for frame in chunk.samples.chunks_exact(meter.channels()) {
            // Non-finite input is silence, as in `process`.
            meter.push_frame(frame.iter().map(|s| if s.is_finite() { *s } else { 0.0 }));
            frames += 1;
        }
        // A few times a second of audio is plenty, and keeps the lock free for the editor.
        if frames - told < rate as u64 / 4 {
            return ControlFlow::Continue(());
        }
        told = frames;
        let done = chunk.total_frames.filter(|&total| total > 0).map_or(0.0, |total| frames as f32 / total as f32);
        if progress(done.min(1.0)) {
            ControlFlow::Continue(())
        } else {
            ControlFlow::Break(())
        }
    })?;
    if surround {
        return Err("Only mono and stereo files can be measured".to_owned());
    }
    let mut meter = meter.filter(|_| frames > 0).ok_or("The file has no audio")?;
    let (integrated, range) = (meter.integrated as f32, meter.range.map(|(low, high)| (high - low) as f32));
    for _ in 0..TAIL_FRAMES {
        meter.push_frame([0.0; 2]);
    }
    Ok(FileReadings {
        integrated,
        range,
        true_peak: (0..meter.channels()).map(|ch| meter.max_peaks(ch).true_peak as f32).fold(0.0, f32::max),
        seconds: frames as f64 / rate as f64,
        mono: meter.channels() == 1,
        damaged: damaged > 0,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use samples::Sample;
    use std::f32::consts::TAU;
    use std::time::{Duration, Instant};

    /// A folder for one test's files, gone when the test ends.
    pub(crate) struct Folder(PathBuf);

    impl Folder {
        pub(crate) fn new(test: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("loudness-files-{test}-{}", std::process::id()));
            std::fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }

        /// Writes a sine as a float WAV, and returns its path.
        pub(crate) fn tone(&self, name: &str, rate: f32, db: f32, seconds: f32, stereo: bool) -> PathBuf {
            let amp = 10f32.powf(db / 20.0);
            let step = 1000.0 / rate as f64;
            let tone: Vec<f32> = (0..(seconds * rate) as usize).map(|n| amp * (TAU * (n as f64 * step).fract() as f32).sin()).collect();
            self.write(name, &Sample::from_frames(name, rate, tone.clone(), stereo.then_some(tone)).bytes)
        }

        fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
            let path = self.0.join(name);
            std::fs::write(&path, bytes).unwrap();
            path
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    pub(crate) fn wait(checks: &FileChecks) -> Vec<CheckedFile> {
        let start = Instant::now();
        loop {
            let files = checks.list();
            if files.iter().all(|file| matches!(file.state, State::Done(_) | State::Failed(_))) {
                return files;
            }
            assert!(start.elapsed() < Duration::from_secs(60), "still measuring: {files:?}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    // EBU Tech 3341 case 1, as a file.
    #[test]
    fn the_reference_tone_reads_minus_23_from_a_file() {
        let folder = Folder::new("reference");
        for rate in [44_100.0, 48_000.0, 96_000.0] {
            let readings = measure(&folder.tone("tone.wav", rate, -23.0, 20.0, true), |_| true).unwrap();
            assert!((readings.integrated + 23.0).abs() <= 0.1, "{rate} Hz: {readings:?}");
            assert!((20.0 * readings.true_peak.log10() + 23.0).abs() <= 0.2, "{rate} Hz: {readings:?}");
            assert!((readings.seconds - 20.0).abs() < 0.001, "{rate} Hz: {readings:?}");
            assert!(!readings.mono && !readings.damaged);
        }
    }

    #[test]
    fn a_mono_file_reads_3_lu_lower() {
        let folder = Folder::new("mono");
        let readings = measure(&folder.tone("mono.wav", 48_000.0, -23.0, 5.0, false), |_| true).unwrap();
        assert!(readings.mono);
        assert!((readings.integrated + 26.0).abs() <= 0.1, "{readings:?}");
    }

    #[test]
    fn a_file_longer_than_a_sample_may_be_is_measured_to_its_end() {
        let folder = Folder::new("long");
        let rate = 8000.0;
        let mut audio = vec![0.0; (samples::MAX_SECONDS as usize + 10) * rate as usize];
        *audio.last_mut().unwrap() = 0.5;
        let path = folder.write("long.wav", &Sample::from_frames("long", rate, audio, None).bytes);
        let readings = measure(&path, |_| true).unwrap();
        assert_eq!(readings.seconds, samples::MAX_SECONDS + 10.0);
        assert!(readings.true_peak >= 0.5, "the last sample was missed: {readings:?}");
    }

    #[test]
    fn a_hit_shorter_than_a_block_has_a_peak_but_no_loudness() {
        let folder = Folder::new("short");
        let readings = measure(&folder.tone("kick.wav", 48_000.0, -6.0, 0.15, true), |_| true).unwrap();
        assert_eq!(readings.integrated, f32::NEG_INFINITY);
        assert!(readings.true_peak > 0.49, "{readings:?}");
    }

    #[test]
    fn a_surround_file_is_refused() {
        let folder = Folder::new("surround");
        let mut bytes = Sample::from_frames("s", 48_000.0, vec![0.1; 600], None).bytes.to_vec();
        // The same data as four channels: the count, the bytes a second and the bytes a frame.
        bytes[22..24].copy_from_slice(&4u16.to_le_bytes());
        bytes[28..32].copy_from_slice(&(48_000u32 * 16).to_le_bytes());
        bytes[32..34].copy_from_slice(&16u16.to_le_bytes());
        let error = measure(&folder.write("quad.wav", &bytes), |_| true).unwrap_err();
        assert!(error.contains("mono and stereo"), "{error}");
    }

    #[test]
    fn files_are_listed_once_and_measured_again_after_a_new_export() {
        let folder = Folder::new("recheck");
        let (song, missing) = (folder.tone("song.wav", 48_000.0, -23.0, 2.0, true), folder.0.join("missing.wav"));
        let mut checks = FileChecks::default();
        checks.add(vec![song.clone(), missing.clone(), song.clone()]);
        let files = wait(&checks);
        assert_eq!(files.iter().map(|file| &file.path).collect::<Vec<_>>(), [&song, &missing]);
        assert!(matches!(files[1].state, State::Failed(_)), "{files:?}");

        folder.tone("song.wav", 48_000.0, -14.0, 2.0, true);
        checks.recheck();
        let files = wait(&checks);
        let State::Done(readings) = &files[0].state else { panic!("{files:?}") };
        assert!((readings.integrated + 14.0).abs() <= 0.1, "{readings:?}");
    }

    #[test]
    fn clearing_the_list_stops_the_measurement() {
        let folder = Folder::new("clear");
        let path = folder.tone("song.wav", 48_000.0, -23.0, 30.0, true);
        let mut told = 0;
        measure(&path, |_| {
            told += 1;
            false
        })
        .unwrap();
        assert_eq!(told, 1);

        let mut checks = FileChecks::default();
        checks.add(vec![path]);
        checks.clear();
        drop(checks);
    }
}
