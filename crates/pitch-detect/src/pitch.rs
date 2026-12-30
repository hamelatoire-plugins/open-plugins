//! Pitch detection with the McLeod Pitch Method (MPM).
//!
//! MPM computes the normalized square difference function (NSDF) of a frame and picks the first
//! strong peak. Unlike FFT peak-picking it finds the fundamental even when a harmonic is louder,
//! which is common on bass. The autocorrelation inside the NSDF is computed with an FFT, so a
//! frame of a few thousand samples costs well under a millisecond.
//!
//! Every buffer is allocated up front, so [`PitchDetector::detect`] is safe to call on the audio
//! thread.

use realfft::num_complex::Complex;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use std::sync::Arc;

/// The lowest pitch looked for: below a 5-string bass's low B (30.87 Hz).
pub const MIN_FREQ: f32 = 25.0;
/// The highest pitch looked for: above a guitar's 24th fret on the high E string (1318.5 Hz).
pub const MAX_FREQ: f32 = 1500.0;

/// How close a peak must be to the highest peak to be chosen. The first peak above this share
/// wins, which avoids picking a multiple of the period (an octave too low).
const PEAK_THRESHOLD: f32 = 0.9;
/// How many periods of the lowest note a frame holds. MPM needs a little over two.
const PERIODS_PER_FRAME: f32 = 2.5;
/// The FFT's length is a multiple of this. Lengths with many factors of two are the quickest, and of
/// the steps from 2 to 256 this one was the quickest overall for the plugins' lowest notes, at
/// 44.1 to 192 kHz.
const FFT_STEP: usize = 128;
/// The octave guard takes the octave below when the wave repeats this much better, as a share of its
/// energy, after two periods than after one. A fundamental at 15% of the second harmonic passes it,
/// and a string an octave below, still ringing 20 dB down, doesn't.
const GUARD_LIFT: f32 = 0.03;

/// A detected pitch.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pitch {
    /// The fundamental frequency in Hz.
    pub freq: f32,
    /// How periodic the frame is, from 0 to 1. Clean notes score above 0.9.
    pub clarity: f32,
}

/// The longest lag looked at, in samples: one period of the lowest note.
fn longest_lag(size: usize, sample_rate: f32, min_freq: f32) -> usize {
    ((sample_rate / min_freq).ceil() as usize).min(size - 2)
}

/// The FFT's length for a frame of `size` samples. The zeros after the frame have to outlast the
/// longest lag, and the one after it that the interpolation reads, or the end of the frame wraps
/// round onto its start. Past that, it's the next multiple of [`FFT_STEP`] with no prime factor over
/// 5: an FFT whose length has a large one takes several times as long.
fn fft_length(size: usize, longest_lag: usize) -> usize {
    let mut length = (size + longest_lag + 1).next_multiple_of(FFT_STEP);
    while !is_fast(length) {
        length += FFT_STEP;
    }
    length
}

/// Whether 2, 3 and 5 are the only prime factors of `length`.
fn is_fast(mut length: usize) -> bool {
    for factor in [2, 3, 5] {
        while length.is_multiple_of(factor) {
            length /= factor;
        }
    }
    length == 1
}

/// Finds the pitch of a frame of samples. Its buffers are made in [`new()`][Self::new()].
pub struct PitchDetector {
    size: usize,
    sample_rate: f32,
    min_freq: f32,
    fft: Arc<dyn RealToComplex<f32>>,
    ifft: Arc<dyn ComplexToReal<f32>>,
    centered: Vec<f32>,
    time: Vec<f32>,
    spectrum: Vec<Complex<f32>>,
    fft_scratch: Vec<Complex<f32>>,
    ifft_scratch: Vec<Complex<f32>>,
    nsdf: Vec<f32>,
}

impl PitchDetector {
    /// Creates a detector for frames of `size` samples, down to [`MIN_FREQ`].
    pub fn new(size: usize, sample_rate: f32) -> Self {
        Self::with_lowest(size, sample_rate, MIN_FREQ)
    }

    /// Creates a detector for notes down to `min_freq`, in Hz, with the shortest frame that holds
    /// them, 2.5 periods. A higher lowest note answers sooner.
    pub fn down_to(min_freq: f32, sample_rate: f32) -> Self {
        let size = ((sample_rate / min_freq) * PERIODS_PER_FRAME).ceil().max(256.0) as usize;
        Self::with_lowest(size, sample_rate, min_freq)
    }

