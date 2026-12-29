//! The vibrato engine: one delay line per channel, read at a delay the LFO sweeps up and
//! down. A delay that moves changes the pitch, and a wet-only signal is what makes it a
//! vibrato (ADRs 0004 and 0006). The Bucket brigade character reads a chip's delay instead
//! (ADR 0016).

use crate::delay::{flush, DelayLine};
use lfo::{shape_value, Lfo, Rate, Shape, Transport};
use pedal_blocks::BucketBrigade;

pub const MAX_CHANNELS: usize = 2;
/// The deepest vibrato, as the peak pitch change upwards, in cents.
pub const MAX_DEPTH_CENTS: f32 = 100.0;
/// The slowest and fastest free LFO rates, in Hz.
pub const MIN_RATE_HZ: f32 = 0.5;
pub const MAX_RATE_HZ: f32 = 14.0;
/// The most the delay is ever swept by, in ms. A slow LFO at a deep setting would need more,
/// so it gets a shallower vibrato than asked for instead (ADR 0004).
pub const MAX_SWEEP_MS: f32 = 40.0;
/// The shortest delay, in ms. The signal is always at least this far behind, so the
/// interpolator never needs a sample from the future.
pub const BASE_DELAY_MS: f32 = 0.5;
/// How fast the sweep follows a change in depth or rate.
const SWEEP_SMOOTHING_MS: f32 = 30.0;
/// The brigade's buckets: a 2048-stage chip. At the longest delay its clock is still above 25 kHz.
const BUCKETS: usize = 1024;
/// How long a change of character crossfades.
const CHARACTER_FADE_MS: f32 = 30.0;

/// The LFO's shape (ADR 0006).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VibratoShape {
    /// A smooth wobble, the pitch following a cosine.
    Sine,
    /// A delay ramping up and down at a steady speed: the pitch flips between sharp and flat.
    Triangle,
}

impl VibratoShape {
    pub fn shape(self) -> Shape {
        match self {
            Self::Sine => Shape::Sine,
            Self::Triangle => Shape::Triangle,
        }
    }

    /// The peak speed of the delay's sweep is `sweep * rate * factor`.
    fn slope_factor(self) -> f32 {
        match self {
            Self::Sine => std::f32::consts::PI,
            Self::Triangle => 2.0,
        }
    }
}

/// What the delay is made of (ADR 0016).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Character {
    /// The interpolated delay line, with the whole top end.
    #[default]
    Clean,
    /// A bucket-brigade chip, whose filters take the top off.
    BucketBrigade,
}

/// The size of the delay's sweep, in ms, that gives a peak pitch change of `cents` upwards
/// with the LFO at `hz`: the pitch changes by the speed the delay moves at.
pub fn sweep_ms(shape: VibratoShape, cents: f32, hz: f32) -> f32 {
    let ratio = (cents / 1200.0).exp2() - 1.0;
    (ratio / (shape.slope_factor() * hz.max(1e-3)) * 1000.0).min(MAX_SWEEP_MS)
}

/// The settings that change only between blocks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlockSettings {
    pub shape: VibratoShape,
    pub rate: Rate,
    /// How far ahead the right channel's LFO runs of the left's, 0 to 0.5 of a cycle.
    pub spread: f32,
    pub character: Character,
}

impl Default for BlockSettings {
    fn default() -> Self {
        Self { shape: VibratoShape::Sine, rate: Rate::Hz(5.0), spread: 0.0, character: Character::Clean }
    }
}

/// The settings that are smoothed, so they can change every sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SampleSettings {
    /// The peak pitch change upwards, in cents.
    pub depth_cents: f32,
    /// Linear.
    pub output_gain: f32,
}

impl Default for SampleSettings {
    fn default() -> Self {
        Self { depth_cents: 0.0, output_gain: 1.0 }
    }
}

