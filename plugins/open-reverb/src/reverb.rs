//! The reverb engine. The input goes through a pre-delay (ADR 0006) and two chains of allpass
//! diffusers (ADR 0005) into a 16-line feedback delay network mixed by a Hadamard matrix
//! (ADR 0003), or the plate's own tank (ADR 0010), whose lines wander slowly (ADR 0008) and
//! can be frozen (ADR 0007). Early
//! reflections are tapped from the pre-delay line (ADR 0005). The wet signal then goes through
//! the low and high cuts, ducking and width, and is mixed with the untouched dry (ADR 0009). The
//! bypass can let the tail ring out (ADR 0020).

use crate::line::{flush, read_all, Allpass, DelayLine, HighPass, LowPass};
use crate::plate::Plate;
use crate::space::{
    early_taps, gate_ms, gated_taps, line_ms, size_scale, Engine, Space, DIFFUSER_MS, GATED_TAPS, MAX_DIFFUSER_MS, MAX_EARLY, MAX_EARLY_MS,
    MAX_GATE_MS, MAX_LATE_DELAY_MS, MAX_LINE_MS, MAX_MOD_SCALE,
};
use pedal_blocks::{Bypass, Pass};

pub const MAX_CHANNELS: usize = 2;
/// The network's lines.
pub const LINES: usize = 16;
pub const MIN_DECAY_S: f32 = 0.2;
pub const MAX_DECAY_S: f32 = 20.0;
pub const MAX_PREDELAY_MS: f32 = 2_000.0;
/// The deepest wandering of a line, in ms, before the space's own scale.
pub const MAX_MOD_MS: f32 = 1.5;
pub const MIN_MOD_HZ: f32 = 0.05;
pub const MAX_MOD_HZ: f32 = 5.0;
/// The low cut's lowest setting turns it off.
pub const LOW_CUT_OFF_HZ: f32 = 20.0;
/// The high cut's highest setting turns it off.
pub const HIGH_CUT_OFF_HZ: f32 = 20_000.0;
/// The frequency the damping is set at: at full damping, sound there dies 10 times faster.
pub const DAMPING_HZ: f32 = 5_000.0;
/// The shortest high-frequency decay, as a share of the decay time.
pub const MIN_HIGH_RATIO: f32 = 0.1;
/// The input level that ducks the reverb by the full duck amount (-12 dBFS).
pub const DUCK_FULL_LEVEL: f32 = 0.25;
const DUCK_ATTACK_MS: f32 = 10.0;
const DUCK_RELEASE_MS: f32 = 250.0;
/// How long the lengths take to glide to a new size or space, and the pre-delay to a new time.
const GLIDE_MS: f32 = 80.0;
/// How long freezing and unfreezing take.
const FREEZE_MS: f32 = 30.0;
/// A tail left ringing by the bypass parks once it has been under -80 dB for the pre-delay plus
/// this: longer than any gap between its reflections (ADR 0020).
const TAIL_QUIET_MS: f32 = MAX_LATE_DELAY_MS + MAX_EARLY_MS + MAX_LINE_MS + 100.0;
/// The shortest cap on that tail. A long decay gets longer: see `tail_cap_ms`.
const TAIL_CAP_MS: f32 = 6_000.0;
/// No state in the network ever goes past this (about +30 dBFS), whatever happens: the
/// guarantee that a frozen network stays bounded (ADR 0007).
pub const LIMIT: f32 = 32.0;
/// How much of the input goes into each line, and how much of the network comes out. Chosen
/// so a sustained input and the reverb of the default settings sound about as loud.
const INPUT_GAIN: f32 = 0.5;
const LATE_GAIN: f32 = 0.5;
/// The same for the plate's tank.
const PLATE_INPUT_GAIN: f32 = 0.5;
const PLATE_GAIN: f32 = 1.0;
/// The same for the gated cloud.
const GATED_GAIN: f32 = 1.0;

/// Signs for the input going into each line, and the two output rows: rows of a 16x16
/// Hadamard matrix, so the left and right outputs are uncorrelated.
const IN_SIGNS: [f32; LINES] = [1., 1., -1., 1., 1., -1., -1., -1., 1., -1., 1., 1., -1., 1., -1., -1.];
const OUT_LEFT: [f32; LINES] = [1., -1., 1., -1., 1., -1., 1., -1., 1., -1., 1., -1., 1., -1., 1., -1.];
const OUT_RIGHT: [f32; LINES] = [1., 1., -1., -1., 1., 1., -1., -1., 1., 1., -1., -1., 1., 1., -1., -1.];

/// The settings that change only between blocks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlockSettings {
    pub space: Space,
    /// 0 to 1; see `size_scale`.
    pub size: f32,
    /// The pre-delay in ms (already converted from a note length when synced).
    pub predelay_ms: f32,
    /// RT60: how long the late reverb takes to fall by 60 dB, in seconds.
    pub decay_s: f32,
    /// 0 to 1: how much faster highs die than lows.
    pub damping: f32,
    /// 0 to 1: how far the input diffusers smear the input.
    pub diffusion: f32,
    pub mod_hz: f32,
    /// 0 to 1.
    pub mod_depth: f32,
    /// Holds the tail forever and lets no new input in.
    pub freeze: bool,
    /// The host's bypass (ADR 0020): the input stops feeding the reverb and the dry passes.
    pub bypass: bool,
    /// Whether the tail rings out when bypassed, or fades with the input.
    pub trails: bool,
}

impl Default for BlockSettings {
    fn default() -> Self {
        Self {
            space: Space::Hall,
            size: 0.5,
            predelay_ms: 20.0,
            decay_s: 2.5,
            damping: 0.4,
            diffusion: 0.75,
            mod_hz: 0.6,
            mod_depth: 0.3,
            freeze: false,
            bypass: false,
            trails: false,
        }
    }
}

/// The settings that are smoothed, so they can change every sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SampleSettings {
    /// 0 is only early reflections, 1 only the late reverb, 0.5 both at full level.
    pub balance: f32,
    /// At or below `LOW_CUT_OFF_HZ` it's off.
    pub low_cut_hz: f32,
    /// At or above `HIGH_CUT_OFF_HZ` it's off.
    pub high_cut_hz: f32,
    /// How far a loud input pushes the reverb down, 0 to 1.
    pub duck: f32,
    /// The reverb's stereo width: 0 is mono, 1 as is, 2 twice as wide.
    pub width: f32,
    /// 0 is dry, 1 is wet.
    pub mix: f32,
    /// Linear.
    pub output_gain: f32,
}

impl Default for SampleSettings {
    fn default() -> Self {
        Self { balance: 0.5, low_cut_hz: LOW_CUT_OFF_HZ, high_cut_hz: HIGH_CUT_OFF_HZ, duck: 0.0, width: 1.0, mix: 1.0, output_gain: 1.0 }
    }
}

/// The dry and wet gains for a mix of 0 to 1: the dry stays at full level up to 50%, then fades
/// out, while the wet fades in up to 50%, then stays at full level. The family's mix law.
pub fn mix_gains(mix: f32) -> (f32, f32) {
    let mix = if mix.is_finite() { mix.clamp(0.0, 1.0) } else { 0.0 };
    ((2.0 * (1.0 - mix)).min(1.0), (2.0 * mix).min(1.0))
}

/// The early and late gains for the balance, with the same law as the mix.
pub fn balance_gains(balance: f32) -> (f32, f32) {
    mix_gains(if balance.is_finite() { balance } else { 0.5 })
}

/// The decay time held to its range.
pub fn clamp_decay(decay_s: f32) -> f32 {
    if decay_s.is_finite() {
        decay_s.clamp(MIN_DECAY_S, MAX_DECAY_S)
    } else {
        2.0
    }
}

/// How long sound at `DAMPING_HZ` takes to fall by 60 dB: the decay time at no damping, a tenth
/// of it at full damping.
pub fn high_decay_s(decay_s: f32, damping: f32) -> f32 {
    let damping = if damping.is_finite() { damping.clamp(0.0, 1.0) } else { 0.0 };
    clamp_decay(decay_s) * (1.0 - (1.0 - MIN_HIGH_RATIO) * damping)
}

