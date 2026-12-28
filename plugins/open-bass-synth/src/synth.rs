//! The bass synth's engine, ported from the Open Bass Pedalboard's synth pedal (ADR 0018) with its
//! pitch tracker from ADR 0034. It follows the note's pitch from zero crossings for the first
//! period, then from an MPM check with a sub-octave guard, and plays one of eleven voices through a
//! state-variable filter that the note's dynamics sweep. All memory is allocated in `new`.

use std::f32::consts::{PI, TAU};

/// The channels a frame carries (mono or stereo).
pub const MAX_CHANNELS: usize = 2;
pub type Frame = [f32; MAX_CHANNELS];

/// The synth's voices. The order matches `lib::SynthVoice`, whose variant ids are saved in sessions.
pub const SYNTH_VOICES: usize = 11;

pub const SYNTH_MIN_HZ: f32 = 25.0;
pub const SYNTH_MAX_HZ: f32 = 500.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SynthSettings {
    pub on: bool,
    pub dry: f32,
    pub synth: f32,
    /// How much playing strength opens the synth and its filter, 0 to 1.
    pub sens: f32,
    /// The cutoff, or the LFO speed for Wobble, or the glide time for Glide, 0 to 1.
    pub ctrl: f32,
    pub voice: usize,
}

// ------------------------------------------------------------------ building blocks
// Copied from the pedalboard's `dsp.rs` and `effects.rs` so this crate stands alone (ADR 0034's
// code, unchanged). A fix to either copy belongs in both.

/// Flushes values too small to matter, so filters never run on denormals.
#[inline]
fn flush(x: f32) -> f32 {
    if x.abs() < 1e-20 || !x.is_finite() {
        0.0
    } else {
        x
    }
}

/// Biquad coefficients from the RBJ cookbook, normalised so a0 is 1.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Coeffs {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
}

impl Coeffs {
    fn normalise(b0: f64, b1: f64, b2: f64, a0: f64, a1: f64, a2: f64) -> Self {
        Self { b0: (b0 / a0) as f32, b1: (b1 / a0) as f32, b2: (b2 / a0) as f32, a1: (a1 / a0) as f32, a2: (a2 / a0) as f32 }
    }

    fn parts(sample_rate: f32, freq: f32, q: f32) -> (f64, f64, f64) {
        let freq = (freq as f64).clamp(10.0, sample_rate as f64 * 0.45);
        let w = 2.0 * std::f64::consts::PI * freq / sample_rate as f64;
        (w.cos(), w.sin(), w.sin() / (2.0 * q as f64))
    }

    fn lowpass(sample_rate: f32, freq: f32, q: f32) -> Self {
        let (c, _, alpha) = Self::parts(sample_rate, freq, q);
        let s = (1.0 - c) / 2.0;
        Self::normalise(s, 2.0 * s, s, 1.0 + alpha, -2.0 * c, 1.0 - alpha)
    }
}

/// A biquad in transposed direct form II.
#[derive(Clone, Copy, Debug)]
struct Biquad {
    c: Coeffs,
    z1: f32,
    z2: f32,
}

impl Biquad {
    fn new(c: Coeffs) -> Self {
        Self { c, z1: 0.0, z2: 0.0 }
    }

    fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let c = &self.c;
        let y = c.b0 * x + self.z1;
        self.z1 = flush(c.b1 * x - c.a1 * y + self.z2);
        self.z2 = flush(c.b2 * x - c.a2 * y);
        y
    }
}

/// A one-pole smoother with a time constant in seconds.
fn one_pole(sample_rate: f32, seconds: f32) -> f32 {
    1.0 - (-1.0 / (seconds.max(1e-5) * sample_rate)).exp()
}

/// A state-variable filter (Cytomic's trapezoidal form), stable while the cutoff moves.
#[derive(Clone, Copy, Debug, Default)]
struct Svf {
    ic1: f32,
    ic2: f32,
}

impl Svf {
    fn reset(&mut self) {
        *self = Self::default();
    }

