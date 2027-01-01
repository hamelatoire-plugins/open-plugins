//! Reading a file's audio piece by piece, so its length doesn't matter. Nothing here is for the
//! audio thread.

use std::fs::File;
use std::ops::ControlFlow;
use std::path::Path;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

/// The next piece of a file's audio.
#[derive(Clone, Copy, Debug)]
pub struct Chunk<'a> {
    /// In Hz, as recorded.
    pub sample_rate: u32,
    pub channels: usize,
    /// The whole file's length in frames, if it says.
    pub total_frames: Option<u64>,
    /// A sample per channel for each frame, interleaved.
    pub samples: &'a [f32],
}

/// Gives `each` the audio of a WAV, AIFF or FLAC file in order, until the end or until it breaks.
/// Returns how many damaged packets were left out.
pub fn stream_file(path: &Path, each: impl FnMut(Chunk) -> ControlFlow<()>) -> Result<usize, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let extension = path.extension().map(|e| e.to_string_lossy().to_lowercase());
    stream(Box::new(file), extension.as_deref(), each)
}

/// [`stream_file`] for any source. `extension` is a hint; the contents decide.
pub(crate) fn stream(
    source: Box<dyn MediaSource>,
    extension: Option<&str>,
    mut each: impl FnMut(Chunk) -> ControlFlow<()>,
) -> Result<usize, String> {
    let source = MediaSourceStream::new(source, Default::default());
    let mut hint = Hint::new();
    if let Some(extension) = extension {
        hint.with_extension(extension);
    }
    let probed = symphonia::default::get_probe()
        .format(&hint, source, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|e| format!("Not a WAV, AIFF or FLAC file ({e})"))?;
    let mut format = probed.format;
    let track = format.tracks().iter().find(|t| t.codec_params.codec != CODEC_TYPE_NULL).ok_or("The file has no audio")?;
    let track_id = track.id;
    let total_frames = track.codec_params.n_frames;
    let sample_rate = track.codec_params.sample_rate.ok_or("The file has no sample rate")?;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| format!("Unsupported audio format ({e})"))?;

    let mut damaged = 0;
    let mut buffer: Option<SampleBuffer<f32>> = None;
    loop {
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(SymphoniaError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SymphoniaError::ResetRequired) => break,
            Err(e) => return Err(e.to_string()),
        };
        if packet.track_id() != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(decoded) => decoded,
            // A damaged packet is skipped, as players do.
            Err(SymphoniaError::DecodeError(_)) => {
                damaged += 1;
                continue;
            }
            Err(e) => return Err(e.to_string()),
        };
        let spec = *decoded.spec();
        let channels = spec.channels.count();
        let buf = match &mut buffer {
            Some(buf) if buf.capacity() >= decoded.capacity() * channels => buf,
            _ => buffer.insert(SampleBuffer::new(decoded.capacity() as u64, spec)),
        };
        buf.copy_interleaved_ref(decoded);
        if each(Chunk { sample_rate, channels, total_frames, samples: buf.samples() }).is_break() {
            break;
        }
    }
    Ok(damaged)
}
