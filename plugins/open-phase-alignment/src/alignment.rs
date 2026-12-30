//! The alignment maths: a delay line, the all-pass filter that turns the phase of the lows, and the
//! search for the lag and polarity between two signals.
//!
//! Nothing here allocates after `Delay::new` and `Search::new`, so it all runs on the audio thread.
//! The search does the same small share of its work with every sample it's given (ADR 0001).

/// A delay line: the sample written `delay` samples ago comes back out.
pub struct Delay {
    buffer: Vec<f32>,
    write: usize,
}

impl Delay {
    /// A delay line that can hold back up to `max_delay` samples (0 passes straight through).
    pub fn new(max_delay: usize) -> Self {
        Self { buffer: vec![0.0; max_delay + 1], write: 0 }
    }

    pub fn clear(&mut self) {
        self.buffer.fill(0.0);
        self.write = 0;
    }

    /// Pushes the next sample.
    #[inline]
    pub fn push(&mut self, input: f32) {
        self.write = (self.write + 1) % self.buffer.len();
        self.buffer[self.write] = input;
    }

    /// The sample pushed `delay` pushes before the last one. `delay` is clamped to the line's
    /// capacity, so a larger value never reads out of bounds.
    #[inline]
    pub fn read(&self, delay: usize) -> f32 {
        let len = self.buffer.len();
        self.buffer[(self.write + len - delay.min(len - 1)) % len]
    }
}

/// The highest corner an `AllPass` is given, as the tangent bilinear filters use. Without a limit, a
/// turn of 180 degrees would put its pole on the unit circle, where the filter's state never settles.
/// With it, the largest turn at 1 kHz is still 179.6 degrees at 44.1 kHz.
const MAX_CORNER: f64 = 20.0;

/// The `gain` that makes an `AllPass` turn `frequency_hz` ahead by `degrees`, from 0 to 180.
pub fn turn_gain(degrees: f32, frequency_hz: f32, sample_rate: f32) -> f64 {
    let frequency = (std::f64::consts::PI * f64::from(frequency_hz) / f64::from(sample_rate)).tan();
    let corner = (frequency * (f64::from(degrees).clamp(0.0, 180.0).to_radians() / 2.0).tan()).clamp(0.0, MAX_CORNER);
    corner / (1.0 + corner)
}

/// A first-order all-pass filter: the signal less twice its lows. Far above its corner it changes
/// nothing, at the corner it turns the phase 90 degrees ahead, and far below it 180 (ADR 0002).
#[derive(Debug, Clone, Copy, Default)]
pub struct AllPass {
    /// The low-pass filter's memory.
    state: f64,
}

impl AllPass {
    /// Filters one sample, with a `gain` from `turn_gain`. A gain of 0 returns the input itself.
    #[inline]
    pub fn process(&mut self, x: f32, gain: f64) -> f32 {
        if gain == 0.0 {
            self.state = 0.0;
            return x;
        }
        let step = (f64::from(x) - self.state) * gain;
        let low = self.state + step;
        self.state = low + step;
        // Silence decays to nothing, never to denormals.
        if self.state.abs() < 1e-15 {
            self.state = 0.0;
        }
        (f64::from(x) - 2.0 * low) as f32
    }
}

/// How `b` relates to `a`: `b` is `a` delayed by `lag` samples (negative when `b` is earlier),
/// and `correlation` is their normalised correlation at that lag, from -1 to 1. A negative
/// correlation means `b` is polarity-inverted against `a`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Alignment {
    pub lag: isize,
    pub correlation: f32,
}

/// How much sound the search listens to, in seconds: about 40 cycles of a bass's low E.
pub const LISTEN_SECONDS: f32 = 1.0;
/// The weakest correlation, either way, that counts as the same source in both signals.
pub const MIN_CORRELATION: f32 = 0.4;
/// Both signals must average at least this level (-60 dBFS) over the time listened to.
const MIN_RMS: f64 = 1e-3;
/// Listening starts at the first sample above this level (-50 dBFS) in either signal.
const START_LEVEL: f32 = 3.2e-3;
/// A smaller lag wins over a larger one that correlates better by less than this share. The lags of
/// a steady note repeat with its period, and the nearest is the likeliest.
const TIE: f32 = 0.005;