    /// The low-pass output, for a cutoff `freq` and resonance `q`.
    #[inline]
    fn lowpass(&mut self, x: f32, sample_rate: f32, freq: f32, q: f32) -> f32 {
        let g = (PI * freq.clamp(10.0, sample_rate * 0.45) / sample_rate).tan();
        let k = 1.0 / q.max(0.1);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let v3 = x - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + a2 * self.ic1 + a3 * v3;
        self.ic1 = flush(2.0 * v1 - self.ic1);
        self.ic2 = flush(2.0 * v2 - self.ic2);
        v2
    }
}

/// A 0 to 1 fade that follows the footswitch, so switching never clicks.
#[derive(Clone, Copy, Debug)]
struct Fade {
    value: f32,
    target: f32,
    step: f32,
}

impl Fade {
    fn new(on: bool, sample_rate: f32) -> Self {
        let v = if on { 1.0 } else { 0.0 };
        Self { value: v, target: v, step: 1.0 / (0.01 * sample_rate) }
    }

    fn set(&mut self, on: bool) {
        self.target = if on { 1.0 } else { 0.0 };
    }

    #[inline]
    fn next(&mut self) -> f32 {
        if self.value < self.target {
            self.value = (self.value + self.step).min(self.target);
        } else if self.value > self.target {
            self.value = (self.value - self.step).max(self.target);
        }
        self.value
    }
}

fn mono(frame: &Frame, n: usize) -> f32 {
    frame[..n].iter().sum::<f32>() / n.max(1) as f32
}

/// A sine LFO's phase, advanced by one sample.
fn advance(phase: &mut f32, rate_hz: f32, sr: f32) {
    *phase = (*phase + rate_hz / sr).fract();
}

// --------------------------------------------------------------------------- voices

#[derive(Clone, Copy, Debug, PartialEq)]
enum Wave {
    Saw,
    Square,
    Pulse,
    Sine,
}

/// How each voice is built from the same parts.
#[derive(Clone, Copy, Debug)]
struct Voice {
    wave: Wave,
    /// Octaves below the note.
    octave_down: i32,
    /// A second oscillator this many cents above the first, or 0 for none.
    detune_cents: f32,
    /// A square one octave below, mixed in at this level.
    sub: f32,
    /// How far the playing strength moves the cutoff, in octaves (negative closes it).
    env_octaves: f32,
    resonance: f32,
    /// Ctrl is the speed of an LFO on the cutoff instead of the cutoff itself.
    lfo: bool,
    /// Ctrl is a glide time between notes instead of the cutoff.
    glide: bool,
    /// No filter at all: raw and buzzy.
    raw: bool,
}

const VOICES: [Voice; SYNTH_VOICES] = [
    // Saw: a classic filtered saw that opens as you dig in.
    Voice {
        wave: Wave::Saw,
        octave_down: 0,
        detune_cents: 0.0,
        sub: 0.0,
        env_octaves: 3.0,
        resonance: 1.5,
        lfo: false,
        glide: false,
        raw: false,
    },
    // Square: hollow and round.
    Voice {
        wave: Wave::Square,
        octave_down: 0,
        detune_cents: 0.0,
        sub: 0.0,
        env_octaves: 2.5,
        resonance: 1.2,
        lfo: false,
        glide: false,
        raw: false,
    },
    // Sub pulse: a narrow pulse an octave down, for weight.
    Voice {
        wave: Wave::Pulse,
        octave_down: 1,
        detune_cents: 0.0,
        sub: 0.0,
        env_octaves: 2.0,
        resonance: 1.0,
        lfo: false,
        glide: false,
        raw: false,
    },
    // Twin saw: two saws a little apart, wide and thick.
    Voice {
        wave: Wave::Saw,
        octave_down: 0,
        detune_cents: 12.0,
        sub: 0.0,
        env_octaves: 2.5,
        resonance: 1.2,
        lfo: false,
        glide: false,
        raw: false,
    },
    // Octave stack: a saw with a square sub.
    Voice {
        wave: Wave::Saw,
        octave_down: 0,
        detune_cents: 0.0,
        sub: 0.8,
        env_octaves: 2.5,
        resonance: 1.4,
        lfo: false,
        glide: false,
        raw: false,
    },
    // Squelch: a big resonant sweep.
    Voice {
        wave: Wave::Saw,
        octave_down: 0,
        detune_cents: 0.0,
        sub: 0.0,
        env_octaves: 4.5,
        resonance: 7.0,
        lfo: false,
        glide: false,
        raw: false,
    },
    // Wobble: the cutoff swings on an LFO.
    Voice {
        wave: Wave::Square,
        octave_down: 0,
        detune_cents: 0.0,
        sub: 0.5,
        env_octaves: 0.0,
        resonance: 4.0,
        lfo: true,
        glide: false,
        raw: false,
    },
    // Chip: a raw square, no filter.
    Voice {
        wave: Wave::Square,
        octave_down: 0,
        detune_cents: 0.0,
        sub: 0.0,
        env_octaves: 0.0,
        resonance: 0.7,
        lfo: false,
        glide: false,
        raw: true,
    },
    // Sweep down: the filter closes as you play harder.
    Voice {
        wave: Wave::Saw,
        octave_down: 0,
        detune_cents: 0.0,
        sub: 0.0,
        env_octaves: -3.0,
        resonance: 3.0,
        lfo: false,
        glide: false,
        raw: false,
    },
    // Glide: a saw that slides between notes.
    Voice {
        wave: Wave::Saw,
        octave_down: 0,
        detune_cents: 0.0,
        sub: 0.3,
        env_octaves: 2.0,
        resonance: 1.5,
        lfo: false,
        glide: true,
        raw: false,
    },
    // Ghost: a soft sine an octave down.
    Voice {
        wave: Wave::Sine,
        octave_down: 1,
        detune_cents: 0.0,
        sub: 0.0,
        env_octaves: 1.0,
        resonance: 0.8,
        lfo: false,
        glide: false,
        raw: false,
    },
];

