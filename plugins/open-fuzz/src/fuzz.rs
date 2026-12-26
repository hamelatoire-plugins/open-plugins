//! The fuzz (ADR 0001, ported from the pedalboard's `Fuzz` in `src/effects.rs`, ADR 0018, ADR 0025,
//! ADR 0036 and ADR 0053): a transistor-style asymmetric clipper with a bias that sags with the
//! note, anti-aliased by ADAA and a 2x oversampler, a Tone low-pass and a Blend that brings the
//! clean bass back under the fuzz.

use crate::analogue::ln_cosh;
use crate::dsp::{db_to_gain, Biquad, Coeffs, Fade};
use crate::oversampling::{Aligned, Oversampler};

/// Two channels, as the rest of the plugin (the pedalboard's `MAX_CHANNELS`).
pub const MAX_CHANNELS: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FuzzSettings {
    pub on: bool,
    /// The clipper's gain, 0 to 1 (`fuzz_gain`).
    pub fuzz: f32,
    /// The Tone low-pass, 0 to 1 (`fuzz_tone_hz`).
    pub tone: f32,
    /// Clean low end under the fuzz (below `CLEAN_LOWS_HZ`), 0 to 1.
    pub blend: f32,
    pub level_db: f32,
    /// How far the note's own level sags the clipper's operating point, 0 to 1 (ADR 0036). At 0
    /// the clipper is the static curve.
    pub bias: f32,
}

/// The most the bias can move the clipper's operating point, in units of its recent output
/// (ADR 0036).
pub const BIAS_MAX: f32 = 0.15;
/// Low-passes the clipper's output so the even harmonics the bias adds fold back quieter (ADR 0036).
pub const ANTIALIAS_HZ: f32 = 9_000.0;
/// The coupling capacitor's charge rises fast on a loud note and bleeds back slowly (ADR 0036).
pub const BIAS_RISE_S: f32 = 0.005;
pub const BIAS_FALL_S: f32 = 0.25;
/// The clean blend is low-passed here: fuzz above, clean fundamental below.
pub const CLEAN_LOWS_HZ: f32 = 250.0;
/// Scales the clean blend, as in the pedalboard.
const BLEND_GAIN: f32 = 1.5;
/// The output level before the user's Level, as in the pedalboard.
const OUTPUT_TRIM: f32 = 0.6;

/// The fuzz's gain for a Fuzz setting.
pub fn fuzz_gain(fuzz: f32) -> f32 {
    3.0 * 100f32.powf(fuzz)
}

/// The fuzz's clipper: soft on one side and hard on the other, like a transistor fuzz.
pub fn fuzz_curve(x: f32) -> f32 {
    if x > 0.0 {
        (1.4 * x).tanh()
    } else {
        (x * 1.1).max(-0.75)
    }
}

/// An antiderivative of `fuzz_curve` that is 0 at 0, for anti-aliasing (ADR 0025). The negative
/// side is linear, so past its clip the antiderivative is a line.
pub fn fuzz_antiderivative(x: f32) -> f32 {
    if x > 0.0 {
        ln_cosh(1.4 * x) / 1.4
    } else {
        let knee = -0.75 / 1.1;
        if x >= knee {
            0.55 * x * x
        } else {
            0.55 * knee * knee - 0.75 * (x - knee)
        }
    }
}

pub fn tone_hz(tone: f32) -> f32 {
    500.0 * 16f32.powf(tone)
}

pub struct Fuzz {
    fade: Fade,
    sr: f32,
    dc: [Biquad; MAX_CHANNELS],
    tone: [Biquad; MAX_CHANNELS],
    lows: [[Biquad; 2]; MAX_CHANNELS],
    /// 2x oversampling of the clipper (ADR 0053). The wet path is `OVERSAMPLE_LATENCY` late.
    os: [Oversampler; MAX_CHANNELS],
    /// The dry path, delayed to line up with the wet one for the blend, the fade and the bypass.
    dry: [Aligned; MAX_CHANNELS],
    anti: [Biquad; MAX_CHANNELS],
    gain: f32,
    blend: f32,
    level: f32,
    /// The bias's operating-point shift per unit of charge, and its per-sample rates.
    bias_k: f32,
    bias_rise: f32,
    bias_fall: f32,
    /// The coupling capacitor's charge per channel, following the clipper's output level.
    charge: [f32; MAX_CHANNELS],
}

impl Fuzz {
    pub fn new(sr: f32) -> Self {
        Self {
            fade: Fade::new(false, sr),
            sr,
            dc: [Biquad::new(Coeffs::highpass(sr, 8.0, 0.707)); MAX_CHANNELS],
            tone: [Biquad::new(Coeffs::PASS); MAX_CHANNELS],
            lows: [[Biquad::new(Coeffs::lowpass(sr, CLEAN_LOWS_HZ, 0.707)); 2]; MAX_CHANNELS],
            os: [Oversampler::new(); MAX_CHANNELS],
            dry: [Aligned::default(); MAX_CHANNELS],
            anti: [Biquad::new(Coeffs::lowpass(sr, ANTIALIAS_HZ, 0.707)); MAX_CHANNELS],
            gain: 10.0,
            blend: 0.0,
            level: 1.0,
            bias_k: 0.0,
            bias_rise: 1.0 - (-1.0 / (BIAS_RISE_S * sr)).exp(),
            bias_fall: 1.0 - (-1.0 / (BIAS_FALL_S * sr)).exp(),
            charge: [0.0; MAX_CHANNELS],
        }
    }

