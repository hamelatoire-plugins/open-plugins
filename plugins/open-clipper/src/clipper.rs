//! The clipper's DSP: a drive, a soft (tanh) or hard (clamp) curve, a ceiling, and a dry mix.
//!
//! The curve runs at 2x (the half-band oversampler below, copied from Open Bass Pedalboard's
//! `src/oversampling.rs`, ADR 0053 there), so the harmonics it makes above Nyquist fold back
//! less. The dry path is delayed by the same `OVERSAMPLE_LATENCY` so a mix stays comb-free.
//! Everything here is free of nice-plug, so the tests drive it directly.

/// The most channels the clipper runs (a stereo plugin).
pub const MAX_CHANNELS: usize = 2;

/// The delay the oversampler adds, round trip, in host samples. The plugin reports it.
pub const OVERSAMPLE_LATENCY: usize = 3;

/// The even branch's allpass coefficients, and the odd branch's.
const EVEN_COEFFS: [f32; 2] = [0.5726287, 0.0895902];
const ODD_COEFFS: [f32; 2] = [0.8467317, 0.3099376];

/// Flushes values too small to matter (under -400 dB), so an allpass decays to exact silence and
/// never into subnormals.
#[inline]
fn flush(x: f32) -> f32 {
    if x.abs() < 1e-20 || !x.is_finite() {
        0.0
    } else {
        x
    }
}

/// `y = a x + x[n-1] - a y[n-1]`: a first-order allpass at the host rate.
#[derive(Clone, Copy, Debug, Default)]
struct Allpass {
    a: f32,
    x1: f32,
    y1: f32,
}

impl Allpass {
    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = flush(self.a * x + self.x1 - self.a * self.y1);
        self.x1 = x;
        self.y1 = y;
        y
    }
}

/// One polyphase branch: two allpass sections in a row.
#[derive(Clone, Copy, Debug)]
struct Branch([Allpass; 2]);

impl Branch {
    fn new(a: [f32; 2]) -> Self {
        Self([Allpass { a: a[0], ..Allpass::default() }, Allpass { a: a[1], ..Allpass::default() }])
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let [first, second] = &mut self.0;
        second.process(first.process(x))
    }

    fn reset(&mut self) {
        for s in &mut self.0 {
            s.x1 = 0.0;
            s.y1 = 0.0;
        }
    }
}

/// A 2x oversampler around one memoryless curve, per channel.
#[derive(Clone, Copy, Debug)]
pub struct Oversampler {
    even_up: Branch,
    odd_up: Branch,
    even_down: Branch,
    odd_down: Branch,
    /// The odd branch's output from the previous host sample, which joins the even one.
    odd_prev: f32,
}

impl Default for Oversampler {
    fn default() -> Self {
        Self::new()
    }
}

impl Oversampler {
    pub fn new() -> Self {
        Self {
            even_up: Branch::new(EVEN_COEFFS),
            odd_up: Branch::new(ODD_COEFFS),
            even_down: Branch::new(EVEN_COEFFS),
            odd_down: Branch::new(ODD_COEFFS),
            odd_prev: 0.0,
        }
    }

    /// Upsample `x` to its 2x pair, (even, odd).
    #[inline]
    pub fn up(&mut self, x: f32) -> [f32; 2] {
        [self.even_up.process(x), self.odd_up.process(x)]
    }

    /// The 2x pair back to one host sample.
    #[inline]
    pub fn down(&mut self, pair: [f32; 2]) -> f32 {
        let even = self.even_down.process(pair[0]);
        let odd = self.odd_down.process(pair[1]);
        let y = 0.5 * (even + self.odd_prev);
        self.odd_prev = odd;
        y
    }

    /// Upsample, apply `curve` to each 2x sample, and downsample. The output is
    /// `OVERSAMPLE_LATENCY` host samples behind the input.
    #[inline]
    pub fn process(&mut self, x: f32, curve: fn(f32) -> f32) -> f32 {
        let [even, odd] = self.up(x);
        self.down([curve(even), curve(odd)])
    }

    pub fn reset(&mut self) {
        for b in [&mut self.even_up, &mut self.odd_up, &mut self.even_down, &mut self.odd_down] {
            b.reset();
        }
        self.odd_prev = 0.0;
    }
}

/// Delays the dry path by `OVERSAMPLE_LATENCY`, so it lines up with the oversampled wet path.
#[derive(Clone, Copy, Debug, Default)]
pub struct Aligned {
    buf: [f32; OVERSAMPLE_LATENCY],
}

impl Aligned {
    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let out = self.buf[OVERSAMPLE_LATENCY - 1];
        self.buf.copy_within(0..OVERSAMPLE_LATENCY - 1, 1);
        self.buf[0] = x;
        out
    }

    pub fn reset(&mut self) {
        self.buf = [0.0; OVERSAMPLE_LATENCY];
    }
}

/// The two clipping curves. Both map ±1 to about ±1, so the ceiling sets the level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// `tanh`: rounds off gradually and never reaches the rail.
    Soft,
    /// A hard clamp at ±1: a flat top and sharp corners.
    Hard,
}

/// Soft clipping: `tanh`, which rounds the peaks and never quite reaches ±1.
#[inline]
pub fn soft_curve(x: f32) -> f32 {
    x.tanh()
}

