//! What runs on the audio thread: the expander itself, its filters and delay, the listen modes
//! and the meters. Everything allocates in `new()`, so the per-sample paths are safe on the
//! audio thread.

use nice_plug::prelude::Enum;
use std::f32::consts::{PI, TAU};

/// Energy below this counts as silence, so the width never divides by zero.
const ENERGY_FLOOR: f32 = 1e-10;
/// The longest delay the Delay parameter reaches, in milliseconds.
pub const MAX_DELAY_MS: f32 = 30.0;
/// At full Delay depth, the delay sweeps this far either side of its setting, as a fraction.
pub const MOD_RANGE: f32 = 0.5;
/// How fast the delay sweeps, in hertz. Slow, so it decorrelates without audible vibrato.
pub const MOD_RATE_HZ: f32 = 0.37;
/// The Q at no resonance (a Butterworth response) and at full resonance.
pub const MIN_Q: f32 = std::f32::consts::FRAC_1_SQRT_2;
pub const MAX_Q: f32 = 6.0;
/// The Q of the high-pass that makes the lows mono: critically damped, so a panned sound leans as
/// little as it can to the wrong side below the cutoff (ADR 0015).
pub const MONO_LOWS_Q: f32 = 0.5;
/// How long the mono lows take to switch on or off, in seconds.
const MONO_LOWS_FADE_S: f32 = 0.03;

/// Mid and side of a stereo pair, scaled so a mono signal's mid equals each channel.
pub fn mid_side(left: f32, right: f32) -> (f32, f32) {
    (0.5 * (left + right), 0.5 * (left - right))
}

/// The Q for a Resonance from 0 to 1, rising evenly in octaves of bandwidth.
pub fn resonance_to_q(resonance: f32) -> f32 {
    MIN_Q * (MAX_Q / MIN_Q).powf(resonance.clamp(0.0, 1.0))
}

/// A filter whose states are both under this (-400 dB) is cleared, so it decays to exact silence
/// and never into subnormals.
const SILENCE: f32 = 1e-20;

/// A two-pole state-variable filter in its topology-preserving form (Zavalishin, Simper), so
/// its cutoff can move every few samples without clicks.
#[derive(Clone, Copy, Default)]
pub struct Svf {
    g: f32,
    k: f32,
    a1: f32,
    ic1: f32,
    ic2: f32,
}

/// What a [`Svf::tick`] returns.
pub struct SvfOut {
    pub low: f32,
    pub high: f32,
}

impl Svf {
    pub fn new(sample_rate: f32, cutoff: f32, q: f32) -> Self {
        let mut f = Self::default();
        f.set(sample_rate, cutoff, q);
        f
    }

    pub fn set(&mut self, sample_rate: f32, cutoff: f32, q: f32) {
        // Keep the cutoff below Nyquist, where tan() blows up.
        let cutoff = cutoff.clamp(1.0, 0.49 * sample_rate);
        self.g = (PI * cutoff / sample_rate).tan();
        self.k = 1.0 / q.max(0.1);
        self.a1 = 1.0 / (1.0 + self.g * (self.g + self.k));
    }

    pub fn reset(&mut self) {
        self.ic1 = 0.0;
        self.ic2 = 0.0;
    }

    pub fn tick(&mut self, x: f32) -> SvfOut {
        let v1 = self.a1 * (self.ic1 + self.g * (x - self.ic2));
        let v2 = self.ic2 + self.g * v1;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        // Together: clearing one alone would stop the other's decay and leave a tiny constant.
        if self.ic1.abs() < SILENCE && self.ic2.abs() < SILENCE {
            self.ic1 = 0.0;
            self.ic2 = 0.0;
        }
        SvfOut { low: v2, high: x - self.k * v1 - v2 }
    }
}

/// The magnitude of the band the expander widens, at `freq`: a two-pole high-pass at `high_pass`
/// times a two-pole low-pass at `low_pass`, both with quality `q`. For drawing.
pub fn band_gain(freq: f32, high_pass: f32, low_pass: f32, q: f32) -> f32 {
    let two_pole = |x: f32| 1.0 / ((1.0 - x * x).powi(2) + (x / q).powi(2)).sqrt();
    let h = high_pass / freq;
    let l = freq / low_pass;
    two_pole(h) * two_pole(l)
}