/// A polyBLEP correction for a step at phase 0, so the saw and square don't alias much.
fn poly_blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let t = t / dt;
        2.0 * t - t * t - 1.0
    } else if t > 1.0 - dt {
        let t = (t - 1.0) / dt;
        t * t + 2.0 * t + 1.0
    } else {
        0.0
    }
}

fn oscillator(wave: Wave, phase: f32, dt: f32) -> f32 {
    match wave {
        Wave::Saw => 2.0 * phase - 1.0 - poly_blep(phase, dt),
        Wave::Square | Wave::Pulse => {
            let width = if wave == Wave::Pulse { 0.25 } else { 0.5 };
            let naive = if phase < width { 1.0 } else { -1.0 };
            naive + poly_blep(phase, dt) - poly_blep((phase + 1.0 - width).fract(), dt)
        }
        Wave::Sine => (TAU * phase).sin(),
    }
}

// -------------------------------------------------------------------------- tracker

/// The longest window the MPM pitch check reads, in decimated samples.
const MPM_RING: usize = 1024;
const MPM_MIN_WINDOW: usize = 512;
/// The note is under 500 Hz, so the MPM check works on about 8 kHz (ADR 0034).
const MPM_RATE: f32 = 8_000.0;
/// How often the MPM check runs (ADR 0034 measured 5 ms at about 67 ms of CPU per second).
const MPM_EVERY_S: f32 = 0.010;
/// McLeod's clarity: a confident MPM peak is at least this high in the normalised difference.
const MPM_CLARITY: f32 = 0.9;

/// The MPM pitch check (McLeod's NSDF with the key-maximum rule and a sub-octave guard, ADR 0034).
/// It keeps its own buffers, allocated in `new`, so `process` allocates nothing.
struct Mpm {
    /// The last `MPM_RING` decimated samples of the low-passed note, and where the next one goes.
    ring: Vec<f32>,
    head: usize,
    win: Vec<f32>,
    prefix: Vec<f32>,
    nsdf: Vec<f32>,
    peaks: Vec<(usize, f32)>,
    /// The decimation factor, the decimated rate, and the decimated samples between checks.
    dec: usize,
    fs: f32,
    every: usize,
    dec_sum: f32,
    dec_count: usize,
    decimated: usize,
    /// The last confident pitch, or none, until the next check.
    held: Option<f32>,
}

impl Mpm {
    fn new(sr: f32) -> Self {
        let dec = (sr / MPM_RATE).round().max(1.0) as usize;
        let fs = sr / dec as f32;
        Self {
            ring: vec![0.0; MPM_RING],
            head: 0,
            win: vec![0.0; MPM_RING],
            prefix: vec![0.0; MPM_RING + 1],
            nsdf: vec![0.0; MPM_RING / 2 + 1],
            peaks: Vec::with_capacity(MPM_RING / 2 + 1),
            dec,
            fs,
            every: ((MPM_EVERY_S * fs).round() as usize).max(1),
            dec_sum: 0.0,
            dec_count: 0,
            decimated: 0,
            held: None,
        }
    }

