//! The stretch fit (Open Bass Pedalboard ADR 0049, option S): the fundamental of a stiff string, read from the
//! stretched partials, so the cents readout isn't pulled sharp by the string's stiffness. The
//! fast reading still comes from [`Analyzer`][crate::Analyzer] or [`PitchDetector`][crate::PitchDetector].
//!
//! The fit listens at about 12 kHz, whatever the sample rate: every few samples are averaged into
//! one. The partials it reads are low, and at the full rate the FFT took up to a third of a small
//! buffer's time, all in one buffer.
//!
//! It takes the last 0.4 s, Hann-windowed and zero-padded to four times its length, finds
//! each partial near `k * guess`, refines it by parabolic interpolation and fits
//! `(f_k / k)^2 = f0^2 (1 + B k^2)` by least squares. The intercept is `f0^2`. All buffers are
//! made in [`StretchFit::new`]: [`StretchFit::push`] and [`StretchFit::estimate`] allocate
//! nothing, so the estimate can run on the audio thread.

use realfft::num_complex::Complex32;
use realfft::{RealFftPlanner, RealToComplex};
use std::f32::consts::TAU;
use std::sync::Arc;

/// The window the fit reads, in seconds.
pub const WINDOW_SECONDS: f32 = 0.4;
/// The rate the fit listens at, at least, in Hz. Its eighth partial fits under half of it up to 750 Hz.
const RATE: f32 = 12_000.0;
/// The spectrum is this many times the window, so each partial is placed to a fraction of a bin.
const PAD: usize = 4;
/// Partials: the fit uses up to this many harmonics.
const MAX_PARTIALS: usize = 8;
/// A partial weaker than this share of the strongest one is not used.
const MIN_PARTIAL: f32 = 0.02;

/// The fit and the window it reads. Its buffers are made in [`new()`][Self::new()].
pub struct StretchFit {
    /// How many samples are averaged into one, and the sum so far.
    factor: usize,
    sum: f32,
    summed: usize,
    window: usize,
    /// The last `window` averages, as a circular buffer; `pos` is the oldest.
    ring: Vec<f32>,
    pos: usize,
    /// How many averages have come in since the last reset, up to `window`.
    filled: usize,
    hann: Vec<f32>,
    /// The rate of the averages, in Hz.
    rate: f32,
    fft: Arc<dyn RealToComplex<f32>>,
    input: Vec<f32>,
    spectrum: Vec<Complex32>,
    scratch: Vec<Complex32>,
}

impl StretchFit {
    /// A fit with an empty window, for samples at `sample_rate` Hz.
    pub fn new(sample_rate: f32) -> Self {
        let factor = (sample_rate / RATE).floor().max(1.0) as usize;
        let rate = sample_rate / factor as f32;
        let window = (WINDOW_SECONDS * rate).round() as usize;
        let mut planner = RealFftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(window * PAD);
        let input = fft.make_input_vec();
        let spectrum = fft.make_output_vec();
        let scratch = fft.make_scratch_vec();
        let hann = (0..window).map(|i| 0.5 - 0.5 * (TAU * i as f32 / window as f32).cos()).collect();
        Self { factor, sum: 0.0, summed: 0, window, ring: vec![0.0; window], pos: 0, filled: 0, hann, rate, fft, input, spectrum, scratch }
    }

    /// Forgets the window, so the next estimate waits for a full window of new input.
    pub fn reset(&mut self) {
        (self.sum, self.summed) = (0.0, 0);
        self.ring.fill(0.0);
        self.pos = 0;
        self.filled = 0;
    }

    /// Adds one mono sample.
    pub fn push(&mut self, sample: f32) {
        self.sum += sample;
        self.summed += 1;
        if self.summed < self.factor {
            return;
        }
        self.ring[self.pos] = self.sum / self.factor as f32;
        (self.sum, self.summed) = (0.0, 0);
        self.pos = (self.pos + 1) % self.window;
        self.filled = (self.filled + 1).min(self.window);
    }