/// Hard clipping: a clamp at ±1.
#[inline]
pub fn hard_curve(x: f32) -> f32 {
    x.clamp(-1.0, 1.0)
}

impl Shape {
    pub fn curve(self) -> fn(f32) -> f32 {
        match self {
            Self::Soft => soft_curve,
            Self::Hard => hard_curve,
        }
    }
}

/// What the clipper does, per sample. Levels are in dB, `mix` is 0 (dry) to 1 (clipped).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub drive_db: f32,
    pub ceiling_db: f32,
    pub shape: Shape,
    pub mix: f32,
}

/// One channel's clipper.
#[derive(Clone, Copy, Debug, Default)]
pub struct Clipper {
    over: Oversampler,
    dry: Aligned,
}

impl Clipper {
    pub fn reset(&mut self) {
        self.over.reset();
        self.dry.reset();
    }

    /// One sample through the clipper. Non-finite input is treated as silence (the rule the
    /// Open Bass Pedalboard keeps: no NaNs out).
    #[inline]
    pub fn process(&mut self, x: f32, s: &Settings) -> f32 {
        let x = if x.is_finite() { x } else { 0.0 };
        let drive = 10.0_f32.powf(s.drive_db / 20.0);
        let ceiling = 10.0_f32.powf(s.ceiling_db / 20.0);
        let wet = self.over.process(x * drive, s.shape.curve()) * ceiling;
        let dry = self.dry.process(x);
        dry * (1.0 - s.mix) + wet * s.mix
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOUD: Settings = Settings { drive_db: 24.0, ceiling_db: 0.0, shape: Shape::Hard, mix: 1.0 };

    /// The round trip, from an impulse, is the reported latency.
    #[test]
    fn the_round_trip_is_the_reported_latency() {
        let mut o = Oversampler::new();
        let mut peak = (0usize, 0.0f32);
        for k in 0..512 {
            let x = if k == 100 { 1.0 } else { 0.0 };
            let y = o.process(x, |v| v);
            if y.abs() > peak.1.abs() {
                peak = (k, y);
            }
        }
        assert_eq!(peak.0 - 100, OVERSAMPLE_LATENCY);
    }

    /// Mix 0 is the dry input, delayed by the latency and nothing else.
    #[test]
    fn mix_zero_is_the_delayed_dry_signal() {
        let mut c = Clipper::default();
        let s = Settings { mix: 0.0, ..LOUD };
        for k in 0..256 {
            let x = (k as f32 * 0.05).sin();
            let y = c.process(x, &s);
            if k >= OVERSAMPLE_LATENCY {
                let expected = ((k - OVERSAMPLE_LATENCY) as f32 * 0.05).sin();
                assert_eq!(y, expected, "sample {k}");
            }
        }
    }

    /// The hard curve never goes past its ceiling by more than the oversampler's ringing.
    #[test]
    fn hard_clipping_stays_near_the_ceiling() {
        let mut c = Clipper::default();
        let s = Settings { ceiling_db: -6.0, ..LOUD };
        let ceiling = 10.0_f32.powf(-6.0 / 20.0);
        let peak = (0..4096)
            .map(|k| c.process((k as f32 * 0.01).sin() * 4.0, &s).abs())
            .fold(0.0, f32::max);
        assert!(peak < ceiling * 1.1, "peak {peak} over ceiling {ceiling}");
    }

    /// Soft clipping leaves a quiet signal almost alone.
    #[test]
    fn soft_clipping_is_near_linear_at_low_level() {
        let mut c = Clipper::default();
        let s = Settings { drive_db: 0.0, ceiling_db: 0.0, shape: Shape::Soft, mix: 1.0 };
        for k in 0..2048 {
            let x = 0.01 * (k as f32 * 0.02).sin();
            let y = c.process(x, &s);
            if k >= 64 {
                let delayed = 0.01 * (((k - OVERSAMPLE_LATENCY) as f32) * 0.02).sin();
                assert!((y - delayed).abs() < 0.002, "sample {k}: {y} vs {delayed}");
            }
        }
    }

    /// After the input goes silent the output decays to exact zeros, never through the
    /// subnormals. The limit sits above them (they're under 1.2e-38), so a decay toward them
    /// fails here even on a CPU set to flush them to zero.
    #[test]
    fn a_silent_tail_decays_to_zero_not_to_subnormals() {
        const QUIETEST: f32 = 1e-35;
        for shape in [Shape::Soft, Shape::Hard] {
            for drive_db in [0.0, 12.0, 36.0] {
                for ceiling_db in [-24.0, -1.0, 0.0] {
                    for mix in [0.0, 0.01, 0.5, 1.0] {
                        let s = Settings { drive_db, ceiling_db, shape, mix };
                        let mut c = Clipper::default();
                        for k in 0..4_800 {
                            c.process(0.8 * (k as f32 * 0.05).sin(), &s);
                        }
                        let mut last = 0.0;
                        for k in 0..4_800 {
                            last = c.process(0.0, &s);
                            assert!(last == 0.0 || last.abs() >= QUIETEST, "{last:e} at {k}, {s:?}");
                        }
                        assert_eq!(last, 0.0, "{s:?}");
                    }
                }
            }
        }
    }

    /// Silence in, silence out, and non-finite input never reaches the output.
    #[test]
    fn non_finite_input_is_silence() {
        let mut c = Clipper::default();
        for x in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(c.process(x, &LOUD).is_finite());
        }
    }
}
