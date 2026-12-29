//! The engine: the LFO turned into gains for the tremolo or the auto-pan (ADR 0003), the
//! optional band split for the harmonic tremolo and the steady lows (ADRs 0005 and 0016), the
//! optical response (ADR 0016), and the slews that keep every change click-free with no latency
//! (ADR 0006).

use crate::lfo::{shape_value, Lfo, Rate, Shape, Transport};
use pedal_blocks::Photocell;
use std::f32::consts::{FRAC_PI_2, PI, SQRT_2};

pub const MAX_CHANNELS: usize = 2;
pub const MIN_CROSSOVER_HZ: f32 = 150.0;
pub const MAX_CROSSOVER_HZ: f32 = 5_000.0;
/// How long the gains take to follow the LFO: short enough not to blunt a fast square, long
/// enough that a hard edge, a new shape or a new mode doesn't click.
pub const GAIN_SLEW_MS: f32 = 1.5;
/// How long switching the band split (the harmonic mode or the steady lows) on or off crossfades for.
pub const SPLIT_FADE_MS: f32 = 20.0;

/// Flushes values that would decay into denormals.
#[inline]
pub fn flush(x: f32) -> f32 {
    if x.abs() < 1e-20 {
        0.0
    } else {
        x
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// The level goes up and down.
    Tremolo,
    /// The sound moves between the left and the right.
    Pan,
}

/// The settings that change at most once a block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlockSettings {
    pub mode: Mode,
    pub shape: Shape,
    pub rate: Rate,
    pub harmonic: bool,
    /// The LFO drives a lamp and a photocell instead of the gain itself (ADR 0016).
    pub optical: bool,
    /// The low band holds still and only the high band moves (ADR 0016).
    pub steady_lows: bool,
}

impl BlockSettings {
    /// Whether the sound is split in two bands.
    pub fn splits(&self) -> bool {
        self.harmonic || self.steady_lows
    }
}

impl Default for BlockSettings {
    fn default() -> Self {
        Self { mode: Mode::Tremolo, shape: Shape::Sine, rate: Rate::Hz(4.0), harmonic: false, optical: false, steady_lows: false }
    }
}

/// The smoothed settings for one sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SampleSettings {
    /// 0 to 1.
    pub depth: f32,
    /// How much the jumps in the shape are rounded off, 0 to 1.
    pub smooth: f32,
    /// How far ahead the right channel's LFO runs, in cycles (0 to 1).
    pub offset: f32,
    pub crossover_hz: f32,
    pub output_gain: f32,
}

impl Default for SampleSettings {
    fn default() -> Self {
        Self { depth: 0.5, smooth: 0.1, offset: 0.0, crossover_hz: 800.0, output_gain: 1.0 }
    }
}

/// The tremolo's gain at an LFO value (-1 to 1): 1 at the top of the LFO, `1 - depth` at the
/// bottom. It never goes above 1, so the tremolo never makes anything louder.
#[inline]
pub fn tremolo_gain(value: f32, depth: f32) -> f32 {
    1.0 - depth * (1.0 - value) * 0.5
}

/// The left and right gains at a pan position (-1 left to 1 right): the side the sound moves
/// towards stays at unity and the other falls along a quarter cosine, so the centre is
/// transparent and nothing gets louder.
#[inline]
pub fn pan_gains(position: f32) -> [f32; 2] {
    [(position.max(0.0) * FRAC_PI_2).cos(), ((-position).max(0.0) * FRAC_PI_2).cos()]
}

/// The gains the LFO asks for at one sample.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Gains {
    /// Each channel's gain when the sound isn't split.
    whole: [f32; 2],
    /// Each band's, `[band][channel]`: band 0 is the low band, band 1 the high band.
    bands: [[f32; 2]; 2],
}

/// The gains to aim for at the LFO's value (-1 to 1) on each channel.
fn target_gains(block: &BlockSettings, s: &SampleSettings, values: [f32; 2], channels: usize) -> Gains {
    let depth = s.depth.clamp(0.0, 1.0);
    let [mut whole, mut against] = [[1.0; 2]; 2];
    if block.mode == Mode::Pan && channels >= 2 {
        let p = depth * values[0];
        (whole, against) = (pan_gains(p), pan_gains(-p));
    } else {
        // A tremolo, and an auto-pan on a mono track, which has nowhere to pan to.
        for c in 0..channels.min(MAX_CHANNELS) {
            whole[c] = tremolo_gain(values[c], depth);
            against[c] = tremolo_gain(-values[c], depth);
        }
    }
    // In the harmonic mode the high band goes down while the low band goes up.
    let low = if block.steady_lows { [1.0; 2] } else { whole };
    let high = if block.steady_lows && !block.harmonic { whole } else { against };
    Gains { whole, bands: [low, high] }
}

