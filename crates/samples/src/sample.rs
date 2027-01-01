//! A decoded sample, with the bytes of the file it came from, so that a plugin's state can carry it.
//! Nothing here is for the audio thread.

use crate::stream::stream;
use std::io::Cursor;
use std::ops::ControlFlow;
use std::path::Path;
use std::sync::Arc;

/// The longest sample that loads, in seconds. These plugins play hits and loops, and this keeps
/// a wrongly chosen hour-long file from filling the memory and the saved project.
pub const MAX_SECONDS: f64 = 600.0;

/// The file types the dialogs offer.
pub const EXTENSIONS: &[&str] = &["wav", "wave", "aif", "aiff", "aifc", "flac"];

/// Points per channel in [`Sample::peaks`].
pub const PEAK_POINTS: usize = 1024;

pub struct Sample {
    /// The file's name, for the window to show.
    pub name: String,
    /// Where it was loaded from, if it came from a file. Only shown: the audio comes from
    /// [`bytes`](Self::bytes).
    pub path: String,
    /// The original file, as read. This is what a plugin saves.
    pub bytes: Arc<[u8]>,
    /// In Hz, as recorded.
    pub sample_rate: f32,
    /// The left and right channels. A mono file has the same data in both, so playback is the
    /// same for both; [`stereo`](Self::stereo) says which it was.
    pub left: Vec<f32>,
    pub right: Vec<f32>,
    pub stereo: bool,
    /// The largest absolute value in each of [`PEAK_POINTS`] stretches, for the waveform.
    pub peaks: Vec<f32>,
}

impl std::fmt::Debug for Sample {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sample")
            .field("name", &self.name)
            .field("frames", &self.frames())
            .field("sample_rate", &self.sample_rate)
            .field("stereo", &self.stereo)
            .finish()
    }
}

impl Sample {
    /// The length in frames, at [`sample_rate`](Self::sample_rate).
    pub fn frames(&self) -> usize {
        self.left.len()
    }

    /// The length in seconds, played at its recorded pitch.
    pub fn seconds(&self) -> f64 {
        self.frames() as f64 / self.sample_rate as f64
    }

    /// Reads and decodes a file.
    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let extension = path.extension().map(|e| e.to_string_lossy().to_lowercase());
        Self::decode(name, path.to_string_lossy().into_owned(), bytes.into(), extension.as_deref())
    }

    /// Decodes a WAV, AIFF or FLAC file held in memory. `extension` is a hint; the contents
    /// decide.
    pub fn decode(name: String, path: String, bytes: Arc<[u8]>, extension: Option<&str>) -> Result<Self, String> {
        let (mut left, mut right) = (Vec::new(), Vec::new());
        let (mut channels, mut sample_rate) = (0, 0);
        stream(Box::new(Cursor::new(bytes.to_vec())), extension, |chunk| {
            (channels, sample_rate) = (chunk.channels, chunk.sample_rate);
            let max_frames = (MAX_SECONDS * sample_rate as f64) as usize;
            for frame in chunk.samples.chunks_exact(channels.max(1)) {
                left.push(frame[0]);
                right.push(*frame.get(1).unwrap_or(&frame[0]));
            }
            if left.len() < max_frames {
                return ControlFlow::Continue(());
            }
            left.truncate(max_frames);
            right.truncate(max_frames);
            ControlFlow::Break(())
        })?;
        if left.is_empty() {
            return Err("The file has no audio".into());
        }
        let stereo = channels > 1;
        let peaks = peaks(&left, &right);
        Ok(Self { name, path, bytes, sample_rate: sample_rate as f32, left, right, stereo, peaks })
    }

    /// A sample made in memory, for tests and generated sounds. Its bytes are a 32-bit float WAV
    /// file, so it saves like any other.
    pub fn from_frames(name: &str, sample_rate: f32, left: Vec<f32>, right: Option<Vec<f32>>) -> Self {
        let stereo = right.is_some();
        let right = right.unwrap_or_else(|| left.clone());
        let bytes = wav_bytes(sample_rate as u32, &left, stereo.then_some(&right[..]));
        let peaks = peaks(&left, &right);
        Self { name: name.to_owned(), path: String::new(), bytes: bytes.into(), sample_rate, left, right, stereo, peaks }
    }

    /// The file extension the bytes should be saved with.
    pub fn extension(&self) -> &'static str {
        match self.bytes.get(..4) {
            Some(b"fLaC") => "flac",
            Some(b"FORM") => "aif",
            _ => "wav",
        }
    }
}

fn peaks(left: &[f32], right: &[f32]) -> Vec<f32> {
    let frames = left.len();
    (0..PEAK_POINTS)
        .map(|i| {
            let from = i * frames / PEAK_POINTS;
            let to = ((i + 1) * frames / PEAK_POINTS).max(from + 1).min(frames);
            (from..to).map(|n| left[n].abs().max(right[n].abs())).fold(0.0, f32::max)
        })
        .collect()
}

/// A 32-bit float WAV file.
fn wav_bytes(sample_rate: u32, left: &[f32], right: Option<&[f32]>) -> Vec<u8> {
    let channels: u16 = if right.is_some() { 2 } else { 1 };
    let data_len = left.len() as u32 * channels as u32 * 4;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&3u16.to_le_bytes()); // IEEE float
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * channels as u32 * 4).to_le_bytes());
    out.extend_from_slice(&(channels * 4).to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for (n, l) in left.iter().enumerate() {
        out.extend_from_slice(&l.to_le_bytes());
        if let Some(right) = right {
            out.extend_from_slice(&right[n].to_le_bytes());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_its_own_wav_bytes() {
        let left: Vec<f32> = (0..1000).map(|n| (n as f32 * 0.01).sin() * 0.5).collect();
        let right: Vec<f32> = left.iter().map(|x| -x).collect();
        let made = Sample::from_frames("tone", 44_100.0, left.clone(), Some(right.clone()));
        let decoded = Sample::decode("tone.wav".into(), String::new(), made.bytes.clone(), Some("wav")).unwrap();
        assert_eq!(decoded.sample_rate, 44_100.0);
        assert!(decoded.stereo);
        assert_eq!(decoded.left, left);
        assert_eq!(decoded.right, right);
        assert_eq!(decoded.extension(), "wav");
    }

    #[test]
    fn a_mono_file_plays_the_same_on_both_sides() {
        let made = Sample::from_frames("mono", 48_000.0, vec![0.25; 64], None);
        let decoded = Sample::decode("m.wav".into(), String::new(), made.bytes.clone(), None).unwrap();
        assert!(!decoded.stereo);
        assert_eq!(decoded.left, decoded.right);
    }

    #[test]
    fn garbage_is_an_error_not_a_panic() {
        let bytes: Arc<[u8]> = vec![1u8; 300].into();
        assert!(Sample::decode("x.wav".into(), String::new(), bytes, Some("wav")).is_err());
    }
}