/// Where the delay is, for the editor.
#[derive(Clone, Copy, Debug, Default)]
pub struct Frame {
    /// The delay on each channel, in ms.
    pub delay_ms: [f32; MAX_CHANNELS],
    /// The pitch change on each channel right now, in cents (positive is sharp).
    pub cents: [f32; MAX_CHANNELS],
    /// The LFO's phase on the left channel, 0 to 1.
    pub phase: f32,
}

pub struct Vibrato {
    sample_rate: f32,
    block: BlockSettings,
    /// The LFO's speed, in Hz, for the block.
    hz: f32,
    lfo: Lfo,
    lines: [DelayLine; MAX_CHANNELS],
    brigades: [BucketBrigade; MAX_CHANNELS],
    /// How far the character has faded to the bucket brigade, 0 to 1. At 0 the brigades don't run.
    brigade_mix: f32,
    brigade_step: f32,
    /// The sweep now, in ms, following its target.
    sweep: f32,
    sweep_coef: f32,
    /// Each channel's last delay, in samples, to work out how fast it moved.
    previous: [f32; MAX_CHANNELS],
    /// Set by `reset`: the next sample jumps straight to its sweep and delay.
    settle: bool,
}

impl Vibrato {
    pub fn new(sample_rate: f32) -> Self {
        let max_delay = ((BASE_DELAY_MS + MAX_SWEEP_MS) * 0.001 * sample_rate).ceil() as usize + 4;
        Self {
            sample_rate,
            block: BlockSettings::default(),
            hz: 5.0,
            lfo: Lfo::default(),
            lines: [DelayLine::new(max_delay), DelayLine::new(max_delay)],
            brigades: std::array::from_fn(|_| BucketBrigade::new(sample_rate, BUCKETS)),
            brigade_mix: 0.0,
            brigade_step: 1.0 / (CHARACTER_FADE_MS * 0.001 * sample_rate),
            sweep: 0.0,
            sweep_coef: 1.0 - (-1.0 / (SWEEP_SMOOTHING_MS * 0.001 * sample_rate)).exp(),
            previous: [0.0; MAX_CHANNELS],
            settle: true,
        }
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    pub fn set_block(&mut self, settings: &BlockSettings, transport: &Transport) {
        self.block = BlockSettings { spread: settings.spread.clamp(0.0, 0.5), ..*settings };
        self.lfo.begin_block(self.block.rate, transport, true, self.sample_rate);
        let hz = match self.block.rate {
            Rate::Hz(hz) => hz,
            Rate::Sync(division) => division.hz(transport.tempo()) as f32,
        };
        self.hz = if hz.is_finite() { hz.max(1e-3) } else { MIN_RATE_HZ };
    }

    pub fn reset(&mut self) {
        self.lfo.reset();
        for line in &mut self.lines {
            line.reset();
        }
        for brigade in &mut self.brigades {
            brigade.reset();
        }
        self.settle = true;
    }

    /// The LFO's phase now, 0 to 1.
    pub fn lfo_phase(&self) -> f64 {
        self.lfo.phase()
    }

    /// Processes one sample frame: `input` and `output` have one value per channel (one or
    /// two). Non-finite input is treated as silence.
    pub fn process(&mut self, s: &SampleSettings, input: &[f32], output: &mut [f32]) -> Frame {
        let channels = input.len().min(output.len()).min(MAX_CHANNELS);
        let block = self.block;
        let phase = self.lfo.advance();
        let depth = if s.depth_cents.is_finite() { s.depth_cents.clamp(0.0, MAX_DEPTH_CENTS) } else { 0.0 };
        let target = sweep_ms(block.shape, depth, self.hz);
        let settle = std::mem::take(&mut self.settle);
        if settle {
            self.sweep = target;
        } else {
            self.sweep += self.sweep_coef * (target - self.sweep);
        }
        let brigade_target = if block.character == Character::BucketBrigade { 1.0 } else { 0.0 };
        let brigade_starts = self.brigade_mix == 0.0 && brigade_target > 0.0 && !settle;
        if settle {
            self.brigade_mix = brigade_target;
        } else {
            self.brigade_mix += (brigade_target - self.brigade_mix).clamp(-self.brigade_step, self.brigade_step);
        }
        let gain = if s.output_gain.is_finite() { s.output_gain } else { 1.0 };

        let mut frame = Frame { phase: phase as f32, ..Frame::default() };
        for c in 0..channels {
            let x = if input[c].is_finite() { input[c] } else { 0.0 };
            let line = &mut self.lines[c];
            line.push(flush(x));
            let p = phase + c as f64 * block.spread as f64;
            let ms = BASE_DELAY_MS + self.sweep * 0.5 * (shape_value(block.shape.shape(), p) + 1.0);
            let delay = ms * self.sample_rate / 1000.0;
            if settle {
                self.previous[c] = delay;
            }
            // The delay shrinking by a sample per sample plays the signal twice as fast.
            let ratio = (1.0 - (delay - self.previous[c])).clamp(0.5, 2.0);
            self.previous[c] = delay;
            frame.delay_ms[c] = ms;
            frame.cents[c] = 1200.0 * ratio.log2();
            // The line is always written, so it has the recent past for either character to start from.
            let mut y = 0.0;
            if self.brigade_mix < 1.0 {
                y = line.read(delay);
            }
            if self.brigade_mix > 0.0 {
                let brigade = &mut self.brigades[c];
                if brigade_starts {
                    // From the sample before this one, which goes in next.
                    let line = &*line;
                    brigade.prime(ms, |ago_ms| line.read(1.0 + ago_ms * self.sample_rate / 1000.0));
                }
                y += (brigade.process_smooth(flush(x), ms) - y) * self.brigade_mix;
            }
            output[c] = flush(y) * gain;
        }
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lfo::Division;

    const SR: f32 = 48_000.0;

    fn noise(len: usize, seed: u32) -> Vec<f32> {
        let mut state = seed.max(1);
        (0..len)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                (state >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0
            })
            .collect()
    }

    fn run(v: &mut Vibrato, s: &SampleSettings, left: &[f32], right: Option<&[f32]>) -> (Vec<f32>, Vec<f32>) {
        let mut out = (Vec::with_capacity(left.len()), Vec::with_capacity(left.len()));
        for (i, &l) in left.iter().enumerate() {
            let r = right.map_or(l, |r| r[i]);
            let mut o = [0.0; 2];
            v.process(s, &[l, r], &mut o);
            out.0.push(o[0]);
            out.1.push(o[1]);
        }
        out
    }

    fn vibrato(block: BlockSettings) -> Vibrato {
        let mut v = Vibrato::new(SR);
        v.set_block(&block, &Transport::default());
        v
    }

    #[test]
    fn depth_zero_is_a_pure_delayed_copy() {
        let input = noise(10_000, 9);
        for shape in [VibratoShape::Sine, VibratoShape::Triangle] {
            let mut v = vibrato(BlockSettings { shape, rate: Rate::Hz(3.0), spread: 0.25, ..Default::default() });
            let (l, r) = run(&mut v, &SampleSettings::default(), &input, None);
            // 0.5 ms at 48 kHz is 24 samples.
            for i in 0..input.len() {
                let expected = if i >= 24 { input[i - 24] } else { 0.0 };
                assert_eq!(l[i], expected, "{i}");
                assert_eq!(r[i], expected, "{i}");
            }
        }
    }

    #[test]
    fn the_peak_pitch_change_is_the_depth_whatever_the_rate() {
        for shape in [VibratoShape::Sine, VibratoShape::Triangle] {
            for hz in [2.0, 5.0, 12.0] {
                let mut v = vibrato(BlockSettings { shape, rate: Rate::Hz(hz), spread: 0.0, ..Default::default() });
                let s = SampleSettings { depth_cents: 40.0, ..Default::default() };
                let (mut lo, mut hi) = (f32::MAX, f32::MIN);
                for i in 0..SR as usize * 2 {
                    let f = v.process(&s, &[0.0, 0.0], &mut [0.0; 2]);
                    if i > 100 {
                        lo = lo.min(f.cents[0]);
                        hi = hi.max(f.cents[0]);
                    }
                }
                assert!((hi - 40.0).abs() < 0.5, "{shape:?} {hz}: {hi}");
                // The way down is a little wider, the cents scale being logarithmic.
                assert!(lo < -39.0 && lo > -43.0, "{shape:?} {hz}: {lo}");
            }
        }
    }

    #[test]
    fn a_sine_comes_out_at_the_shifted_pitch() {
        // A 5 kHz tone at the steepest point of a 5 Hz sweep, where the pitch is highest
        // (the delay falling fastest, at half a cycle: 100 ms).
        let mut v = vibrato(BlockSettings { shape: VibratoShape::Sine, rate: Rate::Hz(5.0), spread: 0.0, ..Default::default() });
        let s = SampleSettings { depth_cents: 50.0, ..Default::default() };
        let freq = 5_000.0;
        let input: Vec<f32> = (0..SR as usize / 4).map(|i| (std::f32::consts::TAU * freq * i as f32 / SR).sin()).collect();
        let (out, _) = run(&mut v, &s, &input, None);
        let (from, to) = (4_560, 5_040);
        let mut crossings = Vec::new();
        for i in from..to {
            if out[i] < 0.0 && out[i + 1] >= 0.0 {
                crossings.push(i as f32 + -out[i] / (out[i + 1] - out[i]));
            }
        }
        let n = crossings.len() - 1;
        let measured = n as f32 / (crossings[n] - crossings[0]) * SR;
        let cents = 1200.0 * (measured / freq).log2();
        assert!((cents - 49.8).abs() < 2.0, "{cents}");
    }

    #[test]
    fn the_sweep_is_capped_so_a_slow_deep_vibrato_is_shallower() {
        assert_eq!(sweep_ms(VibratoShape::Sine, MAX_DEPTH_CENTS, 0.01), MAX_SWEEP_MS);
        assert!(sweep_ms(VibratoShape::Sine, 50.0, 5.0) < 3.0);
        let mut v = vibrato(BlockSettings { shape: VibratoShape::Sine, rate: Rate::Hz(MIN_RATE_HZ), spread: 0.0, ..Default::default() });
        let s = SampleSettings { depth_cents: MAX_DEPTH_CENTS, ..Default::default() };
        let mut longest = 0.0f32;
        for _ in 0..SR as usize * 3 {
            longest = longest.max(v.process(&s, &[0.0, 0.0], &mut [0.0; 2]).delay_ms[0]);
        }
        assert!(longest <= BASE_DELAY_MS + MAX_SWEEP_MS + 1e-3, "{longest}");
    }

    #[test]
    fn spread_offsets_the_right_channel() {
        let mut v = vibrato(BlockSettings { shape: VibratoShape::Sine, rate: Rate::Hz(1.0), spread: 0.5, ..Default::default() });
        let s = SampleSettings { depth_cents: 50.0, ..Default::default() };
        let mid = BASE_DELAY_MS + sweep_ms(VibratoShape::Sine, 50.0, 1.0) * 0.5;
        for _ in 0..10_000 {
            let f = v.process(&s, &[0.0, 0.0], &mut [0.0; 2]);
            // Half a cycle apart, the right is as far above the middle as the left is below.
            assert!(((f.delay_ms[0] - mid) + (f.delay_ms[1] - mid)).abs() < 1e-3);
        }
    }

    #[test]
    fn no_nans_or_denormals_at_extreme_settings() {
        for shape in [VibratoShape::Sine, VibratoShape::Triangle] {
            for &(depth_cents, hz) in
                &[(MAX_DEPTH_CENTS, MAX_RATE_HZ), (MAX_DEPTH_CENTS, MIN_RATE_HZ), (0.0, 1.0), (f32::NAN, f32::NAN), (f32::INFINITY, 0.0)]
            {
                let mut v = vibrato(BlockSettings { shape, rate: Rate::Hz(hz), spread: 0.5, ..Default::default() });
                let s = SampleSettings { depth_cents, output_gain: 1.0 };
                let mut input = noise(24_000, 5);
                input[100] = f32::NAN;
                input[200] = f32::INFINITY;
                input[300] = 1e30;
                input.extend(std::iter::repeat_n(0.0, SR as usize));
                let (l, r) = run(&mut v, &s, &input, None);
                for y in l.iter().chain(&r) {
                    assert!(y.is_finite(), "{shape:?}");
                    assert!(*y == 0.0 || y.abs() >= f32::MIN_POSITIVE, "denormal {y:e} in {shape:?}");
                }
                // Long after the input stops, it's silent.
                assert!(l[l.len() - 1000..].iter().all(|y| y.abs() < 1e-6), "{shape:?} {s:?}");
            }
        }
    }

    #[test]
    fn synced_rate_follows_the_tempo() {
        // A quarter note at 120 BPM is 2 Hz: the LFO's phase moves a quarter in 6000 samples.
        let mut v = Vibrato::new(SR);
        let block = BlockSettings { rate: Rate::Sync(Division::Quarter), ..Default::default() };
        v.set_block(&block, &Transport { playing: false, tempo: Some(120.0), pos_beats: None });
        let start = v.lfo_phase();
        for _ in 0..6_000 {
            v.process(&SampleSettings::default(), &[0.0], &mut [0.0]);
        }
        assert!(((v.lfo_phase() - start).rem_euclid(1.0) - 0.25).abs() < 1e-6, "{}", v.lfo_phase());
        // Playing, it locks to the song position: beat 2.5 of a bar-long cycle is 5/8 through.
        let block = BlockSettings { rate: Rate::Sync(Division::Bar1), ..Default::default() };
        v.set_block(&block, &Transport { playing: true, tempo: Some(90.0), pos_beats: Some(6.5) });
        assert!((v.lfo_phase() - 0.625).abs() < 1e-9);
        // The depth in cents holds at the synced rate too: a bar at 120 BPM is 0.5 Hz.
        let s = SampleSettings { depth_cents: 20.0, ..Default::default() };
        let mut hi = f32::MIN;
        for _ in 0..SR as usize * 3 {
            hi = hi.max(v.process(&s, &[0.0, 0.0], &mut [0.0; 2]).cents[0]);
        }
        assert!((hi - 20.0).abs() < 0.5, "{hi}");
    }

    #[test]
    fn mono_works() {
        let mut v = vibrato(BlockSettings::default());
        let s = SampleSettings { depth_cents: 30.0, ..Default::default() };
        let mut out = [0.0];
        for x in noise(2_000, 4) {
            v.process(&s, &[x], &mut out);
            assert!(out[0].is_finite());
        }
    }

    #[test]
    fn changing_the_depth_or_rate_doesnt_click() {
        let mut v = vibrato(BlockSettings { shape: VibratoShape::Sine, rate: Rate::Hz(5.0), spread: 0.0, ..Default::default() });
        let dc = vec![0.5; 4_800];
        run(&mut v, &SampleSettings { depth_cents: 10.0, ..Default::default() }, &dc, None);
        v.set_block(
            &BlockSettings { shape: VibratoShape::Sine, rate: Rate::Hz(1.0), spread: 0.0, ..Default::default() },
            &Transport::default(),
        );
        let (l, _) = run(&mut v, &SampleSettings { depth_cents: 100.0, ..Default::default() }, &dc, None);
        let biggest_step = l.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
        assert!(biggest_step < 0.01, "{biggest_step}");
    }

    #[test]
    fn processing_never_allocates() {
        let mut v = Vibrato::new(96_000.0);
        nice_assert_no_alloc::assert_no_alloc(|| {
            for i in 0..20_000 {
                if i % 512 == 0 {
                    let block = BlockSettings {
                        shape: VibratoShape::Triangle,
                        rate: Rate::Sync(Division::Half),
                        spread: 0.3,
                        ..Default::default()
                    };
                    v.set_block(&block, &Transport { playing: true, tempo: Some(128.0), pos_beats: Some(i as f64 / 1000.0) });
                }
                let s = SampleSettings { depth_cents: 40.0, output_gain: 0.9 };
                let x = (i as f32 * 0.01).sin();
                v.process(&s, &[x, x], &mut [0.0; 2]);
            }
        });
    }

    /// The engine as it was before the characters, to compare Clean with.
    fn old_engine(block: &BlockSettings, s: impl Fn(usize) -> SampleSettings, input: &[f32]) -> Vec<[f32; 2]> {
        let Rate::Hz(hz) = block.rate else { panic!("free rates only") };
        let mut lfo = Lfo::default();
        lfo.begin_block(block.rate, &Transport::default(), true, SR);
        let mut lines = [DelayLine::new(2_000), DelayLine::new(2_000)];
        let coef = 1.0 - (-1.0 / (SWEEP_SMOOTHING_MS * 0.001 * SR)).exp();
        let mut sweep = sweep_ms(block.shape, s(0).depth_cents, hz);
        let mut out = Vec::new();
        for (i, &x) in input.iter().enumerate() {
            let phase = lfo.advance();
            if i > 0 {
                sweep += coef * (sweep_ms(block.shape, s(i).depth_cents, hz) - sweep);
            }
            out.push(std::array::from_fn(|c| {
                lines[c].push(flush(x));
                let p = phase + c as f64 * block.spread as f64;
                let ms = BASE_DELAY_MS + sweep * 0.5 * (shape_value(block.shape.shape(), p) + 1.0);
                flush(lines[c].read(ms * SR / 1000.0)) * s(i).output_gain
            }));
        }
        out
    }

    #[test]
    fn clean_is_bit_for_bit_the_sound_from_before_the_bucket_brigade() {
        let input = noise(30_000, 3);
        let settings = |i: usize| SampleSettings { depth_cents: if i < 15_000 { 80.0 } else { 20.0 }, output_gain: 0.8 };
        for shape in [VibratoShape::Sine, VibratoShape::Triangle] {
            for hz in [0.5, 6.0, 14.0] {
                let block = BlockSettings { shape, rate: Rate::Hz(hz), spread: 0.3, ..Default::default() };
                let old = old_engine(&block, settings, &input);
                let mut v = vibrato(block);
                for (i, &x) in input.iter().enumerate() {
                    let mut y = [0.0; 2];
                    v.process(&settings(i), &[x, x], &mut y);
                    assert_eq!(y.map(f32::to_bits), old[i].map(f32::to_bits), "{shape:?} {hz} Hz, sample {i}");
                }
            }
        }
    }

    fn brigade(hz: f32) -> BlockSettings {
        BlockSettings { rate: Rate::Hz(hz), character: Character::BucketBrigade, ..Default::default() }
    }

    fn sine(hz: f32, len: usize) -> Vec<f32> {
        (0..len).map(|i| (std::f64::consts::TAU * hz as f64 * i as f64 / SR as f64).sin() as f32).collect()
    }

    #[test]
    fn the_brigade_takes_the_top_off_and_leaves_the_lows() {
        let level = |hz| {
            let (y, _) = run(&mut vibrato(brigade(5.0)), &SampleSettings::default(), &sine(hz, 24_000), None);
            let rms = (y[4_800..].iter().map(|y| y * y).sum::<f32>() / (y.len() - 4_800) as f32).sqrt();
            20.0 * (rms * std::f32::consts::SQRT_2).log10()
        };
        assert!(level(100.0).abs() < 0.1, "{}", level(100.0));
        assert!(level(1_000.0).abs() < 0.1, "{}", level(1_000.0));
        assert!((-20.0..-8.0).contains(&level(10_000.0)), "{}", level(10_000.0));
    }

    /// The highest and lowest pitch of a 1 kHz tone through the vibrato, in cents, from the time
    /// ten cycles take.
    fn pitch_range(block: BlockSettings, depth_cents: f32) -> (f32, f32) {
        let (y, _) =
            run(&mut vibrato(block), &SampleSettings { depth_cents, ..Default::default() }, &sine(1_000.0, SR as usize * 5 / 2), None);
        let crossings: Vec<f64> = (SR as usize / 4..y.len() - 1)
            .filter(|&i| y[i] < 0.0 && y[i + 1] >= 0.0)
            .map(|i| i as f64 + (-y[i] / (y[i + 1] - y[i])) as f64)
            .collect();
        crossings.windows(11).fold((f32::MAX, f32::MIN), |(lo, hi), w| {
            let cents = (1200.0 * (10.0 * SR as f64 / (w[10] - w[0]) / 1_000.0).log2()) as f32;
            (lo.min(cents), hi.max(cents))
        })
    }

    #[test]
    fn the_brigade_bends_the_pitch_as_far_as_the_clean_delay() {
        for (hz, depth) in [(5.0, 30.0), (7.0, 60.0), (0.5, 100.0)] {
            let clean = pitch_range(BlockSettings { rate: Rate::Hz(hz), ..Default::default() }, depth);
            let bbd = pitch_range(brigade(hz), depth);
            assert!((clean.0 - bbd.0).abs() < 4.0 && (clean.1 - bbd.1).abs() < 4.0, "{hz} Hz, {depth} cents: {clean:?} and {bbd:?}");
        }
    }

    #[test]
    fn changing_the_character_crossfades_without_a_click_or_a_gap() {
        let clean = BlockSettings { rate: Rate::Hz(0.5), ..Default::default() };
        let s = SampleSettings { depth_cents: 60.0, ..Default::default() };
        let tone = sine(200.0, 24_000);
        for (from, to) in [(clean, brigade(0.5)), (brigade(0.5), clean)] {
            let mut v = vibrato(from);
            let (before, _) = run(&mut v, &s, &tone[..12_000], None);
            v.set_block(&to, &Transport::default());
            let (after, _) = run(&mut v, &s, &tone[12_000..], None);
            let y: Vec<f32> = before.into_iter().chain(after).collect();
            let step = y[4_800..].windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
            // The tone itself moves by 0.026 a sample.
            assert!(step < 0.03, "{step}");
            // Every cycle still reaches its height.
            for (i, cycle) in y[11_000..16_000].chunks(250).enumerate() {
                assert!(cycle.iter().fold(0.0f32, |m, y| m.max(y.abs())) > 0.95, "cycle {i}");
            }
        }
    }

    #[test]
    fn the_brigade_is_finite_silent_after_the_sound_and_never_allocates() {
        for sample_rate in [44_100.0, 192_000.0] {
            let mut v = Vibrato::new(sample_rate);
            let mut last = [1.0; 2];
            nice_assert_no_alloc::assert_no_alloc(|| {
                for i in 0..100_000usize {
                    if i % 512 == 0 {
                        // Changes character while the sound plays, and ends on the brigade.
                        let character = if (i / 2_048) % 3 == 1 && i < 50_000 { Character::Clean } else { Character::BucketBrigade };
                        v.set_block(&BlockSettings { spread: 0.5, character, ..brigade(0.5) }, &Transport::default());
                    }
                    let x = match i {
                        100 => f32::NAN,
                        200 => f32::INFINITY,
                        300 => 1e30,
                        _ if i < 50_000 => (i as f32 * 0.05).sin(),
                        _ => 0.0,
                    };
                    v.process(&SampleSettings { depth_cents: MAX_DEPTH_CENTS, output_gain: 1.0 }, &[x, -x], &mut last);
                    assert!(last.iter().all(|y| y.is_finite() && (*y == 0.0 || y.abs() >= f32::MIN_POSITIVE)));
                }
            });
            assert_eq!(last, [0.0; 2]);
        }
    }

    #[test]
    fn a_reset_empties_the_brigade() {
        let mut v = vibrato(brigade(5.0));
        run(&mut v, &SampleSettings::default(), &noise(5_000, 2), None);
        v.reset();
        let (l, r) = run(&mut v, &SampleSettings::default(), &[0.0; 5_000], None);
        assert!(l.iter().chain(&r).all(|y| *y == 0.0));
    }
}