/// How many steps a cycle takes when the optical response is worked out ahead of time.
const SETTLE_STEPS: f64 = 96.0;
/// How long the photocell takes to forget where it started, in seconds: five of its slow falls.
const SETTLE_S: f64 = 0.75;

/// The optical response on one channel (ADR 0016): the LFO drives a lamp, and a photocell that
/// sees it turns the sound down. The cell answers light fast and darkness slowly, so the dips
/// are quick and the swells slow.
#[derive(Clone, Copy, Debug)]
pub struct Optical {
    cell: Photocell,
    /// Where in its cycle the LFO was at the last sample, 0 to 1.
    phase: f64,
}

impl Optical {
    /// The response as if the LFO had been running at `hz` for a while when it reaches
    /// `position`, so it starts at its full swing. `sample_rate` is how often `value` is then called.
    pub fn settled(shape: Shape, position: f64, smooth: f32, hz: f64, sample_rate: f32) -> Self {
        let hz = hz.max(1e-3);
        let cycles = (SETTLE_S * hz).ceil().max(2.0);
        let mut optical = Self { cell: Photocell::new((hz * SETTLE_STEPS) as f32), phase: 0.0 };
        let steps = (cycles * SETTLE_STEPS).min(8_192.0) as usize;
        for i in (1..=steps).rev() {
            optical.value(shape, position - i as f64 / SETTLE_STEPS, smooth);
        }
        optical.cell.set_sample_rate(sample_rate);
        optical
    }

    /// The LFO's value (-1 to 1) at a position (in cycles), as the photocell passes it on.
    #[inline]
    pub fn value(&mut self, shape: Shape, position: f64, smooth: f32) -> f32 {
        // The lamp is brightest where the level is lowest.
        let lamp = 0.5 - 0.5 * shape_value(shape, position, smooth);
        let phase = position.rem_euclid(1.0);
        // Only a step back of more than half a cycle is a new cycle: a synced LFO is set from the
        // song's position at each block, which can put it back by a rounding error.
        let new_cycle = phase + 0.5 < self.phase;
        self.phase = phase;
        let dip = if shape == Shape::Random {
            // Each cycle has its own level, so its swing isn't brought back up to the full depth.
            self.cell.follow(lamp)
        } else {
            self.cell.dip(lamp, new_cycle)
        };
        1.0 - 2.0 * dip
    }
}

/// A state-variable filter's coefficients (the trapezoidal form, so the crossover can move
/// without clicks).
#[derive(Clone, Copy, Debug, Default)]
struct SvfCoeffs {
    a1: f32,
    a2: f32,
    a3: f32,
}

impl SvfCoeffs {
    /// A Butterworth (Q of 1/sqrt 2) low and high pass at `hz`.
    fn butterworth(hz: f32, sample_rate: f32) -> Self {
        let g = (PI * hz.clamp(10.0, 0.45 * sample_rate) / sample_rate).tan();
        let a1 = 1.0 / (1.0 + g * (g + SQRT_2));
        let a2 = g * a1;
        Self { a1, a2, a3: g * a2 }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Svf {
    ic1: f32,
    ic2: f32,
}

impl Svf {
    /// One sample in, the low and high pass out.
    #[inline]
    fn tick(&mut self, x: f32, k: &SvfCoeffs) -> (f32, f32) {
        let v3 = x - self.ic2;
        let v1 = k.a1 * self.ic1 + k.a2 * v3;
        let v2 = self.ic2 + k.a2 * self.ic1 + k.a3 * v3;
        self.ic1 = flush(2.0 * v1 - self.ic1);
        self.ic2 = flush(2.0 * v2 - self.ic2);
        (v2, x - SQRT_2 * v1 - v2)
    }
}

/// A fourth-order Linkwitz-Riley crossover: two Butterworths in a row for each band, so the
/// bands add back up to the input's level at every frequency (ADR 0005).
#[derive(Clone, Copy, Debug, Default)]
struct Crossover {
    first: Svf,
    low: Svf,
    high: Svf,
}

impl Crossover {
    #[inline]
    fn split(&mut self, x: f32, k: &SvfCoeffs) -> (f32, f32) {
        let (lp, hp) = self.first.tick(x, k);
        (self.low.tick(lp, k).0, self.high.tick(hp, k).1)
    }
}

/// What the editor shows after a sample.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    /// The LFO's position, in cycles.
    pub position: f64,
    /// The gains as applied, `[band][channel]`.
    pub gain: [[f32; 2]; 2],
    /// How far the band split (the harmonic mode or the steady lows) is faded in, 0 to 1.
    pub split: f32,
}

/// The gains at rest.
const UNITY: Gains = Gains { whole: [1.0; 2], bands: [[1.0; 2]; 2] };

pub struct Tremolo {
    sample_rate: f32,
    lfo: Lfo,
    block: BlockSettings,
    crossovers: [Crossover; MAX_CHANNELS],
    coeffs: SvfCoeffs,
    coeffs_hz: f32,
    /// The LFO's rate for the block, in Hz.
    hz: f64,
    /// Each channel's photocell while the optical response is on. `None` until the first sample
    /// that needs it, which starts it settled.
    optical: Option<[Optical; MAX_CHANNELS]>,
    /// The gains as applied, slewing towards the LFO's.
    gain: Gains,
    slew: f32,
    split: f32,
    split_step: f32,
}

impl Tremolo {
    pub fn new(sample_rate: f32) -> Self {
        let sample_rate = if sample_rate.is_finite() && sample_rate > 0.0 { sample_rate } else { 48_000.0 };
        let hz = SampleSettings::default().crossover_hz;
        Self {
            sample_rate,
            lfo: Lfo::default(),
            block: BlockSettings::default(),
            crossovers: [Crossover::default(); MAX_CHANNELS],
            coeffs: SvfCoeffs::butterworth(hz, sample_rate),
            coeffs_hz: hz,
            hz: 0.0,
            optical: None,
            gain: UNITY,
            slew: 1.0 - (-1000.0 / (GAIN_SLEW_MS * sample_rate)).exp(),
            split: 0.0,
            split_step: 1000.0 / (SPLIT_FADE_MS * sample_rate),
        }
    }