    fn reset(&mut self) {
        self.ring.fill(0.0);
        self.head = 0;
        self.dec_sum = 0.0;
        self.dec_count = 0;
        self.decimated = 0;
        self.held = None;
    }

    /// Takes one low-passed sample. `zc_hz` is the zero-crossing pitch, which sets the window.
    fn push(&mut self, low: f32, zc_hz: f32) {
        self.dec_sum += low;
        self.dec_count += 1;
        if self.dec_count < self.dec {
            return;
        }
        self.ring[self.head] = self.dec_sum / self.dec as f32;
        self.head = (self.head + 1) % MPM_RING;
        self.dec_sum = 0.0;
        self.dec_count = 0;
        self.decimated += 1;
        if self.decimated.is_multiple_of(self.every) {
            // Six periods of the zero-crossing pitch, 512 to 1024 samples. It must hold the lag of a
            // 25 Hz fundamental, so it can't shrink with a pitch that is an octave high.
            let window = ((6.0 * self.fs / zc_hz).round() as usize).clamp(MPM_MIN_WINDOW, MPM_RING);
            self.held = if self.decimated >= window { self.check(window) } else { None };
        }
    }

    fn check(&mut self, w: usize) -> Option<f32> {
        for k in 0..w {
            self.win[k] = self.ring[(self.head + MPM_RING - w + k) % MPM_RING];
        }
        let (hz, clarity) = mpm_pick(&self.win[..w], self.fs, &mut self.prefix, &mut self.nsdf, &mut self.peaks)?;
        (clarity >= MPM_CLARITY).then_some(hz)
    }
}

/// McLeod's pick on one window: the first NSDF peak at least 93 % of the highest, refined to a
/// fraction of a lag, then the sub-octave guard. Returns (Hz, clarity) or none.
fn mpm_pick(buf: &[f32], fs: f32, prefix: &mut [f32], nsdf: &mut [f32], peaks: &mut Vec<(usize, f32)>) -> Option<(f32, f32)> {
    let w = buf.len();
    let n = w / 2;
    // Prefix sums of the squares, so each lag's energy is two differences, not a second sum.
    prefix[0] = 0.0;
    for i in 0..w {
        prefix[i + 1] = prefix[i] + buf[i] * buf[i];
    }
    let head_energy = prefix[n];
    for (tau, slot) in nsdf.iter_mut().enumerate().take(n + 1) {
        let mut r = 0.0;
        for j in 0..n {
            r += buf[j] * buf[j + tau];
        }
        let m = head_energy + prefix[n + tau] - prefix[tau];
        *slot = if m > 0.0 { 2.0 * r / m } else { 0.0 };
    }
    // The best peak of each positive region after lag 0.
    peaks.clear();
    let mut t = 1;
    while t < n && nsdf[t] > 0.0 {
        t += 1;
    }
    while t < n {
        while t < n && nsdf[t] <= 0.0 {
            t += 1;
        }
        let mut best: Option<(usize, f32)> = None;
        while t < n && nsdf[t] > 0.0 {
            if best.is_none_or(|(_, v)| nsdf[t] > v) {
                best = Some((t, nsdf[t]));
            }
            t += 1;
        }
        peaks.extend(best);
    }
    let max = peaks.iter().map(|p| p.1).fold(0.0, f32::max);
    // The first peak that is at least 93 % of the highest, so an octave-down (double period) peak
    // is taken over a higher-lag one.
    let &(tau, val) = peaks.iter().find(|p| p.1 >= 0.93 * max)?;
    let (y0, y1, y2) = (nsdf[tau - 1], nsdf[tau], nsdf[tau + 1]);
    let denom = y0 - 2.0 * y1 + y2;
    let shift = if denom.abs() > 1e-9 { 0.5 * (y0 - y2) / denom } else { 0.0 };
    let hz = octave_guard(buf, fs / (tau as f32 + shift), fs);
    ((SYNTH_MIN_HZ..=SYNTH_MAX_HZ).contains(&hz)).then_some((hz, val))
}