    /// The fundamental in Hz, from the last window, or `None` when the window isn't full or
    /// the partials don't fit. `guess` is the fast tracker's reading, which places the partials.
    pub fn estimate(&mut self, guess: f32) -> Option<f32> {
        if self.filled < self.window || guess.is_nan() || guess <= 0.0 {
            return None;
        }
        // The oldest sample is at `pos`, so the window runs from `pos` round to `pos` again.
        let (newer, older) = self.ring.split_at(self.pos);
        for (i, s) in older.iter().chain(newer.iter()).enumerate() {
            self.input[i] = s * self.hann[i];
        }
        // The rest of the input is the zero padding. `process_with_scratch` may write to it.
        self.input[self.window..].fill(0.0);
        self.fft.process_with_scratch(&mut self.input, &mut self.spectrum, &mut self.scratch).ok()?;

        let bin_hz = self.rate / (self.window * PAD) as f32;
        let mags = &self.spectrum;
        let peak = mags.iter().skip(1).fold(0.0f32, |m, c| m.max(c.norm()));
        let mut pts = [(0.0f32, 0.0f32); MAX_PARTIALS];
        let mut count = 0;
        for k in 1..=MAX_PARTIALS {
            let kf = k as f32;
            let lo = ((kf * guess * 0.97) / bin_hz).floor() as usize;
            let hi = ((kf * guess * 1.03) / bin_hz).ceil() as usize;
            if lo < 1 || hi + 1 >= mags.len() {
                break;
            }
            let mut best = lo;
            for b in lo..=hi {
                if mags[b].norm() > mags[best].norm() {
                    best = b;
                }
            }
            if mags[best].norm() < MIN_PARTIAL * peak {
                continue;
            }
            let (a, b, c) = (mags[best - 1].norm(), mags[best].norm(), mags[best + 1].norm());
            let denom = a - 2.0 * b + c;
            let shift = if denom.abs() < 1e-12 { 0.0 } else { 0.5 * (a - c) / denom };
            let f = (best as f32 + shift) * bin_hz;
            pts[count] = (kf * kf, (f / kf) * (f / kf));
            count += 1;
        }
        let pts = &pts[..count];
        if pts.len() < 2 {
            return None;
        }
        // Least squares of y on x: the intercept is f0^2.
        let m = pts.len() as f32;
        let sx: f32 = pts.iter().map(|p| p.0).sum();
        let sy: f32 = pts.iter().map(|p| p.1).sum();
        let sxx: f32 = pts.iter().map(|p| p.0 * p.0).sum();
        let sxy: f32 = pts.iter().map(|p| p.0 * p.1).sum();
        let denom = m * sxx - sx * sx;
        if denom.abs() < 1e-9 {
            return None;
        }
        let slope = (m * sxy - sx * sy) / denom;
        let intercept = (sy - slope * sx) / m;
        (intercept > 0.0).then(|| intercept.sqrt())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    const SR: f32 = 48_000.0;

    /// A bass string with stretched partials (stiffness `b`), harmonics at 1/k with the
    /// fundamental at 0.4, and white noise at `noise` times the signal's RMS (fixed seed).
    fn bass_string(hz: f32, b: f32, noise: f32, seconds: f32) -> Vec<f32> {
        let clean: Vec<f32> = (0..(seconds * SR) as usize)
            .map(|i| {
                let t = i as f32 / SR;
                let mut v = 0.0;
                for k in 1..=8 {
                    let kf = k as f32;
                    let fk = kf * hz * (1.0 + b * kf * kf).sqrt();
                    let level = if k == 1 { 0.4 } else { 1.0 };
                    v += level / kf * (TAU * fk * t).sin();
                }
                0.4 * v / 2.0
            })
            .collect();
        let rms = (clean.iter().map(|s| s * s).sum::<f32>() / clean.len() as f32).sqrt();
        let mut state = 987_654_321u32;
        clean
            .iter()
            .map(|&s| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let u = (state >> 8) as f32 / (1 << 24) as f32 - 0.5;
                s + noise * rms * u * 12f32.sqrt()
            })
            .collect()
    }

    fn cents(a: f32, b: f32) -> f32 {
        1200.0 * (a / b).log2()
    }

    /// Feeds `x` through a fit and estimates at the end, with the window ending at `end`.
    fn fit_at(x: &[f32], end: usize, guess: f32) -> Option<f32> {
        let mut f = StretchFit::new(SR);
        for &s in &x[..end] {
            f.push(s);
        }
        f.estimate(guess)
    }