    pub fn reset(&mut self) {
        self.lfo.reset();
        self.crossovers = [Crossover::default(); MAX_CHANNELS];
        self.optical = None;
        self.gain = UNITY;
        self.split = if self.block.splits() { 1.0 } else { 0.0 };
    }

    pub fn set_block(&mut self, block: &BlockSettings, transport: &Transport) {
        self.block = *block;
        self.hz = block.rate.hz(transport.tempo());
        self.lfo.begin_block(block.rate, transport, self.sample_rate);
        if !block.optical {
            self.optical = None;
        }
    }

    pub fn lfo_position(&self) -> f64 {
        self.lfo.position()
    }

    /// Processes one sample of each channel (one or two).
    pub fn process(&mut self, s: &SampleSettings, input: &[f32], output: &mut [f32]) -> Frame {
        let channels = input.len().min(output.len()).min(MAX_CHANNELS);
        let position = self.lfo.advance();
        let values = self.lfo_values(s, position, channels);
        let target = target_gains(&self.block, s, values, channels);
        let slew = |g: &mut f32, t: f32| {
            let d = t - *g;
            // Snap the last step, so the gain lands exactly on its target (unity at depth 0).
            *g = if d.abs() < 1e-6 { t } else { *g + self.slew * d };
        };
        for c in 0..MAX_CHANNELS {
            slew(&mut self.gain.whole[c], target.whole[c]);
            for band in 0..2 {
                slew(&mut self.gain.bands[band][c], target.bands[band][c]);
            }
        }

        let goal = if self.block.splits() { 1.0 } else { 0.0 };
        self.split = if self.split < goal { (self.split + self.split_step).min(goal) } else { (self.split - self.split_step).max(goal) };
        let hz = if s.crossover_hz.is_finite() { s.crossover_hz.clamp(MIN_CROSSOVER_HZ, MAX_CROSSOVER_HZ) } else { 800.0 };
        if hz != self.coeffs_hz {
            self.coeffs = SvfCoeffs::butterworth(hz, self.sample_rate);
            self.coeffs_hz = hz;
        }
        let gain_out = if s.output_gain.is_finite() { s.output_gain } else { 1.0 };

        for c in 0..channels {
            let x = if input[c].is_finite() { input[c] } else { 0.0 };
            // The crossover always runs, so its state is ready when the split fades in.
            let (low, high) = self.crossovers[c].split(x, &self.coeffs);
            let plain = x * self.gain.whole[c];
            let y = if self.split == 0.0 {
                plain
            } else {
                let split = low * self.gain.bands[0][c] + high * self.gain.bands[1][c];
                plain + self.split * (split - plain)
            };
            output[c] = flush(y * gain_out);
        }
        Frame { position, gain: self.gain.bands, split: self.split }
    }