/// Goertzel power of `x` at `hz`.
fn power_at(x: &[f32], hz: f32, fs: f32) -> f32 {
    let w = TAU * hz / fs;
    let c = 2.0 * w.cos();
    let (mut s1, mut s2) = (0.0f32, 0.0f32);
    for &v in x {
        let s = v + c * s1 - s2;
        s2 = s1;
        s1 = s;
    }
    s1 * s1 + s2 * s2 - c * s1 * s2
}

/// The sub-octave guard: a pitch whose octave below carries at least a tenth of its power in the
/// window is that octave below. It fixes a weak fundamental under a strong second harmonic, where
/// the zero crossings and the MPM peak both lock an octave high.
fn octave_guard(win: &[f32], hz: f32, fs: f32) -> f32 {
    let half = hz / 2.0;
    if half < SYNTH_MIN_HZ || win.len() < 64 {
        return hz;
    }
    if power_at(win, half, fs) >= 0.1 * power_at(win, hz, fs) {
        half
    } else {
        hz
    }
}

// --------------------------------------------------------------------------- synth

/// A monophonic bass synth: it follows the note's pitch, from its zero crossings for the first
/// period and then from an MPM check that is steadier on a weak fundamental (ADR 0034), and plays
/// an oscillator through an envelope-swept filter, at the note's own dynamics.
pub struct Synth {
    fade: Fade,
    sr: f32,
    track: [Biquad; 2],
    positive: bool,
    floor: f32,
    since_crossing: f32,
    /// The zero-crossing pitch, and the MPM check that takes over when it is confident.
    zc_hz: f32,
    mpm: Mpm,
    /// The pitch the tracker follows before the oscillator's glide, and where the oscillator is.
    target_hz: f32,
    freq_hz: f32,
    phase: [f32; 3],
    env: f32,
    attack: f32,
    release: f32,
    lfo: f32,
    filter: Svf,
    settings: SynthSettings,
}

impl Synth {
    pub fn new(sr: f32) -> Self {
        let lp = Biquad::new(Coeffs::lowpass(sr, 300.0, 0.707));
        Self {
            fade: Fade::new(false, sr),
            sr,
            track: [lp, lp],
            positive: false,
            floor: 0.0,
            since_crossing: 0.0,
            zc_hz: 55.0,
            mpm: Mpm::new(sr),
            target_hz: 55.0,
            freq_hz: 55.0,
            phase: [0.0; 3],
            env: 0.0,
            attack: one_pole(sr, 0.002),
            release: one_pole(sr, 0.05),
            lfo: 0.0,
            filter: Svf::default(),
            settings: SynthSettings { on: false, dry: 0.0, synth: 1.0, sens: 0.5, ctrl: 0.5, voice: 0 },
        }
    }

    pub fn set(&mut self, s: &SynthSettings) {
        self.fade.set(s.on);
        self.settings = *s;
    }

    /// The pitch the synth is playing, in Hz.
    pub fn freq(&self) -> f32 {
        self.freq_hz
    }

    /// The pitch the tracker follows, in Hz, before the oscillator's glide.
    pub fn tracked_hz(&self) -> f32 {
        self.target_hz
    }