    fn with_lowest(size: usize, sample_rate: f32, min_freq: f32) -> Self {
        let mut planner = RealFftPlanner::<f32>::new();
        let length = fft_length(size, longest_lag(size, sample_rate, min_freq));
        let fft = planner.plan_fft_forward(length);
        let ifft = planner.plan_fft_inverse(length);
        let fft_scratch = fft.make_scratch_vec();
        let ifft_scratch = ifft.make_scratch_vec();
        Self {
            size,
            sample_rate,
            min_freq,
            time: fft.make_input_vec(),
            spectrum: fft.make_output_vec(),
            fft,
            ifft,
            centered: vec![0.0; size],
            fft_scratch,
            ifft_scratch,
            nsdf: vec![0.0; size],
        }
    }

    /// A frame size that holds at least 2.5 periods of [`MIN_FREQ`] at this sample rate.
    pub fn frame_size_for(sample_rate: f32) -> usize {
        ((sample_rate / MIN_FREQ) * PERIODS_PER_FRAME).ceil().max(1024.0) as usize
    }

    /// The frame size, in samples.
    pub fn size(&self) -> usize {
        self.size
    }

    /// Finds the pitch of `frame`, which must hold exactly [`size()`][Self::size()] samples.
    pub fn detect(&mut self, frame: &[f32]) -> Option<Pitch> {
        self.find(frame, false).map(|(pitch, _)| pitch)
    }

    /// Like [`detect()`][Self::detect()], with a guard against reading a weak low note an octave high.
    ///
    /// A low string's fundamental can be far weaker than its second harmonic. The wave then nearly
    /// repeats after half its period, and MPM settles for that. The guard looks an octave below, and
    /// takes it when the wave repeats clearly better there. It only answers within an octave of the
    /// lowest note, where strings do this. A note an octave above a string that's still ringing,
    /// within about 14 dB, is read as that string.
    ///
    /// Also returns whether the guard moved the pitch down. A frame that's part silence, as after a
    /// pluck, hides the octave below: until it's full, don't trust an unmoved pitch that
    /// [`guards()`][Self::guards()] covers.
    pub fn detect_guarded(&mut self, frame: &[f32]) -> Option<(Pitch, bool)> {
        self.find(frame, true)
    }

    /// Whether the guard checks the octave below a reading of `freq` Hz.
    pub fn guards(&self, freq: f32) -> bool {
        (2.0 * self.min_freq..=4.0 * self.min_freq).contains(&freq)
    }

    fn find(&mut self, frame: &[f32], guard: bool) -> Option<(Pitch, bool)> {
        assert_eq!(frame.len(), self.size);
        let n = self.size;

        let mean = frame.iter().sum::<f32>() / n as f32;
        for (c, &x) in self.centered.iter_mut().zip(frame) {
            *c = x - mean;
        }

        // Autocorrelation r(tau) via the power spectrum.
        self.time[..n].copy_from_slice(&self.centered);
        self.time[n..].fill(0.0);
        self.fft.process_with_scratch(&mut self.time, &mut self.spectrum, &mut self.fft_scratch).ok()?;
        for bin in self.spectrum.iter_mut() {
            *bin = Complex::new(bin.norm_sqr(), 0.0);
        }
        self.ifft.process_with_scratch(&mut self.spectrum, &mut self.time, &mut self.ifft_scratch).ok()?;
        // `time` now holds r(tau) scaled by the FFT length; the scale cancels below.

        let min_tau = (self.sample_rate / MAX_FREQ).floor().max(1.0) as usize;
        let max_tau = longest_lag(n, self.sample_rate, self.min_freq);

        // NSDF: n(tau) = 2 r(tau) / m(tau), where m(tau) is the energy of both overlapping parts.
        let mut m = 2.0 * self.centered.iter().map(|x| x * x).sum::<f32>();
        if m <= f32::EPSILON {
            return None;
        }
        // realfft doesn't normalize, so the round trip scales r by the FFT length.
        let r_scale = 1.0 / self.time.len() as f32;
        for tau in 0..=max_tau + 1 {
            if tau > 0 {
                let a = self.centered[tau - 1];
                let b = self.centered[n - tau];
                m -= a * a + b * b;
            }
            self.nsdf[tau] = if m > 0.0 { 2.0 * self.time[tau] * r_scale / m } else { 0.0 };
        }

        let (mut tau, mut clarity) = self.pick_peak(min_tau, max_tau)?;
        let below = if guard { self.octave_below(tau, clarity, max_tau) } else { None };
        if let Some(below) = below {
            (tau, clarity) = below;
        }
        Some((Pitch { freq: self.sample_rate / tau, clarity: clarity.min(1.0) }, below.is_some()))
    }

