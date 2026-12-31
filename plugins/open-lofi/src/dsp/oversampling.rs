//! Oversampling by cascaded 2x stages of linear-phase half-band FIR filters (ADR 0008).
//!
//! Each stage doubles the rate on the way up and halves it on the way down. A half-band filter
//! has every other tap zero, so each stage costs about half its length per sample. The first
//! stage is long and steep, since its transition band sits right at the host's Nyquist
//! frequency. The later stages only have to clear the gap the first one leaves, so they're
//! short.
//!
//! The filters are linear-phase, so the latency is exact: stage `k` (counting from 0) delays
//! by `D_k / 2^k` host samples, where `D_k` is its centre tap. A short delay at the highest rate
//! rounds the total up to whole host samples, so the plugin can report it and delay the dry
//! signal by the same amount.

use std::f64::consts::PI;

/// The oversampling factors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Factor {
    X1,
    X2,
    X4,
    X8,
}

impl Factor {
    pub const ALL: [Factor; 4] = [Factor::X1, Factor::X2, Factor::X4, Factor::X8];

    /// How many 2x stages it takes.
    pub fn stages(self) -> usize {
        match self {
            Factor::X1 => 0,
            Factor::X2 => 1,
            Factor::X4 => 2,
            Factor::X8 => 3,
        }
    }

    pub fn ratio(self) -> usize {
        1 << self.stages()
    }
}

/// The length of the first stage's filter, which sets the steepness at the host's Nyquist.
pub const FIRST_STAGE_TAPS: usize = 79;
/// The length of the later stages' filters.
pub const LATER_STAGE_TAPS: usize = 23;
/// The Kaiser window's beta, for about 80 dB of stopband attenuation.
pub const KAISER_BETA: f64 = 7.86;

const MAX_STAGES: usize = 3;
const MAX_RATIO: usize = 1 << MAX_STAGES;

/// A half-band low-pass: a Kaiser-windowed sinc cut off at a quarter of the sample rate,
/// normalised to unity gain at DC. `taps` must be `4m + 3` so the centre tap is odd and the
/// taps on either side of it are non-zero.
pub fn half_band(taps: usize) -> Vec<f64> {
    assert!(taps % 4 == 3, "a half-band filter needs 4m + 3 taps");
    let centre = (taps - 1) as f64 / 2.0;
    let i0_beta = bessel_i0(KAISER_BETA);
    let mut h: Vec<f64> = (0..taps)
        .map(|i| {
            let n = i as f64 - centre;
            let sinc = if n == 0.0 { 0.5 } else { (0.5 * PI * n).sin() / (PI * n) };
            let r = n / centre;
            let window = bessel_i0(KAISER_BETA * (1.0 - r * r).max(0.0).sqrt()) / i0_beta;
            sinc * window
        })
        .collect();
    // Exact zeros where the sinc crosses zero, so the sparse form below can skip them.
    let c = (taps - 1) / 2;
    for (i, tap) in h.iter_mut().enumerate() {
        let n = i as i64 - c as i64;
        if n != 0 && n % 2 == 0 {
            *tap = 0.0;
        }
    }
    // The centre stays exactly 0.5 and the side taps are scaled to sum to 0.5, so the
    // interpolator's odd branch is an exact delay and the DC gain is exactly 1.
    let sides: f64 = h.iter().sum::<f64>() - h[c];
    for (i, tap) in h.iter_mut().enumerate() {
        if i != c {
            *tap *= 0.5 / sides;
        }
    }
    h
}

/// The zeroth-order modified Bessel function of the first kind, by its power series.
fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    let half = x / 2.0;
    for k in 1..50 {
        term *= (half / k as f64) * (half / k as f64);
        sum += term;
        if term < 1e-12 * sum {
            break;
        }
    }
    sum
}

/// One sample of each channel. The channels go through the filters side by side, so the compiler can do
/// both at once. A mono signal leaves the second at zero.
pub type Frame = [f32; 2];

