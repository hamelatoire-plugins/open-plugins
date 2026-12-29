//! Runs the shifter the settings ask for: the grains (`shifter.rs`), for any sound, or the one that
//! follows the note (`crates/psola`), for a single note at a time (ADR 0015).
//!
//! Only the chosen one runs. Switching starts the other from silence, keeps the first playing until
//! the other has filled up, then crossfades. Every buffer is allocated in [`Engine::new`], so
//! [`Engine::process`] is safe to call on the audio thread.

use crate::shifter::{ratio_of, Settings, Shifter, MAX_CHANNELS, MAX_SEMITONES};
use psola::{Psola, Shift};

/// How long a shifter runs before it's heard: more than either one's latency, and the tenth of a
/// second the note is read from.
const WARM_SECONDS: f32 = 0.2;
const FADE_SECONDS: f32 = 0.02;

pub struct Engine {
    grains: Shifter,
    note: Psola,
    /// Whether the note shifter is the one chosen.
    follow: bool,
    /// How much of the note shifter is heard, 0 to 1.
    heard: f32,
    fade_step: f32,
    /// Samples left before the fade to the chosen shifter starts.
    warming: usize,
    warm_samples: usize,
}

impl Engine {
    pub fn new(sample_rate: f32, grain_ms: f32, follow: bool) -> Self {
        Self {
            grains: Shifter::new(sample_rate, grain_ms),
            note: Psola::new(sample_rate),
            follow,
            heard: if follow { 1.0 } else { 0.0 },
            fade_step: 1.0 / (FADE_SECONDS * sample_rate),
            warming: 0,
            warm_samples: (WARM_SECONDS * sample_rate) as usize,
        }
    }

    /// How late the chosen shifter's output is, in samples.
    pub fn latency(&self) -> usize {
        if self.follow {
            self.note.latency()
        } else {
            self.grains.latency()
        }
    }

    pub fn set_grain_ms(&mut self, grain_ms: f32) {
        self.grains.set_grain_ms(grain_ms);
    }

    /// Chooses the shifter: the one that follows the note, or the grains.
    pub fn set_follow(&mut self, follow: bool) {
        if follow == self.follow {
            return;
        }
        let was_running = if follow { self.note_runs() } else { self.grains_run() };
        self.follow = follow;
        self.warming = 0;
        if !was_running {
            if follow {
                self.note.reset();
            } else {
                self.grains.reset();
            }
            self.warming = self.warm_samples;
        }
    }

    pub fn reset(&mut self) {
        self.grains.reset();
        self.note.reset();
        self.heard = if self.follow { 1.0 } else { 0.0 };
        self.warming = 0;
    }

    fn note_runs(&self) -> bool {
        self.follow || self.heard > 0.0
    }

    fn grains_run(&self) -> bool {
        !self.follow || self.heard < 1.0
    }

    /// Takes one sample per channel and returns the shifted output and the input delayed by the
    /// latency, for the dry signal. Channels past `input.len()` are silent.
    pub fn process(&mut self, input: &[f32], settings: &Settings, wet: &mut [f32; MAX_CHANNELS], dry: &mut [f32; MAX_CHANNELS]) {
        if self.warming > 0 {
            self.warming -= 1;
        } else if self.follow {
            self.heard = (self.heard + self.fade_step).min(1.0);
        } else {
            self.heard = (self.heard - self.fade_step).max(0.0);
        }
        if self.grains_run() {
            self.grains.process(input, settings, wet, dry);
        }
        if self.note_runs() {
            let (note_wet, note_dry) = self.follow_note(input, settings.ratio);
            if self.heard >= 1.0 {
                (*wet, *dry) = (note_wet, note_dry);
            } else {
                for c in 0..MAX_CHANNELS {
                    wet[c] += (note_wet[c] - wet[c]) * self.heard;
                    dry[c] += (note_dry[c] - dry[c]) * self.heard;
                }
            }
        }
    }

