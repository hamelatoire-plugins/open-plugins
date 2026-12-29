//! Pitch-synchronous overlap-add (TD-PSOLA): moves the pitch and the formants of one note apart
//! from each other, for up to three voices at once
//! (Open Formant Shifter ADR 0015).
//!
//! The tracker is `PitchDetector` from `crates/pitch-detect`. Marks are placed one period apart
//! on the input, each where the last period best matches the period before the previous mark,
//! and pulled towards where the period's energy is, since the formants ring from there.
//!
//! A grain is the input around one mark, faded in from the mark before and out to the mark
//! after. Each voice lays its grains one *new* period apart, which sets the pitch, and reads
//! inside them `formant` times as fast, which moves the formants. The fades of neighbouring
//! marks sum to one, so with neither moved the grains add back up to the input.
//!
//! The output lags the input by two periods of the lowest note tracked (`latency`): one for the
//! part of a grain before its centre and one for the part after. Everything is allocated in
//! [`Psola::new`], so [`Psola::process`] is safe to call on the audio thread.

use pitch_detect::pitch::{PitchDetector, MIN_FREQ};
use std::f64::consts::PI;

/// The lead and the two harmony voices.
pub const VOICES: usize = 3;
/// The highest note followed, in Hz.
const MAX_HZ: f32 = 1_000.0;
/// The period before the tracker's first reading.
const START_HZ: f32 = 110.0;
/// Below this clarity a reading is ignored, and the last period kept.
const CONFIDENT: f32 = 0.8;
const READINGS_PER_SECOND: f32 = 100.0;
/// How many marks are kept: more than fit in the input a grain can reach back to.
const MARKS: usize = 256;
/// A mark is looked for this share of a period either side of where it's expected.
const SEARCH: f64 = 0.125;
/// A mark moves towards the energy by up to this share of a period each time.
const PULL: f64 = 1.0 / 16.0;
/// A mark this close to the energy, as a share of a period, stays. Marks that kept stepping a sample
/// back and forth would make a steady note rough.
const CLOSE: f64 = 1.0 / 32.0;
/// How many points of a period are compared to place a mark, at most. Fewer leave the marks of a
/// low note a few samples apart from each other, which is heard as roughness.
const COMPARED: usize = 512;
/// How many steps a period is searched in before the best one is refined to a sample.
const SEARCH_STEPS: f64 = 128.0;

/// What one voice does to the note, as frequency ratios.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shift {
    pub pitch: f32,
    pub formant: f32,
}

#[derive(Clone, Copy, Debug, Default)]
struct Mark {
    /// The input sample it's on.
    at: i64,
    /// How far past that sample the period really ends, about half a sample at most.
    fraction: f64,
    /// The note's period here, in samples.
    period: f64,
}

pub struct Psola {
    sample_rate: f32,
    /// One period of the lowest note tracked, in samples.
    max_period: i64,
    mask: usize,
    /// What the grains are cut from, left and right.
    source: Vec<[f32; 2]>,
    /// The whole input in mono, for the tracker and to place the marks.
    mono: Vec<f32>,
    output: [Vec<[f32; 2]>; VOICES],
    /// The grain being laid: its window, left and right.
    grain: Vec<[f32; 3]>,
    detector: PitchDetector,
    frame: Vec<f32>,
    hop: usize,
    until_reading: usize,
    period: f64,
    /// The last note read, in Hz; 0 before the first.
    freq: f32,
    /// Whether the last reading was clear.
    clear: bool,
    marks: [Mark; MARKS],
    mark_count: usize,
    /// Where each voice's next grain is centred.
    next: [f64; VOICES],
    /// The time of the newest input sample.
    now: i64,
}