/// Why a second of sound gave no match.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Miss {
    /// One of the signals was too quiet.
    Quiet,
    /// They don't look like the same source. The strongest correlation there was, either way.
    Unlike(f32),
}

/// Finds how `b` lines up with `a`, within a range of lags either way, by correlating them at every
/// lag at once. Each sample adds one product to each lag's sum, so the work is the same for every
/// sample, however long the search listens. A search starts with the first sound, and starts over
/// until it finds a match.
///
/// Rates from 88.2 kHz are averaged down to 44.1 or 48 kHz first. The result is still finer than one
/// of those samples, because the peak is placed between them.
pub struct Search {
    /// The host's samples per sample searched, and the ones averaged so far.
    step: usize,
    taken: usize,
    sum: [f32; 2],
    /// The largest lag either way, in samples searched.
    max_lag: usize,
    /// The last `lags()` samples of `a`, written twice so they can always be read in one piece.
    history: Vec<f32>,
    write: usize,
    /// The last `max_lag` samples of `b`: `b` is compared that late, so `a` is known on both sides.
    b: Delay,
    /// `history`'s samples just before listening started, oldest first.
    before: Vec<f32>,
    /// The sum of products at each lag, from the most negative.
    products: Vec<f32>,
    energy_a: f64,
    energy_b: f64,
    listened: usize,
    window: usize,
    /// Why the last second listened to gave no match, if there was one.
    miss: Option<Miss>,
}

impl Search {
    /// A search for lags up to `max_lag` samples either way.
    pub fn new(max_lag: usize, sample_rate: f32) -> Self {
        let step = ((sample_rate / 44_100.0) as usize).max(1);
        let max_lag = max_lag / step;
        let lags = 2 * max_lag + 1;
        Self {
            step,
            taken: 0,
            sum: [0.0; 2],
            max_lag,
            history: vec![0.0; 2 * lags],
            write: 0,
            b: Delay::new(max_lag),
            before: vec![0.0; lags],
            products: vec![0.0; lags],
            energy_a: 0.0,
            energy_b: 0.0,
            listened: 0,
            window: (LISTEN_SECONDS * sample_rate / step as f32) as usize,
            miss: None,
        }
    }

    /// How much of the second it needs it has listened to, from 0 to 1. 0 while it waits for sound.
    pub fn progress(&self) -> f32 {
        self.listened as f32 / self.window.max(1) as f32
    }

    /// Why the last second it listened to gave no match, or `None` if it hasn't listened to one yet.
    pub fn miss(&self) -> Option<Miss> {
        self.miss
    }

    /// Forgets everything heard, to start from silence.
    pub fn restart(&mut self) {
        self.taken = 0;
        self.sum = [0.0; 2];
        self.history.fill(0.0);
        self.write = 0;
        self.b.clear();
        self.listened = 0;
        self.miss = None;
    }

    /// Takes one sample of each signal, and returns the match once there is one.
    #[inline]
    pub fn process(&mut self, a: f32, b: f32) -> Option<Alignment> {
        self.sum[0] += a;
        self.sum[1] += b;
        self.taken += 1;
        if self.taken < self.step {
            return None;
        }
        let [a, b] = self.sum.map(|x| x / self.step as f32);
        self.taken = 0;
        self.sum = [0.0; 2];
        self.listen(a, b)
    }

    /// Adds one sample searched to every sum, and gives the match at the end of the listening time.
    fn listen(&mut self, a: f32, b: f32) -> Option<Alignment> {
        let lags = self.products.len();
        if self.listened == 0 {
            if a.abs().max(b.abs()) < START_LEVEL {
                self.push(a, b);
                return None;
            }
            self.before.copy_from_slice(&self.history[self.write..self.write + lags]);
            self.products.fill(0.0);
            self.energy_a = 0.0;
            self.energy_b = 0.0;
        }
        self.push(a, b);
        let b = self.b.read(self.max_lag);
        // Oldest first. `b` is `max_lag` samples old, so the oldest `a` is `max_lag` older than it:
        // that's `b` arriving late, the largest lag.
        let recent = &self.history[self.write..self.write + lags];
        for (sum, &a) in self.products.iter_mut().zip(recent) {
            *sum += a * b;
        }
        self.energy_a += f64::from(a) * f64::from(a);
        self.energy_b += f64::from(b) * f64::from(b);
        self.listened += 1;
        if self.listened < self.window {
            return None;
        }
        self.listened = 0;
        self.best()
    }