/// The last samples, newest first: a ring buffer written twice, so they're always contiguous.
#[derive(Debug, Clone)]
struct History {
    buffer: Vec<Frame>,
    pos: usize,
}

impl History {
    fn new(len: usize) -> Self {
        Self { buffer: vec![[0.0; 2]; 2 * len], pos: 0 }
    }

    fn reset(&mut self) {
        self.buffer.fill([0.0; 2]);
        self.pos = 0;
    }

    /// Adds `x` and returns the newest `len` samples, `x` first.
    #[inline]
    fn push(&mut self, x: Frame) -> &[Frame] {
        let len = self.buffer.len() / 2;
        self.pos = if self.pos == 0 { len - 1 } else { self.pos - 1 };
        self.buffer[self.pos] = x;
        self.buffer[self.pos + len] = x;
        &self.buffer[self.pos..self.pos + len]
    }
}

/// `sum` with each of `taps` times its sample added, in order.
#[inline]
fn add_taps(mut sum: Frame, taps: &[f32], samples: &[Frame]) -> Frame {
    for (&h, x) in taps.iter().zip(samples) {
        sum[0] += h * x[0];
        sum[1] += h * x[1];
    }
    sum
}

/// One 2x stage: an interpolator and a decimator sharing the same half-band filter.
///
/// The centre tap `c` is odd, so the non-zero side taps all sit at even indices. Split into
/// polyphase branches, the interpolator's even outputs are `2·Σ h[2j]·x[n-j]` and its odd
/// outputs are the centre tap alone, `2·h[c]·x[n-(c-1)/2]`, a pure delay. The decimator keeps
/// the even outputs of its filter, so a round trip delays by exactly `c` samples at the
/// stage's low rate, and its side taps only ever meet the first sample of each pair, and its centre
/// tap the second.
#[derive(Debug, Clone)]
struct Stage {
    centre: usize,
    /// `2·h[2j]`, applied to `x[n - j]`.
    up_taps: Vec<f32>,
    up_history: History,
    /// `h[2j]`.
    down_taps: Vec<f32>,
    /// The first and the second sample of each pair.
    down_firsts: History,
    down_seconds: History,
}

impl Stage {
    fn new(taps: usize) -> Self {
        let h = half_band(taps);
        let centre = (taps - 1) / 2;
        let sides = centre + 1;
        Self {
            centre,
            up_taps: (0..sides).map(|j| (2.0 * h[2 * j]) as f32).collect(),
            up_history: History::new(sides),
            down_taps: (0..sides).map(|j| h[2 * j] as f32).collect(),
            down_firsts: History::new(sides),
            down_seconds: History::new(sides / 2),
        }
    }

    fn reset(&mut self) {
        self.up_history.reset();
        self.down_firsts.reset();
        self.down_seconds.reset();
    }

    /// One sample in, two out at twice the rate.
    #[inline]
    fn up(&mut self, x: Frame) -> [Frame; 2] {
        let recent = self.up_history.push(x);
        // 2·h[c] is exactly 1.
        [add_taps([0.0; 2], &self.up_taps, recent), recent[(self.centre - 1) / 2]]
    }

    /// Two samples in at the high rate, one out.
    #[inline]
    fn down(&mut self, [first, second]: [Frame; 2]) -> Frame {
        let half = self.down_taps.len() / 2;
        // The second sample comes after this output, so the centre tap meets the one from `half` pairs
        // ago: the oldest there is, before this one goes in.
        let middle = self.down_seconds.buffer[self.down_seconds.pos + half - 1];
        self.down_seconds.push(second);
        let recent = self.down_firsts.push(first);
        // In the order of the taps, since another order rounds differently.
        let sum = add_taps([0.0; 2], &self.down_taps[..half], &recent[..half]);
        // h[c] is exactly 0.5.
        let sum = [sum[0] + 0.5 * middle[0], sum[1] + 0.5 * middle[1]];
        add_taps(sum, &self.down_taps[half..], &recent[half..])
    }
}