    /// The LFO's value for each channel, through its photocell when the response is optical.
    fn lfo_values(&mut self, s: &SampleSettings, position: f64, channels: usize) -> [f32; 2] {
        let smooth = s.smooth.clamp(0.0, 1.0);
        let shape = self.block.shape;
        let at = |c: usize| position + (s.offset as f64) * c as f64;
        let mut values = [0.0; 2];
        if self.block.optical {
            let (hz, sample_rate) = (self.hz, self.sample_rate);
            let cells =
                self.optical.get_or_insert_with(|| std::array::from_fn(|c| Optical::settled(shape, at(c), smooth, hz, sample_rate)));
            for (c, cell) in cells.iter_mut().enumerate() {
                values[c] = cell.value(shape, at(c), smooth);
            }
        } else {
            for (c, value) in values.iter_mut().enumerate().take(channels) {
                *value = shape_value(shape, at(c), smooth);
            }
        }
        values
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lfo::Division;

    const SR: f32 = 48_000.0;

    fn engine(block: BlockSettings) -> Tremolo {
        let mut t = Tremolo::new(SR);
        t.set_block(&block, &Transport::default());
        t.reset();
        t
    }

    fn noise(n: usize, seed: u32) -> Vec<f32> {
        let mut x = seed.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
        (0..n)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                x as f32 / u32::MAX as f32 * 2.0 - 1.0
            })
            .collect()
    }