impl Psola {
    pub fn new(sample_rate: f32) -> Self {
        let max_period = (sample_rate / MIN_FREQ).ceil() as i64;
        let detector = PitchDetector::new(PitchDetector::frame_size_for(sample_rate), sample_rate);
        let size = (5 * max_period as usize).next_power_of_two();
        let mut psola = Self {
            sample_rate,
            max_period,
            mask: size - 1,
            source: vec![[0.0; 2]; size],
            mono: vec![0.0; size],
            output: std::array::from_fn(|_| vec![[0.0; 2]; size]),
            grain: vec![[0.0; 3]; 2 * max_period as usize + 2],
            frame: vec![0.0; detector.size()],
            detector,
            hop: (sample_rate / READINGS_PER_SECOND).round().max(1.0) as usize,
            until_reading: 0,
            period: 0.0,
            freq: 0.0,
            clear: false,
            marks: [Mark::default(); MARKS],
            mark_count: 0,
            next: [0.0; VOICES],
            now: -1,
        };
        psola.reset();
        psola
    }

    /// How late the output is, in samples. No note or setting changes it.
    pub fn latency(&self) -> usize {
        2 * self.max_period as usize
    }

    /// The note being tracked, in Hz: the last clear reading, or `None` before the first.
    pub fn freq(&self) -> Option<f32> {
        (self.freq > 0.0).then_some(self.freq)
    }

    /// Whether the input has one clear pitch now.
    pub fn is_clear(&self) -> bool {
        self.clear
    }

    /// Starts again from silence.
    pub fn reset(&mut self) {
        self.source.fill([0.0; 2]);
        self.mono.fill(0.0);
        for output in &mut self.output {
            output.fill([0.0; 2]);
        }
        self.until_reading = self.hop;
        self.period = (self.sample_rate / START_HZ) as f64;
        self.freq = 0.0;
        self.clear = false;
        self.now = -1;
        self.next = [-self.max_period as f64; VOICES];
        self.mark_count = 0;
        // Marks in the silence before the input, so there's always one with a neighbour each side.
        let period = self.period.round() as i64;
        for at in [-self.max_period - 2 * period, -self.max_period - period, -self.max_period] {
            self.push_mark(Mark { at, fraction: 0.0, period: self.period });
        }
    }

    fn slot(&self, time: i64) -> usize {
        time as usize & self.mask
    }

    /// Takes one sample of the sound to shift and of the whole input in mono. Fills in each
    /// voice's output and returns the sound to shift, one latency late. A voice that's `None`
    /// lays no new grains.
    pub fn process(&mut self, source: [f32; 2], mono: f32, shifts: &[Option<Shift>; VOICES], voices: &mut [[f32; 2]; VOICES]) -> [f32; 2] {
        self.now += 1;
        let slot = self.slot(self.now);
        self.source[slot] = source;
        self.mono[slot] = mono;
        self.until_reading -= 1;
        if self.until_reading == 0 {
            self.until_reading = self.hop;
            self.read_pitch();
        }
        self.place_marks();

        // Grains are laid one longest period before their centre is played: early enough for the
        // fade-in, and late enough that the fade-out's input has arrived.
        let horizon = self.now - self.max_period;
        for (v, shift) in shifts.iter().enumerate() {
            match shift {
                Some(shift) => {
                    while self.next[v] <= horizon as f64 {
                        self.lay_grain(v, *shift);
                    }
                }
                None => self.next[v] = (horizon + 1) as f64,
            }
        }

        let slot = self.slot(self.now - self.latency() as i64);
        for (out, ring) in voices.iter_mut().zip(&mut self.output) {
            *out = std::mem::take(&mut ring[slot]);
        }
        self.source[slot]
    }

    /// Reads the period of the newest frame. An unclear one keeps the last period.
    fn read_pitch(&mut self) {
        let start = self.now + 1 - self.frame.len() as i64;
        for i in 0..self.frame.len() {
            self.frame[i] = self.mono[self.slot(start + i as i64)];
        }
        self.clear = false;
        if let Some(pitch) = self.detector.detect(&self.frame) {
            if pitch.clarity > CONFIDENT && pitch.freq.is_finite() && pitch.freq > 0.0 {
                self.clear = true;
                self.freq = pitch.freq;
                let period = (self.sample_rate / pitch.freq) as f64;
                self.period = period.clamp((self.sample_rate / MAX_HZ) as f64, (self.max_period - 2) as f64);
            }
        }
    }