/// A fixed delay at the highest rate, to round the latency up to whole host samples.
#[derive(Debug, Clone)]
struct Pad {
    buffer: [Frame; MAX_RATIO],
    pos: usize,
    delay: usize,
}

impl Pad {
    fn new() -> Self {
        Self { buffer: [[0.0; 2]; MAX_RATIO], pos: 0, delay: 0 }
    }

    #[inline]
    fn process(&mut self, x: Frame) -> Frame {
        self.buffer[self.pos % MAX_RATIO] = x;
        let out = self.buffer[(self.pos + MAX_RATIO - self.delay) % MAX_RATIO];
        self.pos = (self.pos + 1) % MAX_RATIO;
        out
    }

    fn reset(&mut self) {
        self.buffer = [[0.0; 2]; MAX_RATIO];
        self.pos = 0;
    }
}

/// The stage delays in host samples, as a fraction over `MAX_RATIO`.
fn latency_eighths(factor: Factor, stages: &[Stage]) -> usize {
    stages[..factor.stages()].iter().enumerate().map(|(k, stage)| (stage.centre * MAX_RATIO) >> k).sum()
}

/// Two channels' oversampler, with room for every factor so switching never allocates.
#[derive(Debug, Clone)]
pub struct Oversampler {
    factor: Factor,
    stages: Vec<Stage>,
    pad: Pad,
    latency: usize,
}

impl Oversampler {
    pub fn new(factor: Factor) -> Self {
        let stages = vec![Stage::new(FIRST_STAGE_TAPS), Stage::new(LATER_STAGE_TAPS), Stage::new(LATER_STAGE_TAPS)];
        let mut this = Self { factor, stages, pad: Pad::new(), latency: 0 };
        this.set_factor(factor);
        this
    }

    /// The round trip's delay in host samples, for `factor`.
    pub fn latency_for(factor: Factor) -> usize {
        // The stage lengths are fixed, so this doesn't depend on the instance.
        let centres = [(FIRST_STAGE_TAPS - 1) / 2, (LATER_STAGE_TAPS - 1) / 2, (LATER_STAGE_TAPS - 1) / 2];
        let eighths: usize = centres[..factor.stages()].iter().enumerate().map(|(k, c)| (c * MAX_RATIO) >> k).sum();
        eighths.div_ceil(MAX_RATIO)
    }

    pub fn factor(&self) -> Factor {
        self.factor
    }

    pub fn latency(&self) -> usize {
        self.latency
    }

    /// Switches the factor and clears the filters.
    pub fn set_factor(&mut self, factor: Factor) {
        self.factor = factor;
        let eighths = latency_eighths(factor, &self.stages);
        self.latency = eighths.div_ceil(MAX_RATIO);
        // The pad runs at the highest rate in use, `ratio` samples per host sample.
        let spare_eighths = self.latency * MAX_RATIO - eighths;
        self.pad.delay = spare_eighths * factor.ratio() / MAX_RATIO;
        debug_assert_eq!(spare_eighths * factor.ratio() % MAX_RATIO, 0);
        self.reset();
    }

    pub fn reset(&mut self) {
        for stage in &mut self.stages {
            stage.reset();
        }
        self.pad.reset();
    }