    fn run(t: &mut Tremolo, s: &SampleSettings, left: &[f32], right: Option<&[f32]>) -> (Vec<f32>, Vec<f32>) {
        let mut out = (Vec::new(), Vec::new());
        for (i, &l) in left.iter().enumerate() {
            let mut y = [0.0; 2];
            match right {
                Some(r) => {
                    t.process(s, &[l, r[i]], &mut y);
                }
                None => {
                    t.process(s, &[l], &mut y[..1]);
                }
            }
            out.0.push(y[0]);
            out.1.push(y[1]);
        }
        out
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    fn sine(hz: f32, n: usize) -> Vec<f32> {
        (0..n).map(|i| (std::f32::consts::TAU * hz * i as f32 / SR).sin()).collect()
    }

    #[test]
    fn depth_zero_is_bit_transparent() {
        for mode in [Mode::Tremolo, Mode::Pan] {
            for shape in Shape::ALL {
                let mut t = engine(BlockSettings { mode, shape, rate: Rate::Hz(7.0), harmonic: false, ..Default::default() });
                let s = SampleSettings { depth: 0.0, offset: 0.5, ..Default::default() };
                let (left, right) = (noise(4_000, 1), noise(4_000, 2));
                let (l, r) = run(&mut t, &s, &left, Some(&right));
                assert_eq!(l, left, "{mode:?} {shape:?}");
                assert_eq!(r, right, "{mode:?} {shape:?}");
            }
        }
    }

    #[test]
    fn full_depth_tremolo_swings_from_silence_to_unity() {
        let mut t = engine(BlockSettings { rate: Rate::Hz(2.0), ..Default::default() });
        let s = SampleSettings { depth: 1.0, ..Default::default() };
        let (l, _) = run(&mut t, &s, &vec![1.0; 48_000], None);
        // A sine LFO at 2 Hz: the top a quarter in, the bottom three quarters in.
        assert!((l[6_000] - 1.0).abs() < 1e-3, "{}", l[6_000]);
        assert!(l[18_000].abs() < 1e-3, "{}", l[18_000]);
        assert!(l.iter().all(|y| *y <= 1.0 + 1e-6 && *y >= -1e-6));
    }

    #[test]
    fn stereo_offset_moves_the_right_channel() {
        let mut t = engine(BlockSettings { rate: Rate::Hz(2.0), ..Default::default() });
        let s = SampleSettings { depth: 1.0, offset: 0.5, ..Default::default() };
        let dc = vec![1.0; 24_000];
        let (l, r) = run(&mut t, &s, &dc, Some(&dc));
        // Half a cycle apart, one channel is up while the other is down.
        assert!(l[6_000] > 0.99 && r[6_000] < 0.01);
        assert!(l[18_000] < 0.01 && r[18_000] > 0.99);
        // With no offset both channels move together.
        let mut t = engine(BlockSettings { rate: Rate::Hz(2.0), shape: Shape::Random, ..Default::default() });
        let s = SampleSettings { depth: 1.0, offset: 0.0, ..Default::default() };
        let (l, r) = run(&mut t, &s, &dc, Some(&dc));
        assert_eq!(l, r);
    }

    #[test]
    fn auto_pan_moves_the_sound_between_the_sides() {
        let mut t = engine(BlockSettings { mode: Mode::Pan, rate: Rate::Hz(2.0), ..Default::default() });
        let s = SampleSettings { depth: 1.0, ..Default::default() };
        let dc = vec![1.0; 24_000];
        let (l, r) = run(&mut t, &s, &dc, Some(&dc));
        // At the LFO's top it's hard right, at its bottom hard left, and through the middle centred.
        assert!(l[6_000] < 1e-3 && (r[6_000] - 1.0).abs() < 1e-3);
        assert!((l[18_000] - 1.0).abs() < 1e-3 && r[18_000] < 1e-3);
        assert!((l[12_000] - 1.0).abs() < 1e-3 && (r[12_000] - 1.0).abs() < 1e-3);
        assert!(l.iter().chain(&r).all(|y| *y <= 1.0 + 1e-6));
    }

    #[test]
    fn auto_pan_on_mono_is_a_tremolo() {
        let mut t = engine(BlockSettings { mode: Mode::Pan, rate: Rate::Hz(2.0), ..Default::default() });
        let s = SampleSettings { depth: 1.0, ..Default::default() };
        let (l, _) = run(&mut t, &s, &vec![1.0; 24_000], None);
        assert!((l[6_000] - 1.0).abs() < 1e-3 && l[18_000] < 1e-3);
    }

    #[test]
    fn crossover_bands_add_back_up_to_a_flat_level() {
        // With the gains at unity the split signal keeps the input's level at every frequency.
        let mut t = engine(BlockSettings { harmonic: true, ..Default::default() });
        let s = SampleSettings { depth: 0.0, crossover_hz: 800.0, ..Default::default() };
        for hz in [50.0, 200.0, 800.0, 3_000.0, 12_000.0] {
            let x = sine(hz, 48_000);
            let (l, _) = run(&mut t, &s, &x, None);
            let ratio = rms(&l[24_000..]) / rms(&x[24_000..]);
            assert!((ratio - 1.0).abs() < 0.01, "{hz} Hz: {ratio}");
        }
    }

    #[test]
    fn harmonic_mode_moves_the_bands_in_opposite_directions() {
        let mut t = engine(BlockSettings { harmonic: true, rate: Rate::Hz(1.0), ..Default::default() });
        let s = SampleSettings { depth: 1.0, crossover_hz: 800.0, ..Default::default() };
        // Lows are loud at the LFO's top and highs at its bottom.
        let level_at = |t: &mut Tremolo, hz: f32, phase: f64| {
            t.reset();
            let x = sine(hz, 48_000);
            let (l, _) = run(t, &s, &x, None);
            let at = (phase * 48_000.0) as usize;
            rms(&l[at - 1_200..at + 1_200])
        };
        let low_top = level_at(&mut t, 80.0, 0.25);
        let low_bottom = level_at(&mut t, 80.0, 0.75);
        let high_top = level_at(&mut t, 8_000.0, 0.25);
        let high_bottom = level_at(&mut t, 8_000.0, 0.75);
        assert!(low_top > 0.6 && low_bottom < 0.1, "{low_top} {low_bottom}");
        assert!(high_top < 0.1 && high_bottom > 0.6, "{high_top} {high_bottom}");
    }

    #[test]
    fn switching_harmonic_mode_crossfades() {
        let mut t = engine(BlockSettings::default());
        let s = SampleSettings { depth: 0.0, ..Default::default() };
        let x = sine(1_000.0, 4_800);
        run(&mut t, &s, &x, None);
        t.set_block(&BlockSettings { harmonic: true, ..Default::default() }, &Transport::default());
        let (l, _) = run(&mut t, &s, &x, None);
        let biggest_step = l.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
        // A 1 kHz sine moves at most 0.131 a sample; a click would add a jump on top.
        assert!(biggest_step < 0.14, "{biggest_step}");
    }

    #[test]
    fn hard_edges_and_mode_changes_do_not_click() {
        // A square at full depth with no smoothing still takes about a millisecond to switch.
        let mut t = engine(BlockSettings { shape: Shape::Square, rate: Rate::Hz(5.0), ..Default::default() });
        let s = SampleSettings { depth: 1.0, smooth: 0.0, ..Default::default() };
        let dc = vec![1.0; 48_000];
        let (l, _) = run(&mut t, &s, &dc, Some(&dc));
        let biggest_step = l.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
        assert!(biggest_step < 0.02, "{biggest_step}");
        // Switching to the auto-pan mid-cycle slews too.
        t.set_block(
            &BlockSettings { mode: Mode::Pan, shape: Shape::SawUp, rate: Rate::Hz(5.0), ..Default::default() },
            &Transport::default(),
        );
        let (l, r) = run(&mut t, &s, &dc[..4_800], Some(&dc[..4_800]));
        for ch in [&l, &r] {
            let biggest_step = ch.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
            assert!(biggest_step < 0.02, "{biggest_step}");
        }
    }

    #[test]
    fn synced_rate_follows_the_tempo() {
        let mut t = Tremolo::new(SR);
        t.set_block(
            &BlockSettings { rate: Rate::Sync(Division::Quarter), ..Default::default() },
            &Transport { playing: false, tempo: Some(120.0), pos_beats: None },
        );
        let start = t.lfo_position();
        for _ in 0..6_000 {
            t.process(&SampleSettings::default(), &[0.0], &mut [0.0]);
        }
        assert!((t.lfo_position() - start - 0.25).abs() < 1e-6);
        let block = BlockSettings { rate: Rate::Sync(Division::Bar1), ..Default::default() };
        t.set_block(&block, &Transport { playing: true, tempo: Some(90.0), pos_beats: Some(6.5) });
        assert!((t.lfo_position() - 1.625).abs() < 1e-9);
    }

    #[test]
    fn no_nans_or_denormals() {
        for (harmonic, optical) in [(false, false), (true, false), (false, true), (true, true)] {
            for mode in [Mode::Tremolo, Mode::Pan] {
                let shape = if optical { Shape::Square } else { Shape::Random };
                let mut t = engine(BlockSettings { mode, shape, rate: Rate::Hz(30.0), harmonic, optical, steady_lows: optical });
                let s = SampleSettings { depth: 1.0, smooth: 0.0, offset: 0.25, crossover_hz: MIN_CROSSOVER_HZ, output_gain: 4.0 };
                let mut input = noise(4_800, 3);
                input[100] = f32::NAN;
                input[200] = f32::INFINITY;
                input[300] = 1e-38;
                input.extend(std::iter::repeat_n(0.0, 48_000));
                let (l, r) = run(&mut t, &s, &input, Some(&input));
                for y in l.iter().chain(&r) {
                    assert!(y.is_finite());
                    assert!(*y == 0.0 || y.abs() >= f32::MIN_POSITIVE, "denormal {y:e}");
                }
                assert!(l[l.len() - 1_000..].iter().all(|y| y.abs() < 1e-6));
            }
        }
    }

    #[test]
    fn no_latency() {
        // The first sample of an impulse comes out on the first sample.
        let mut t = engine(BlockSettings::default());
        let mut impulse = vec![0.0; 100];
        impulse[0] = 1.0;
        let (l, _) = run(&mut t, &SampleSettings { depth: 0.3, ..Default::default() }, &impulse, None);
        assert!(l[0] > 0.5);
    }

    /// The engine as it was before the optical response and the steady lows (ADR 0016).
    struct Before {
        lfo: Lfo,
        crossovers: [Crossover; MAX_CHANNELS],
        gain: [[f32; 2]; 2],
        harmonic: f32,
    }

    impl Before {
        fn process(&mut self, block: &BlockSettings, s: &SampleSettings, input: &[f32; 2]) -> [f32; 2] {
            let position = self.lfo.advance();
            let mut target = [[1.0; 2]; 2];
            if block.mode == Mode::Pan {
                let p = s.depth * shape_value(block.shape, position, s.smooth);
                target = [pan_gains(p), pan_gains(-p)];
            } else {
                for c in 0..2 {
                    let v = shape_value(block.shape, position + (s.offset as f64) * c as f64, s.smooth);
                    target[0][c] = tremolo_gain(v, s.depth);
                    target[1][c] = tremolo_gain(-v, s.depth);
                }
            }
            let slew = 1.0 - (-1000.0 / (GAIN_SLEW_MS * SR)).exp();
            for (g, t) in self.gain.iter_mut().flatten().zip(target.iter().flatten()) {
                let d = t - *g;
                *g = if d.abs() < 1e-6 { *t } else { *g + slew * d };
            }
            let step = 1000.0 / (SPLIT_FADE_MS * SR);
            self.harmonic = if block.harmonic { (self.harmonic + step).min(1.0) } else { (self.harmonic - step).max(0.0) };
            let k = SvfCoeffs::butterworth(s.crossover_hz, SR);
            std::array::from_fn(|c| {
                let (low, high) = self.crossovers[c].split(input[c], &k);
                let plain = input[c] * self.gain[0][c];
                let split = low * self.gain[0][c] + high * self.gain[1][c];
                let y = if self.harmonic == 0.0 { plain } else { plain + self.harmonic * (split - plain) };
                flush(y * s.output_gain)
            })
        }
    }

    #[test]
    fn with_the_new_controls_off_the_sound_is_bit_for_bit_the_old_one() {
        for mode in [Mode::Tremolo, Mode::Pan] {
            for (i, shape) in Shape::ALL.into_iter().enumerate() {
                let mut t = engine(BlockSettings::default());
                let mut before =
                    Before { lfo: Lfo::default(), crossovers: [Crossover::default(); MAX_CHANNELS], gain: [[1.0; 2]; 2], harmonic: 0.0 };
                let input = noise(24_000, 5 + i as u32);
                for (n, x) in input.iter().enumerate() {
                    // The harmonic mode goes on and off along the way.
                    let block = BlockSettings { mode, shape, rate: Rate::Hz(6.0), harmonic: (n / 5_000) % 2 == 1, ..Default::default() };
                    if n % 256 == 0 {
                        t.set_block(&block, &Transport::default());
                        before.lfo.begin_block(block.rate, &Transport::default(), SR);
                    }
                    let block = t.block;
                    let s = SampleSettings { depth: 0.8, smooth: 0.2, offset: 0.25, crossover_hz: 700.0, output_gain: 0.9 };
                    let mut y = [0.0; 2];
                    t.process(&s, &[*x, x * 0.5], &mut y);
                    assert_eq!(y, before.process(&block, &s, &[*x, x * 0.5]), "{mode:?} {shape:?} sample {n}");
                }
            }
        }
    }

    /// The gain the engine applies over `seconds`, read off a constant input.
    fn gains(block: BlockSettings, depth: f32, seconds: f32) -> Vec<f32> {
        run(&mut engine(block), &SampleSettings { depth, ..Default::default() }, &vec![1.0; (SR * seconds) as usize], None).0
    }

    fn span(x: &[f32]) -> (f32, f32) {
        x.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &v| (lo.min(v), hi.max(v)))
    }

