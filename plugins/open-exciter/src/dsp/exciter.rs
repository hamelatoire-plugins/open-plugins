//! The exciter's signal path, with no dependency on the plugin framework, so the tests drive
//! it directly. See `docs/adr/0001-high-band-parallel-exciter.md`.
//!
//! ```text
//! in ─┬──────────────────────────────────────────────── dry ─┐
//!     └─ HP(crossover) ─ ×drive ─ shaper(x + bias) ─ DC block ─ ×amount ─┴─ + ─ ×output
//! ```
//!
//! The exciter only ever sees the band above the crossover, so the low end passes through
//! untouched: the bass fundamental never reaches the shaper and so never makes harmonics.

use std::f32::consts::FRAC_1_SQRT_2;

/// The most channels the exciter processes (a stereo pair).
pub const MAX_CHANNELS: usize = 2;

/// A filter whose states are both under this (-400 dB) is cleared, so it decays to exact silence
/// and never into subnormals.
const SILENCE: f32 = 1e-20;

/// A second-order biquad (transposed direct form II), with the RBJ high-pass and low-pass
/// formulas. Two of them in series make a fourth-order Linkwitz-Riley split.
#[derive(Debug, Clone, Copy, Default)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    /// A Butterworth-Q high-pass at `hz`.
    fn high_pass(hz: f32, sample_rate: f32) -> Self {
        let (cos_w, alpha) = Self::angle(hz, sample_rate, FRAC_1_SQRT_2);
        let a0 = 1.0 + alpha;
        Self {
            b0: (1.0 + cos_w) / 2.0 / a0,
            b1: -(1.0 + cos_w) / a0,
            b2: (1.0 + cos_w) / 2.0 / a0,
            a1: -2.0 * cos_w / a0,
            a2: (1.0 - alpha) / a0,
            ..Self::default()
        }
    }

    /// Takes another filter's response and keeps its own state, so it can change while playing.
    fn retune(&mut self, to: Self) {
        *self = Self { z1: self.z1, z2: self.z2, ..to };
    }

    fn angle(hz: f32, sample_rate: f32, q: f32) -> (f32, f32) {
        let hz = hz.clamp(10.0, sample_rate * 0.45);
        let w = 2.0 * std::f32::consts::PI * hz / sample_rate;
        (w.cos(), w.sin() / (2.0 * q))
    }

    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        // Together: clearing one alone would stop the other's decay and leave a tiny constant.
        if self.z1.abs() < SILENCE && self.z2.abs() < SILENCE {
            self.reset();
        }
        y
    }

    fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }
}

/// A fourth-order (two cascaded Butterworth) high-pass at `hz`.
#[derive(Debug, Clone, Copy, Default)]
struct HighPass4 {
    first: Biquad,
    second: Biquad,
}

impl HighPass4 {
    /// Moves the cutoff and keeps the state.
    fn set_cutoff(&mut self, hz: f32, sample_rate: f32) {
        let stage = Biquad::high_pass(hz, sample_rate);
        self.first.retune(stage);
        self.second.retune(stage);
    }

    fn process(&mut self, x: f32) -> f32 {
        self.second.process(self.first.process(x))
    }

    fn reset(&mut self) {
        self.first.reset();
        self.second.reset();
    }
}

/// Settings the exciter takes each control block.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// Where the band the exciter works on starts, in Hz.
    pub crossover_hz: f32,
    /// Gain into the shaper, linear. 1.0 is 0 dB.
    pub drive: f32,
    /// Offset before the shaper: non-zero makes it lopsided, which adds even harmonics.
    pub bias: f32,
    /// How much of the generated harmonics are mixed back in, 0 to 1.
    pub amount: f32,
    /// Output gain, linear.
    pub output: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self { crossover_hz: 1500.0, drive: 1.0, bias: 0.0, amount: 0.0, output: 1.0 }
    }
}

/// The shaper: `tanh` with an optional offset, minus its value at zero so silence stays
/// silent, and divided by its slope at zero so a small signal comes out at unity gain.
/// `drive` sets how hard the input is pushed into the knee.
pub fn shape(x: f32, drive: f32, bias: f32) -> f32 {
    let k = drive.max(1e-6);
    let offset = (k * bias).tanh();
    let slope = k;
    ((k * (x + bias)).tanh() - offset) / slope
}

/// Harmonics for a stereo or mono pair of channels, one exciter per channel.
pub struct Exciter {
    sample_rate: f32,
    crossover_hz: f32,
    band: [HighPass4; MAX_CHANNELS],
    /// A second-order high-pass after the shaper, at 20 Hz, to take out the offset it leaves.
    dc: [Biquad; MAX_CHANNELS],
    settings: Settings,
}

impl Exciter {
    pub fn new(sample_rate: f32) -> Self {
        let settings = Settings::default();
        let mut exciter = Self {
            sample_rate,
            crossover_hz: 0.0,
            band: [HighPass4::default(); MAX_CHANNELS],
            dc: [Biquad::high_pass(20.0, sample_rate); MAX_CHANNELS],
            settings,
        };
        exciter.set_crossover(settings.crossover_hz);
        exciter
    }

    fn set_crossover(&mut self, hz: f32) {
        if (hz - self.crossover_hz).abs() < f32::EPSILON {
            return;
        }
        self.crossover_hz = hz;
        for band in &mut self.band {
            band.set_cutoff(hz, self.sample_rate);
        }
    }