    fn follow_note(&mut self, input: &[f32], ratio: f32) -> ([f32; MAX_CHANNELS], [f32; MAX_CHANNELS]) {
        let source: [f32; MAX_CHANNELS] = std::array::from_fn(|c| input.get(c).copied().unwrap_or(0.0));
        let mono = source.iter().sum::<f32>() / input.len().clamp(1, MAX_CHANNELS) as f32;
        let ratio = ratio.clamp(ratio_of(-MAX_SEMITONES), ratio_of(MAX_SEMITONES));
        // Going up, the formants go with the note, as they do in the grains: left where they are, an
        // octave up on a bass loses about 11 dB. Going down they stay, since moving them would cut
        // the grains short and lose the lows (ADR 0015).
        let shift = Shift { pitch: ratio, formant: ratio.max(1.0) };
        let mut voices = [[0.0; MAX_CHANNELS]; psola::VOICES];
        let dry = self.note.process(source, mono, &[Some(shift), None, None], &mut voices);
        (voices[0], dry)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pitch::PitchDetector;
    use std::f32::consts::TAU;

    const SR: f32 = 48_000.0;
    const B0: f32 = 30.868;
    const E1: f32 = 41.203;
    const A1: f32 = 55.0;

    /// A plucked bass note: eight harmonics, each fading faster than the one below. `fundamental`
    /// is the first one's share of its usual level, which is low on a weak low string.
    fn bass_note(hz: f32, fundamental: f32, seconds: f32) -> Vec<f32> {
        (0..(seconds * SR) as usize)
            .map(|i| {
                let t = i as f32 / SR;
                let harmonic = |k: i32| {
                    let level = if k == 1 { fundamental } else { (k as f32).powf(-1.2) };
                    level * (TAU * hz * k as f32 * t).sin() * (-(0.5 + 0.5 * k as f32) * t).exp()
                };
                0.25 * (1..=8).map(harmonic).sum::<f32>()
            })
            .collect()
    }

    fn settings(semitones: f32) -> Settings {
        Settings { ratio: ratio_of(semitones), ..Settings::default() }
    }

    fn step(engine: &mut Engine, x: f32, settings: &Settings) -> (f32, f32) {
        let (mut wet, mut dry) = ([0.0; 2], [0.0; 2]);
        engine.process(&[x, x], settings, &mut wet, &mut dry);
        (wet[0], dry[0])
    }

    fn run(input: &[f32], semitones: f32, follow: bool) -> Vec<f32> {
        let mut engine = Engine::new(SR, 60.0, follow);
        input.iter().map(|&x| step(&mut engine, x, &settings(semitones)).0).collect()
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|x| x * x).sum::<f32>() / x.len() as f32).sqrt()
    }

    /// How far the output is from `hz`, in cents. It reads below a low B an octave down.
    fn cents_off(output: &[f32], hz: f32) -> f32 {
        let mut detector = PitchDetector::new(SR, 12.0);
        let from = output.len() - detector.size();
        let heard = detector.detect(&output[from..]).expect("a pitch").freq;
        1200.0 * (heard / hz).log2()
    }

    #[test]
    fn low_bass_notes_land_on_their_pitch() {
        // The last two have the weak fundamental of a low string.
        for (hz, fundamental) in [(B0, 1.0), (A1, 1.0), (B0, 0.15), (E1, 0.15)] {
            let input = bass_note(hz, fundamental, 0.8);
            for semitones in [-12.0, -2.0, 7.0, 12.0, 24.0] {
                let off = cents_off(&run(&input, semitones, true), hz * ratio_of(semitones));
                assert!(off.abs() < 5.0, "{hz} Hz, fundamental {fundamental}, {semitones:+} st: {off:.1} cents off");
            }
        }
    }

    #[test]
    fn a_low_b_is_closer_than_with_the_grains() {
        // The gain over the grains at their default size, which hold less than two of its periods.
        let input = bass_note(B0, 1.0, 0.8);
        for semitones in [-12.0, -2.0, 12.0] {
            let target = B0 * ratio_of(semitones);
            let grains = cents_off(&run(&input, semitones, false), target).abs();
            let note = cents_off(&run(&input, semitones, true), target).abs();
            println!("{semitones:+} st: grains {grains:.1} cents off, following the note {note:.1}");
            assert!(grains > 20.0 && note < 5.0, "{semitones:+} st: grains {grains:.1} cents off, following the note {note:.1}");
        }
    }

    #[test]
    fn the_level_holds_at_every_shift() {
        for hz in [B0, E1] {
            let input = bass_note(hz, 1.0, 0.8);
            for semitones in [-12.0, -5.0, 7.0, 24.0] {
                let output = run(&input, semitones, true);
                let late = Engine::new(SR, 60.0, true).latency();
                let from = 24_000;
                let db = 20.0 * (rms(&output[from..from + 9_600]) / rms(&input[from - late..from - late + 9_600])).log10();
                assert!(db.abs() < 2.5, "{hz} Hz, {semitones:+} st: {db:.1} dB");
            }
        }
    }

    #[test]
    fn no_shift_passes_the_input_through_after_the_latency() {
        let input = bass_note(E1, 1.0, 1.0);
        let mut engine = Engine::new(SR, 60.0, true);
        let late = engine.latency();
        for i in 0..input.len() {
            let (wet, dry) = step(&mut engine, input[i], &settings(0.0));
            let want = if i >= late { input[i - late] } else { 0.0 };
            assert_eq!(dry, want, "dry sample {i}");
            assert!((wet - want).abs() < 1e-5, "sample {i}: {wet}, not {want}");
        }
    }

    #[test]
    fn with_follow_off_the_grains_are_untouched() {
        let input = bass_note(A1, 1.0, 1.0);
        let mut engine = Engine::new(SR, 60.0, false);
        let mut grains = Shifter::new(SR, 60.0);
        assert_eq!(engine.latency(), grains.latency());
        for &x in &input {
            let (mut wet, mut dry) = ([0.0; 2], [0.0; 2]);
            grains.process(&[x, x], &settings(7.0), &mut wet, &mut dry);
            assert_eq!(step(&mut engine, x, &settings(7.0)), (wet[0], dry[0]));
        }
    }

    #[test]
    fn switching_shifters_leaves_no_gap_and_no_click() {
        let input: Vec<f32> = (0..3 * 48_000).map(|i| 0.5 * (TAU * 110.0 * i as f32 / SR).sin()).collect();
        let mut engine = Engine::new(SR, 60.0, false);
        let mut output = Vec::new();
        for (i, &x) in input.iter().enumerate() {
            match i {
                48_000 => engine.set_follow(true),
                96_000 => engine.set_follow(false),
                _ => {}
            }
            output.push(step(&mut engine, x, &settings(0.0)).0);
        }
        let steepest = 0.5 * TAU * 110.0 / SR;
        for i in 24_000..output.len() {
            assert!((output[i] - output[i - 1]).abs() < 2.5 * steepest, "a click at {i}");
        }
        // The two are apart in time, so a fade between them may dip, but the sound goes on.
        for (k, block) in output[24_000..].as_chunks::<960>().0.iter().enumerate() {
            assert!(rms(block) > 0.03, "a gap in block {k}");
        }
    }

    #[test]
    fn stays_finite_on_noise_and_chords_at_the_extremes() {
        let mut state = 1u32;
        for semitones in [-24.0, 24.0] {
            let mut engine = Engine::new(SR, 60.0, true);
            for i in 0..96_000 {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = state as f32 / u32::MAX as f32 * 8.0 - 4.0;
                let t = i as f32 / SR;
                let chord = (TAU * 110.0 * t).sin() + (TAU * 138.6 * t).sin() + (TAU * 164.8 * t).sin();
                let (wet, dry) = step(&mut engine, if i < 48_000 { noise } else { chord }, &settings(semitones));
                assert!(wet.is_finite() && wet.abs() < 40.0 && dry.is_finite(), "{semitones:+} st, sample {i}: {wet}");
            }
        }
    }

    #[test]
    fn processing_never_allocates() {
        let mut engine = Engine::new(SR, 60.0, false);
        let input = bass_note(E1, 1.0, 1.0);
        nice_assert_no_alloc::assert_no_alloc(|| {
            for (i, &x) in input.iter().enumerate() {
                if i % 12_000 == 0 {
                    engine.set_follow(i % 24_000 == 0);
                }
                step(&mut engine, x, &settings(12.0));
            }
            engine.reset();
        });
    }
}