/// How much of the side is left at `freq` with the lows made mono below `mono_hz`. For drawing.
pub fn mono_lows_gain(freq: f32, mono_hz: f32) -> f32 {
    1.0 / (1.0 + (mono_hz / freq).powi(2))
}

/// A delay line read with linear interpolation, long enough for the longest swept delay.
pub struct DelayLine {
    buffer: Vec<f32>,
    write: usize,
}

impl DelayLine {
    pub fn new(max_samples: usize) -> Self {
        Self { buffer: vec![0.0; max_samples + 2], write: 0 }
    }

    pub fn reset(&mut self) {
        self.buffer.fill(0.0);
        self.write = 0;
    }

    /// Writes `x` and returns what was written `delay` samples ago.
    pub fn tick(&mut self, x: f32, delay: f32) -> f32 {
        let len = self.buffer.len();
        self.buffer[self.write] = x;
        let delay = delay.clamp(0.0, (len - 2) as f32);
        let whole = delay.floor();
        let frac = delay - whole;
        let a = self.buffer[(self.write + len - whole as usize) % len];
        let b = self.buffer[(self.write + len - whole as usize - 1) % len];
        self.write = (self.write + 1) % len;
        a + (b - a) * frac
    }
}

/// The settings the expander reads for one sample, already smoothed.
#[derive(Clone, Copy, Debug)]
pub struct Settings {
    /// How loud the new side is, from 0 to 1: 1 makes it as loud as the band it comes from.
    pub depth: f32,
    /// How much of the input's own side is kept, from 0 (mono) through 1 to 2.
    pub width: f32,
    /// The delay of the new side, in milliseconds.
    pub delay_ms: f32,
    /// How far the delay sweeps, from 0 to 1.
    pub delay_depth: f32,
    /// Takes the lows out of the whole side, below [`Expander::set_mono_lows`]'s frequency.
    pub mono_lows: bool,
}

/// Builds a side signal out of the mid, and adds it to the input's own side. The mid is
/// band-limited, delayed and added to the left and taken from the right, so the two channels get
/// complementary comb filters and sound wider, while their sum, the mid, is untouched: the
/// result folds down to mono exactly as the input does. The mono lows only take away from the side,
/// so they don't change that either.
pub struct Expander {
    sample_rate: f32,
    high_pass: Svf,
    low_pass: Svf,
    delay: DelayLine,
    lfo_phase: f32,
    /// The side's own high-pass, and how far it's faded in, from 0 to 1.
    mono_lows: Svf,
    mono_mix: f32,
    mono_step: f32,
    /// Set by `new` and `reset`: the switch starts where it is instead of fading there.
    settle: bool,
}

impl Expander {
    pub fn new(sample_rate: f32) -> Self {
        let max_ms = MAX_DELAY_MS * (1.0 + MOD_RANGE);
        Self {
            sample_rate,
            high_pass: Svf::new(sample_rate, 100.0, MIN_Q),
            low_pass: Svf::new(sample_rate, 8000.0, MIN_Q),
            delay: DelayLine::new((max_ms / 1000.0 * sample_rate).ceil() as usize + 1),
            lfo_phase: 0.0,
            mono_lows: Svf::new(sample_rate, 120.0, MONO_LOWS_Q),
            mono_mix: 0.0,
            mono_step: 1.0 / (MONO_LOWS_FADE_S * sample_rate),
            settle: true,
        }
    }

    pub fn reset(&mut self) {
        self.high_pass.reset();
        self.low_pass.reset();
        self.delay.reset();
        self.lfo_phase = 0.0;
        self.mono_lows.reset();
        self.settle = true;
    }

    /// Moves the band. Cheap enough to call every few samples while a knob turns.
    pub fn set_band(&mut self, high_pass: f32, low_pass: f32, q: f32) {
        self.high_pass.set(self.sample_rate, high_pass, q);
        self.low_pass.set(self.sample_rate, low_pass, q);
    }

    /// Moves the frequency the lows are mono below, as [`Self::set_band`] moves the band.
    pub fn set_mono_lows(&mut self, hz: f32) {
        self.mono_lows.set(self.sample_rate, hz, MONO_LOWS_Q);
    }