    #[inline]
    fn push(&mut self, a: f32, b: f32) {
        let lags = self.products.len();
        self.history[self.write] = a;
        self.history[self.write + lags] = a;
        self.write = (self.write + 1) % lags;
        self.b.push(b);
    }

    /// Turns the sums into correlations and picks the best. One pass over the lags.
    fn best(&mut self) -> Option<Alignment> {
        let quiet = MIN_RMS * MIN_RMS * self.window as f64;
        if self.energy_b < quiet || self.energy_a < quiet {
            self.miss = Some(Miss::Quiet);
            return None;
        }
        // Each lag compares `b` with a stretch of `a` that starts and ends one sample earlier than
        // the last, so its energy follows from its neighbour's. `energy_a` is the latest stretch's.
        let recent = &self.history[self.write..self.write + self.products.len()];
        let mut energy_a = self.energy_a;
        for (i, sum) in self.products.iter_mut().enumerate().rev() {
            // A stretch with next to no sound can't be a match, and rounding would inflate it.
            *sum = if energy_a < quiet { 0.0 } else { (f64::from(*sum) / (energy_a * self.energy_b).sqrt()) as f32 };
            energy_a += f64::from(self.before[i]).powi(2) - f64::from(recent[i]).powi(2);
        }

        let size = |i: usize| self.products[i].abs();
        let peak = (0..self.products.len()).map(size).fold(0.0, f32::max);
        if peak < MIN_CORRELATION {
            self.miss = Some(Miss::Unlike(peak));
            return None;
        }
        let is_peak = |i: usize| {
            size(i) >= peak * (1.0 - TIE) && (i == 0 || size(i) >= size(i - 1)) && (i + 1 == self.products.len() || size(i) >= size(i + 1))
        };
        let best = (0..self.products.len()).filter(|&i| is_peak(i)).min_by_key(|&i| i.abs_diff(self.max_lag))?;
        // The top of the parabola through the peak and its neighbours.
        let between = if best == 0 || best + 1 == self.products.len() {
            0.0
        } else {
            let (left, right) = (size(best - 1), size(best + 1));
            let bend = left - 2.0 * size(best) + right;
            if bend < 0.0 {
                0.5 * (left - right) / bend
            } else {
                0.0
            }
        };
        let lag = (self.max_lag as f32 - best as f32 - between) * self.step as f32;
        Some(Alignment { lag: lag.round() as isize, correlation: self.products[best] })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deterministic white noise, so the tests need no random-number crate.
    fn noise(len: usize, mut seed: u32) -> Vec<f32> {
        (0..len)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 8) as f32 / (1u32 << 23) as f32 - 1.0
            })
            .collect()
    }

    fn delayed(line: &mut Delay, x: f32, delay: usize) -> f32 {
        line.push(x);
        line.read(delay)
    }

    #[test]
    fn delay_returns_the_sample_from_that_many_samples_ago() {
        let mut d = Delay::new(8);
        let input: Vec<f32> = (1..=10).map(|i| i as f32).collect();
        let out: Vec<f32> = input.iter().map(|&x| delayed(&mut d, x, 3)).collect();
        assert_eq!(&out[..3], &[0.0, 0.0, 0.0]);
        assert_eq!(&out[3..], &input[..7]);
    }

    #[test]
    fn zero_delay_passes_straight_through() {
        let mut d = Delay::new(4);
        for x in [0.5, -0.25, 1.0] {
            assert_eq!(delayed(&mut d, x, 0), x);
        }
    }

    #[test]
    fn delay_beyond_capacity_is_clamped_not_out_of_bounds() {
        let mut d = Delay::new(2);
        let _ = delayed(&mut d, 1.0, 100);
        assert!(delayed(&mut d, 0.0, 100).is_finite());
    }

    /// The gain in dB and the turn in degrees, from -180 to 180, of an `AllPass` at `frequency_hz`,
    /// measured on a sine once the filter has settled.
    fn measure(gain: f64, frequency_hz: f32, sample_rate: f32) -> (f64, f64) {
        let mut filter = AllPass::default();
        let step = std::f64::consts::TAU * f64::from(frequency_hz) / f64::from(sample_rate);
        let settle = sample_rate as usize;
        // Whole cycles, so the sine's own ripple averages out.
        let cycles = (f64::from(frequency_hz) / 4.0).ceil();
        let len = (cycles * f64::from(sample_rate) / f64::from(frequency_hz)).round() as usize;
        let (mut re, mut im) = (0.0, 0.0);
        for i in 0..settle + len {
            let (sin, cos) = (step * i as f64).sin_cos();
            let y = f64::from(filter.process((0.5 * sin) as f32, gain));
            if i >= settle {
                re += y * sin;
                im += y * cos;
            }
        }
        (20.0 * (re.hypot(im) * 4.0 / len as f64).log10(), im.atan2(re).to_degrees())
    }

    const RATES: [f32; 5] = [44_100.0, 48_000.0, 88_200.0, 96_000.0, 192_000.0];

    #[test]
    fn the_phase_turns_by_the_angle_asked_for_at_the_chosen_frequency() {
        for sample_rate in RATES {
            for frequency in [20.0, 80.0, 300.0, 1_000.0] {
                for degrees in [1.0, 45.0, 90.0, 135.0, 175.0] {
                    let (_, turned) = measure(turn_gain(degrees, frequency, sample_rate), frequency, sample_rate);
                    assert!((turned - f64::from(degrees)).abs() < 0.1, "{turned} for {degrees} at {frequency} Hz, {sample_rate} Hz");
                }
            }
        }
    }

    /// Below the chosen frequency it turns further, and above it less, as `atan` says.
    #[test]
    fn the_turn_fades_out_above_the_chosen_frequency() {
        for sample_rate in RATES {
            let gain = turn_gain(90.0, 100.0, sample_rate);
            for (frequency, expected) in [(25.0, 151.93), (50.0, 126.87), (100.0, 90.0), (200.0, 53.13), (400.0, 28.07), (2_000.0, 5.72)] {
                let (_, turned) = measure(gain, frequency, sample_rate);
                assert!((turned - expected).abs() < 0.2, "{turned} at {frequency} Hz, {sample_rate} Hz");
            }
        }
    }

    #[test]
    fn turning_the_phase_never_changes_the_level() {
        for sample_rate in RATES {
            for degrees in [1.0, 90.0, 180.0] {
                let gain = turn_gain(degrees, 100.0, sample_rate);
                for frequency in [20.0, 60.0, 100.0, 300.0, 1_000.0, 5_000.0, 18_000.0] {
                    let (level, _) = measure(gain, frequency, sample_rate);
                    assert!(level.abs() < 0.01, "{level} dB at {frequency} Hz, turned {degrees} at {sample_rate} Hz");
                }
            }
        }
    }

    #[test]
    fn half_a_turn_settles_and_is_the_polarity_flipped() {
        let mut filter = AllPass::default();
        let gain = turn_gain(180.0, 1_000.0, 44_100.0);
        let (_, turned) = measure(gain, 1_000.0, 44_100.0);
        assert!(turned.abs() > 179.5, "{turned}");
        noise(1_000, 8).iter().for_each(|&x| {
            filter.process(x, gain);
        });
        (0..1_000).for_each(|_| {
            filter.process(0.0, gain);
        });
        assert_eq!(filter.process(0.0, gain), 0.0);
    }

    /// `b` as `a` arriving `lag` samples late, or early when it's negative.
    fn late(a: &[f32], lag: isize) -> Vec<f32> {
        (0..a.len() as isize).map(|i| usize::try_from(i - lag).ok().and_then(|j| a.get(j)).copied().unwrap_or(0.0)).collect()
    }

    /// Plays both signals to a new search and returns the first match, with the sample it came at.
    fn search(a: &[f32], b: &[f32], max_lag: usize, sample_rate: f32) -> Option<(usize, Alignment)> {
        let mut search = Search::new(max_lag, sample_rate);
        a.iter().zip(b).enumerate().find_map(|(i, (&a, &b))| search.process(a, b).map(|found| (i, found)))
    }

    #[test]
    fn finds_a_known_lag_either_way_at_every_rate() {
        for sample_rate in [44_100.0f32, 48_000.0, 88_200.0, 96_000.0, 192_000.0] {
            let max_lag = (sample_rate / 100.0) as usize;
            // Smoothed, as a real signal is: white noise at 192 kHz would be mostly above hearing.
            let mut smooth = 0.0;
            let a: Vec<f32> = noise((1.1 * sample_rate) as usize, 1)
                .iter()
                .map(|x| {
                    smooth += 0.2 * (x - smooth);
                    smooth
                })
                .collect();
            for lag in [0, 7, -5, 133, -400] {
                let (_, found) = search(&a, &late(&a, lag), max_lag, sample_rate).expect("the same sound twice");
                assert_eq!(found.lag, lag, "at {sample_rate} Hz");
                // A lag that falls between two of the samples searched correlates a little less.
                assert!(found.correlation > 0.85, "correlation {}", found.correlation);
            }
        }
    }

    #[test]
    fn finds_an_inverted_match_as_a_negative_correlation() {
        let a = noise(50_000, 2);
        let b: Vec<f32> = late(&a, 31).iter().map(|x| -0.1 * x).collect();
        let (_, found) = search(&a, &b, 480, 48_000.0).expect("the same sound twice");
        assert_eq!(found.lag, 31);
        assert!(found.correlation < -0.99, "correlation {}", found.correlation);
    }

    /// Against the definition: at every lag, the products over the root of both energies.
    #[test]
    fn the_running_sums_are_the_correlation_by_its_definition() {
        const MAX: usize = 20;
        // Uneven in level, so each lag's stretch of `a` has its own energy.
        let a: Vec<f32> = noise(50_000, 3).iter().enumerate().map(|(i, x)| x * (1.0 + (i as f32 * 1e-3).sin())).collect();
        let b: Vec<f32> = late(&a, 4).iter().zip(noise(50_000, 4)).map(|(x, n)| x + 0.5 * n).collect();
        let mut s = Search::new(MAX, 48_000.0);
        let end = a.iter().zip(&b).position(|(&a, &b)| s.process(a, b).is_some()).expect("much the same sound");
        for (i, &fast) in s.products.iter().enumerate() {
            let lag = MAX as isize - i as isize;
            let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
            for t in 0..s.window as isize {
                let at = end as isize - t - MAX as isize;
                let of = |x: &[f32], i: isize| usize::try_from(i).ok().map_or(0.0, |i| f64::from(x[i]));
                let (x, y) = (of(&a, at - lag), of(&b, at));
                ab += x * y;
                aa += x * x;
                bb += y * y;
            }
            let slow = (ab / (aa * bb).sqrt()) as f32;
            assert!((fast - slow).abs() < 1e-4, "at lag {lag}: {fast} against {slow}");
        }
    }

    /// A 100 Hz note repeats every 480 samples, and is its own opposite every 240.
    #[test]
    fn a_steady_note_takes_the_nearest_lag() {
        let note: Vec<f32> = (0..60_000).map(|i| 0.5 * (std::f32::consts::TAU * 100.0 * i as f32 / 48_000.0).sin()).collect();
        let (_, found) = search(&note, &late(&note, 30), 480, 48_000.0).expect("the same note twice");
        assert_eq!(found.lag, 30);
        assert!(found.correlation > 0.99);
    }

    #[test]
    fn waits_for_sound_and_then_listens_for_its_whole_length() {
        let mut a = vec![0.0; 30_000];
        a.extend(noise(50_000, 5));
        let (at, found) = search(&a, &late(&a, 12), 480, 48_000.0).expect("the same sound twice");
        assert_eq!(found.lag, 12);
        assert!((78_000 - 10..78_000 + 10).contains(&at), "found at sample {at}");
    }

    #[test]
    fn different_sounds_and_silence_never_match() {
        let (a, b) = (noise(150_000, 6), noise(150_000, 77_777));
        assert_eq!(search(&a, &b, 480, 48_000.0), None);
        assert_eq!(search(&a, &vec![0.0; a.len()], 480, 48_000.0), None);
        assert_eq!(search(&vec![0.0; a.len()], &b, 480, 48_000.0), None);
    }

    #[test]
    fn searching_never_allocates() {
        let a = noise(50_000, 7);
        let mut s = Search::new(480, 48_000.0);
        let found = nice_assert_no_alloc::assert_no_alloc(|| {
            let found = a.iter().find_map(|&x| s.process(x, x));
            s.restart();
            found
        });
        assert_eq!(found.map(|f| f.lag), Some(0));
    }
}