/// The gain that makes a line of `samples` lose 60 dB in `decay_s` seconds, `10^(-3 d / T)`.
/// Always below 1, so the network always decays (ADR 0003).
pub fn line_gain(samples: f32, decay_s: f32, sample_rate: f32) -> f32 {
    10f32.powf(-3.0 * samples / (clamp_decay(decay_s) * sample_rate))
}

/// The one-pole low-pass in each line, `y = g (1 - p) x + p y[n-1]`: its gain is `g` at DC and
/// `g_high` at `DAMPING_HZ`, and falls in between, so it never adds gain. Returns `p`.
pub fn damping_pole(g: f32, g_high: f32, sample_rate: f32) -> f32 {
    let r = (g_high / g).clamp(0.0, 1.0);
    if r >= 0.999_999 {
        return 0.0;
    }
    let w = (std::f32::consts::TAU * DAMPING_HZ / sample_rate).min(std::f32::consts::PI * 0.9);
    // |H(w)|^2 = (1 - p)^2 / (1 - 2 p cos w + p^2) = r^2 is p^2 - 2 b p + 1 = 0.
    let r2 = r * r;
    let b = (1.0 - r2 * w.cos()) / (1.0 - r2);
    (b - (b * b - 1.0).max(0.0).sqrt()).clamp(0.0, 0.999)
}

/// How long a tail may ring after the bypass: past the time it takes to fall from full level to
/// -80 dB, which is 1.33 times the decay, so only a tail that isn't falling reaches it.
fn tail_cap_ms(predelay_ms: f32, decay_s: f32) -> f32 {
    TAIL_CAP_MS.max(predelay_ms + 1_500.0 * decay_s)
}

/// A cheap sine of `2 pi phase`, for the slow wandering of the lines: phase in 0 to 1.
#[inline]
fn lfo_sin(phase: f32) -> f32 {
    let t = 2.0 * phase - 1.0;
    let y = 4.0 * t * (1.0 - t.abs());
    // The parabola refined to within 0.1% of a sine, negated since t runs from -1.
    -(0.225 * (y * y.abs() - y) + y)
}

/// The fast Walsh-Hadamard transform of 16 values, scaled by 1/4: an orthogonal matrix, so it
/// moves energy between the lines without adding or losing any.
#[inline]
fn hadamard(x: &mut [f32; LINES]) {
    let mut h = 1;
    while h < LINES {
        let mut i = 0;
        while i < LINES {
            for j in i..i + h {
                let (a, b) = (x[j], x[j + h]);
                x[j] = a + b;
                x[j + h] = a - b;
            }
            i += 2 * h;
        }
        h *= 2;
    }
    for v in x.iter_mut() {
        *v *= 0.25;
    }
}

/// Moves `value` towards `target` by `step`, and lands on it.
#[inline]
fn ramp(value: f32, target: f32, step: f32) -> f32 {
    if value < target {
        (value + step).min(target)
    } else {
        (value - step).max(target)
    }
}

/// Where the engine is, for the editor.
#[derive(Clone, Copy, Debug, Default)]
pub struct Frame {
    /// The reverb's gain from ducking, 1 when not ducked.
    pub duck_gain: f32,
    /// The loudest wet sample of this frame, before the mix.
    pub wet_level: f32,
}

/// A value that glides towards a target with a one-pole, and lands on it exactly.
#[derive(Clone, Copy, Debug)]
struct Glide {
    value: f32,
    target: f32,
}

impl Glide {
    fn new(value: f32) -> Self {
        Self { value, target: value }
    }

    #[inline]
    fn next(&mut self, coef: f32) -> f32 {
        if self.value != self.target {
            self.value += coef * (self.target - self.value);
            if (self.value - self.target).abs() < 1e-3 {
                self.value = self.target;
            }
        }
        self.value
    }
}

pub struct Reverb {
    sample_rate: f32,
    block: BlockSettings,
    /// One per channel: the pre-delay, and where the early reflections are tapped.
    pre: [DelayLine; MAX_CHANNELS],
    predelay: Glide,
    diffusers: [[Allpass; 4]; MAX_CHANNELS],
    diffuser_gain: f32,
    plate: Plate,
    /// The low-pass on the input of a band-limited space (80s Digital).
    band: [LowPass; MAX_CHANNELS],
    lines: [DelayLine; LINES],
    /// Each line's length in samples, gliding to a new size or space.
    lengths: [Glide; LINES],
    gains: [f32; LINES],
    poles: [f32; LINES],
    damp_state: [f32; LINES],
    phases: [f32; LINES],
    phase_steps: [f32; LINES],
    /// How far each line wanders, in samples.
    line_mod: [f32; LINES],
    /// 0 is a smooth sine wander, 1 a random one.
    mod_random: f32,
    /// Each line's random wander: its generator's state, and the values it comes from and goes to.
    random: [u32; LINES],
    random_from: [f32; LINES],
    random_to: [f32; LINES],
    /// How many samples in a row put nothing but zeros in the network.
    silent_for: usize,
    /// How much later than the pre-delay the late reverb starts, in samples.
    late_delay: Glide,
    /// The gated cloud: one line per channel holding the diffused input, and its taps.
    cloud: [DelayLine; MAX_CHANNELS],
    gated: [[(usize, f32); GATED_TAPS]; MAX_CHANNELS],
    early: [[(Glide, f32); MAX_EARLY]; MAX_CHANNELS],
    early_count: [usize; MAX_CHANNELS],
    /// 0 to 1: how far the freeze keeps new sound out.
    freeze: f32,
    /// 0 to 1: how frozen the network is. The same as `freeze`, except that a tail ringing out
    /// after the bypass is let go, so it falls while new sound still stays out (ADR 0020).
    hold: f32,
    freeze_step: f32,
    glide: f32,
    low_cut: [HighPass; MAX_CHANNELS],
    high_cut: [LowPass; MAX_CHANNELS],
    duck_env: f32,
    duck_attack: f32,
    duck_release: f32,
    bypass: Bypass,
    /// Set by `new` and `reset`: the next block jumps straight to its lengths.
    settle: bool,
}