    /// Takes new settings. The crossover is rebuilt here, so call this once per control
    /// block, not per sample.
    pub fn update(&mut self, settings: &Settings) {
        self.set_crossover(settings.crossover_hz);
        self.settings = *settings;
    }

    pub fn reset(&mut self) {
        for band in &mut self.band {
            band.reset();
        }
        for dc in &mut self.dc {
            dc.reset();
        }
    }

    /// Processes one frame, one sample per channel, in place. With `amount` at zero the frame
    /// comes back exactly as it went in (apart from the output gain), so a bypassed exciter
    /// is bit-exact.
    pub fn process(&mut self, frame: &mut [f32]) {
        let s = self.settings;
        for (ch, sample) in frame.iter_mut().enumerate().take(MAX_CHANNELS) {
            let dry = if sample.is_finite() { *sample } else { 0.0 };
            // The band the shaper sees is only the part above the crossover.
            let high = self.band[ch].process(dry);
            let shaped = shape(high, s.drive, s.bias);
            let excited = self.dc[ch].process(shaped);
            let wet = if excited.is_finite() { excited } else { 0.0 };
            *sample = (dry + wet * s.amount) * s.output;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn sine(hz: f32, amplitude: f32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| amplitude * (2.0 * std::f32::consts::PI * hz * i as f32 / SR).sin())
            .collect()
    }

    /// Runs a mono signal through the exciter with the given settings.
    fn run(settings: Settings, input: &[f32]) -> Vec<f32> {
        let mut exciter = Exciter::new(SR);
        exciter.update(&settings);
        input
            .iter()
            .map(|&x| {
                let mut frame = [x, x];
                exciter.process(&mut frame);
                frame[0]
            })
            .collect()
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    fn hot() -> Settings {
        Settings { drive: 8.0, bias: 0.15, amount: 1.0, ..Settings::default() }
    }

    #[test]
    fn zero_amount_is_a_bit_exact_bypass() {
        let input = sine(440.0, 0.5, 4800);
        let out = run(Settings { drive: 8.0, bias: 0.3, amount: 0.0, ..Settings::default() }, &input);
        assert_eq!(out, input);
    }

    #[test]
    fn the_bass_fundamental_is_left_alone() {
        // E1 and a 60 Hz tone sit far below the 1.5 kHz crossover, so the exciter's own
        // output must have almost no energy there, even with everything turned up.
        let input = sine(41.2, 0.5, 48_000);
        let out = run(hot(), &input);
        let added: Vec<f32> = out.iter().zip(&input).map(|(o, i)| o - i).collect();
        let added_db = 20.0 * (rms(&added) / rms(&input)).log10();
        assert!(added_db < -40.0, "the exciter added {added_db:.1} dB of low end");
    }

    #[test]
    fn a_high_tone_gets_harmonics_above_it() {
        // A 3 kHz tone through the shaper makes energy at 6 kHz, which a sine doesn't have.
        let input = sine(3000.0, 0.3, 48_000);
        let out = run(hot(), &input);
        let added: Vec<f32> = out.iter().zip(&input).map(|(o, i)| o - i).collect();
        let added_rms = rms(&added);
        assert!(added_rms > 0.01, "no harmonics were added: {added_rms}");
        let at_second_harmonic = goertzel(&added, 6000.0);
        assert!(at_second_harmonic > 0.001, "no energy at 6 kHz: {at_second_harmonic}");
    }

    /// The amplitude of one frequency in a signal, by the Goertzel algorithm.
    fn goertzel(x: &[f32], hz: f32) -> f32 {
        let w = 2.0 * std::f32::consts::PI * hz / SR;
        let coeff = 2.0 * w.cos();
        let (mut s1, mut s2) = (0.0_f32, 0.0_f32);
        for &v in x {
            let s0 = v + coeff * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        (s1 * s1 + s2 * s2 - coeff * s1 * s2).max(0.0).sqrt() / (x.len() as f32 / 2.0)
    }

    #[test]
    fn shaper_is_silent_at_zero_and_unity_for_small_signals() {
        assert_eq!(shape(0.0, 4.0, 0.0), 0.0);
        let small = 1e-4;
        let gain = shape(small, 4.0, 0.0) / small;
        assert!((gain - 1.0).abs() < 1e-3, "small-signal gain {gain}");
    }

    #[test]
    fn non_finite_input_is_silence_and_output_stays_finite() {
        let mut exciter = Exciter::new(SR);
        exciter.update(&hot());
        for x in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e30, -1e30] {
            let mut frame = [x, x];
            exciter.process(&mut frame);
            assert!(frame.iter().all(|v| v.is_finite()), "input {x} gave {frame:?}");
        }
    }

    #[test]
    fn moving_the_crossover_keeps_the_sound_going() {
        let settings = |hz| Settings { crossover_hz: hz, amount: 1.0, ..Settings::default() };
        let mut moved = Exciter::new(48_000.0);
        moved.update(&settings(1_500.0));
        let mut still = Exciter::new(48_000.0);
        still.update(&settings(1_500.0));
        for i in 0..4_800 {
            if i == 2_400 {
                moved.update(&settings(1_501.0));
            }
            let x = 0.5 * (std::f32::consts::TAU * 3_000.0 * i as f32 / 48_000.0).sin();
            let (mut a, mut b) = ([x], [x]);
            moved.process(&mut a);
            still.process(&mut b);
            // 1 Hz changes next to nothing. Starting the filters from silence would click.
            assert!((a[0] - b[0]).abs() < 0.005, "{} and {} at sample {i}", a[0], b[0]);
        }
    }
}
