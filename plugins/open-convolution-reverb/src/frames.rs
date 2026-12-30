//! Changes the spectrum of a sound over time, in short overlapping frames, for Damping and the
//! built-in rooms (ADR 0013 and ADR 0014). Off the audio thread.

use realfft::RealFftPlanner;
use std::f32::consts::PI;

/// How many frames overlap at each sample.
const OVERLAP: usize = 4;

/// `x` with each frame of `size` samples (a power of two) turned by a gain for each frequency.
/// `gains` is given the time of the frame's middle, in seconds, which is before 0 at first, and fills in
/// a gain for each bin, from 0 Hz to half the sample rate.
pub fn shape(x: &[f32], sample_rate: f32, size: usize, mut gains: impl FnMut(f32, &mut [f32])) -> Vec<f32> {
    let hop = size / OVERLAP;
    let mut planner = RealFftPlanner::<f32>::new();
    let (fft, ifft) = (planner.plan_fft_forward(size), planner.plan_fft_inverse(size));
    let window: Vec<f32> = (0..size).map(|i| 0.5 - 0.5 * (2.0 * PI * i as f32 / size as f32).cos()).collect();
    // The windows are applied before and after, and their squares add up to 3/8 of the overlap.
    let scale = 1.0 / (0.375 * OVERLAP as f32 * size as f32);
    let mut frame = fft.make_input_vec();
    let mut spectrum = fft.make_output_vec();
    let mut gain = vec![1.0; spectrum.len()];
    let mut out = vec![0.0; x.len()];
    // The first frame ends one hop in, so every sample is in as many frames.
    for end in (hop..x.len() + size).step_by(hop) {
        let from = end.saturating_sub(size);
        let to = end.min(x.len());
        if from >= to {
            break;
        }
        let at = from + size - end;
        frame.fill(0.0);
        for ((f, x), w) in frame[at..].iter_mut().zip(&x[from..to]).zip(&window[at..]) {
            *f = x * w;
        }
        let _ = fft.process(&mut frame, &mut spectrum);
        gains((end as f32 - size as f32 / 2.0) / sample_rate, &mut gain);
        for (s, g) in spectrum.iter_mut().zip(&gain) {
            *s *= g * scale;
        }
        let _ = ifft.process(&mut spectrum, &mut frame);
        for ((o, f), w) in out[from..to].iter_mut().zip(&frame[at..]).zip(&window[at..]) {
            *o += f * w;
        }
    }
    out
}

/// The frequency of each bin of a frame of `size` samples, in Hz.
pub fn frequencies(sample_rate: f32, size: usize) -> impl Iterator<Item = f32> {
    (0..=size / 2).map(move |bin| bin as f32 * sample_rate / size as f32)
}