    /// Processes one frame. `n` is the number of channels in `frame`.
    pub fn process(&mut self, frame: &mut Frame, n: usize) {
        let fade = self.fade.next();
        if fade == 0.0 {
            return;
        }
        let s = self.settings;
        let voice = VOICES[s.voice.min(SYNTH_VOICES - 1)];
        let x = mono(frame, n);

        // Pitch: the time between upward zero crossings of the low-passed note.
        let first = self.track[0].process(x);
        let low = self.track[1].process(first);
        self.floor = flush(self.floor * 0.9995).max(low.abs() * 0.05);
        let h = self.floor + 1e-5;
        self.since_crossing += 1.0;
        if !self.positive && low > h {
            self.positive = true;
            let hz = self.sr / self.since_crossing;
            if (SYNTH_MIN_HZ..=SYNTH_MAX_HZ).contains(&hz) {
                self.zc_hz = hz;
            }
            self.since_crossing = 0.0;
        } else if self.positive && low < -h {
            self.positive = false;
        }
        // The MPM check takes over from the zero crossings once it is confident (ADR 0034).
        self.mpm.push(low, self.zc_hz);
        self.target_hz = self.mpm.held.unwrap_or(self.zc_hz);
        let glide_s = if voice.glide { 0.005 + s.ctrl * 0.4 } else { 0.004 };
        self.freq_hz += (self.target_hz - self.freq_hz) * one_pole(self.sr, glide_s);

        // Dynamics: the synth follows the note's level, and Sens sets how much it takes.
        let coeff = if x.abs() > self.env { self.attack } else { self.release };
        self.env = flush(self.env + coeff * (x.abs() - self.env));
        // Below about -60 dB the note has stopped: the synth goes silent instead of hissing on.
        let strength = if self.env < 1e-3 { 0.0 } else { (self.env * (2.0 + s.sens * 30.0)).min(1.0) };

        // Oscillators.
        let f = self.freq_hz / 2f32.powi(voice.octave_down);
        let freqs = [f, f * 2f32.powf(voice.detune_cents / 1200.0), f * 0.5];
        let mut tone = 0.0;
        for (i, (phase, hz)) in self.phase.iter_mut().zip(freqs).enumerate() {
            let dt = (hz / self.sr).min(0.5);
            let level = match i {
                0 => 1.0,
                1 if voice.detune_cents != 0.0 => 0.8,
                2 => voice.sub,
                _ => 0.0,
            };
            if level > 0.0 {
                let wave = if i == 2 { Wave::Square } else { voice.wave };
                tone += level * oscillator(wave, *phase, dt);
            }
            *phase = (*phase + dt).fract();
        }

        // Filter.
        let wet = if voice.raw {
            tone * 0.35
        } else {
            let base = if voice.lfo || voice.glide { 400.0 } else { 80.0 * 40f32.powf(s.ctrl) };
            let mut octaves = voice.env_octaves * strength;
            if voice.lfo {
                advance(&mut self.lfo, 0.5 + s.ctrl * 7.5, self.sr);
                octaves += 2.5 * (0.5 + 0.5 * (self.lfo * TAU).sin());
            }
            let cutoff = (base * 2f32.powf(octaves)).clamp(40.0, self.sr * 0.4);
            self.filter.lowpass(tone, self.sr, cutoff, voice.resonance) * 0.5 / voice.resonance.sqrt().max(1.0)
        };
        let synth = wet * strength * s.synth;
        for v in &mut frame[..n] {
            let out = *v * s.dry + synth;
            *v += (out - *v) * fade;
        }
    }