    pub fn process(&mut self, left: f32, right: f32, s: Settings) -> (f32, f32) {
        let (mid, side) = mid_side(left, right);
        let band = self.low_pass.tick(self.high_pass.tick(mid).high).low;

        let sweep = 1.0 + MOD_RANGE * s.delay_depth * (TAU * self.lfo_phase).sin();
        self.lfo_phase += MOD_RATE_HZ / self.sample_rate;
        if self.lfo_phase >= 1.0 {
            self.lfo_phase -= 1.0;
        }
        let delay = s.delay_ms / 1000.0 * self.sample_rate * sweep;
        let new_side = self.delay.tick(band, delay);

        let mut side = side * s.width + new_side * s.depth;
        // It always runs, so it's ready when the switch fades in. Off, the side is untouched.
        let high = self.mono_lows.tick(side).high;
        let target = if s.mono_lows { 1.0 } else { 0.0 };
        self.mono_mix = if self.settle { target } else { self.mono_mix + (target - self.mono_mix).clamp(-self.mono_step, self.mono_step) };
        self.settle = false;
        if self.mono_mix > 0.0 {
            side += (high - side) * self.mono_mix;
        }
        (mid + side, mid - side)
    }
}

/// What the plugin sends to its output. The meters always show the stereo result.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Listen {
    #[id = "stereo"]
    #[name = "Stereo"]
    Stereo,
    #[id = "mono"]
    #[name = "Mono"]
    Mono,
    #[id = "side"]
    #[name = "Side"]
    Side,
}

impl Listen {
    pub fn apply(self, left: f32, right: f32) -> (f32, f32) {
        let (mid, side) = mid_side(left, right);
        match self {
            Listen::Stereo => (left, right),
            Listen::Mono => (mid, mid),
            Listen::Side => (side, side),
        }
    }
}

/// Peaks of left and right, and the width (side energy over mid energy) over a running mean.
pub struct StereoMeter {
    keep: f32,
    mm: f32,
    ss: f32,
    peaks: [f32; 2],
}

impl StereoMeter {
    /// `seconds` is the integration time of the width.
    pub fn new(sample_rate: f32, seconds: f32) -> Self {
        Self { keep: (-1.0 / (sample_rate * seconds)).exp(), mm: 0.0, ss: 0.0, peaks: [0.0; 2] }
    }

    pub fn reset(&mut self) {
        self.mm = 0.0;
        self.ss = 0.0;
        self.peaks = [0.0; 2];
    }

    pub fn push(&mut self, left: f32, right: f32) {
        let (mid, side) = mid_side(left, right);
        let k = self.keep;
        self.mm = k * self.mm + (1.0 - k) * mid * mid;
        self.ss = k * self.ss + (1.0 - k) * side * side;
        self.peaks[0] = self.peaks[0].max(left.abs());
        self.peaks[1] = self.peaks[1].max(right.abs());
    }

    /// The peaks of L and R since the last call, as gains, and starts over.
    pub fn take_peaks(&mut self) -> [f32; 2] {
        std::mem::take(&mut self.peaks)
    }