    fn optical(hz: f32) -> BlockSettings {
        BlockSettings { rate: Rate::Hz(hz), optical: true, ..Default::default() }
    }

    #[test]
    fn the_optical_response_dips_quickly_and_swells_slowly() {
        for hz in [1.0, 4.0] {
            let g = gains(optical(hz), 0.6, 4.0);
            let cycle = (SR / hz) as usize;
            let last = &g[g.len() - cycle..];
            let (lo, hi) = span(last);
            // It still reaches the depth it's set to: 1.0 down to 0.4.
            assert!((lo - 0.4).abs() < 0.02 && (hi - 1.0).abs() < 0.02, "{hz} Hz: {lo} to {hi}");
            let at = |v: f32| last.iter().position(|&y| y == v).unwrap();
            let dip = (at(lo) + cycle - at(hi)) % cycle;
            assert!((cycle - dip) as f32 > 1.1 * dip as f32, "{hz} Hz: dips in {dip} of {cycle} samples");
        }
        // Too fast for the cell to follow, so it moves less.
        let g = gains(optical(30.0), 0.6, 4.0);
        let (lo, hi) = span(&g[g.len() - 4_800..]);
        assert!(hi - lo < 0.5, "30 Hz: {lo} to {hi}");
    }

    #[test]
    fn the_optical_response_starts_at_its_full_swing() {
        // The first cycle and the eighth are the same, but for the gain's slew from rest and the
        // coarser steps the start is worked out in.
        for hz in [0.5, 4.0, 15.0] {
            let g = gains(optical(hz), 1.0, 8.0 / hz);
            let cycle = (SR / hz) as usize;
            for i in 1_000..cycle {
                assert!((g[i] - g[7 * cycle + i]).abs() < 0.05, "{hz} Hz, sample {i}: {} then {}", g[i], g[7 * cycle + i]);
            }
        }
    }