    /// Runs one host sample through `shape` at the oversampled rate and back. `shape` gets all the
    /// samples between this host sample and the next, oldest first, to change in place.
    #[inline]
    pub fn process(&mut self, x: Frame, shape: impl FnOnce(&mut [Frame])) -> Frame {
        let stages = self.factor.stages();
        let mut buf = [[0.0_f32; 2]; MAX_RATIO];
        buf[0] = x;
        let mut len = 1;
        // Up: each stage doubles the samples, fed to it oldest first.
        for stage in &mut self.stages[..stages] {
            let input = buf;
            for i in 0..len {
                let [a, b] = stage.up(input[i]);
                buf[2 * i] = a;
                buf[2 * i + 1] = b;
            }
            len *= 2;
        }
        if self.pad.delay > 0 {
            for v in &mut buf[..len] {
                *v = self.pad.process(*v);
            }
        }
        shape(&mut buf[..len]);
        // Down: each stage halves them, front to back.
        for stage in self.stages[..stages].iter_mut().rev() {
            len /= 2;
            for i in 0..len {
                buf[i] = stage.down([buf[2 * i], buf[2 * i + 1]]);
            }
        }
        buf[0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_band_has_the_half_band_shape() {
        for taps in [FIRST_STAGE_TAPS, LATER_STAGE_TAPS] {
            let h = half_band(taps);
            let c = (taps - 1) / 2;
            assert_eq!(h[c], 0.5);
            assert!((h.iter().sum::<f64>() - 1.0).abs() < 1e-12);
            for k in 0..taps {
                assert!((h[k] - h[taps - 1 - k]).abs() < 1e-15, "not symmetric");
            }
        }
    }

    #[test]
    fn first_stage_stopband_is_at_least_75_db_down() {
        // The response from 0.57 of the low rate's Nyquist (where images and aliases land) up.
        let h = half_band(FIRST_STAGE_TAPS);
        let magnitude = |f: f64| {
            let (re, im) = h.iter().enumerate().fold((0.0, 0.0), |(re, im), (n, &t)| {
                let w = 2.0 * PI * f * n as f64;
                (re + t * w.cos(), im - t * w.sin())
            });
            (re * re + im * im).sqrt()
        };
        // f is in cycles per high-rate sample: the low rate's Nyquist is 0.25.
        for i in 0..=200 {
            let f = 0.285 + (0.5 - 0.285) * i as f64 / 200.0;
            let db = 20.0 * magnitude(f).log10();
            assert!(db < -75.0, "{db:.1} dB at {f}");
        }
        for i in 0..=100 {
            let f = 0.2 * i as f64 / 100.0;
            let db = 20.0 * magnitude(f).log10();
            assert!(db.abs() < 0.01, "passband {db} dB at {f}");
        }
    }

    #[test]
    fn latency_is_reported_in_whole_host_samples() {
        assert_eq!(Oversampler::latency_for(Factor::X1), 0);
        assert_eq!(Oversampler::latency_for(Factor::X2), 39);
        assert_eq!(Oversampler::latency_for(Factor::X4), 45);
        assert_eq!(Oversampler::latency_for(Factor::X8), 48);
        for factor in Factor::ALL {
            assert_eq!(Oversampler::new(factor).latency(), Oversampler::latency_for(factor));
        }
    }

    #[test]
    fn a_linear_round_trip_is_the_input_delayed_by_the_latency() {
        let sr = 48_000.0_f32;
        for factor in Factor::ALL {
            let mut os = Oversampler::new(factor);
            let latency = os.latency();
            let input: Vec<f32> = (0..4800)
                .map(|n| {
                    let t = n as f32 / sr;
                    0.5 * (2.0 * std::f32::consts::PI * 997.0 * t).sin() + 0.3 * (2.0 * std::f32::consts::PI * 7_919.0 * t).sin()
                })
                .collect();
            let output: Vec<f32> = input
                .iter()
                .map(|&x| {
                    let [left, right] = os.process([x, -x], |_| {});
                    assert_eq!(left, -right, "the channels go through the same filters");
                    left
                })
                .collect();
            let worst = (1000..input.len()).map(|n| (output[n] - input[n - latency]).abs()).fold(0.0_f32, f32::max);
            assert!(worst < 2e-3, "{factor:?}: off by {worst} at latency {latency}");
            // One sample either side is clearly worse, so the latency isn't just close.
            for wrong in [Some(latency + 1), latency.checked_sub(1)].into_iter().flatten() {
                let off = (1000..input.len()).map(|n| (output[n] - input[n - wrong]).abs()).fold(0.0_f32, f32::max);
                assert!(off > 0.05, "{factor:?}: latency {wrong} also fits ({off})");
            }
        }
    }
}