    /// Returns the interpolated lag and height of the chosen NSDF peak.
    fn pick_peak(&self, min_tau: usize, max_tau: usize) -> Option<(f32, f32)> {
        let nsdf = &self.nsdf;

        // Skip the lobe around lag 0, which is always the highest.
        let mut tau = 1;
        while tau <= max_tau && nsdf[tau] > 0.0 {
            tau += 1;
        }

        // One key maximum per positive region; at most a few dozen fit in the lag range.
        let mut keys = [(0usize, 0.0f32); 64];
        let mut count = 0;
        let mut best: Option<(usize, f32)> = None;
        while tau <= max_tau {
            let v = nsdf[tau];
            if v > 0.0 {
                if best.is_none_or(|(_, b)| v > b) {
                    best = Some((tau, v));
                }
            } else if let Some(key) = best.take() {
                if count < keys.len() {
                    keys[count] = key;
                    count += 1;
                }
            }
            tau += 1;
        }
        if let Some(key) = best {
            if count < keys.len() {
                keys[count] = key;
                count += 1;
            }
        }

        let keys = &keys[..count];
        let keys_in_range = || keys.iter().filter(|(t, _)| *t >= min_tau);
        let highest = keys_in_range().map(|(_, v)| *v).fold(0.0f32, f32::max);
        if highest <= 0.0 {
            return None;
        }
        let &(t, _) = keys_in_range().find(|(_, v)| *v >= PEAK_THRESHOLD * highest)?;

        Some(self.refine(t))
    }

    /// The octave guard: the peak at twice the lag `tau`, if it's clearly higher than the one there.
    fn octave_below(&self, tau: f32, height: f32, max_tau: usize) -> Option<(f32, f32)> {
        if !self.guards(self.sample_rate / tau) {
            return None;
        }
        let double = 2.0 * tau;
        // Stiff strings and the rounding of `tau` put the peak a little off, never as far as a semitone.
        let reach = (double / 24.0).ceil() as usize;
        let middle = double.round() as usize;
        let t = (middle - reach..=(middle + reach).min(max_tau)).max_by(|&a, &b| self.nsdf[a].total_cmp(&self.nsdf[b]))?;
        (self.nsdf[t] > height + GUARD_LIFT).then(|| self.refine(t))
    }

    /// The lag and height of the peak at `t`, by parabolic interpolation through its neighbours.
    fn refine(&self, t: usize) -> (f32, f32) {
        let nsdf = &self.nsdf;
        let (a, b, c) = (nsdf[t - 1], nsdf[t], nsdf[t + 1]);
        let denom = a - 2.0 * b + c;
        if denom.abs() < f32::EPSILON {
            return (t as f32, b);
        }
        let shift = 0.5 * (a - c) / denom;
        (t as f32 + shift, b - 0.25 * (a - c) * shift)
    }
}

/// Steadies the detector's output for display: drops unclear or quiet frames and takes the
/// median of recent readings, so one bad frame doesn't make the needle jump.
pub struct PitchTracker {
    recent: [f32; Self::LEN],
    filled: usize,
    next: usize,
    misses: u32,
}

impl PitchTracker {
    const LEN: usize = 5;
    /// Readings below this clarity are ignored.
    pub const MIN_CLARITY: f32 = 0.8;
    /// Consecutive misses after which the pitch is forgotten.
    const MAX_MISSES: u32 = 4;

    /// A tracker that has heard nothing yet.
    pub fn new() -> Self {
        Self { recent: [0.0; Self::LEN], filled: 0, next: 0, misses: 0 }
    }

    /// Forgets every reading.
    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// Feeds one reading and returns the current pitch in Hz, or `None` when there's no note.
    pub fn update(&mut self, reading: Option<Pitch>) -> Option<f32> {
        match reading {
            Some(p) if p.clarity >= Self::MIN_CLARITY => {
                // A new note (more than a semitone away from the median) restarts the window, so
                // the display follows a string change at once.
                if let Some(current) = self.median() {
                    if (12.0 * (p.freq / current).log2()).abs() > 1.0 {
                        self.filled = 0;
                        self.next = 0;
                    }
                }
                self.recent[self.next] = p.freq;
                self.next = (self.next + 1) % Self::LEN;
                self.filled = (self.filled + 1).min(Self::LEN);
                self.misses = 0;
            }
            _ => {
                self.misses += 1;
                if self.misses >= Self::MAX_MISSES {
                    self.filled = 0;
                    self.next = 0;
                }
            }
        }
        self.median()
    }

