//! What the plugin does to the sound (ADR 0015): splits off the low end, runs the rest through
//! the shifter (`psola.rs`), and mixes the lead, the harmony voices and the dry low band.
//!
//! ```text
//! input ─┬─ low ──(kept dry)── delay ───────────────────────────────────┐
//!        └─ high ── PSOLA ─┬─ lead ── high-pass once the pitch moves ───┼─ mix ─ output
//!                          └─ voices ── high-pass ── level and pan ─────┘
//! ```
//!
//! The two bands add up to the input in level at every frequency, with the crossover's phase
//! shift. The low band and the dry side of Mix are delayed by the shifter's latency, so
//! everything lines up. Every buffer is allocated in [`Engine::new`], so [`Engine::process`] is
//! safe to call on the audio thread.

use crate::psola::{Psola, Shift, VOICES};
use crate::scale::Scale;
use crossover::TwoWay;

pub const HARMONIES: usize = VOICES - 1;
/// The widest lead shift, and the widest interval of a harmony voice, in semitones.
pub const MAX_SEMITONES: f32 = 12.0;
/// The furthest the formants move, in percent.
pub const MAX_FORMANT: f32 = 30.0;
pub const MIN_CROSSOVER_HZ: f32 = 80.0;
pub const MAX_CROSSOVER_HZ: f32 = 200.0;
/// How long level changes take to settle to a third, in seconds.
const RAMP_SECONDS: f32 = 0.01;
/// The tracked note changes once the pitch is this far from it, in semitones, so vibrato between
/// two notes doesn't flip the snapped interval.
const NOTE_CHANGE: f32 = 0.6;
/// Outputs below this (-400 dB) are silence, which keeps subnormals out.
const SILENCE: f32 = 1e-20;

/// One harmony voice.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Harmony {
    pub on: bool,
    /// From the lead, in whole semitones.
    pub interval: i32,
    pub cents: f32,
    pub level_db: f32,
    /// -1 is left, 1 is right.
    pub pan: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// The lead's shift, in semitones.
    pub shift: f32,
    /// How far the formants of the lead and the voices move, in percent.
    pub formant: f32,
    pub harmonies: [Harmony; HARMONIES],
    /// The scale the voices snap to, and its key from 0 (C) to 11 (B).
    pub snap: Option<(Scale, i32)>,
    /// Keep the sound below the crossover dry.
    pub keep_low: bool,
    pub crossover_hz: f32,
    /// 0 is the input, 1 the shifted sound with its voices.
    pub mix: f32,
}

impl Default for Settings {
    fn default() -> Self {
        let harmony = |interval| Harmony { on: false, interval, cents: 0.0, level_db: -6.0, pan: 0.0 };
        Self { shift: 0.0, formant: 0.0, harmonies: [harmony(7), harmony(12)], snap: None, keep_low: true, crossover_hz: 120.0, mix: 1.0 }
    }
}

/// A value that glides to its target.
#[derive(Clone, Copy, Debug, Default)]
struct Ramp {
    now: f32,
    target: f32,
}

impl Ramp {
    fn next(&mut self, coefficient: f32) -> f32 {
        let left = self.target - self.now;
        // Close enough not to be heard, and then the value stays exact.
        self.now = if left.abs() <= 1e-5 * (1.0 + self.target.abs()) { self.target } else { self.now + left * coefficient };
        self.now
    }

    fn jump(&mut self) {
        self.now = self.target;
    }
}

pub struct Engine {
    psola: Psola,
    settings: Settings,
    /// The shifts the settings and the tracked note come to, in semitones. `None` is off.
    shifts: [Option<f32>; VOICES],
    ratios: [Option<Shift>; VOICES],
    /// The tracked note as a MIDI number.
    note: Option<i32>,
    split: TwoWay<2>,
    /// The high-pass on what's shifted: the lead's two channels, then each voice.
    guard: TwoWay<{ 2 + HARMONIES }>,
    /// The low band kept dry, delayed by the latency.
    low: Vec<[f32; 2]>,
    low_at: usize,
    coefficient: f32,
    keep_low: Ramp,
    crossover: Ramp,
    mix: Ramp,
    /// How much of the lead goes through the high-pass.
    lead_guard: Ramp,
    /// Each voice's gain on the left and the right.
    gains: [[Ramp; 2]; HARMONIES],
    /// Settings glide from the second sample on, not from the values of an unplayed engine.
    fresh: bool,
}