impl Reverb {
    pub fn new(sample_rate: f32) -> Self {
        let samples = |ms: f32| (ms * sample_rate / 1000.0).ceil() as usize + 4;
        let pre_len = samples(MAX_PREDELAY_MS + MAX_EARLY_MS.max(MAX_LATE_DELAY_MS) + 10.0);
        let line_len = samples(MAX_LINE_MS * 1.03 + MAX_MOD_MS * MAX_MOD_SCALE + 1.0);
        let cloud_len = samples(MAX_GATE_MS + 10.0);
        let diffuser = || Allpass::new(samples(MAX_DIFFUSER_MS + 1.0));
        let coef = |ms: f32| 1.0 - (-1.0 / (ms * 0.001 * sample_rate)).exp();
        let mut phases = [0.0; LINES];
        for (i, p) in phases.iter_mut().enumerate() {
            *p = i as f32 / LINES as f32;
        }
        let mut reverb = Self {
            sample_rate,
            block: BlockSettings::default(),
            pre: [DelayLine::new(pre_len), DelayLine::new(pre_len)],
            predelay: Glide::new(0.0),
            diffusers: std::array::from_fn(|_| std::array::from_fn(|_| diffuser())),
            diffuser_gain: 0.5,
            plate: Plate::new(sample_rate),
            band: [LowPass::default(); MAX_CHANNELS],
            lines: std::array::from_fn(|_| DelayLine::new(line_len)),
            lengths: [Glide::new(1.0); LINES],
            gains: [0.0; LINES],
            poles: [0.0; LINES],
            damp_state: [0.0; LINES],
            phases,
            phase_steps: [0.0; LINES],
            line_mod: [0.0; LINES],
            mod_random: 0.0,
            random: std::array::from_fn(|i| 0x9E37_79B9 ^ (i as u32).wrapping_mul(0x85EB_CA6B).wrapping_add(1)),
            random_from: [0.0; LINES],
            random_to: [0.0; LINES],
            silent_for: usize::MAX,
            late_delay: Glide::new(0.0),
            cloud: [DelayLine::new(cloud_len), DelayLine::new(cloud_len)],
            gated: [[(1, 0.0); GATED_TAPS]; MAX_CHANNELS],
            early: [[(Glide::new(1.0), 0.0); MAX_EARLY]; MAX_CHANNELS],
            early_count: [0; MAX_CHANNELS],
            freeze: 0.0,
            hold: 0.0,
            freeze_step: 1.0 / (FREEZE_MS * 0.001 * sample_rate),
            glide: coef(GLIDE_MS),
            low_cut: [HighPass::default(); MAX_CHANNELS],
            high_cut: [LowPass::default(); MAX_CHANNELS],
            duck_env: 0.0,
            duck_attack: coef(DUCK_ATTACK_MS),
            duck_release: coef(DUCK_RELEASE_MS),
            bypass: Bypass::new(sample_rate),
            settle: true,
        };
        reverb.set_block(&BlockSettings::default());
        reverb.settle = true;
        reverb
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    pub fn set_block(&mut self, settings: &BlockSettings) {
        self.block = *settings;
        let s = settings;
        let sr = self.sample_rate;
        let to_samples = |ms: f32| ms * sr / 1000.0;
        let voicing = s.space.voicing();
        let scale = size_scale(s.size);
        let decay = clamp_decay(s.decay_s);
        let high_decay = high_decay_s(decay, voicing.damping(s.damping));
        let settle = self.settle;
        let set = |glide: &mut Glide, target: f32| {
            glide.target = target;
            if settle {
                glide.value = target;
            }
        };

        let predelay = if s.predelay_ms.is_finite() { s.predelay_ms.clamp(0.0, MAX_PREDELAY_MS) } else { 0.0 };
        // Whole samples, so the pre-delay line is read exactly once it settles.
        set(&mut self.predelay, to_samples(predelay).round());
        set(&mut self.late_delay, to_samples(voicing.late_delay_ms * scale).round());

        for i in 0..LINES {
            // Whole samples too: with no modulation, a settled network is read exactly and only
            // the damping darkens it.
            let length = to_samples(line_ms(voicing, scale, i)).round().max(2.0);
            set(&mut self.lengths[i], length);
            // The gains follow the length the line is heading for. Each is below 1 whatever
            // the length, so the network decays at every size (ADR 0003).
            let g = line_gain(length, decay, sr);
            let g_high = line_gain(length, high_decay, sr);
            self.gains[i] = g;
            self.poles[i] = damping_pole(g, g_high, sr);
        }

        let mod_hz = if s.mod_hz.is_finite() { s.mod_hz.clamp(MIN_MOD_HZ, MAX_MOD_HZ) } else { 0.5 };
        for (i, step) in self.phase_steps.iter_mut().enumerate() {
            // Each line wanders at its own rate, from 0.7 to 1.3 times the knob, so they never
            // line up.
            *step = mod_hz * (0.7 + 0.6 * ((i * 7) % LINES) as f32 / (LINES - 1) as f32) / sr;
        }
        let depth = if s.mod_depth.is_finite() { s.mod_depth.clamp(0.0, 1.0) } else { 0.0 };
        let mod_samples = to_samples(depth * MAX_MOD_MS * voicing.mod_scale);
        for (line_mod, length) in self.line_mod.iter_mut().zip(&self.lengths) {
            // Never more than about half the line, so the deepest modes stay sane at small sizes.
            *line_mod = mod_samples.min(0.45 * length.target);
        }
        self.mod_random = voicing.mod_random;
        self.plate.set(scale, decay, high_decay, mod_hz, depth * voicing.mod_scale);
        for (c, taps) in self.gated.iter_mut().enumerate() {
            let mut k = 0;
            gated_taps(decay, c, |tap| {
                taps[k] = (to_samples(tap.time_ms).round().max(1.0) as usize, tap.gain);
                k += 1;
            });
        }
        for band in &mut self.band {
            band.set(voicing.bandwidth_hz, sr);
        }

        for (c, taps) in self.early.iter_mut().enumerate() {
            let mut count = 0;
            early_taps(s.space, scale, c, |tap| {
                if count < MAX_EARLY {
                    set(&mut taps[count].0, to_samples(tap.time_ms));
                    taps[count].1 = tap.gain;
                    count += 1;
                }
            });
            self.early_count[c] = count;
        }

        for (c, chain) in self.diffusers.iter_mut().enumerate() {
            for (k, ap) in chain.iter_mut().enumerate() {
                ap.set_delay(to_samples(DIFFUSER_MS[c][k] * voicing.diffuser_scale));
            }
        }
        // The diffusers ring on their own; held so that ring never lasts more than half the
        // decay, or a short decay in a big, dense mode would outlast its knob (ADR 0005).
        let longest = to_samples(DIFFUSER_MS[0][2].max(DIFFUSER_MS[1][2]) * voicing.diffuser_scale);
        // The gated mode has to stop dead: its ring lasts at most a quarter of the gate.
        let ring_s = if voicing.engine == Engine::Gated { 0.25 * gate_ms(decay) / 1000.0 } else { 0.5 * decay };
        let ring_cap = 10f32.powf(-3.0 * longest / (ring_s * sr));
        self.diffuser_gain = voicing.diffuser_gain(s.diffusion).min(ring_cap);
        if settle {
            self.freeze = if s.freeze { 1.0 } else { 0.0 };
            self.hold = self.freeze;
        }
        self.bypass.set(s.bypass, s.trails);
        self.bypass.set_lengths(predelay + TAIL_QUIET_MS, tail_cap_ms(predelay, decay));
        if settle {
            // A fresh start, or a session that opens bypassed, begins where it should be.
            self.bypass.settle(s.bypass);
        }
        self.settle = false;
    }

    /// Empties every line and filter.
    fn clear(&mut self) {
        for line in self.pre.iter_mut().chain(self.lines.iter_mut()).chain(self.cloud.iter_mut()) {
            line.reset();
        }
        for chain in &mut self.diffusers {
            for ap in chain {
                ap.reset();
            }
        }
        for c in 0..MAX_CHANNELS {
            self.low_cut[c].reset();
            self.high_cut[c].reset();
        }
        self.plate.reset();
        for band in &mut self.band {
            band.reset();
        }
        self.damp_state = [0.0; LINES];
        self.silent_for = usize::MAX;
        self.duck_env = 0.0;
    }

    pub fn reset(&mut self) {
        self.clear();
        self.settle = true;
        let block = self.block;
        self.set_block(&block);
    }

    /// Runs the network one sample: reads each line, damps it, mixes the lines and feeds them back
    /// with the input. Returns the left and right outputs. Each step is a loop of its own over the
    /// lines, so the compiler can do several at a time.
    #[inline]
    fn network(&mut self, input: [f32; 2], freeze: f32) -> [f32; 2] {
        let loose = 1.0 - freeze;
        let mut delays = [0.0f32; LINES];
        for (delay, length) in delays.iter_mut().zip(&mut self.lengths) {
            *delay = length.next(self.glide);
        }
        for i in 0..LINES {
            self.phases[i] += self.phase_steps[i];
            if self.phases[i] >= 1.0 {
                self.phases[i] -= 1.0;
                // A random wander picks a new place to head for each cycle.
                let state = &mut self.random[i];
                *state ^= *state << 13;
                *state ^= *state >> 17;
                *state ^= *state << 5;
                self.random_from[i] = self.random_to[i];
                self.random_to[i] = (*state >> 8) as f32 / (1u32 << 23) as f32 - 1.0;
            }
        }
        // Empty lines with nothing coming in stay empty, as they do in the modes with another engine.
        if input != [0.0; 2] {
            self.silent_for = 0;
        } else if self.silent_for >= self.lines[0].capacity() {
            return [0.0; 2];
        }

        // The wandering fades out as the network freezes: a frozen line is read at a whole
        // number of samples, exactly, so nothing is lost to interpolation (ADR 0007).
        if loose > 0.0 {
            let mut wander = self.phases.map(lfo_sin);
            if self.mod_random > 0.0 {
                for i in 0..LINES {
                    let (phase, from, to) = (self.phases[i], self.random_from[i], self.random_to[i]);
                    // A smoothstep from one random place to the next: no corners, no clicks.
                    let random = from + (to - from) * phase * phase * (3.0 - 2.0 * phase);
                    wander[i] += self.mod_random * (random - wander[i]);
                }
            }
            for i in 0..LINES {
                delays[i] += self.line_mod[i] * loose * wander[i];
            }
        }
        // Read before the push, so a length of D samples is D.
        let read = read_all(|i| &self.lines[i], &delays.map(|d| d - 1.0));
        let mut taps = [0.0f32; LINES];
        for i in 0..LINES {
            // Frozen, the gain is 1 and the low-pass opens: the loop loses nothing (ADR 0007).
            let g = self.gains[i] + (1.0 - self.gains[i]) * freeze;
            let p = self.poles[i] * loose;
            let damped = g * (1.0 - p) * read[i] + p * self.damp_state[i];
            self.damp_state[i] = flush(damped);
            taps[i] = damped.clamp(-LIMIT, LIMIT);
        }
        let (mut left, mut right) = (0.0, 0.0);
        for ((tap, l), r) in taps.iter().zip(&OUT_LEFT).zip(&OUT_RIGHT) {
            left += l * tap;
            right += r * tap;
        }
        hadamard(&mut taps);
        for i in 0..LINES {
            taps[i] = flush(taps[i] + input[i % 2] * IN_SIGNS[i]);
        }
        for (line, x) in self.lines.iter_mut().zip(taps) {
            line.push(x);
        }
        let silent = input == [0.0; 2] && taps == [0.0; LINES] && self.damp_state == [0.0; LINES];
        self.silent_for = if silent { self.silent_for + 1 } else { 0 };
        [left, right]
    }

    /// Processes one sample frame: `input` and `output` have one value per channel (one or
    /// two). Non-finite input is treated as silence.
    pub fn process(&mut self, s: &SampleSettings, input: &[f32], output: &mut [f32]) -> Frame {
        let channels = input.len().min(output.len()).min(MAX_CHANNELS);
        if channels == 0 {
            return Frame { duck_gain: 1.0, wet_level: 0.0 };
        }
        let sr = self.sample_rate;
        let clean = |x: f32| if x.is_finite() { x } else { 0.0 };
        let mut dry = [0.0f32; MAX_CHANNELS];
        let mut level = 0.0f32;
        for c in 0..channels {
            dry[c] = clean(input[c]);
            level = level.max(dry[c].abs());
        }
        match self.bypass.advance() {
            Pass::Parked => {
                output[..channels].copy_from_slice(&dry[..channels]);
                return Frame { duck_gain: 1.0, wet_level: 0.0 };
            }
            // An old tail must not come back, but one that's frozen is still being held.
            Pass::Restart if !(self.block.freeze && self.hold >= 1.0) => self.clear(),
            _ => {}
        }
        // A mono input feeds both sides of the reverb.
        let mut x = if channels == 2 { dry } else { [dry[0]; 2] };
        let send = self.bypass.send();
        if send < 1.0 {
            x = x.map(|v| v * send);
        }
        let voicing = self.block.space.voicing();
        if voicing.bandwidth_hz < HIGH_CUT_OFF_HZ {
            for (c, v) in x.iter_mut().enumerate() {
                *v = self.band[c].process(*v);
            }
        }
        let engine = voicing.engine;

        // The gated cloud has no tail to hold, so it ignores freeze.
        let target = if self.block.freeze && engine != Engine::Gated { 1.0 } else { 0.0 };
        let hold_target = if self.bypass.ringing() { 0.0 } else { target };
        self.freeze = ramp(self.freeze, target, self.freeze_step);
        self.hold = ramp(self.hold, hold_target, self.freeze_step);
        let open = 1.0 - self.freeze;
        let freeze = self.hold;

        // The pre-delay, and the early reflections tapped from the same line.
        let predelay = self.predelay.next(self.glide);
        let late_delay = self.late_delay.next(self.glide);
        let diffuser_gain = self.diffuser_gain;
        let (early_gain, late_gain) = balance_gains(s.balance);
        let mut early = [0.0f32; MAX_CHANNELS];
        let mut diffused = [0.0f32; MAX_CHANNELS];
        for c in 0..MAX_CHANNELS {
            self.pre[c].push(flush(x[c]));
            // After the push the newest sample is 0 samples ago, so a pre-delay of D reads D.
            // The late reverb's input can start later than the early reflections: a slow attack.
            let late_at = predelay + late_delay;
            let delayed = if late_at < 1.0 { x[c] } else { self.pre[c].read(late_at) };
            let taps = &mut self.early[c][..self.early_count[c]];
            let mut delays = [1.0; MAX_EARLY];
            for (delay, (glide, _)) in delays.iter_mut().zip(taps.iter_mut()) {
                *delay = predelay + glide.next(self.glide);
            }
            let read = read_all(|_| &self.pre[c], &delays);
            let sum = taps.iter().zip(read).fold(0.0, |sum, ((_, gain), x)| sum + gain * x);
            early[c] = sum * early_gain * open;
            let mut d = delayed;
            for ap in &mut self.diffusers[c] {
                d = ap.process(d, diffuser_gain);
            }
            diffused[c] = d * open;
        }

        // Only the active tank takes input; the other one's tail rings out after a switch.
        let into = if engine == Engine::Network { diffused.map(|d| d * INPUT_GAIN) } else { [0.0; MAX_CHANNELS] };
        let [wet_l, wet_r] = self.network(into, freeze);
        let late = LATE_GAIN * 0.25 * late_gain;
        let plate_in = if engine == Engine::Plate { [diffused[0] * PLATE_INPUT_GAIN, diffused[1] * PLATE_INPUT_GAIN] } else { [0.0; 2] };
        let plate_out = self.plate.process(plate_in, freeze);
        let plate_late = PLATE_GAIN * late_gain;
        // The gated cloud: taps over the diffused input, then nothing (ADR 0011).
        let gated = engine == Engine::Gated;
        let mut cloud = [0.0f32; MAX_CHANNELS];
        for (c, out) in cloud.iter_mut().enumerate() {
            self.cloud[c].push(if gated { flush(diffused[c]) } else { 0.0 });
            if gated {
                let line = &self.cloud[c];
                *out = self.gated[c].iter().map(|&(at, gain)| gain * line.tap(at)).sum::<f32>() * GATED_GAIN * late_gain;
            }
        }
        let mut wet = [
            early[0] + wet_l * late + plate_out[0] * plate_late + cloud[0],
            early[1] + wet_r * late + plate_out[1] * plate_late + cloud[1],
        ];
        // Early converters: the wet signal rounded to a few bits, so tails fade out into grain.
        if voicing.bits > 0 {
            let steps = (1u32 << (voicing.bits - 1)) as f32;
            for w in &mut wet {
                *w = (*w * steps).round() / steps;
            }
        }

        // The low and high cuts on the wet signal.
        let low_cut = s.low_cut_hz > LOW_CUT_OFF_HZ;
        let high_cut = s.high_cut_hz < HIGH_CUT_OFF_HZ;
        for (c, w) in wet.iter_mut().enumerate() {
            if low_cut {
                self.low_cut[c].set(s.low_cut_hz, sr);
                *w = self.low_cut[c].process(*w);
            }
            if high_cut {
                self.high_cut[c].set(s.high_cut_hz, sr);
                *w = self.high_cut[c].process(*w);
            }
            *w = flush(*w);
        }

        // Ducking: the louder the input, the quieter the reverb.
        let coef = if level > self.duck_env { self.duck_attack } else { self.duck_release };
        self.duck_env = flush(self.duck_env + coef * (level - self.duck_env));
        let duck = if s.duck.is_finite() { s.duck.clamp(0.0, 1.0) } else { 0.0 };
        let duck_gain = 1.0 - duck * (self.duck_env / DUCK_FULL_LEVEL).min(1.0);

        let width = if s.width.is_finite() { s.width.clamp(0.0, 2.0) } else { 1.0 };
        if channels == 2 && width != 1.0 {
            let mid = 0.5 * (wet[0] + wet[1]);
            let side = 0.5 * (wet[0] - wet[1]) * width;
            wet = [mid + side, mid - side];
        }
        if channels == 1 {
            wet[0] = 0.5 * (wet[0] + wet[1]);
        }
        let (dry_gain, wet_gain) = mix_gains(s.mix);
        let mut wet_level = 0.0f32;
        for c in 0..channels {
            wet_level = wet_level.max(wet[c].abs());
            // At mix 0 the dry signal goes through bit for bit.
            // A NaN mix counts as 0 too.
            let mixed = if s.mix.is_nan() || s.mix <= 0.0 { dry[c] } else { dry[c] * dry_gain + wet[c] * wet_gain * duck_gain };
            output[c] = self.bypass.mix(dry[c], mixed * s.output_gain, wet[c] * wet_gain * duck_gain * s.output_gain);
        }
        self.bypass.step(wet_level);
        Frame { duck_gain, wet_level }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// Runs a stereo signal (the same on both sides) through.
    fn run(reverb: &mut Reverb, s: &SampleSettings, input: &[f32]) -> (Vec<f32>, Vec<f32>) {
        let mut out = (Vec::with_capacity(input.len()), Vec::with_capacity(input.len()));
        for &x in input {
            let mut o = [0.0; 2];
            reverb.process(s, &[x, x], &mut o);
            out.0.push(o[0]);
            out.1.push(o[1]);
        }
        out
    }

    fn reverb(sr: f32, block: BlockSettings) -> Reverb {
        let mut r = Reverb::new(sr);
        r.set_block(&block);
        r
    }

    /// Runs `test` on every space, a few at a time, for the tests that play minutes of audio.
    fn for_every_space(test: impl Fn(Space) + Sync) {
        let next = std::sync::atomic::AtomicUsize::new(0);
        let spaces: Vec<Space> = Space::all().collect();
        std::thread::scope(|threads| {
            for _ in 0..4 {
                threads.spawn(|| {
                    while let Some(&space) = spaces.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                        test(space);
                    }
                });
            }
        });
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    /// The late reverb's RT60, from the Schroeder integral of the impulse response's energy:
    /// the slope between -5 and -35 dB, extended to 60 dB.
    fn measured_rt60(l: &[f32], r: &[f32], sr: f32) -> f32 {
        let mut tail = vec![0.0f64; l.len() + 1];
        for i in (0..l.len()).rev() {
            tail[i] = tail[i + 1] + (l[i] as f64).powi(2) + (r[i] as f64).powi(2);
        }
        let db = |i: usize| 10.0 * (tail[i] / tail[0]).log10();
        let t5 = (0..l.len()).find(|&i| db(i) < -5.0).unwrap();
        let t35 = (0..l.len()).find(|&i| db(i) < -35.0).unwrap();
        (t35 - t5) as f32 / sr * 2.0
    }

    #[test]
    fn mix_zero_is_bit_transparent() {
        let mut input = noise(20_000, 3);
        input[5] = -0.0;
        input[6] = 1e-40;
        input[7] = 30.0;
        for space in Space::all() {
            for freeze in [false, true] {
                let mut r = reverb(SR, BlockSettings { space, freeze, decay_s: MAX_DECAY_S, ..Default::default() });
                let s = SampleSettings { duck: 1.0, width: 2.0, mix: 0.0, low_cut_hz: 300.0, high_cut_hz: 2_000.0, ..Default::default() };
                let (l, rr) = run(&mut r, &s, &input);
                for i in 0..input.len() {
                    assert_eq!(l[i].to_bits(), input[i].to_bits(), "{space:?} {i}");
                    assert_eq!(rr[i].to_bits(), input[i].to_bits(), "{space:?} {i}");
                }
            }
        }
    }

    #[test]
    fn non_finite_input_is_silence_at_mix_zero() {
        let mut r = reverb(SR, BlockSettings::default());
        let s = SampleSettings { mix: 0.0, ..Default::default() };
        let (l, rr) = run(&mut r, &s, &[f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.5]);
        assert_eq!(l, [0.0, 0.0, 0.0, 0.5]);
        assert_eq!(rr, l);
    }

    #[test]
    fn the_dry_signal_is_not_delayed() {
        // No latency: at 50% the dry is at full level, and the reverb comes later.
        let mut r = reverb(SR, BlockSettings { predelay_ms: 10.0, ..Default::default() });
        let mut impulse = vec![0.0; 400];
        impulse[0] = 1.0;
        let (l, _) = run(&mut r, &SampleSettings { mix: 0.5, ..Default::default() }, &impulse);
        assert_eq!(l[0], 1.0);
        assert!(l[1..].iter().all(|&y| y == 0.0));
    }

    #[test]
    fn mix_and_balance_laws() {
        assert_eq!(mix_gains(0.0), (1.0, 0.0));
        assert_eq!(mix_gains(0.25), (1.0, 0.5));
        assert_eq!(mix_gains(0.5), (1.0, 1.0));
        assert_eq!(mix_gains(1.0), (0.0, 1.0));
        assert_eq!(balance_gains(0.0), (1.0, 0.0));
        assert_eq!(balance_gains(1.0), (0.0, 1.0));
    }

    #[test]
    fn hadamard_is_orthogonal() {
        let mut x: [f32; LINES] = std::array::from_fn(|i| (i as f32 * 0.37).sin());
        let before: f32 = x.iter().map(|v| v * v).sum();
        hadamard(&mut x);
        let after: f32 = x.iter().map(|v| v * v).sum();
        assert!((before - after).abs() < 1e-5);
        // Applied twice it's the identity (H/4 is its own inverse).
        hadamard(&mut x);
        for (i, v) in x.iter().enumerate() {
            assert!((v - (i as f32 * 0.37).sin()).abs() < 1e-5);
        }
        // The output rows are uncorrelated.
        let dot: f32 = OUT_LEFT.iter().zip(&OUT_RIGHT).map(|(a, b)| a * b).sum();
        assert_eq!(dot, 0.0);
    }

    #[test]
    fn lfo_is_close_to_a_sine() {
        for k in 0..1000 {
            let p = k as f32 / 1000.0;
            assert!((lfo_sin(p) - (std::f32::consts::TAU * p).sin()).abs() < 0.002, "{p}");
        }
    }

    #[test]
    fn damping_pole_hits_its_gains() {
        let (g, g_high) = (0.9, 0.5);
        let p = damping_pole(g, g_high, SR);
        let w = std::f32::consts::TAU * DAMPING_HZ / SR;
        // |g (1 - p) / (1 - p e^-jw)|
        let mag = g * (1.0 - p) / (1.0 - 2.0 * p * w.cos() + p * p).sqrt();
        assert!((mag - g_high).abs() < 1e-4, "{mag}");
        assert_eq!(damping_pole(0.9, 0.9, SR), 0.0);
        assert!(damping_pole(0.9, 0.0, SR) < 1.0);
    }

    #[test]
    fn measured_rt60_follows_the_decay() {
        // The decay knob sets how long the lows and mids take to fall 60 dB; the damping, and
        // the air absorption some modes add, only shorten the highs. So the measurement is
        // below 1 kHz. The impulse is loud so the lo-fi modes' rounding doesn't cut the tail
        // short, and the gated mode has no exponential decay to measure.
        for_every_space(|space| {
            if space.engine() == Engine::Gated {
                return;
            }
            for decay_s in [0.5, 2.0, 6.0] {
                let block = BlockSettings { space, decay_s, damping: 0.0, mod_depth: 0.0, predelay_ms: 0.0, ..Default::default() };
                let mut r = reverb(SR, block);
                let len = (SR * (decay_s * 1.5 + 0.5)) as usize;
                let mut impulse = vec![0.0; len];
                impulse[0] = 8.0;
                let s = SampleSettings { balance: 1.0, high_cut_hz: 1_000.0, ..Default::default() };
                let (l, rr) = run(&mut r, &s, &impulse);
                let rt = measured_rt60(&l, &rr, SR);
                assert!((rt / decay_s - 1.0).abs() < 0.15, "{space:?} {decay_s}: measured {rt}");
            }
        });
    }

    #[test]
    fn damping_shortens_the_highs() {
        // Above the damping frequency the tail dies faster than below it.
        let block = BlockSettings { decay_s: 3.0, damping: 1.0, mod_depth: 0.0, ..Default::default() };
        let mut r = reverb(SR, block);
        let mut input = noise(4_800, 9);
        input.extend(std::iter::repeat_n(0.0, SR as usize * 2));
        let s = SampleSettings { balance: 1.0, ..Default::default() };
        let (l, _) = run(&mut r, &s, &input);
        // A crude split: the first difference is mostly highs, the running sum mostly lows.
        let window = |a: usize| &l[a..a + 4_800];
        let highs = |w: &[f32]| rms(&w.windows(2).map(|p| p[1] - p[0]).collect::<Vec<_>>());
        let early = window(9_600);
        let late = window(48_000);
        let high_drop = highs(late) / highs(early);
        let all_drop = rms(late) / rms(early);
        assert!(high_drop < all_drop * 0.5, "{high_drop} {all_drop}");
    }

    #[test]
    fn freeze_sustains_without_blowing_up() {
        let mut r = reverb(SR, BlockSettings { decay_s: 1.0, ..Default::default() });
        let s = SampleSettings { balance: 1.0, ..Default::default() };
        run(&mut r, &s, &noise(SR as usize / 2, 4));
        r.set_block(&BlockSettings { decay_s: 1.0, freeze: true, ..Default::default() });
        // New input doesn't get in while frozen.
        let (l, _) = run(&mut r, &s, &vec![0.0; SR as usize * 12]);
        let second = rms(&l[SR as usize..SR as usize * 2]);
        let last = rms(&l[SR as usize * 11..]);
        assert!(second > 0.01, "{second}");
        // Lossless: within 1 dB after 10 s, where a 1 s decay would have fallen 600 dB.
        let change_db = 20.0 * (last / second).log10();
        assert!(change_db.abs() < 0.1, "{change_db} dB");
        assert!(l.iter().all(|y| y.is_finite() && y.abs() < LIMIT));
        // And it lets new input in, and decays again, once unfrozen.
        r.set_block(&BlockSettings { decay_s: 1.0, ..Default::default() });
        let (l, _) = run(&mut r, &s, &vec![0.0; SR as usize * 4]);
        assert!(rms(&l[l.len() - 4_800..]) < second * 1e-3);
    }

    #[test]
    fn frozen_input_does_not_get_in() {
        let mut r = reverb(SR, BlockSettings { freeze: true, ..Default::default() });
        let (l, rr) = run(&mut r, &SampleSettings::default(), &noise(SR as usize, 6));
        assert!(l.iter().chain(&rr).all(|&y| y == 0.0));
    }

    #[test]
    fn freeze_stays_bounded_with_loud_input_and_every_setting() {
        for_every_space(|space| {
            let block = BlockSettings {
                space,
                size: 1.0,
                decay_s: MAX_DECAY_S,
                mod_depth: 1.0,
                mod_hz: MAX_MOD_HZ,
                damping: 0.0,
                ..Default::default()
            };
            let mut r = reverb(SR, block);
            let s = SampleSettings { balance: 1.0, ..Default::default() };
            let loud: Vec<f32> = noise(SR as usize * 2, 8).iter().map(|x| x * 4.0).collect();
            run(&mut r, &s, &loud);
            r.set_block(&BlockSettings { freeze: true, ..block });
            let (l, rr) = run(&mut r, &s, &vec![0.0; SR as usize * 20]);
            let peak = l.iter().chain(&rr).fold(0.0f32, |m, y| m.max(y.abs()));
            assert!(peak.is_finite() && peak < LIMIT * LATE_GAIN * 4.0, "{space:?} {peak}");
        });
    }

    #[test]
    fn output_is_bounded_at_max_size_and_decay() {
        for_every_space(|space| {
            for size in [0.0, 1.0] {
                let block =
                    BlockSettings { space, size, decay_s: MAX_DECAY_S, damping: 0.0, mod_depth: 1.0, diffusion: 1.0, ..Default::default() };
                let mut r = reverb(SR, block);
                let s = SampleSettings { balance: 1.0, ..Default::default() };
                // Ten seconds of full-scale noise, then a low tone: the worst cases for buildup.
                let mut input = noise(SR as usize * 10, 2);
                input.extend((0..SR as usize * 5).map(|i| (std::f32::consts::TAU * 50.0 * i as f32 / SR).sin()));
                let (l, rr) = run(&mut r, &s, &input);
                let peak = l.iter().chain(&rr).fold(0.0f32, |m, y| m.max(y.abs()));
                // A 20 s reverb builds up, but stays within a fixed bound (about +24 dB).
                assert!(peak.is_finite() && peak < 16.0, "{space:?} {size}: {peak}");
            }
        });
    }

    #[test]
    fn a_long_decay_still_dies_away() {
        let block = BlockSettings { decay_s: 4.0, ..Default::default() };
        let mut r = reverb(SR, block);
        let mut input = noise(SR as usize, 3);
        input.extend(std::iter::repeat_n(0.0, SR as usize * 20));
        let (l, _) = run(&mut r, &SampleSettings::default(), &input);
        let during = rms(&l[SR as usize / 2..SR as usize]);
        let after = rms(&l[l.len() - 4_800..]);
        // 20 s at 4 s RT60 is 300 dB down: nothing but flushed zeros.
        assert!(after < during * 1e-6, "{during} {after}");
    }

    #[test]
    fn no_nans_or_denormals_at_extreme_settings_or_sample_rates() {
        let extremes = [
            BlockSettings {
                space: Space::Room,
                size: 0.0,
                predelay_ms: 0.0,
                decay_s: MIN_DECAY_S,
                damping: 1.0,
                diffusion: 1.0,
                mod_hz: MAX_MOD_HZ,
                mod_depth: 1.0,
                freeze: false,
                bypass: false,
                trails: false,
            },
            BlockSettings {
                space: Space::Ambient,
                size: 1.0,
                predelay_ms: MAX_PREDELAY_MS,
                decay_s: MAX_DECAY_S,
                damping: 0.0,
                diffusion: 0.0,
                mod_hz: MIN_MOD_HZ,
                mod_depth: 0.0,
                freeze: false,
                bypass: false,
                trails: false,
            },
            BlockSettings {
                space: Space::Plate,
                size: f32::NAN,
                predelay_ms: f32::INFINITY,
                decay_s: f32::NAN,
                damping: f32::NAN,
                diffusion: f32::NAN,
                mod_hz: f32::NAN,
                mod_depth: f32::NAN,
                freeze: false,
                bypass: false,
                trails: false,
            },
            BlockSettings { space: Space::Hall, size: 1.0, decay_s: MAX_DECAY_S, mod_depth: 1.0, freeze: true, ..Default::default() },
        ];
        for sr in [22_050.0, 44_100.0, 96_000.0, 192_000.0] {
            for block in extremes {
                let mut r = reverb(sr, block);
                let s = SampleSettings {
                    balance: 0.5,
                    low_cut_hz: f32::NAN,
                    high_cut_hz: 1_000.0,
                    duck: 0.5,
                    width: 2.0,
                    mix: 1.0,
                    output_gain: 1.0,
                };
                let mut input = noise(sr as usize / 2, 5);
                input[100] = f32::NAN;
                input[200] = f32::INFINITY;
                input[300] = 1e30;
                input[400] = 1e-40;
                input.extend(std::iter::repeat_n(0.0, sr as usize * 3));
                let (l, rr) = run(&mut r, &s, &input);
                for y in l.iter().chain(&rr) {
                    assert!(y.is_finite(), "{sr} {block:?}");
                    assert!(*y == 0.0 || y.abs() >= f32::MIN_POSITIVE, "denormal {y:e} at {sr} {block:?}");
                }
            }
        }
    }

    #[test]
    fn early_reflections_arrive_where_drawn() {
        // Early only, no diffusion: the impulse response is the drawn taps after the pre-delay.
        let block = BlockSettings { space: Space::Room, predelay_ms: 10.0, ..Default::default() };
        let mut r = reverb(SR, block);
        let mut impulse = vec![0.0; 9_600];
        impulse[0] = 1.0;
        let (l, _) = run(&mut r, &SampleSettings { balance: 0.0, ..Default::default() }, &impulse);
        let mut taps = Vec::new();
        early_taps(Space::Room, size_scale(0.5), 0, |t| taps.push(t));
        for t in &taps {
            let at = 480.0 + t.time_ms * 48.0;
            let i = at.round() as usize;
            let near = l[i - 2..=i + 2].iter().fold(0.0f32, |m, y| if y.abs() > m.abs() { *y } else { m });
            assert!(near.signum() == t.gain.signum() && near.abs() > t.gain.abs() * 0.5, "{t:?} {near}");
        }
        // Nothing before the pre-delay plus the first reflection.
        let first = (480.0 + taps[0].time_ms * 48.0) as usize - 2;
        assert!(l[..first].iter().all(|&y| y == 0.0));
    }

    #[test]
    fn width_zero_makes_the_reverb_mono() {
        let mut r = reverb(SR, BlockSettings::default());
        let s = SampleSettings { width: 0.0, ..Default::default() };
        let (l, rr) = run(&mut r, &s, &noise(SR as usize, 1));
        assert!(l.iter().zip(&rr).all(|(a, b)| (a - b).abs() < 1e-6));
        // And at 1 the two sides differ.
        let mut r = reverb(SR, BlockSettings::default());
        let (l, rr) = run(&mut r, &SampleSettings::default(), &noise(SR as usize, 1));
        assert!(l.iter().zip(&rr).any(|(a, b)| (a - b).abs() > 1e-3));
    }

    #[test]
    fn ducking_pushes_the_reverb_down_while_the_input_plays() {
        let s = SampleSettings { duck: 1.0, ..Default::default() };
        let mut r = reverb(SR, BlockSettings::default());
        let mut input: Vec<f32> = (0..9_600).map(|i| 0.5 * (i as f32 * 0.05).sin()).collect();
        input.extend(std::iter::repeat_n(0.0, SR as usize * 2));
        let frames: Vec<f32> = input.iter().map(|&x| r.process(&s, &[x, x], &mut [0.0; 2]).duck_gain).collect();
        assert!(frames[9_000] < 0.05, "{}", frames[9_000]);
        assert!(*frames.last().unwrap() > 0.99);
    }

    #[test]
    fn level_is_in_the_ballpark_of_the_input() {
        // Each space's default settings, fully wet, against a sustained noise: within ±10 dB.
        for space in Space::all() {
            let mut r = reverb(SR, BlockSettings { space, ..Default::default() });
            let input = noise(SR as usize * 3, 7);
            let (l, rr) = run(&mut r, &SampleSettings { mix: 1.0, ..Default::default() }, &input);
            let ratio = 20.0 * ((rms(&l[SR as usize * 2..]) + rms(&rr[SR as usize * 2..])) / 2.0 / rms(&input)).log10();
            assert!(ratio.abs() < 10.0, "{space:?} {ratio} dB");
        }
    }

    #[test]
    fn size_changes_glide_without_clicks() {
        let sine: Vec<f32> = (0..SR as usize).map(|i| 0.5 * (std::f32::consts::TAU * 220.0 * i as f32 / SR).sin()).collect();
        let mut r = reverb(SR, BlockSettings::default());
        let s = SampleSettings::default();
        run(&mut r, &s, &sine);
        r.set_block(&BlockSettings { size: 1.0, space: Space::Room, ..Default::default() });
        let (l, _) = run(&mut r, &s, &sine);
        let biggest_step = l.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
        assert!(biggest_step < 0.2, "{biggest_step}");
    }

    #[test]
    fn the_gated_mode_holds_then_stops_dead() {
        let block = BlockSettings { space: Space::Nonlinear, decay_s: 2.5, predelay_ms: 0.0, ..Default::default() };
        let mut r = reverb(SR, block);
        let mut impulse = vec![0.0; SR as usize];
        impulse[0] = 1.0;
        let (l, rr) = run(&mut r, &SampleSettings { balance: 1.0, ..Default::default() }, &impulse);
        let energy = |a: usize, b: usize| l[a..b].iter().chain(&rr[a..b]).map(|y| y * y).sum::<f32>();
        // A 500 ms gate: about as much energy in its second half as in its first...
        let (first, second) = (energy(0, 12_000), energy(12_000, 24_000));
        assert!(second > first * 0.3, "{first} {second}");
        // ...then, once the diffusers' short smear is over, nothing.
        assert!(energy(24_000 + 7_200, 48_000) < (first + second) * 1e-4);
        // Freeze doesn't apply: there's no tail to hold, and the input still gets in.
        let mut r = reverb(SR, BlockSettings { freeze: true, ..block });
        let (l, _) = run(&mut r, &SampleSettings::default(), &impulse);
        assert!(l.iter().any(|y| y.abs() > 1e-3));
    }

    #[test]
    fn lo_fi_modes_round_the_wet_signal() {
        for (space, bits) in [(Space::Digital80s, 12), (Space::DirtyHall, 10), (Space::DarkRoom, 14)] {
            let mut r = reverb(SR, BlockSettings { space, ..Default::default() });
            let (l, rr) = run(&mut r, &SampleSettings::default(), &noise(SR as usize / 2, 3));
            let steps = (1u32 << (bits - 1)) as f32;
            assert!(l.iter().chain(&rr).all(|y| (y * steps - (y * steps).round()).abs() < 1e-3), "{space:?}");
        }
        // A full-resolution mode doesn't.
        let mut r = reverb(SR, BlockSettings::default());
        let (l, _) = run(&mut r, &SampleSettings::default(), &noise(SR as usize / 2, 3));
        assert!(l.iter().any(|y| (y * 2048.0 - (y * 2048.0).round()).abs() > 0.1));
    }

    #[test]
    fn random_wander_differs_from_smooth_wander() {
        // Same lines, depth and rate; only the kind of wander differs.
        let run_mode = |space: Space| {
            let mut r = reverb(SR, BlockSettings { space, mod_depth: 1.0, ..Default::default() });
            run(&mut r, &SampleSettings { balance: 1.0, ..Default::default() }, &noise(SR as usize, 4)).0
        };
        let (a, b) = (run_mode(Space::Hall), run_mode(Space::ChaoticHall));
        assert!(a.iter().zip(&b).any(|(x, y)| (x - y).abs() > 1e-3));
        assert!(b.iter().all(|y| y.is_finite()));
    }

    #[test]
    fn processing_never_allocates() {
        let mut r = Reverb::new(96_000.0);
        nice_assert_no_alloc::assert_no_alloc(|| {
            for i in 0..20_000 {
                if i % 512 == 0 {
                    let space = Space::all().nth((i / 512) % Space::all().count()).unwrap();
                    r.set_block(&BlockSettings {
                        space,
                        size: (i as f32 / 20_000.0),
                        freeze: i % 3_000 < 1_000,
                        bypass: i % 5_000 > 3_500,
                        trails: i % 10_000 < 5_000,
                        ..Default::default()
                    });
                }
                let s = SampleSettings { low_cut_hz: 150.0, high_cut_hz: 5_000.0, duck: 0.5, width: 1.5, mix: 0.5, ..Default::default() };
                let x = (i as f32 * 0.01).sin();
                r.process(&s, &[x, x], &mut [0.0; 2]);
            }
        });
        r.reset();
    }

    /// Half a second of a tone, then quieter noise, with the bypass coming on as the tone stops.
    fn bypassed(block: BlockSettings, seconds: usize) -> (Reverb, Vec<f32>, Vec<f32>) {
        let mut input: Vec<f32> = (0..24_000).map(|i| 0.5 * (i as f32 * 0.03).sin()).collect();
        input.extend(noise(SR as usize * seconds, 11).iter().map(|x| x * 0.01));
        let s = SampleSettings { mix: 0.5, ..Default::default() };
        let mut r = reverb(SR, block);
        let mut out = run(&mut r, &s, &input[..24_000]).0;
        r.set_block(&BlockSettings { bypass: true, ..block });
        out.extend(run(&mut r, &s, &input[24_000..]).0);
        (r, input, out)
    }

    /// What the reverb adds to the input, over 100 ms from `at` seconds.
    fn added(input: &[f32], out: &[f32], at: f32) -> f32 {
        let from = (at * SR) as usize;
        rms(&input[from..from + 4_800].iter().zip(&out[from..]).map(|(x, y)| y - x).collect::<Vec<_>>())
    }

    /// Every mode's tail keeps falling at its own rate after the bypass, then the output is the
    /// input bit for bit (ADR 0020).
    #[test]
    fn a_bypassed_tail_rings_out_then_parks_into_a_bit_exact_bypass() {
        for space in Space::all().filter(|s| s.engine() != Engine::Gated) {
            let block = BlockSettings { space, decay_s: 1.5, trails: true, ..Default::default() };
            let (r, input, out) = bypassed(block, 5);
            let (early, late) = (added(&input, &out, 0.6), added(&input, &out, 1.1));
            // The tone's tail alone falls 20 dB in half a second at this decay. The highs and the
            // onset make that uneven between modes.
            let fall = 20.0 * (early / late).log10();
            assert!(early > 1e-3 && (8.0..32.0).contains(&fall), "{space:?}: {early}, falls {fall} dB");
            assert!(r.bypass.parked(), "{space:?}");
            let end = out.len() - 4_800;
            assert!(out[end..].iter().zip(&input[end..]).all(|(y, x)| y.to_bits() == x.to_bits()), "{space:?}");
        }
    }

    #[test]
    fn without_trails_the_tail_stops_with_the_bypass() {
        let (r, input, out) = bypassed(BlockSettings::default(), 1);
        assert!(r.bypass.parked());
        let end = 24_000 + 481;
        assert!(out[end..].iter().zip(&input[end..]).all(|(y, x)| y.to_bits() == x.to_bits()));
    }

    #[test]
    fn coming_back_from_the_bypass_does_not_replay_the_old_tail() {
        let block = BlockSettings { decay_s: 10.0, ..Default::default() };
        let (mut r, _, _) = bypassed(block, 1);
        r.set_block(&block);
        let (l, _) = run(&mut r, &SampleSettings::default(), &vec![0.0; SR as usize]);
        assert!(l.iter().all(|&y| y == 0.0));
    }

    /// A 2 s pre-delay leaves a gap before the tail starts, and a 20 s decay outlasts the
    /// shortest cap: neither may cut the tail.
    #[test]
    fn a_long_pre_delay_or_decay_does_not_cut_the_tail() {
        let s = SampleSettings { mix: 0.5, ..Default::default() };
        let mut r = reverb(SR, BlockSettings { predelay_ms: MAX_PREDELAY_MS, trails: true, ..Default::default() });
        run(&mut r, &s, &noise(4_800, 5));
        r.set_block(&BlockSettings { predelay_ms: MAX_PREDELAY_MS, trails: true, bypass: true, ..Default::default() });
        let (l, _) = run(&mut r, &s, &vec![0.0; SR as usize * 3]);
        assert!(rms(&l[96_000..110_000]) > 1e-3, "{}", rms(&l[96_000..110_000]));

        let (r, input, out) = bypassed(BlockSettings { decay_s: MAX_DECAY_S, trails: true, ..Default::default() }, 9);
        assert!(!r.bypass.parked());
        assert!(added(&input, &out, 9.0) > 1e-3);
    }

    /// Frozen, the tail would never end. The bypass lets it go, and with trails off it's still
    /// held when the plugin comes back.
    #[test]
    fn the_bypass_lets_a_frozen_tail_ring_out_or_holds_it() {
        let s = SampleSettings::default();
        for trails in [true, false] {
            let block = BlockSettings { decay_s: 1.0, trails, ..Default::default() };
            let mut r = reverb(SR, block);
            run(&mut r, &s, &noise(24_000, 9));
            let frozen = BlockSettings { freeze: true, ..block };
            r.set_block(&frozen);
            let held = rms(&run(&mut r, &s, &vec![0.0; 24_000]).0[12_000..]);
            r.set_block(&BlockSettings { bypass: true, ..frozen });
            run(&mut r, &s, &vec![0.0; SR as usize * 4]);
            assert!(r.bypass.parked(), "trails {trails}");
            r.set_block(&frozen);
            let back = rms(&run(&mut r, &s, &vec![0.0; 24_000]).0[12_000..]);
            if trails {
                assert_eq!(back, 0.0);
            } else {
                assert!((back / held - 1.0).abs() < 0.1, "held {held}, back {back}");
            }
        }
    }

    #[test]
    fn switching_the_bypass_does_not_click() {
        let tone: Vec<f32> = (0..SR as usize * 2).map(|i| 0.5 * (std::f32::consts::TAU * 220.0 * i as f32 / SR).sin()).collect();
        let s = SampleSettings { mix: 0.5, ..Default::default() };
        let step = |x: &[f32]| x.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
        for trails in [true, false] {
            let block = BlockSettings { trails, ..Default::default() };
            let mut r = reverb(SR, block);
            let mut l = run(&mut r, &s, &tone[..48_000]).0;
            r.set_block(&BlockSettings { bypass: true, ..block });
            l.extend(run(&mut r, &s, &tone[48_000..60_000]).0);
            r.set_block(&block);
            l.extend(run(&mut r, &s, &tone[60_000..]).0);
            let normal = step(&l[40_000..47_000]);
            assert!(step(&l[47_000..62_000]) < normal * 1.5, "trails {trails}: {} against {normal}", step(&l[47_000..62_000]));
        }
    }

    #[test]
    fn a_session_that_opens_bypassed_passes_the_input_from_the_first_sample() {
        let mut r = reverb(SR, BlockSettings { bypass: true, trails: true, ..Default::default() });
        let input = noise(2_000, 8);
        let (l, _) = run(&mut r, &SampleSettings { output_gain: 0.5, ..Default::default() }, &input);
        assert!(l.iter().zip(&input).all(|(y, x)| y.to_bits() == x.to_bits()));
    }

    /// The host sets the bypass at a block's start, so the block size only decides when it can.
    #[test]
    fn the_block_size_does_not_change_a_ringing_tail() {
        let input = noise(48_000, 4);
        let s = SampleSettings { mix: 0.5, duck: 0.5, ..Default::default() };
        let render = |size: usize| {
            let mut r = Reverb::new(SR);
            let mut out = Vec::new();
            for (b, block) in input.chunks(size).enumerate() {
                r.set_block(&BlockSettings { bypass: b * size >= 19_200, trails: true, decay_s: 0.3, ..Default::default() });
                out.extend(run(&mut r, &s, block).0);
            }
            out
        };
        let reference = render(19_200);
        for size in [1, 64, 480] {
            assert!(render(size) == reference, "blocks of {size}");
        }
    }

    /// Bursts of noise far enough apart for the network to empty. One reverb may skip it then, and the
    /// other runs it on every sample.
    #[test]
    fn an_empty_network_that_is_skipped_sounds_as_one_that_runs() {
        for space in [Space::Room, Space::Plate] {
            let block = BlockSettings { space, decay_s: MIN_DECAY_S, size: 0.2, mod_depth: 1.0, ..Default::default() };
            let (mut skips, mut runs) = (reverb(SR, block), reverb(SR, block));
            let mut skipped = 0;
            for (n, x) in noise(3 * SR as usize, 5).into_iter().enumerate() {
                let x = if n % 135_000 < 4_800 { x } else { 0.0 };
                let (mut a, mut b) = ([0.0; 2], [0.0; 2]);
                skipped += usize::from(skips.silent_for != usize::MAX && skips.silent_for >= skips.lines[0].capacity());
                skips.process(&SampleSettings::default(), &[x, -x], &mut a);
                runs.silent_for = 0;
                runs.process(&SampleSettings::default(), &[x, -x], &mut b);
                assert_eq!(a, b, "sample {n} of {space:?}");
            }
            // The plate never feeds the network, so it's empty from the start.
            assert!(skipped > 0 || space == Space::Plate, "{space:?} never emptied");
        }
    }
}