    #[test]
    fn the_fit_recovers_the_fundamental_of_a_stiff_string() {
        for hz in [30.87f32, 36.71, 41.20, 55.00, 82.41] {
            for b in [0.0f32, 1e-4, 2e-4, 5e-4] {
                let x = bass_string(hz, b, 0.03, 2.5);
                let est = fit_at(&x, (2.5 * SR) as usize, hz).expect("a fit");
                assert!(cents(est, hz).abs() < 0.1, "{hz} Hz, B {b}: {:+.3} cents", cents(est, hz));
            }
        }
    }

    #[test]
    fn the_fit_is_none_until_a_full_window_has_come_in() {
        let x = bass_string(41.2, 2e-4, 0.0, 0.5);
        assert!(fit_at(&x, (0.3 * SR) as usize, 41.2).is_none());
        assert!(fit_at(&x, (0.4 * SR) as usize, 41.2).is_some());
        assert!(fit_at(&x, (0.4 * SR) as usize, 0.0).is_none());
    }

    #[test]
    fn a_quiet_note_with_noise_still_reads_within_half_a_cent() {
        // A quiet note: the same string at a tenth of the level, against the same noise.
        for hz in [30.87f32, 41.20, 82.41] {
            let x: Vec<f32> = bass_string(hz, 2e-4, 0.03, 2.5).iter().map(|s| s * 0.1).collect();
            let est = fit_at(&x, (2.5 * SR) as usize, hz).expect("a fit");
            assert!(cents(est, hz).abs() < 0.5, "{hz} Hz quiet: {:+.3} cents", cents(est, hz));
        }
    }

    /// Sixty partials reach far above what the fit listens to, where averaging folds them back down.
    /// The guess is off by a few cents, as the fast reading is.
    #[test]
    fn a_bright_string_reads_the_same_at_every_sample_rate() {
        for rate in [44_100.0f32, 48_000.0, 96_000.0, 192_000.0] {
            for hz in [30.87f32, 41.20, 82.41, 196.0, 329.63, 659.26, 1174.66] {
                let b = 1e-4f32;
                let partials: Vec<(f64, f32)> = (1..=60)
                    .map(|k| k as f32)
                    .map(|k| ((k * hz * (1.0 + b * k * k).sqrt()) as f64, k.powf(-0.3)))
                    .filter(|&(f, _)| f < 0.49 * rate as f64)
                    .collect();
                let mut fit = StretchFit::new(rate);
                for i in 0..(0.45 * rate) as usize {
                    let t = i as f64 / rate as f64;
                    let sample = partials
                        .iter()
                        .zip(0..)
                        .map(|(&(f, level), j)| level * (TAU * (f * t + 0.37 * (j * j) as f64).fract() as f32).sin())
                        .sum();
                    fit.push(sample);
                }
                let est = fit.estimate(hz * 1.002).expect("a fit");
                assert!(cents(est, hz).abs() < 0.1, "{hz} Hz at {rate}: {:+.3} cents", cents(est, hz));
            }
        }
    }

    #[test]
    fn the_fit_costs_no_more_at_a_higher_sample_rate() {
        for rate in [44_100.0, 48_000.0, 88_200.0, 96_000.0, 176_400.0, 192_000.0] {
            let points = StretchFit::new(rate).input.len();
            assert!(points <= (1.25 * RATE * WINDOW_SECONDS) as usize * PAD, "{points} points at {rate} Hz");
        }
    }

    #[cfg(debug_assertions)]
    #[test]
    fn the_fit_never_allocates() {
        let x = bass_string(41.2, 2e-4, 0.03, 0.4);
        let mut fit = StretchFit::new(SR);
        nice_assert_no_alloc::assert_no_alloc(|| {
            x.iter().for_each(|&s| fit.push(s));
            assert!(fit.estimate(41.2).is_some());
            fit.reset();
        });
    }

    /// Run with `cargo test --release -p pitch-detect --lib stretch_fit_release_timing -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn stretch_fit_release_timing() {
        let x = bass_string(41.2, 2e-4, 0.03, 0.4);
        let mut f = StretchFit::new(SR);
        for &s in &x {
            f.push(s);
        }
        let n = 200;
        let t = Instant::now();
        for _ in 0..n {
            std::hint::black_box(f.estimate(std::hint::black_box(41.2)));
        }
        println!("stretch fit: {:.0} us per estimate", t.elapsed().as_secs_f32() * 1e6 / n as f32);
    }
}