    /// 0 for mono, 1 when the side is as loud as the mid, above 1 when it's louder.
    pub fn width(&self) -> f32 {
        if self.mm + self.ss < ENERGY_FLOOR {
            return 0.0;
        }
        (self.ss / self.mm.max(ENERGY_FLOOR)).min(100.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn sine(freq: f32, i: usize) -> f32 {
        (TAU * freq * i as f32 / SR).sin()
    }

    /// The RMS of `signal` over its second half, after the filters settle.
    fn rms(signal: &[f32]) -> f32 {
        let tail = &signal[signal.len() / 2..];
        (tail.iter().map(|x| x * x).sum::<f32>() / tail.len() as f32).sqrt()
    }

    fn settings(depth: f32) -> Settings {
        Settings { depth, width: 1.0, delay_ms: 8.0, delay_depth: 0.5, mono_lows: false }
    }

    /// Runs one second of a mono sine through a fresh expander, and returns its output.
    fn expand(freq: f32, s: Settings) -> Vec<(f32, f32)> {
        let mut e = Expander::new(SR);
        e.set_band(200.0, 5000.0, MIN_Q);
        (0..SR as usize).map(|i| e.process(sine(freq, i), sine(freq, i), s)).collect()
    }

    #[test]
    fn the_mono_sum_is_untouched_at_any_setting() {
        let mut e = Expander::new(SR);
        e.set_mono_lows(400.0);
        e.set_band(80.0, 12_000.0, resonance_to_q(1.0));
        let mut s = Settings { depth: 1.0, width: 2.0, delay_ms: 23.0, delay_depth: 1.0, mono_lows: false };
        let mut seed = 7u32;
        for i in 0..20_000 {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let (l, r) = (sine(440.0, i), seed as f32 / u32::MAX as f32 - 0.5);
            s.mono_lows = (i / 4_000) % 2 == 1;
            let (out_l, out_r) = e.process(l, r, s);
            assert!(((out_l + out_r) - (l + r)).abs() < 1e-5, "sample {i}");
        }
    }

    #[test]
    fn no_depth_and_full_width_pass_the_input_through() {
        let mut e = Expander::new(SR);
        let s = Settings { depth: 0.0, width: 1.0, delay_ms: 10.0, delay_depth: 1.0, mono_lows: false };
        for i in 0..1000 {
            let (l, r) = (sine(300.0, i), 0.3 * sine(1000.0, i));
            let (out_l, out_r) = e.process(l, r, s);
            assert!((out_l - l).abs() < 1e-6 && (out_r - r).abs() < 1e-6);
        }
    }

    #[test]
    fn no_width_and_no_depth_make_it_mono() {
        let mut e = Expander::new(SR);
        let s = Settings { depth: 0.0, width: 0.0, delay_ms: 10.0, delay_depth: 0.0, mono_lows: false };
        let (l, r) = e.process(0.8, 0.2, s);
        assert_eq!((l, r), (0.5, 0.5));
    }

    #[test]
    fn a_mono_tone_in_the_band_comes_out_wide() {
        let out = expand(1000.0, settings(1.0));
        let mut meter = StereoMeter::new(SR, 0.3);
        out.iter().for_each(|&(l, r)| meter.push(l, r));
        assert!(meter.width() > 0.2, "width {}", meter.width());
        let left: Vec<f32> = out.iter().map(|o| o.0).collect();
        let right: Vec<f32> = out.iter().map(|o| o.1).collect();
        // The comb filters lift one channel and cut the other.
        assert!((rms(&left) - rms(&right)).abs() > 0.05);
    }

    #[test]
    fn a_mono_tone_outside_the_band_stays_mono() {
        for freq in [25.0, 20_000.0] {
            let out = expand(freq, settings(1.0));
            let side: Vec<f32> = out.iter().map(|&(l, r)| mid_side(l, r).1).collect();
            assert!(rms(&side) < 0.05, "{freq} Hz side {}", rms(&side));
        }
    }

    #[test]
    fn depth_scales_the_new_side() {
        let side = |depth| {
            let out = expand(1000.0, Settings { delay_depth: 0.0, ..settings(depth) });
            rms(&out.iter().map(|&(l, r)| mid_side(l, r).1).collect::<Vec<_>>())
        };
        let (half, full) = (side(0.5), side(1.0));
        assert!((full / half - 2.0).abs() < 0.01, "{half} {full}");
        // A sine in the middle of the band comes out at about its own level.
        assert!((full - 1.0 / 2f32.sqrt()).abs() < 0.05, "{full}");
    }

    /// Nothing but exact zeros leaves below this. It sits above the subnormals (under 1.2e-38), so
    /// a decay toward them fails here even on a CPU set to flush them to zero.
    const QUIETEST: f32 = 1e-35;

    /// Whether `y` is an exact zero or at least [`QUIETEST`], read from its bits. CI runs the Intel
    /// tests under Rosetta, where `y == 0.0` came out false for an exact zero on two runs: the
    /// failure printed `0e0`, from the same memory the comparison read. An integer comparison doesn't
    /// use the floating-point flags. Without its sign, a float's bits sort as its value does.
    fn silent_or_audible(y: f32) -> bool {
        let magnitude = y.to_bits() & !(1 << 31);
        magnitude == 0 || (QUIETEST.to_bits()..=f32::MAX.to_bits()).contains(&magnitude)
    }

    #[test]
    fn only_exact_zeros_and_audible_samples_pass_the_silent_tail_check() {
        for y in [0.0, -0.0, QUIETEST, -QUIETEST, 1e-20, -1.0, f32::MAX] {
            assert!(silent_or_audible(y), "{y:e}");
        }
        for y in [f32::from_bits(1), 1e-40, -1e-40, f32::MIN_POSITIVE, 0.99e-35, -0.99e-35, f32::INFINITY, f32::NAN] {
            assert!(!silent_or_audible(y), "{y:e}");
        }
    }

    #[test]
    fn a_silent_tail_decays_to_zero_not_to_subnormals() {
        // The quietest Output setting.
        let output_gain = 10f32.powf(-24.0 / 20.0);
        for (sample_rate, high_pass, low_pass) in [(48_000.0, 150.0, 8000.0), (48_000.0, 20.0, 1000.0), (192_000.0, 2000.0, 20_000.0)] {
            for resonance in [0.0, 1.0] {
                for (depth, width, delay_ms, delay_depth) in [(0.5, 1.0, 8.0, 0.0), (0.01, 0.0, 0.5, 1.0), (1.0, 2.0, 30.0, 1.0)] {
                    let mut e = Expander::new(sample_rate);
                    e.set_band(high_pass, low_pass, resonance_to_q(resonance));
                    // The quietest one with the slowest mono lows too.
                    e.set_mono_lows(40.0);
                    let s = Settings { depth, width, delay_ms, delay_depth, mono_lows: width != 1.0 };
                    for i in 0..4_800 {
                        e.process(sine(440.0, i), 0.5 * sine(1000.0, i), s);
                    }
                    // The slowest band here, 20 Hz at full resonance, would take about 9 s to reach the subnormals.
                    let silence = 10 * sample_rate as usize;
                    let mut last = 0.0f32;
                    for i in 0..silence {
                        let (l, r) = e.process(0.0, 0.0, s);
                        for listen in [Listen::Stereo, Listen::Mono, Listen::Side] {
                            let (l, r) = listen.apply(l, r);
                            for y in [l * output_gain, r * output_gain] {
                                assert!(
                                    silent_or_audible(y),
                                    "{y:e} ({:#010x}) at {i}, {listen:?}, band {high_pass} to {low_pass} Hz, resonance {resonance}, {s:?}",
                                    y.to_bits()
                                );
                                last = y;
                            }
                        }
                    }
                    assert_eq!(last.to_bits() & !(1 << 31), 0, "still sounding after {silence} samples");
                }
            }
        }
    }

    /// A tone in the left channel only, through the mono lows at 120 Hz: the levels of L and R.
    fn panned(freq: f32, mono_lows: bool) -> (f32, f32) {
        let mut e = Expander::new(SR);
        let s = Settings { depth: 0.0, width: 1.0, delay_ms: 8.0, delay_depth: 0.0, mono_lows };
        let out: Vec<(f32, f32)> = (0..SR as usize).map(|i| e.process(sine(freq, i), 0.0, s)).collect();
        let level = |f: fn(&(f32, f32)) -> f32| rms(&out.iter().map(f).collect::<Vec<_>>());
        (level(|o| o.0), level(|o| o.1))
    }

    fn side_db(freq: f32) -> f32 {
        let mut e = Expander::new(SR);
        let s = Settings { depth: 0.0, width: 1.0, delay_ms: 8.0, delay_depth: 0.0, mono_lows: true };
        let side: Vec<f32> = (0..SR as usize).map(|i| e.process(sine(freq, i), -sine(freq, i), s).0).collect();
        20.0 * (rms(&side) * 2f32.sqrt()).log10()
    }

    #[test]
    fn the_mono_lows_take_the_low_side_out_and_leave_the_rest() {
        for freq in [30.0, 60.0, 120.0, 480.0, 5_000.0] {
            let (measured, drawn) = (side_db(freq), 20.0 * mono_lows_gain(freq, 120.0).log10());
            assert!((measured - drawn).abs() < 0.1, "{freq} Hz: {measured} dB, drawn as {drawn}");
        }
        assert!(side_db(30.0) < -24.0 && side_db(60.0) < -13.9 && side_db(1_000.0) > -0.2);
    }

    #[test]
    fn a_panned_sound_becomes_mono_in_the_lows_and_never_swaps_sides_above_them() {
        let lean = |freq| {
            let (l, r) = panned(freq, true);
            20.0 * (l / r).log10()
        };
        assert!(lean(30.0).abs() < 1.0, "{}", lean(30.0));
        for freq in [125.0, 150.0, 240.0, 1_000.0] {
            assert!(lean(freq) > 0.0, "{freq} Hz leans {} dB to the left", lean(freq));
        }
        // Off, a sound on the left stays only there.
        assert!(panned(30.0, false).1 < 1e-6);
    }

    #[test]
    fn switching_the_mono_lows_fades_and_ends_exactly_off() {
        let s = |mono_lows| Settings { depth: 0.0, width: 1.0, delay_ms: 8.0, delay_depth: 0.0, mono_lows };
        let mut e = Expander::new(SR);
        let mut last = 0.0;
        for i in 0..24_000 {
            let on = (6_000..12_000).contains(&i);
            let (l, r) = (0.5 * sine(60.0, i), -0.5 * sine(60.0, i));
            let out = e.process(l, r, s(on)).0;
            // A 60 Hz sine at this level moves 0.004 a sample.
            assert!((out - last).abs() < 0.006, "{last} to {out} at {i}");
            last = out;
            if !(6_000..13_441).contains(&i) {
                assert_eq!(out, l, "{i}");
            }
        }
        // A project that opens with it on starts there.
        let mut e = Expander::new(SR);
        e.process(0.5, -0.5, s(true));
        assert_eq!(e.mono_mix, 1.0);
    }

    #[test]
    fn the_delay_line_delays_by_whole_and_fractional_samples() {
        let mut d = DelayLine::new(16);
        let out: Vec<f32> = (0..8).map(|i| d.tick(i as f32, 3.0)).collect();
        assert_eq!(out, [0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 4.0]);
        let mut d = DelayLine::new(16);
        let out: Vec<f32> = (0..6).map(|i| d.tick(i as f32, 2.5)).collect();
        assert!((out[5] - 2.5).abs() < 1e-6, "{out:?}");
    }

    #[test]
    fn the_filters_pass_their_own_side() {
        let run = |freq: f32, high: bool| {
            let mut f = Svf::new(SR, 1000.0, MIN_Q);
            let out: Vec<f32> = (0..SR as usize)
                .map(|i| {
                    let o = f.tick(sine(freq, i));
                    if high {
                        o.high
                    } else {
                        o.low
                    }
                })
                .collect();
            rms(&out) * 2f32.sqrt()
        };
        assert!(run(100.0, false) > 0.98 && run(10_000.0, false) < 0.02);
        assert!(run(10_000.0, true) > 0.98 && run(100.0, true) < 0.02);
        // Butterworth: 3 dB down at the cutoff.
        assert!((run(1000.0, false) - std::f32::consts::FRAC_1_SQRT_2).abs() < 0.01);
    }

    #[test]
    fn band_gain_matches_the_filters() {
        assert!((band_gain(1000.0, 100.0, 10_000.0, MIN_Q) - 1.0).abs() < 0.02);
        assert!((band_gain(100.0, 100.0, 1e6, MIN_Q) - MIN_Q).abs() < 1e-3);
        assert!(band_gain(20.0, 200.0, 5000.0, MIN_Q) < 0.02);
    }

    #[test]
    fn resonance_runs_from_butterworth_to_max_q() {
        assert!((resonance_to_q(0.0) - MIN_Q).abs() < 1e-6);
        assert!((resonance_to_q(1.0) - MAX_Q).abs() < 1e-4);
    }

    #[test]
    fn listen_modes() {
        assert_eq!(Listen::Stereo.apply(0.8, 0.2), (0.8, 0.2));
        assert_eq!(Listen::Mono.apply(0.8, 0.2), (0.5, 0.5));
        let (s, s2) = Listen::Side.apply(0.8, 0.2);
        assert!((s - 0.3).abs() < 1e-6 && s == s2);
    }

    #[test]
    fn the_width_meter_reads_mono_as_zero_and_one_channel_as_full() {
        let mut m = StereoMeter::new(SR, 0.3);
        (0..SR as usize).for_each(|i| m.push(sine(440.0, i), sine(440.0, i)));
        assert!(m.width() < 1e-3);
        let mut m = StereoMeter::new(SR, 0.3);
        (0..SR as usize).for_each(|i| m.push(sine(440.0, i), 0.0));
        assert!((m.width() - 1.0).abs() < 1e-3);
        assert_eq!(StereoMeter::new(SR, 0.3).width(), 0.0);
        let mut m = StereoMeter::new(SR, 0.3);
        m.push(0.5, -0.25);
        assert_eq!(m.take_peaks(), [0.5, 0.25]);
        assert_eq!(m.take_peaks(), [0.0, 0.0]);
    }
}