    fn push_mark(&mut self, mark: Mark) {
        self.marks[self.mark_count % MARKS] = mark;
        self.mark_count += 1;
    }

    fn mark(&self, k: usize) -> Mark {
        self.marks[k % MARKS]
    }

    /// Places the marks the newest grains need, as late as they can be, so each has the latest
    /// period reading.
    fn place_marks(&mut self) {
        let period = self.period;
        let needed = (self.now - self.max_period) as f64 + 2.0 * period;
        loop {
            let last = self.mark(self.mark_count - 1);
            let expected = last.at as f64 + last.fraction + period;
            if expected > needed || expected.round() as i64 > self.now {
                break;
            }
            // The match is to the sample the last mark is on, so its fraction carries over.
            let found = self.match_period(last.at, expected, period);
            let matched = found + last.fraction;
            let nearest = matched.round();
            let fraction = matched - nearest;
            let longest = (last.at + self.max_period - 2).min(self.now);
            let at = (nearest as i64 + self.pull_to_energy(nearest as i64, period)).clamp(last.at + 1, longest);
            // The period found here is steadier than the tracker's, and follows a slide sooner.
            self.push_mark(Mark { at, fraction, period: found - last.at as f64 });
        }
    }

    /// Where near `expected` the period before it best matches the one before `last`, to a
    /// fraction of a sample.
    fn match_period(&self, last: i64, expected: f64, period: f64) -> f64 {
        let centre = expected.round() as i64;
        let reach = ((period * SEARCH) as i64).max(1);
        let highest = (centre + reach).min(self.now).min(last + self.max_period - 2);
        let points = (period as usize).clamp(1, COMPARED);
        let stride = period / points as f64;
        // The normalised correlation. A small bias, smooth so it doesn't pull the fraction to a
        // whole sample, settles a sound that matches anywhere on the tracker's period.
        let score = |at: i64| {
            let (mut cross, mut energy) = (0.0f64, 0.0f64);
            for i in 0..points {
                let back = (i as f64 * stride) as i64;
                let a = self.mono[self.slot(last - back)] as f64;
                let b = self.mono[self.slot(at - back)] as f64;
                cross += a * b;
                energy += b * b;
            }
            let fit = if energy > 1e-20 { cross / energy.sqrt() } else { 0.0 };
            fit * (1.0 - 0.01 * ((at as f64 - expected) / reach as f64).powi(2))
        };
        let step = ((period / SEARCH_STEPS) as i64).max(1);
        let mut best = (centre.min(highest), score(centre.min(highest)));
        let consider = |at: i64, best: &mut (i64, f64)| {
            if at <= highest && at > last {
                let s = score(at);
                if s > best.1 {
                    *best = (at, s);
                }
            }
        };
        for i in 1..=reach / step {
            consider(centre - i * step, &mut best);
            consider(centre + i * step, &mut best);
        }
        if step > 1 {
            let coarse = best.0;
            for d in 1..step {
                consider(coarse - d, &mut best);
                consider(coarse + d, &mut best);
            }
        }
        let (at, top) = best;
        let (before, after) = (score(at - 1), if at < self.now { score(at + 1) } else { top });
        let curve = before - 2.0 * top + after;
        let fraction = if at < self.now && curve < -1e-20 { (0.5 * (before - after) / curve).clamp(-0.5, 0.5) } else { 0.0 };
        at as f64 + fraction
    }