    fn median(&self) -> Option<f32> {
        if self.filled == 0 {
            return None;
        }
        let mut sorted = [0.0f32; Self::LEN];
        let values = &mut sorted[..self.filled];
        if self.filled == Self::LEN {
            values.copy_from_slice(&self.recent);
        } else {
            // While filling, the readings sit just before `next`.
            for (i, v) in values.iter_mut().enumerate() {
                *v = self.recent[(self.next + Self::LEN - self.filled + i) % Self::LEN];
            }
        }
        values.sort_by(|a, b| a.total_cmp(b));
        Some(values[values.len() / 2])
    }
}

impl Default for PitchTracker {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    fn cents(a: f32, b: f32) -> f32 {
        1200.0 * (a / b).log2()
    }

    /// A tone made of `(harmonic, amplitude)` partials.
    fn tone(freq: f32, sample_rate: f32, size: usize, partials: &[(f32, f32)]) -> Vec<f32> {
        (0..size)
            .map(|i| {
                let t = i as f32 / sample_rate;
                partials.iter().map(|&(h, a)| a * (TAU * freq * h * t + h).sin()).sum()
            })
            .collect()
    }

    fn detect(freq: f32, sample_rate: f32, partials: &[(f32, f32)]) -> Pitch {
        let size = PitchDetector::frame_size_for(sample_rate);
        let mut detector = PitchDetector::new(size, sample_rate);
        detector.detect(&tone(freq, sample_rate, size, partials)).unwrap_or_else(|| panic!("no pitch found for {freq} Hz"))
    }

    // Open strings of a 5-string bass and a guitar, plus A4 and a high fret.
    const FREQS: [f32; 10] = [30.87, 41.20, 55.00, 73.42, 82.41, 110.0, 146.83, 246.94, 440.0, 1046.5];

    #[test]
    fn finds_pure_tones_within_a_cent() {
        for sample_rate in [44_100.0, 48_000.0, 96_000.0] {
            for freq in FREQS {
                let p = detect(freq, sample_rate, &[(1.0, 0.5)]);
                assert!(cents(p.freq, freq).abs() < 1.0, "{freq} Hz at {sample_rate}: got {} Hz", p.freq);
                assert!(p.clarity > 0.95);
            }
        }
    }

    #[test]
    fn finds_the_fundamental_when_a_harmonic_is_louder() {
        // Like a bass string picked near the bridge: a weak fundamental and strong overtones.
        let partials = [(1.0, 0.25), (2.0, 1.0), (3.0, 0.6), (4.0, 0.3)];
        for freq in FREQS {
            let p = detect(freq, 48_000.0, &partials);
            assert!(cents(p.freq, freq).abs() < 2.0, "{freq} Hz: got {} Hz", p.freq);
        }
    }

    #[test]
    fn finds_a_detuned_string() {
        let freq = 82.41 * 2f32.powf(13.0 / 1200.0); // E2, 13 cents sharp
        let p = detect(freq, 48_000.0, &[(1.0, 0.6), (2.0, 0.4)]);
        assert!(cents(p.freq, freq).abs() < 1.0);
    }

    #[test]
    fn finds_nothing_in_silence() {
        let mut detector = PitchDetector::new(4096, 48_000.0);
        assert_eq!(detector.detect(&[0.0; 4096]), None);
    }