    #[test]
    fn a_synced_optical_response_does_not_depend_on_the_block_size() {
        // The LFO is set from the song at every block, so its phase can step back by a rounding error.
        let render = |size: usize| {
            let mut t = Tremolo::new(SR);
            let block = BlockSettings { rate: Rate::Sync(Division::Eighth), optical: true, ..Default::default() };
            let s = SampleSettings { depth: 1.0, ..Default::default() };
            let mut out = Vec::new();
            for i in 0..96_000usize {
                if i % size == 0 {
                    let pos = i as f64 / SR as f64 * 117.0 / 60.0;
                    t.set_block(&block, &Transport { playing: true, tempo: Some(117.0), pos_beats: Some(pos) });
                }
                let mut y = [0.0];
                t.process(&s, &[1.0], &mut y);
                out.push(y[0]);
            }
            out
        };
        for (i, (a, b)) in render(16).iter().zip(render(1_024)).enumerate() {
            assert!((a - b).abs() < 1e-4, "sample {i}: {a} and {b}");
        }
    }

    #[test]
    fn the_curve_the_editor_draws_is_what_plays() {
        for (shape, hz) in [(Shape::Sine, 4.0), (Shape::Square, 2.0), (Shape::SawUp, 6.0)] {
            let g = gains(BlockSettings { shape, ..optical(hz) }, 1.0, 10.0 / hz);
            let cycle = (SR / hz) as usize;
            let mut drawn = Optical::settled(shape, 0.0, 0.1, hz as f64, hz * 400.0);
            // The gain follows its target 1.5 ms behind.
            let lag = (GAIN_SLEW_MS * 0.001 * SR) as usize;
            for i in 0..390 {
                let curve = tremolo_gain(drawn.value(shape, i as f64 / 400.0, 0.1), 1.0);
                let played = g[9 * cycle + i * cycle / 400 + lag];
                assert!((curve - played).abs() < 0.06, "{shape:?} step {i}: drawn {curve}, played {played}");
            }
        }
    }