    /// How far to move a mark towards the middle of the energy of the period before it. A grain
    /// has to hold the attack of the period whole for its formants to move as one.
    fn pull_to_energy(&self, at: i64, period: f64) -> i64 {
        let points = (period as usize).clamp(1, COMPARED);
        let stride = period / points as f64;
        let (mut re, mut im, mut energy) = (0.0f64, 0.0f64, 0.0f64);
        for i in 0..points {
            let back = (i as f64 * stride) as i64;
            let [l, r] = self.source[self.slot(at - back)];
            let e = (l as f64).powi(2) + (r as f64).powi(2);
            let (sin, cos) = (-2.0 * PI * back as f64 / period).sin_cos();
            re += e * cos;
            im += e * sin;
            energy += e;
        }
        if energy <= 1e-20 {
            return 0;
        }
        // How concentrated the energy is, 0 to 1. A sine has no middle to pull to.
        let focus = (re * re + im * im).sqrt() / energy;
        let offset = im.atan2(re) / (2.0 * PI) * period;
        let far = (offset.abs() - CLOSE * period).max(0.0).copysign(offset);
        (far * focus).clamp(-PULL * period, PULL * period) as i64
    }

    /// Lays voice `v`'s next grain, and moves on to the place of the one after.
    fn lay_grain(&mut self, v: usize, shift: Shift) {
        let mut centre = self.next[v];
        // The nearest mark that has one after it.
        let oldest = self.mark_count.saturating_sub(MARKS) + 1;
        let mut k = self.mark_count - 2;
        while k > oldest && (self.mark(k - 1).at as f64 - centre).abs() <= (self.mark(k).at as f64 - centre).abs() {
            k -= 1;
        }
        let mut mark = self.mark(k);
        let mut after = self.mark(k + 1).at;

        // At the input's own pitch the grains belong exactly on the marks, where they add back
        // up to the input. A voice coming back to it drifts onto them.
        let mut locked = false;
        if shift.pitch == 1.0 {
            let reach = (mark.period * SEARCH).max(1.0);
            let ahead = mark.at as f64 - centre;
            if ahead.abs() <= reach {
                centre = mark.at as f64;
                locked = true;
            } else {
                centre += reach;
                if ahead > 0.0 && k > oldest {
                    k -= 1;
                    after = mark.at;
                    mark = self.mark(k);
                }
            }
        }

        let formant = shift.formant as f64;
        // Reading faster shortens the grain. Reading slower doesn't lengthen it, since a longer
        // one would need more latency.
        let shrink = (1.0 / formant).min(1.0);
        let fade_in = (mark.at - self.mark(k - 1).at) as f64 * shrink;
        let fade_out = (after - mark.at) as f64 * shrink;
        // Packing the grains closer raises the power by the pitch, and moving the formants up
        // lowers it by the formant.
        let gain = (formant / shift.pitch as f64).sqrt();
        let from = if locked { mark.at as f64 } else { mark.at as f64 + mark.fraction };
        let earliest = self.now - self.latency() as i64;
        let first = ((centre - fade_in).ceil() as i64).max(earliest);
        let last = (centre + fade_out).floor() as i64;
        let count = ((last - first + 1).max(0) as usize).min(self.grain.len());
        let (mut sums, mut weight) = ([0.0f32; 2], 0.0f32);
        for i in 0..count {
            let offset = (first + i as i64) as f64 - centre;
            let fade = if offset < 0.0 { fade_in } else { fade_out };
            let window = (0.5 * (1.0 + (PI * offset / fade).cos())) as f32;
            let [l, r] = self.read(from + offset * formant);
            self.grain[i] = [window, l, r];
            sums = [sums[0] + window * l, sums[1] + window * r];
            weight += window;
        }
        // Part of a low harmonic, stretched or cut short, has a constant offset the whole one
        // doesn't. Take it out, except where the grains add back up to the input.
        let neutral = shift.pitch == 1.0 && shift.formant == 1.0;
        let [dc_l, dc_r] = if neutral || weight <= 1e-6 { [0.0; 2] } else { sums.map(|sum| sum / weight) };
        for i in 0..count {
            let [window, l, r] = self.grain[i];
            let window = window * gain as f32;
            let slot = self.slot(first + i as i64);
            let out = &mut self.output[v][slot];
            out[0] += window * (l - dc_l);
            out[1] += window * (r - dc_r);
        }
        self.next[v] = if locked { after as f64 } else { centre + mark.period / shift.pitch.max(0.1) as f64 };
    }