    pub fn reset(&mut self) {
        for b in &mut self.track {
            b.reset();
        }
        self.mpm.reset();
        self.filter.reset();
        self.env = 0.0;
        self.positive = false;
        self.since_crossing = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn sine(i: usize, hz: f32, amp: f32) -> f32 {
        amp * (TAU * hz * i as f32 / SR).sin()
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    fn run<F: FnMut(&mut Frame)>(samples: usize, input: impl Fn(usize) -> f32, mut process: F) -> Vec<f32> {
        (0..samples)
            .map(|i| {
                let mut frame = [input(i), 0.0];
                process(&mut frame);
                frame[0]
            })
            .collect()
    }

    #[test]
    fn synth_plays_at_the_note_s_pitch_for_every_voice() {
        for voice in 0..SYNTH_VOICES {
            let mut s = Synth::new(SR);
            s.set(&SynthSettings { on: true, dry: 0.0, synth: 1.0, sens: 0.6, ctrl: 0.5, voice });
            let out = run(48_000, |i| sine(i, 55.0, 0.4), |f| s.process(f, 1));
            assert!((s.freq() - 55.0).abs() < 1.5, "voice {voice}: {} Hz", s.freq());
            assert!(rms(&out[24_000..]) > 0.01, "voice {voice} is silent");
            assert!(out.iter().all(|v| v.is_finite() && v.abs() < 4.0), "voice {voice}");
        }
    }

    #[test]
    fn synth_goes_quiet_when_the_note_stops() {
        let mut s = Synth::new(SR);
        s.set(&SynthSettings { on: true, dry: 0.0, synth: 1.0, sens: 0.6, ctrl: 0.5, voice: 0 });
        let out = run(48_000, |i| if i < 24_000 { sine(i, 55.0, 0.4) } else { 0.0 }, |f| s.process(f, 1));
        assert!(rms(&out[44_000..]) < rms(&out[10_000..20_000]) * 0.01);
    }

    /// A plucked bass note as ADR 0034 measured it: harmonics at `1/k^tilt`, each decaying faster
    /// than the one below, the fundamental at `fund` against the rest.
    fn pluck(hz: f32, tilt: f32, fund: f32, len: usize) -> Vec<f32> {
        (0..len)
            .map(|i| {
                let t = i as f32 / SR;
                let mut v = 0.0;
                for k in 1..=8 {
                    let kf = k as f32;
                    let decay = 0.6 / (1.0 + 0.3 * (kf - 1.0));
                    let level = if k == 1 { fund } else { 1.0 };
                    v += level * kf.powf(-tilt) * (-t / decay).exp() * (TAU * kf * hz * t).sin();
                }
                0.4 * v / (1.0 + tilt)
            })
            .collect()
    }

    /// The tracker's pitch for each sample of `x`, before the oscillator's glide.
    fn synth_pitch(x: &[f32]) -> Vec<f32> {
        let mut s = Synth::new(SR);
        s.set(&SynthSettings { on: true, dry: 0.0, synth: 1.0, sens: 0.6, ctrl: 0.5, voice: 0 });
        x.iter()
            .map(|&v| {
                let mut frame: Frame = [v, 0.0];
                s.process(&mut frame, 1);
                s.tracked_hz()
            })
            .collect()
    }

    /// The share of `track` (in percent) more than 50 cents off `hz`, and more than an octave off.
    fn glitch_and_octave_pct(track: &[f32], hz: f32) -> (f32, f32) {
        let off = |h: f32| 1200.0 * (h / hz).log2().abs();
        let n = track.len() as f32;
        let glitch = track.iter().filter(|&&h| off(h) > 50.0).count() as f32;
        let octave = track.iter().filter(|&&h| off(h) > 600.0).count() as f32;
        (100.0 * glitch / n, 100.0 * octave / n)
    }

    #[test]
    fn synth_does_not_play_a_weak_fundamental_an_octave_up() {
        for hz in [41.2, 30.87] {
            let mut x = vec![0.0; 9_600];
            x.extend(pluck(hz, 0.8, 0.25, 24_000));
            let track = synth_pitch(&x);
            let steady = &track[9_600 + 4_800..9_600 + 16_800];
            let (glitch, octave) = glitch_and_octave_pct(steady, hz);
            assert!(glitch < 1.0 && octave < 1.0, "{hz} Hz weak fundamental: glitch {glitch} %, octave {octave} %");
        }
    }

    #[test]
    fn synth_holds_plucks_and_a_melody_without_octave_errors() {
        let seq = [(41.2, 1.0), (55.0, 1.0), (30.87, 1.0), (41.2, 1.0)];
        let mut x = Vec::new();
        for (hz, fund) in seq {
            x.extend(pluck(hz, 1.0, fund, 38_400));
        }
        let track = synth_pitch(&x);
        for (k, (hz, _)) in seq.iter().enumerate() {
            let steady = &track[k * 38_400 + 4_800..k * 38_400 + 33_600];
            let (glitch, octave) = glitch_and_octave_pct(steady, *hz);
            assert!(glitch < 1.0 && octave < 1.0, "melody note {hz} Hz: glitch {glitch} %, octave {octave} %");
        }
    }

    #[test]
    fn synth_locks_on_the_first_period_of_a_pluck() {
        let mut x = vec![0.0; 9_600];
        x.extend(pluck(55.0, 1.0, 1.0, 24_000));
        let track = synth_pitch(&x);
        let at = |ms: usize| track[9_600 + ms * 48];
        assert!((at(120) - 55.0).abs() < 2.0, "{}", at(120));
    }

    #[test]
    fn synth_is_silent_and_exact_when_off() {
        let mut s = Synth::new(SR);
        s.set(&SynthSettings { on: false, dry: 0.0, synth: 1.0, sens: 0.6, ctrl: 0.5, voice: 0 });
        let mut frame: Frame = [0.3, 0.2];
        s.process(&mut frame, 2);
        assert_eq!(frame, [0.3, 0.2], "a pedal that is off is a bit-exact bypass (ADR 0003)");
    }
}