    /// How far a tone's level moves at 4 Hz and 60% depth, in dB.
    fn swing_db(block: BlockSettings, crossover_hz: f32, hz: f32) -> f32 {
        let s = SampleSettings { depth: 0.6, crossover_hz, ..Default::default() };
        // Quadrature: the envelope is the sum of squares of the outputs of a sine and a cosine.
        let n = 96_000;
        let phase = |i: usize| std::f64::consts::TAU * hz as f64 * i as f64 / SR as f64;
        let sin: Vec<f32> = (0..n).map(|i| phase(i).sin() as f32).collect();
        let cos: Vec<f32> = (0..n).map(|i| phase(i).cos() as f32).collect();
        let (a, _) = run(&mut engine(block), &s, &sin, None);
        let (b, _) = run(&mut engine(block), &s, &cos, None);
        let (lo, hi) = span(&a[48_000..].iter().zip(&b[48_000..]).map(|(a, b)| a.hypot(*b)).collect::<Vec<_>>());
        20.0 * (lo / hi).log10()
    }

    #[test]
    fn steady_lows_hold_the_bass_and_move_the_top() {
        for optical in [false, true] {
            let block = BlockSettings { steady_lows: true, optical, ..Default::default() };
            // The pedalboard's split, at 250 Hz: its ADR 0044 measured the same.
            for hz in [41.2, 82.4] {
                let db = swing_db(block, 250.0, hz);
                assert!(db.abs() < 0.15, "{hz} Hz moves by {db} dB");
            }
            let db = swing_db(block, 250.0, 2_000.0);
            assert!((db + 7.96).abs() < 0.3, "2 kHz moves by {db} dB");
        }
        // Without them the bass moves as much as the top.
        assert!((swing_db(BlockSettings::default(), 250.0, 41.2) + 7.96).abs() < 0.1);
    }

    #[test]
    fn switching_the_new_controls_does_not_click() {
        let s = SampleSettings { depth: 1.0, crossover_hz: 250.0, ..Default::default() };
        let x = sine(100.0, 9_600);
        let mut t = engine(BlockSettings::default());
        let mut out = Vec::new();
        for (steady_lows, optical) in [(false, false), (true, false), (true, true), (false, true), (false, false)] {
            t.set_block(&BlockSettings { steady_lows, optical, ..Default::default() }, &Transport::default());
            out.extend(run(&mut t, &s, &x, None).0);
        }
        // A 100 Hz sine moves at most 0.0131 a sample, and the 1.5 ms gain slew adds up to 0.0139.
        let biggest_step = out.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
        assert!(biggest_step < 0.027, "{biggest_step}");
    }

    #[test]
    fn processing_never_allocates() {
        let mut t = Tremolo::new(96_000.0);
        nice_assert_no_alloc::assert_no_alloc(|| {
            for i in 0..20_000 {
                if i % 512 == 0 {
                    let block = BlockSettings {
                        mode: if (i / 512) % 2 == 0 { Mode::Tremolo } else { Mode::Pan },
                        shape: Shape::ALL[(i / 512) % Shape::ALL.len()],
                        rate: Rate::Sync(Division::EighthTriplet),
                        harmonic: (i / 1024) % 2 == 0,
                        optical: (i / 1024) % 3 == 1,
                        steady_lows: (i / 512) % 5 == 2,
                    };
                    t.set_block(&block, &Transport { playing: true, tempo: Some(128.0), pos_beats: Some(i as f64 / 1000.0) });
                }
                let s = SampleSettings { depth: 0.8, smooth: 0.3, offset: 0.25, crossover_hz: 500.0 + i as f32 * 0.1, output_gain: 1.0 };
                let x = (i as f32 * 0.01).sin();
                t.process(&s, &[x, x], &mut [0.0; 2]);
            }
        });
    }
}