    /// The source at a fractional time, with 4-point Hermite interpolation. Exact on a sample.
    fn read(&self, time: f64) -> [f32; 2] {
        let floor = time.floor();
        let t = (time - floor) as f32;
        let i = (floor as i64).min(self.now);
        if t == 0.0 {
            return self.source[self.slot(i)];
        }
        let at = |d: i64| self.source[self.slot((i + d).min(self.now))];
        let (a, b, c, d) = (at(-1), at(0), at(1), at(2));
        std::array::from_fn(|ch| {
            let (a, b, c, d) = (a[ch], b[ch], c[ch], d[ch]);
            let c1 = 0.5 * (c - a);
            let c2 = a - 2.5 * b + 2.0 * c - 0.5 * d;
            let c3 = 0.5 * (d - a) + 1.5 * (b - c);
            ((c3 * t + c2) * t + c1) * t + b
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nice_assert_no_alloc::{assert_no_alloc, AllocDisabler};
    use pitch_detect::Analyzer;
    use std::f32::consts::TAU;

    /// Aborts the test when code inside `assert_no_alloc` allocates.
    #[global_allocator]
    static ALLOCATOR: AllocDisabler = AllocDisabler;

    const SR: f32 = 48_000.0;

    /// A low B with six harmonics.
    fn low_b(i: usize) -> f32 {
        let t = i as f32 / SR;
        (1..=6).map(|k| 0.2 / k as f32 * (TAU * 30.868 * k as f32 * t).sin()).sum()
    }

    #[test]
    fn unmoved_it_passes_the_input_through_after_the_latency() {
        let mut psola = Psola::new(SR);
        let late = psola.latency();
        assert_eq!(late, 2 * (SR / MIN_FREQ).ceil() as usize);
        let mut voices = [[0.0; 2]; VOICES];
        for i in 0..48_000 {
            let x = low_b(i);
            let dry = psola.process([x, -x], x, &[Some(Shift { pitch: 1.0, formant: 1.0 }), None, None], &mut voices);
            let want = if i >= late { low_b(i - late) } else { 0.0 };
            assert_eq!(dry, [want, -want], "sample {i}");
            assert!((voices[0][0] - want).abs() < 1e-5, "sample {i}: {} for {want}", voices[0][0]);
            assert_eq!(voices[1], [0.0; 2], "a voice that's off is silent");
        }
    }

    #[test]
    fn each_voice_lands_on_its_own_pitch() {
        let shifts = [2.0f32, 1.5, 0.89].map(|pitch| Some(Shift { pitch, formant: 1.0 }));
        let mut psola = Psola::new(SR);
        let mut tuners: [Analyzer; VOICES] = std::array::from_fn(|_| Analyzer::new(SR));
        let mut voices = [[0.0; 2]; VOICES];
        for i in 0..72_000 {
            let x = low_b(i);
            psola.process([x, x], x, &shifts, &mut voices);
            for (tuner, voice) in tuners.iter_mut().zip(&voices) {
                tuner.push(voice[0]);
            }
        }
        for (tuner, shift) in tuners.iter().zip(shifts) {
            let want = 30.868 * shift.map_or(1.0, |s| s.pitch);
            let cents = 1200.0 * (tuner.freq().expect("a pitch") / want).log2();
            assert!(cents.abs() < 5.0, "{want} Hz: {cents:.1} cents off");
        }
    }

    #[test]
    fn processing_never_allocates() {
        let mut psola = Psola::new(SR);
        let shift = Some(Shift { pitch: 1.3, formant: 0.8 });
        let mut voices = [[0.0; 2]; VOICES];
        assert_no_alloc(|| {
            for i in 0..24_000 {
                let x = low_b(i);
                psola.process([x, x], x, &[shift; VOICES], &mut voices);
            }
            psola.reset();
        });
    }
}
