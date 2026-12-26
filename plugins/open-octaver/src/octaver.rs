//! The octaver engine (ADR 0030, ported from Open Bass Pedalboard): a flip-flop sub, one or two
//! octaves down, tracked so a pick click or a second harmonic doesn't flip it, and a chord
//! follows its lowest note; a level gate closes the octaves when the note has gone. One octave
//! up is a rectified note with no flip. Nothing is delayed and nothing is allocated per sample.

use pedal_blocks::{flush, Biquad, Coeffs, Fade};

pub const MAX_CHANNELS: usize = 2;

/// A crossing within this fraction of the tracked period of the last accepted one is ignored.
const LOCK: f32 = 0.6;
/// The gate opens while the level is above this fraction of a slow peak (about -40 dB).
const GATE_RATIO: f32 = 0.01;
/// How fast the gate's peak falls back, per sample.
const PEAK_DECAY: f32 = 0.999_999;

/// The octaver's settings. Each level is 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OctSettings {
    pub on: bool,
    /// The level of the note one octave down.
    pub sub: f32,
    /// The level of the original note.
    pub dry: f32,
    /// The level of the note one octave up.
    pub up: f32,
    /// The level of the note two octaves down.
    pub sub2: f32,
}

impl Default for OctSettings {
    fn default() -> Self {
        Self { on: true, sub: 0.7, dry: 1.0, up: 0.0, sub2: 0.0 }
    }
}

#[derive(Clone, Copy)]
struct Channel {
    /// The 260 Hz low-pass, twice: the note the tracker and the sub follow.
    pre: [Biquad; 2],
    level: Biquad,
    post: Biquad,
    post2: Biquad,
    up_pre: Biquad,
    up_post: Biquad,
    gate_lp: Biquad,
    positive: bool,
    flip: bool,
    flip2: bool,
    floor: f32,
    /// Samples so far, and the sample of the last crossing seen and of the last one accepted.
    n: u64,
    seen: u64,
    last: u64,
    /// The tracked period in samples, 0 until two crossings have been accepted.
    t_est: f32,
    gate_peak: f32,
}

impl Channel {
    fn new(sr: f32) -> Self {
        let pre = Biquad::new(Coeffs::lowpass(sr, 260.0, 0.707));
        Self {
            pre: [pre, pre],
            level: Biquad::new(Coeffs::lowpass(sr, 60.0, 0.707)),
            post: Biquad::new(Coeffs::lowpass(sr, 140.0, 0.707)),
            post2: Biquad::new(Coeffs::lowpass(sr, 90.0, 0.707)),
            up_pre: Biquad::new(Coeffs::lowpass(sr, 1_500.0, 0.707)),
            up_post: Biquad::new(Coeffs::highpass(sr, 50.0, 0.707)),
            gate_lp: Biquad::new(Coeffs::lowpass(sr, 20.0, 0.707)),
            positive: false,
            flip: false,
            flip2: false,
            floor: 0.0,
            n: 0,
            seen: 0,
            last: 0,
            t_est: 0.0,
            gate_peak: 0.0,
        }
    }

    /// Whether an upward crossing at the current sample is accepted, and if so updates the
    /// period estimate. A note that has stopped for more than two periods starts the tracker again.
    fn accept_crossing(&mut self) -> bool {
        let since_seen = (self.n - self.seen) as f32;
        self.seen = self.n;
        if self.t_est > 0.0 && (self.n - self.last) as f32 > 2.0 * self.t_est {
            self.t_est = 0.0;
        }
        let blocked = self.t_est > 0.0 && since_seen < LOCK * self.t_est;
        if blocked {
            return false;
        }
        if self.last > 0 {
            let p = (self.n - self.last) as f32;
            self.t_est = if self.t_est == 0.0 { p } else { 0.8 * self.t_est + 0.2 * p };
        }
        self.last = self.n;
        true
    }

    /// 1 while the level is above the gate's threshold, smoothed, else 0.
    fn gate(&mut self, level: f32) -> f32 {
        self.gate_peak = level.max(self.gate_peak * PEAK_DECAY);
        let target = if level > GATE_RATIO * self.gate_peak { 1.0 } else { 0.0 };
        self.gate_lp.process(target)
    }
}

/// The octaver for up to two channels. Its output is exactly its input while it is off.
pub struct OctaveEngine {
    fade: Fade,
    channels: [Channel; MAX_CHANNELS],
    sub: f32,
    dry: f32,
    up: f32,
    sub2: f32,
}

impl OctaveEngine {
    pub fn new(sample_rate: f32) -> Self {
        // Starts off, as the pedalboard's pedals do: the first `set` with `on` fades it in.
        Self {
            fade: Fade::new(false, sample_rate),
            channels: [Channel::new(sample_rate); MAX_CHANNELS],
            sub: 0.7,
            dry: 1.0,
            up: 0.0,
            sub2: 0.0,
        }
    }

    pub fn set(&mut self, s: &OctSettings) {
        self.fade.set(s.on);
        self.sub = s.sub;
        self.dry = s.dry;
        self.up = s.up;
        self.sub2 = s.sub2;
    }

    /// Processes one frame in place: one sample per channel, at most `MAX_CHANNELS`.
    pub fn process(&mut self, frame: &mut [f32]) {
        // Non-finite input is treated as silence, so no NaN reaches the filters or the output.
        for x in frame.iter_mut() {
            if !x.is_finite() {
                *x = 0.0;
            }
        }
        let fade = self.fade.next();
        if fade == 0.0 {
            return;
        }
        for (x, c) in frame.iter_mut().zip(&mut self.channels) {
            let first = c.pre[0].process(*x);
            let low = c.pre[1].process(first);
            c.floor = flush(c.floor * 0.9995).max(low.abs() * 0.05);
            let h = c.floor + 1e-5;
            c.n += 1;
            let rise = if !c.positive && low > h {
                c.positive = true;
                c.accept_crossing()
            } else {
                if c.positive && low < -h {
                    c.positive = false;
                }
                false
            };
            if rise {
                c.flip = !c.flip;
                if c.flip {
                    c.flip2 = !c.flip2;
                }
            }
            // The rectified level, smoothed, is about 0.64 of the peak of a sine.
            let level = c.level.process(low.abs()) * 2.2;
            let gate = c.gate(level);
            let square = if c.flip { 1.0 } else { -1.0 };
            let sub = c.post.process(square * level) * self.sub * 2.0 * gate;
            let square2 = if c.flip2 { 1.0 } else { -1.0 };
            let sub2 = c.post2.process(square2 * level) * self.sub2 * 2.0 * gate;
            // |x| doubles the frequency; the high-pass takes off the DC it leaves.
            let up = c.up_post.process(c.up_pre.process(*x).abs()) * self.up * 2.0;
            let wet = *x * self.dry + sub + sub2 + up;
            *x += (wet - *x) * fade;
        }
    }

    pub fn reset(&mut self) {
        for c in &mut self.channels {
            for b in &mut c.pre {
                b.reset();
            }
            c.level.reset();
            c.post.reset();
            c.post2.reset();
            c.up_pre.reset();
            c.up_post.reset();
            c.gate_lp.reset();
            c.positive = false;
            c.flip = false;
            c.flip2 = false;
            c.floor = 0.0;
            c.n = 0;
            c.seen = 0;
            c.last = 0;
            c.t_est = 0.0;
            c.gate_peak = 0.0;
        }
    }
}