    #[test]
    fn noise_is_unclear() {
        let mut detector = PitchDetector::new(4096, 48_000.0);
        // A simple LCG, so the test needs no extra dependency.
        let mut state = 12345u32;
        let noise: Vec<f32> = (0..4096)
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (state >> 8) as f32 / (1 << 24) as f32 - 0.5
            })
            .collect();
        let clarity = detector.detect(&noise).map_or(0.0, |p| p.clarity);
        assert!(clarity < PitchTracker::MIN_CLARITY, "clarity {clarity}");
    }

    #[test]
    fn the_fft_is_a_fast_length_that_holds_the_frame_and_the_longest_lag() {
        for sample_rate in [44_100.0, 48_000.0, 88_200.0, 96_000.0, 192_000.0] {
            for min_freq in [MIN_FREQ, 29.0, 35.0, 58.0, 70.0] {
                let detector = PitchDetector::down_to(min_freq, sample_rate);
                let (length, needed) = (detector.time.len(), detector.size() + longest_lag(detector.size(), sample_rate, min_freq) + 1);
                assert!(is_fast(length) && length.is_multiple_of(FFT_STEP), "{length} for {min_freq} Hz at {sample_rate}");
                assert!((needed..needed + needed / 5).contains(&length), "{length} for {needed}, {min_freq} Hz at {sample_rate}");
            }
        }
    }

    #[test]
    fn the_fft_gives_every_lag_as_a_direct_sum_does() {
        for min_freq in [29.0, 35.0, 58.0, 70.0] {
            let mut detector = PitchDetector::down_to(min_freq, 48_000.0);
            let n = detector.size();
            // Loudest at both ends, where a wrap round would show.
            let mut frame = tone(1.3 * min_freq, 48_000.0, n, &[(1.0, 0.4), (2.0, 0.3), (5.0, 0.2)]);
            for (i, x) in frame.iter_mut().enumerate() {
                *x *= 1.0 + 4.0 * (2.0 * i as f32 / n as f32 - 1.0).powi(2);
            }
            detector.detect(&frame);
            let mean = frame.iter().map(|&x| x as f64).sum::<f64>() / n as f64;
            for tau in 0..=longest_lag(n, 48_000.0, min_freq) + 1 {
                let (mut r, mut m) = (0.0, 0.0);
                for (a, b) in frame.iter().zip(&frame[tau..]) {
                    let (a, b) = (*a as f64 - mean, *b as f64 - mean);
                    r += a * b;
                    m += a * a + b * b;
                }
                let error = (detector.nsdf[tau] as f64 - 2.0 * r / m).abs();
                assert!(error < 1e-4, "lag {tau} from {min_freq} Hz: off by {error}");
            }
        }
    }

    #[test]
    fn a_higher_lowest_note_has_a_shorter_frame() {
        let mut detector = PitchDetector::down_to(70.0, 48_000.0);
        let size = detector.size();
        assert!(size < 2_000, "frame of {size} samples");
        for freq in [73.42, 82.41, 196.0, 329.63, 1046.5] {
            let p = detector.detect(&tone(freq, 48_000.0, size, &[(1.0, 0.6), (2.0, 0.4)])).expect("a pitch");
            assert!(cents(p.freq, freq).abs() < 2.0, "{freq} Hz: got {} Hz", p.freq);
        }
    }

    #[test]
    fn the_guard_reads_a_weak_fundamental_at_its_own_octave() {
        // The fundamental and the odd harmonics are far under the second harmonic.
        let mut detector = PitchDetector::down_to(29.0, 48_000.0);
        let size = detector.size();
        for freq in [30.87, 41.2, 55.0] {
            let frame = tone(freq, 48_000.0, size, &[(1.0, 0.15), (2.0, 1.0), (3.0, 0.05), (4.0, 0.4)]);
            let plain = detector.detect(&frame).expect("a pitch");
            assert!(cents(plain.freq, 2.0 * freq).abs() < 20.0, "{freq} Hz without the guard: {} Hz", plain.freq);
            let (guarded, moved) = detector.detect_guarded(&frame).expect("a pitch");
            assert!(moved);
            assert!(cents(guarded.freq, freq).abs() < 10.0, "{freq} Hz with the guard: {} Hz", guarded.freq);
        }
    }

    #[test]
    fn the_guard_leaves_other_notes_alone() {
        let mut detector = PitchDetector::down_to(29.0, 48_000.0);
        let size = detector.size();
        for freq in [30.87, 61.74, 82.41, 110.0, 440.0] {
            // The last partial is a string an octave below, still ringing 20 dB down.
            let frame = tone(freq, 48_000.0, size, &[(1.0, 1.0), (2.0, 0.5), (3.0, 0.3), (0.5, 0.1)]);
            let plain = detector.detect(&frame).map(|pitch| (pitch, false));
            assert_eq!(detector.detect_guarded(&frame), plain, "{freq} Hz");
        }
    }

    #[test]
    fn tracker_ignores_one_bad_reading() {
        let mut tracker = PitchTracker::new();
        let good = Some(Pitch { freq: 110.0, clarity: 0.95 });
        for _ in 0..4 {
            tracker.update(good);
        }
        let glitch = Some(Pitch { freq: 111.0, clarity: 0.95 });
        tracker.update(glitch);
        assert_eq!(tracker.update(good), Some(110.0));
    }

    #[test]
    fn tracker_follows_a_new_note_at_once() {
        let mut tracker = PitchTracker::new();
        for _ in 0..5 {
            tracker.update(Some(Pitch { freq: 110.0, clarity: 0.95 }));
        }
        let next = tracker.update(Some(Pitch { freq: 146.8, clarity: 0.95 }));
        assert_eq!(next, Some(146.8));
    }

    #[test]
    fn tracker_forgets_the_note_after_silence() {
        let mut tracker = PitchTracker::new();
        tracker.update(Some(Pitch { freq: 110.0, clarity: 0.95 }));
        for _ in 0..3 {
            assert_eq!(tracker.update(None), Some(110.0));
        }
        assert_eq!(tracker.update(None), None);
    }
}