impl Engine {
    pub fn new(sample_rate: f32) -> Self {
        let psola = Psola::new(sample_rate);
        let settings = Settings::default();
        let mut engine = Self {
            low: vec![[0.0; 2]; psola.latency()],
            low_at: 0,
            psola,
            settings,
            shifts: [None; VOICES],
            ratios: [None; VOICES],
            note: None,
            split: TwoWay::new(sample_rate, settings.crossover_hz),
            guard: TwoWay::new(sample_rate, settings.crossover_hz),
            coefficient: 1.0 - (-1.0 / (RAMP_SECONDS * sample_rate)).exp(),
            keep_low: Ramp::default(),
            crossover: Ramp::default(),
            mix: Ramp::default(),
            lead_guard: Ramp::default(),
            gains: Default::default(),
            fresh: true,
        };
        engine.apply(&settings);
        engine
    }

    /// How late the output is, in samples. No setting changes it.
    pub fn latency(&self) -> usize {
        self.psola.latency()
    }

    /// Starts again from silence.
    pub fn reset(&mut self) {
        self.psola.reset();
        self.split.reset();
        self.guard.reset();
        self.low.fill([0.0; 2]);
        self.low_at = 0;
        self.note = None;
        self.fresh = true;
        self.update_shifts();
    }

    /// The shift of the lead and of each voice, in semitones. `None` is off.
    pub fn shifts(&self) -> [Option<f32>; VOICES] {
        self.shifts
    }

    /// The pitch being tracked, in Hz, or `None` while the input has no clear one.
    pub fn freq(&self) -> Option<f32> {
        self.psola.freq().filter(|_| self.psola.is_clear())
    }

