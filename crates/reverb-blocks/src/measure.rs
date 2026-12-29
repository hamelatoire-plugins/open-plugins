//! What the reverbs' tests measure with: test signals, levels, pitch and decay times. For tests only:
//! it allocates, and panics on empty input.

use std::f64::consts::TAU;

/// White noise from -1 to 1.
pub fn noise(samples: usize, seed: u32) -> Vec<f32> {
    let mut state = seed.max(1);
    (0..samples)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as f32 / u32::MAX as f32 * 2.0 - 1.0
        })
        .collect()
}

/// A sine of `level` at its peak, from zero.
pub fn sine(hz: f32, level: f32, sample_rate: f32, seconds: f32) -> Vec<f32> {
    let step = TAU * hz as f64 / sample_rate as f64;
    (0..(seconds * sample_rate) as usize).map(|i| level * (step * i as f64).sin() as f32).collect()
}

/// The amplitude of the sine at `hz` in `x`, through a Hann window.
pub fn level_at(x: &[f32], sample_rate: f32, hz: f32) -> f32 {
    let (step, n) = (TAU * hz as f64 / sample_rate as f64, x.len() as f64);
    let (mut re, mut im) = (0.0, 0.0);
    for (i, &x) in x.iter().enumerate() {
        let window = 1.0 - (TAU * i as f64 / n).cos();
        let (sin, cos) = (step * i as f64).sin_cos();
        re += x as f64 * window * cos;
        im += x as f64 * window * sin;
    }
    (2.0 * re.hypot(im) / n) as f32
}

/// The loudest frequency within a semitone of `near`, to a quarter of a hertz.
pub fn peak_hz(x: &[f32], sample_rate: f32, near: f32) -> f32 {
    let loudest = |x: &[f32], centre: f32, reach: f32, step: f32| {
        let steps = (reach / step).ceil() as i32;
        let at = |k: i32| centre + k as f32 * step;
        (-steps..=steps).map(|k| (at(k), level_at(x, sample_rate, at(k)))).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0
    };
    // A quarter of a second tells pitches 4 Hz apart, so no peak falls between the steps.
    let coarse = loudest(&x[x.len() - (sample_rate / 4.0) as usize..], near, 0.06 * near, 3.0);
    loudest(x, coarse, 4.0, 0.25)
}

/// The time a decaying tail takes to fall by 60 dB, from the line that best fits its backward
/// energy sum (Schroeder's method) between `from` and `to` dB below its start.
pub fn rt60(tail: &[f32], sample_rate: f32, from: f32, to: f32) -> f32 {
    let mut left = 0.0f64;
    let mut sums: Vec<f64> = tail.iter().rev().map(|&x| (left += (x as f64).powi(2), left).1).collect();
    sums.reverse();
    let start = sums[0];
    let points: Vec<(f64, f64)> = sums
        .iter()
        .enumerate()
        .step_by(64)
        .map(|(i, s)| (i as f64 / sample_rate as f64, 10.0 * (s / start).log10()))
        .filter(|(_, db)| (-(to as f64)..=-(from as f64)).contains(db))
        .collect();
    let n = points.len() as f64;
    let (mt, md) = (points.iter().map(|p| p.0).sum::<f64>() / n, points.iter().map(|p| p.1).sum::<f64>() / n);
    let slope = points.iter().map(|p| (p.0 - mt) * (p.1 - md)).sum::<f64>() / points.iter().map(|p| (p.0 - mt).powi(2)).sum::<f64>();
    (-60.0 / slope) as f32
}

/// The RMS level in dB.
pub fn rms_db(x: &[f32]) -> f32 {
    (10.0 * (x.iter().map(|&x| (x as f64).powi(2)).sum::<f64>() / x.len() as f64 + 1e-30).log10()) as f32
}