    pub fn set(&mut self, s: &FuzzSettings) {
        self.fade.set(s.on);
        self.gain = fuzz_gain(s.fuzz);
        self.blend = s.blend;
        self.level = db_to_gain(s.level_db) * OUTPUT_TRIM;
        self.bias_k = BIAS_MAX * s.bias;
        let tone = Coeffs::lowpass(self.sr, tone_hz(s.tone), 0.707);
        for t in &mut self.tone {
            t.set(tone);
        }
    }

    /// Runs one frame (one sample per channel) in place. Allocation-free. The output is
    /// `OVERSAMPLE_LATENCY` samples late whether the fuzz is on, off or fading, so the latency the
    /// plugin reports never changes.
    pub fn process(&mut self, frame: &mut [f32]) {
        let fade = self.fade.next();
        for (c, x) in frame.iter_mut().enumerate().take(MAX_CHANNELS) {
            let dry = self.dry[c].process(*x);
            if fade == 0.0 {
                *x = dry;
                continue;
            }
            // The operating point moves with the charge: a loud note shifts the clipper and a
            // decaying one lets it relax, the fuzz's sputter (ADR 0036). Bias 0 leaves the input.
            let u = *x * self.gain - self.bias_k * self.charge[c];
            let clipped = self.os[c].process(u, fuzz_curve, fuzz_antiderivative);
            let r = clipped.abs();
            let k = if r > self.charge[c] { self.bias_rise } else { self.bias_fall };
            self.charge[c] += (r - self.charge[c]) * k;
            let fuzzed = self.anti[c].process(self.tone[c].process(self.dc[c].process(clipped)));
            let first = self.lows[c][0].process(dry);
            let clean_lows = self.lows[c][1].process(first);
            let out = fuzzed * self.level + clean_lows * self.blend * BLEND_GAIN;
            *x = dry + (out - dry) * fade;
        }
    }

    pub fn reset(&mut self) {
        for b in self.dc.iter_mut().chain(&mut self.tone).chain(self.lows.iter_mut().flatten()) {
            b.reset();
        }
        for o in &mut self.os {
            o.reset();
        }
        for d in &mut self.dry {
            d.reset();
        }
        for a in &mut self.anti {
            a.reset();
        }
        self.charge = [0.0; MAX_CHANNELS];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oversampling::OVERSAMPLE_LATENCY;

    const SR: f32 = 48_000.0;

    fn settings(on: bool, bias: f32) -> FuzzSettings {
        FuzzSettings { on, fuzz: 0.5, tone: 0.5, blend: 0.5, level_db: 0.0, bias }
    }

    fn sine(hz: f32, n: usize, amp: f32) -> Vec<f32> {
        (0..n).map(|i| amp * (std::f32::consts::TAU * hz * i as f32 / SR).sin()).collect()
    }

    fn run(f: &mut Fuzz, input: &[f32]) -> Vec<f32> {
        input
            .iter()
            .map(|&x| {
                let mut frame = [x, x];
                f.process(&mut frame);
                frame[0]
            })
            .collect()
    }

    /// Off, the only change is the reported latency, so the host lines the track up sample for sample.
    #[test]
    fn off_is_a_bit_exact_bypass_delayed_by_the_latency() {
        let mut f = Fuzz::new(SR);
        f.set(&settings(false, 1.0));
        let input = sine(41.2, 4_800, 0.8);
        let output = run(&mut f, &input);
        assert_eq!(output[..OVERSAMPLE_LATENCY], [0.0; OVERSAMPLE_LATENCY]);
        assert_eq!(output[OVERSAMPLE_LATENCY..], input[..input.len() - OVERSAMPLE_LATENCY]);
    }

    /// The clipper's round trip, from an impulse, is the reported latency.
    #[test]
    fn the_round_trip_is_the_reported_latency() {
        let mut os = Oversampler::new();
        let output: Vec<f32> = (0..200)
            .map(|k| {
                let pair = os.up(if k == 100 { 1.0 } else { 0.0 });
                os.down(pair)
            })
            .collect();
        let peak = (0..output.len()).max_by(|&a, &b| output[a].abs().total_cmp(&output[b].abs())).unwrap();
        assert_eq!(peak - 100, OVERSAMPLE_LATENCY);
    }

    /// The footswitch's fade mixes two signals with the same delay, so the timing never jumps.
    #[test]
    fn switching_on_fades_from_the_delayed_input() {
        let input = sine(2_000.0, 1_000, 0.8);
        let mut f = Fuzz::new(SR);
        f.set(&settings(false, 1.0));
        run(&mut f, &input[..500]);
        f.set(&settings(true, 1.0));
        let first = run(&mut f, &input[500..501])[0];
        let delayed = input[500 - OVERSAMPLE_LATENCY];
        // The 10 ms fade's first step lets in 1/480 of the fuzz.
        assert!((first - delayed).abs() < 0.01, "{first} against {delayed}");
    }

    #[test]
    fn output_stays_finite_at_the_extremes() {
        let mut f = Fuzz::new(SR);
        f.set(&FuzzSettings { on: true, fuzz: 1.0, tone: 1.0, blend: 1.0, level_db: 12.0, bias: 1.0 });
        let input = sine(41.2, 4_800, 3.0);
        assert!(run(&mut f, &input).iter().all(|y| y.is_finite()));
    }

    #[test]
    fn bias_changes_a_steady_note() {
        let input = sine(41.2, 19_200, 0.5);
        let render = |bias: f32| {
            let mut f = Fuzz::new(SR);
            f.set(&settings(true, bias));
            run(&mut f, &input)
        };
        let (flat, biased) = (render(0.0), render(1.0));
        let diff: f32 = flat.iter().zip(&biased).map(|(a, b)| (a - b).abs()).sum();
        assert!(diff > 1.0, "bias made no difference: {diff}");
    }
}