    fn apply(&mut self, settings: &Settings) {
        self.settings = *settings;
        self.keep_low.target = if settings.keep_low { 1.0 } else { 0.0 };
        self.crossover.target = settings.crossover_hz.clamp(MIN_CROSSOVER_HZ, MAX_CROSSOVER_HZ);
        self.mix.target = settings.mix.clamp(0.0, 1.0);
        for (gains, harmony) in self.gains.iter_mut().zip(&settings.harmonies) {
            let level = if harmony.on { 10f32.powf(harmony.level_db / 20.0) } else { 0.0 };
            // Equal power, with both sides at full level in the middle.
            let angle = (harmony.pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
            gains[0].target = level * std::f32::consts::SQRT_2 * angle.cos();
            gains[1].target = level * std::f32::consts::SQRT_2 * angle.sin();
        }
        self.update_shifts();
    }

    /// Follows the tracked note, and holds the last one through unclear input.
    fn follow_note(&mut self) {
        let Some(freq) = self.psola.freq() else { return };
        let pitch = 69.0 + 12.0 * (freq / 440.0).log2();
        if self.note.is_none_or(|note| (pitch - note as f32).abs() > NOTE_CHANGE) {
            self.note = Some(pitch.round() as i32);
            self.update_shifts();
        }
    }

    fn update_shifts(&mut self) {
        let settings = &self.settings;
        let lead = settings.shift.clamp(-MAX_SEMITONES, MAX_SEMITONES);
        self.shifts[0] = Some(lead);
        for (shift, harmony) in self.shifts[1..].iter_mut().zip(&settings.harmonies) {
            let semitones = match (settings.snap, self.note) {
                (Some((scale, key)), Some(note)) => {
                    let lead_note = note + lead.round() as i32;
                    scale.nearest(key, lead_note + harmony.interval) - lead_note
                }
                _ => harmony.interval,
            };
            *shift = harmony.on.then_some(lead + semitones as f32 + harmony.cents / 100.0);
        }
        let formant = 1.0 + settings.formant.clamp(-MAX_FORMANT, MAX_FORMANT) / 100.0;
        self.ratios = self.shifts.map(|shift| shift.map(|st| Shift { pitch: 2f32.powf(st / 12.0), formant }));
        self.lead_guard.target = if lead == 0.0 { 0.0 } else { 1.0 };
    }

    /// Processes one sample, left and right.
    pub fn process(&mut self, input: [f32; 2], settings: &Settings) -> [f32; 2] {
        if *settings != self.settings {
            self.apply(settings);
        }
        if std::mem::take(&mut self.fresh) {
            for ramp in [&mut self.keep_low, &mut self.crossover, &mut self.mix, &mut self.lead_guard] {
                ramp.jump();
            }
            self.gains.iter_mut().flatten().for_each(Ramp::jump);
        }
        let c = self.coefficient;
        let crossover = self.crossover.next(c);
        self.split.set_freq(crossover);
        self.guard.set_freq(crossover);
        let keep_low = self.keep_low.next(c);
        let mix = self.mix.next(c);
        let lead_guard = self.lead_guard.next(c) * keep_low;

        // Split off the low end. What isn't kept dry is shifted with the rest.
        let (mut kept, mut source) = ([0.0; 2], [0.0; 2]);
        for ch in 0..2 {
            // Non-finite input is silence.
            let x = if input[ch].is_finite() { input[ch] } else { 0.0 };
            let [low, high] = self.split.split(ch, x);
            kept[ch] = low * keep_low;
            source[ch] = high + low * (1.0 - keep_low);
        }
        let mono = 0.5 * (source[0] + kept[0] + source[1] + kept[1]);

        let mut voices = [[0.0; 2]; VOICES];
        let unshifted = self.psola.process(source, mono, &self.ratios, &mut voices);
        let low = std::mem::replace(&mut self.low[self.low_at], kept);
        self.low_at = (self.low_at + 1) % self.low.len();

        let mut wet = [0.0; 2];
        for ch in 0..2 {
            let lead = voices[0][ch];
            let high = self.guard.split(ch, lead)[1];
            wet[ch] = lead + (high - lead) * lead_guard;
        }
        for (v, gains) in self.gains.iter_mut().enumerate() {
            let [l, r] = voices[v + 1];
            let voice = 0.5 * (l + r);
            let high = self.guard.split(2 + v, voice)[1];
            let voice = voice + (high - voice) * keep_low;
            for ch in 0..2 {
                wet[ch] += voice * gains[ch].next(c);
            }
        }
        self.follow_note();

        std::array::from_fn(|ch| {
            let y = low[ch] + unshifted[ch] + (wet[ch] - unshifted[ch]) * mix;
            if y.abs() < SILENCE || !y.is_finite() {
                0.0
            } else {
                y
            }
        })
    }

    /// Clears what's left of a decay in the filters. Call once per block.
    pub fn flush(&mut self) {
        self.split.flush();
        self.guard.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pitch_detect::PitchDetector;
    use std::f32::consts::TAU;

    const SR: f32 = 48_000.0;
    const B0: f32 = 30.868;
    const E1: f32 = 41.203;
    const A1: f32 = 55.0;
    const G2: f32 = 97.999;

    /// A bass-like note: [`pulses`] with a strong fundamental under them.
    fn bass(f0: f32, formant_hz: f32, seconds: f32) -> Vec<f32> {
        let fundamental = |i: usize| 0.2 * (std::f64::consts::TAU * (f0 as f64 * i as f64 / SR as f64).fract()).sin() as f32;
        pulses(f0, formant_hz, seconds).iter().enumerate().map(|(i, x)| x + fundamental(i)).collect()
    }

    /// A pulse a period through one resonance, the formant.
    fn pulses(f0: f32, formant_hz: f32, seconds: f32) -> Vec<f32> {
        let radius = (-std::f32::consts::PI * 120.0 / SR).exp();
        let (a1, a2) = (2.0 * radius * (TAU * formant_hz / SR).cos(), -radius * radius);
        let (mut y1, mut y2, mut phase) = (0.0, 0.0, 0.0f64);
        (0..(seconds * SR) as usize)
            .map(|_| {
                let step = (f0 / SR) as f64;
                let last = phase;
                phase = (phase + step).fract();
                // Shared between two samples, so a pulse's place isn't rounded.
                let pulse = if phase < last { (phase / step) as f32 } else { 0.0 };
                let late = if last < step { 1.0 - (last / step) as f32 } else { 0.0 };
                let y = pulse + late + a1 * y1 + a2 * y2;
                (y2, y1) = (y1, y);
                0.03 * y
            })
            .collect()
    }

    fn only_shift(shift: f32, formant: f32) -> Settings {
        Settings { shift, formant, keep_low: false, ..Default::default() }
    }

    fn run_stereo(input: &[f32], settings: &Settings) -> Vec<[f32; 2]> {
        let mut engine = Engine::new(SR);
        input.iter().map(|&x| engine.process([x, x], settings)).collect()
    }

    fn run(input: &[f32], settings: &Settings) -> Vec<f32> {
        run_stereo(input, settings).iter().map(|y| y[0]).collect()
    }

    fn tail(signal: &[f32]) -> &[f32] {
        &signal[signal.len() - SR as usize..]
    }

    fn pitch_of(signal: &[f32]) -> f32 {
        let size = PitchDetector::frame_size_for(SR);
        PitchDetector::new(size, SR).detect(&signal[signal.len() - size..]).expect("a pitch").freq
    }

    fn cents(hz: f32, target: f32) -> f32 {
        1200.0 * (hz / target).log2()
    }

    fn rms(signal: &[f32]) -> f32 {
        (signal.iter().map(|x| x * x).sum::<f32>() / signal.len() as f32).sqrt()
    }

    fn db(ratio: f32) -> f32 {
        20.0 * ratio.max(1e-10).log10()
    }

    /// The amplitude at one frequency over the last second, through a Hann window.
    fn amplitude(signal: &[f32], hz: f32) -> f32 {
        let signal = tail(signal);
        let (mut re, mut im) = (0.0f64, 0.0f64);
        // Turned a step at a time, which is far quicker than a sine for each sample.
        let step = (std::f64::consts::TAU * hz as f64 / SR as f64).sin_cos();
        let slow = (std::f64::consts::TAU / signal.len() as f64).sin_cos();
        let (mut at, mut window) = ((0.0f64, 1.0f64), (0.0f64, 1.0f64));
        let turn = |a: (f64, f64), b: (f64, f64)| (a.0 * b.1 + a.1 * b.0, a.1 * b.1 - a.0 * b.0);
        for &x in signal {
            let x = x as f64 * (1.0 - window.1);
            re += x * at.1;
            im += x * at.0;
            at = turn(at, step);
            window = turn(window, slow);
        }
        (2.0 * (re * re + im * im).sqrt() / signal.len() as f64) as f32
    }

    /// The middle of the envelope over the harmonics of `f0` above 200 Hz, by power.
    fn centroid(signal: &[f32], f0: f32) -> f32 {
        let (mut sum, mut total) = (0.0, 0.0);
        for k in (1..).map(|k| k as f32 * f0).skip_while(|&hz| hz < 200.0).take_while(|&hz| hz < 3_000.0) {
            let power = amplitude(signal, k).powi(2);
            sum += k * power;
            total += power;
        }
        sum / total
    }

    #[test]
    fn formants_move_and_the_pitch_stays() {
        for f0 in [B0, E1, A1, G2] {
            let input = bass(f0, 700.0, 1.6);
            let before = centroid(&input, f0);
            for formant in [-30.0, -15.0, 15.0, 30.0] {
                let out = run(&input, &only_shift(0.0, formant));
                let moved = centroid(&out, f0) / before;
                let error = 100.0 * (moved / (1.0 + formant / 100.0) - 1.0);
                let off = cents(pitch_of(&out), f0);
                println!("{f0} Hz, formant {formant}: {error:.1} % off, {off:.1} cents, {:.1} dB", db(rms(tail(&out)) / rms(tail(&input))));
                assert!(error.abs() < 5.0, "{f0} Hz, formant {formant}: the envelope is {error} % off");
                assert!(off.abs() < 5.0, "{f0} Hz, formant {formant}: {off} cents");
            }
        }
    }

    #[test]
    fn the_pitch_moves_and_the_formants_stay() {
        for f0 in [B0, E1, A1, G2] {
            let input = bass(f0, 700.0, 1.6);
            let before = centroid(&input, f0);
            for shift in [-12.0, -5.0, -2.0, 3.0, 7.0, 12.0] {
                let target = f0 * 2f32.powf(shift / 12.0);
                let out = run(&input, &only_shift(shift, 0.0));
                let error = 100.0 * (centroid(&out, target) / before - 1.0);
                // Below the tracker's range, measure the pitch by its harmonics instead.
                let off = if target > 26.0 { cents(pitch_of(&out), target) } else { 0.0 };
                println!("{f0} Hz by {shift}: envelope {error:.1} %, {off:.1} cents, {:.1} dB", db(rms(tail(&out)) / rms(tail(&input))));
                assert!(error.abs() < 6.0, "{f0} Hz by {shift}: the envelope moved {error} %");
                assert!(off.abs() < 5.0, "{f0} Hz by {shift}: {off} cents");
            }
        }
    }

    #[test]
    fn pitch_and_formants_move_together_without_touching_each_other() {
        let input = bass(A1, 700.0, 1.6);
        let before = centroid(&input, A1);
        for (shift, formant) in [(7.0, -20.0), (-5.0, 25.0), (12.0, 30.0)] {
            let target = A1 * 2f32.powf(shift / 12.0);
            let out = run(&input, &only_shift(shift, formant));
            let error = 100.0 * (centroid(&out, target) / before / (1.0 + formant / 100.0) - 1.0);
            assert!(error.abs() < 6.0, "{shift} st, {formant} %: the envelope is {error} % off");
            let off = cents(pitch_of(&out), target);
            assert!(off.abs() < 5.0, "{shift} st, {formant} %: {off} cents");
        }
    }

    /// The power off the harmonics of a note near `f0`, against the whole, in dB.
    fn roughness(signal: &[f32], f0: f32) -> f32 {
        // The pitch is good to a fraction of a cent, which is still enough to put the high
        // harmonics between the bins. Find the note exactly, by one near the formant.
        let k = (700.0 / f0).round();
        let level = |c: &i32| amplitude(signal, k * f0 * 2f32.powf(*c as f32 / 24_000.0));
        let fine = (-20..=20).max_by(|a, b| level(a).total_cmp(&level(b))).unwrap();
        let f0 = f0 * 2f32.powf(fine as f32 / 24_000.0);
        // Through the same window as the harmonics, or the ends of a low note would count as noise.
        let (mut total, mut weight) = (0.0, 0.0);
        for (i, x) in tail(signal).iter().enumerate() {
            let window = 1.0 - (TAU * i as f32 / SR).cos();
            total += (x * window).powi(2) as f64;
            weight += window.powi(2) as f64;
        }
        let total = (total / weight) as f32;
        let harmonics: f32 =
            (1..).map(|k| k as f32 * f0).take_while(|&hz| hz < 8_000.0).map(|hz| amplitude(signal, hz).powi(2) / 2.0).sum();
        10.0 * ((total - harmonics).abs() / total).max(1e-10).log10()
    }

    /// An exactly periodic note, up to 4 kHz, with one formant and a strong fundamental.
    fn periodic(f0: f32, formant_hz: f32, seconds: f32) -> Vec<f32> {
        let mut out = vec![0.0; (seconds * SR) as usize];
        for k in (1..).take_while(|&k| k as f32 * f0 < 4_000.0) {
            let hz = k as f32 * f0;
            let level = 0.1 / (1.0 + ((hz - formant_hz) / 150.0).powi(2)) + if k == 1 { 0.2 } else { 0.0 };
            let step = std::f64::consts::TAU * f0 as f64 * k as f64 / SR as f64;
            for (i, x) in out.iter_mut().enumerate() {
                // The phase turns across the formant, as a resonance's does.
                *x += level * (step * i as f64 - ((hz - formant_hz) / 150.0).atan() as f64).cos() as f32;
            }
        }
        out
    }

    #[test]
    fn a_shifted_note_is_clean() {
        let mut worst = f32::MIN;
        for (f0, shift, formant) in [(E1, 7.0, 0.0), (E1, 12.0, 0.0), (A1, -5.0, 0.0), (G2, 4.0, 20.0), (G2, 0.0, -30.0), (220.0, 3.0, 0.0)]
        {
            let input = periodic(f0, 700.0, 1.6);
            let own = roughness(&input, f0);
            let rest = roughness(&run(&input, &only_shift(shift, formant)), f0 * 2f32.powf(shift / 12.0));
            println!("{f0} Hz by {shift}, {formant} %: {rest:.1} dB off the harmonics, the input {own:.1} dB");
            assert!(own < -50.0, "the input itself is {own} dB rough");
            worst = worst.max(rest);
        }
        assert!(worst < -28.0, "{worst} dB off the harmonics");
    }

    #[test]
    fn moving_the_formants_leaves_no_constant_offset() {
        let input = periodic(G2, 700.0, 1.6);
        for (shift, formant) in [(0.0, -30.0), (0.0, 30.0), (-7.0, -30.0), (7.0, 0.0)] {
            let out = run(&input, &only_shift(shift, formant));
            let offset = tail(&out).iter().sum::<f32>() / SR;
            assert!(offset.abs() < 1e-3, "{shift} st, {formant} %: {offset}");
        }
    }

    /// Noise and two notes at once, which the tracker can't follow.
    fn anything(n: usize) -> Vec<[f32; 2]> {
        let mut seed = 1u32;
        (0..n)
            .map(|i| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = (seed >> 8) as f32 / (1 << 24) as f32 - 0.5;
                let t = i as f32 / SR;
                let chord = 0.2 * ((TAU * 110.0 * t).sin() + (TAU * 138.6 * t).sin() + (TAU * 164.8 * t).sin());
                [chord + 0.2 * noise, 0.5 * chord - 0.1 * noise]
            })
            .collect()
    }

    /// At the default settings the output is the input, one latency late, with the crossover's
    /// phase shift and nothing else, whatever the input is.
    #[test]
    fn neutral_settings_pass_any_input_through() {
        let mut inputs = vec![anything(96_000)];
        inputs.push(bass(B0, 700.0, 2.0).iter().map(|&x| [x, x]).collect());
        for keep_low in [true, false] {
            for input in &inputs {
                let mut engine = Engine::new(SR);
                let mut split = TwoWay::<2>::new(SR, 120.0);
                let late = engine.latency();
                let settings = Settings { keep_low, ..Default::default() };
                let mut worst = 0.0f32;
                let mut expected = Vec::new();
                for (i, &x) in input.iter().enumerate() {
                    let out = engine.process(x, &settings);
                    expected.push([0, 1].map(|ch| split.split(ch, x[ch]).iter().sum::<f32>()));
                    if i >= late {
                        for ch in 0..2 {
                            worst = worst.max((out[ch] - expected[i - late][ch]).abs());
                        }
                    }
                }
                assert!(worst < 1e-5, "keep low {keep_low}: {worst}");
            }
        }
    }

    #[test]
    fn neutral_settings_are_flat() {
        for hz in [30.0, 60.0, 120.0, 250.0, 1_000.0, 5_000.0] {
            let input: Vec<f32> = (0..96_000).map(|i| 0.5 * (TAU * hz * (i % 48_000) as f32 / SR).sin()).collect();
            let off = db(rms(tail(&run(&input, &Settings::default()))) / rms(tail(&input)));
            assert!(off.abs() < 0.1, "{hz} Hz: {off} dB");
        }
    }

    #[test]
    fn back_at_no_shift_the_input_passes_through_again() {
        let input = anything(192_000);
        let mut engine = Engine::new(SR);
        let mut split = TwoWay::<2>::new(SR, 120.0);
        let late = engine.latency();
        let (mut expected, mut worst) = (Vec::new(), 0.0f32);
        for (i, &x) in input.iter().enumerate() {
            let shift = if (10_000..60_000).contains(&i) { 5.0 } else { 0.0 };
            let out = engine.process(x, &Settings { shift, ..Default::default() });
            expected.push(split.split(0, x[0]).iter().sum::<f32>());
            if i > 150_000 {
                worst = worst.max((out[0] - expected[i - late]).abs());
            }
        }
        assert!(worst < 1e-5, "{worst}");
    }

    #[test]
    fn low_band_is_the_dry_input() {
        // Well under the crossover, whatever the shift, only the delayed input is left.
        for (shift, formant) in [(0.0, 30.0), (0.0, -30.0), (7.0, 0.0), (-12.0, -30.0)] {
            let input = bass(E1, 700.0, 1.6);
            let settings = Settings { shift, formant, crossover_hz: 200.0, ..Default::default() };
            let out = run(&input, &settings);
            let late = Engine::new(SR).latency();
            let mut split = TwoWay::<1>::new(SR, 200.0);
            let dry: Vec<f32> = input.iter().map(|&x| split.split(0, x).iter().sum()).collect();
            let n = SR as usize;
            let end = out.len() - 10_000;
            // Compared as complex amplitudes, so in level and in phase.
            let bin = |signal: &[f32], from: usize| {
                let (mut re, mut im) = (0.0f64, 0.0f64);
                for i in 0..n {
                    let window = 1.0 - (std::f64::consts::TAU * i as f64 / n as f64).cos();
                    let (s, c) = (std::f64::consts::TAU * E1 as f64 * i as f64 / SR as f64).sin_cos();
                    re += signal[from + i] as f64 * window * c;
                    im += signal[from + i] as f64 * window * s;
                }
                (re, im)
            };
            let (a, b) = (bin(&out, end - n), bin(&dry, end - n - late));
            let error = db((((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt() / (b.0 * b.0 + b.1 * b.1).sqrt()) as f32);
            println!("{shift} st, {formant} %: {error:.1} dB");
            assert!(error < -20.0, "{shift} st, {formant} %: {error} dB from the dry fundamental");
        }
    }

    /// Two voices alone: the mix of everything less the lead.
    fn voices_alone(input: &[f32], settings: &Settings) -> Vec<[f32; 2]> {
        let none = Settings { harmonies: settings.harmonies.map(|h| Harmony { on: false, ..h }), ..*settings };
        let (with, without) = (run_stereo(input, settings), run_stereo(input, &none));
        with.iter().zip(&without).map(|(a, b)| [a[0] - b[0], a[1] - b[1]]).collect()
    }

    fn one_voice(interval: i32) -> Settings {
        let mut settings = Settings::default();
        settings.harmonies[0] = Harmony { on: true, interval, cents: 0.0, level_db: 0.0, pan: 0.0 };
        settings
    }

    #[test]
    fn harmony_stays_above_the_crossover() {
        for interval in [-12, -5, 7] {
            // An octave under the crossover's 200 Hz.
            let f0 = 100.0 / 2f32.powf(interval as f32 / 12.0);
            let input = bass(f0, 700.0, 1.6);
            let level = |keep_low| {
                let settings = Settings { keep_low, crossover_hz: 200.0, ..one_voice(interval) };
                let voice: Vec<f32> = voices_alone(&input, &settings).iter().map(|y| y[0]).collect();
                db(amplitude(&voice, 100.0))
            };
            let drop = level(true) - level(false);
            assert!(drop < -20.0, "{interval} semitones: only {drop} dB down");
        }
    }

    #[test]
    fn voices_land_on_their_interval() {
        for f0 in [E1, A1, G2] {
            let input = bass(f0, 700.0, 1.6);
            for (interval, detune) in [(-12, 0.0), (-5, 0.0), (4, 10.0), (7, 0.0), (12, -15.0)] {
                let mut settings = Settings { keep_low: false, ..one_voice(interval) };
                settings.harmonies[0].cents = detune;
                let target = f0 * 2f32.powf((interval as f32 + detune / 100.0) / 12.0);
                if target < 26.0 {
                    continue;
                }
                let voice: Vec<f32> = voices_alone(&input, &settings).iter().map(|y| y[0]).collect();
                let off = cents(pitch_of(&voice), target);
                assert!(off.abs() < 5.0, "{interval} semitones over {f0} Hz: {off} cents");
            }
        }
    }

    #[test]
    fn a_snapped_voice_stays_in_the_key() {
        // Four semitones up in C major: a major third over C, a minor third over D.
        for (note, semitones) in [(36, 4.0), (38, 3.0), (40, 3.0), (41, 4.0)] {
            let f0 = 440.0 * 2f32.powf((note - 69) as f32 / 12.0);
            let input = bass(f0, 700.0, 1.0);
            let settings = Settings { snap: Some((Scale::Major, 0)), ..one_voice(4) };
            let mut engine = Engine::new(SR);
            input.iter().for_each(|&x| _ = engine.process([x, x], &settings));
            assert_eq!(engine.shifts()[1], Some(semitones), "over MIDI {note}");
            // The interval counts from the shifted lead: up a tone, C plays D.
            let settings = Settings { shift: 2.0, ..settings };
            input.iter().for_each(|&x| _ = engine.process([x, x], &settings));
            let lead = note + 2;
            assert_eq!(engine.shifts()[1], Some((Scale::Major.nearest(0, lead + 4) - note) as f32), "over MIDI {lead}");
        }
    }

    #[test]
    fn pan_moves_a_voice_and_the_middle_is_full_level() {
        let input = bass(A1, 700.0, 2.0);
        let level = |pan: f32| {
            let mut settings = one_voice(7);
            settings.harmonies[0].pan = pan;
            let voice = voices_alone(&input, &settings);
            [0, 1].map(|ch| rms(tail(&voice.iter().map(|y| y[ch]).collect::<Vec<_>>())))
        };
        let ([l, r], [left, silent]) = (level(0.0), level(-1.0));
        assert!((l - r).abs() < 1e-6);
        assert!((db(left / l) - 3.01).abs() < 0.1, "{} dB", db(left / l));
        assert!(db(silent / l) < -80.0);
    }

    /// For a sound that is mostly formants. A lone strong fundamental is part of the envelope that
    /// stays, so a note shifted away from it gets quieter.
    #[test]
    fn the_level_stays_close() {
        for f0 in [A1, G2] {
            let input = pulses(f0, 700.0, 1.6);
            for (shift, formant) in [(-12.0, 0.0), (-5.0, 0.0), (7.0, 0.0), (12.0, 0.0), (0.0, -30.0), (0.0, 30.0)] {
                let off = db(rms(tail(&run(&input, &only_shift(shift, formant)))) / rms(tail(&input)));
                assert!(off.abs() < 3.0, "{f0} Hz, {shift} st, {formant} %: {off} dB");
            }
        }
    }

    #[test]
    fn mix_at_zero_is_the_input() {
        let input = anything(48_000);
        let mut neutral = Engine::new(SR);
        let mut mixed = Engine::new(SR);
        let mut settings = Settings { shift: 7.0, formant: 20.0, mix: 0.0, ..one_voice(12) };
        settings.harmonies[1].on = true;
        for &x in &input {
            let (a, b) = (neutral.process(x, &Settings { mix: 0.0, ..Default::default() }), mixed.process(x, &settings));
            assert_eq!(a, b);
        }
    }

    #[test]
    fn switching_a_voice_on_does_not_click() {
        let input: Vec<f32> = (0..96_000).map(|i| 0.5 * (TAU * 200.0 * (i % 48_000) as f32 / SR).sin()).collect();
        let mut engine = Engine::new(SR);
        let (mut last, mut steepest) = (0.0f32, 0.0f32);
        for (i, &x) in input.iter().enumerate() {
            let mut settings = one_voice(0);
            settings.harmonies[0].on = (i / 9_600) % 2 == 1;
            let y = engine.process([x, x], &settings)[0];
            steepest = steepest.max((y - last).abs());
            last = y;
        }
        // Both in phase would be twice the input's steepest step, 0.013.
        assert!(steepest < 0.04, "{steepest}");
    }

    #[test]
    fn the_latency_is_two_periods_of_the_lowest_note() {
        for rate in [44_100.0, 48_000.0, 96_000.0] {
            assert_eq!(Engine::new(rate).latency(), 2 * (rate / 25.0f32).ceil() as usize);
        }
    }

    #[test]
    fn stays_finite_at_the_extremes() {
        for rate in [44_100.0, 192_000.0] {
            for sign in [-1.0, 1.0] {
                let harmony = |cents| Harmony { on: true, interval: 12 * sign as i32, cents, level_db: 6.0, pan: sign };
                let settings = Settings {
                    shift: 12.0 * sign,
                    formant: -30.0 * sign,
                    harmonies: [harmony(100.0 * sign), harmony(0.0)],
                    snap: Some((Scale::Blues, 11)),
                    ..Default::default()
                };
                let mut engine = Engine::new(rate);
                for (i, x) in anything(rate as usize).into_iter().enumerate() {
                    let x = match i % 997 {
                        0 => [f32::NAN, f32::INFINITY],
                        1 => [f32::NEG_INFINITY, 1.0],
                        _ => x.map(|x| x * 8.0),
                    };
                    let y = engine.process(x, &settings);
                    assert!(y.iter().all(|y| y.is_finite() && y.abs() < 500.0), "{rate} Hz, sample {i}: {y:?}");
                }
            }
        }
    }

    #[test]
    fn processing_never_allocates() {
        let input = anything(20_000);
        let mut engine = Engine::new(SR);
        nice_assert_no_alloc::assert_no_alloc(|| {
            for (i, &x) in input.iter().enumerate() {
                let mut settings = one_voice(7);
                settings.shift = (i / 4_000) as f32 * 3.0 - 6.0;
                settings.formant = (i / 100) as f32 % 30.0;
                settings.snap = (i % 2_000 > 1_000).then_some((Scale::Minor, 4));
                engine.process(x, &settings);
            }
            engine.flush();
            engine.reset();
        });
    }
}
