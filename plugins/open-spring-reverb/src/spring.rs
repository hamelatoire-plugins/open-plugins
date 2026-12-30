//! The spring engine (ADR 0001, ADR 0002): four springs, two a side. Each is a loop of a delay and
//! a long chain of allpass filters that holds back sound near the top of the spring's range, so
//! every echo is a chirp. A second, quieter set of loops carries what is above that range. The drip
//! is an extra push into the springs when a note starts.
//!
//! Every buffer is allocated in `new`.

use reverb_blocks::{damping_pole, flush, loop_gain, mix_gains, steep_cut_db, Cut, DelayLine, SteepCut};
use std::f32::consts::{FRAC_1_SQRT_2, TAU};

pub const MAX_CHANNELS: usize = 2;
/// The springs: the first two are heard on the left, the others on the right.
pub const SPRINGS: usize = 4;
/// One value per spring. They run side by side, which the processor does as fast as one.
type Lanes = [f32; SPRINGS];
/// How long sound takes there and back in each spring, in ms. It's heard at the far end, half way.
const TRIP_MS: Lanes = [39.0, 52.3, 44.1, 56.9];
/// The top of the springs' range in Hz, where the chirp is slowest: a real tank's is 3 to 5 kHz.
/// The chain's whole-sample delays move it a little: 4 kHz at 48 kHz, 4.41 kHz at 44.1 kHz.
const TOP_HZ: f32 = 4_300.0;
/// The allpasses in each spring's chain, and in the chain for the sound above the range.
const STAGES: usize = 80;
const HIGH_STAGES: usize = 48;
/// Each chain runs as this many segments side by side, each a sample behind the one before, so the
/// processor needn't wait for one stage to finish before it starts another. It divides `STAGES` and
/// `HIGH_STAGES`.
const SEGMENTS: usize = 4;
/// How many samples late that makes a chain. The loop's delay is shorter by as much.
const SEGMENTS_LATE: usize = SEGMENTS - 1;
/// The high chain's coefficient: it holds back its lowest sound the most.
const HIGH_COEFFICIENT: f32 = -0.6;
/// How loud the sound above the range is, at a tension of 0 and 1.
const HIGH_LEVEL: (f32, f32) = (0.04, 0.22);
/// How much the two springs of a side pass to each other each trip, as an angle.
const COUPLING: f32 = 0.25;
/// Sound at this frequency dies in `HIGH_DECAY` of the decay time.
const DAMPING_HZ: f32 = 3_000.0;
const HIGH_DECAY: f32 = 0.7;
/// How far the springs' length wanders, in ms, as a hanging spring's does.
const WANDER_MS: f32 = 0.08;
/// The rattle: where the drip's push repeats, in ms, and how loud.
pub const RATTLE: [(f32, f32); 4] = [(0.0, 1.0), (7.3, -0.7), (15.1, 0.55), (24.7, -0.4)];
/// The push's gain with the drip at full.
const DRIP_GAIN: f32 = 5.0;
/// The drip only pushes what is above this, in Hz: the part of the spring that chirps.
pub const DRIP_HZ: f32 = 1_500.0;
/// Nothing goes into the springs past this (about +24 dBFS).
const LIMIT: f32 = 16.0;
/// How often the filters and gains follow the settings, in samples.
const CONTROL_SAMPLES: u32 = 16;

/// The controls, as the engine takes them for each sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// 0 is dry, 1 is wet.
    pub mix: f32,
    /// RT60 in seconds: 0.3 to 8.
    pub decay_s: f32,
    /// 0 to 1: how strongly the springs chirp, and how bright they are.
    pub tension: f32,
    /// 0 to 1: how much the springs rattle when a note starts.
    pub drip: f32,
    pub low_cut_hz: f32,
    pub high_cut_hz: f32,
    /// Linear.
    pub output_gain: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self { mix: 0.3, decay_s: 2.0, tension: 0.5, drip: 0.3, low_cut_hz: 180.0, high_cut_hz: 8_000.0, output_gain: 1.0 }
    }
}

/// The chain's allpass coefficient for a tension of 0 to 1: the higher, the longer the chirp.
fn coefficient(tension: f32) -> f32 {
    0.35 + 0.42 * tension.clamp(0.0, 1.0)
}

/// How much of the springs' range is heard for a tension of 0 to 1. A slack spring is duller: half
/// the range, where the chirp is short, up to nearly all of it.
fn brightness(tension: f32) -> f32 {
    0.5 + 0.45 * tension.clamp(0.0, 1.0).sqrt()
}

/// The wet sound's gain for a decay time, which takes back half of what a longer tail adds, in dB.
fn wet_gain(decay_s: f32) -> f32 {
    0.51 * (2.0 / decay_s).powf(0.25)
}

/// The chain's whole-sample delay `k`, which sets the top of the springs' range.
fn stretch(sample_rate: f32) -> usize {
    (sample_rate / (2.0 * TOP_HZ)).round().max(1.0) as usize
}

/// The top of the springs' range, in Hz: the chain repeats itself above it.
pub fn top_hz(sample_rate: f32) -> f32 {
    sample_rate / (2 * stretch(sample_rate)) as f32
}

/// How long a chain of allpasses holds back sound at `hz`, in samples.
fn chain_delay(stages: usize, stretch: usize, a: f32, hz: f32, sample_rate: f32) -> f32 {
    let turn = TAU * hz / sample_rate * stretch as f32;
    (stages * stretch) as f32 * (1.0 - a * a) / (1.0 + a * a + 2.0 * a * turn.cos())
}

/// When sound at `hz` comes out of a spring for the `echo`th time, from 0, in ms after it goes in. For
/// the window, as is [`echo_db`].
pub fn echo_ms(s: &Settings, spring: usize, echo: usize, hz: f32, sample_rate: f32) -> f32 {
    let (k, a) = (stretch(sample_rate), coefficient(s.tension));
    let bend = chain_delay(STAGES, k, a, hz, sample_rate) - chain_delay(STAGES, k, a, 0.0, sample_rate);
    let trip = TRIP_MS[spring % SPRINGS];
    // Heard at the far end, half a trip in, then once more each trip. Every trip bends it again.
    trip * (echo as f32 + 0.5) + bend * (echo + 1) as f32 / sample_rate * 1000.0
}

/// How loud that echo is, in dB below a sound that nothing filters and that has made no trip.
pub fn echo_db(s: &Settings, spring: usize, echo: usize, hz: f32, sample_rate: f32) -> f32 {
    let trip = TRIP_MS[spring % SPRINGS] * 0.001 * sample_rate;
    let gain = loop_gain(trip, s.decay_s, sample_rate);
    let pole = damping_pole(loop_gain(trip, HIGH_DECAY * s.decay_s, sample_rate) / gain, DAMPING_HZ, sample_rate);
    let damped = (1.0 - pole) / (1.0 - 2.0 * pole * (TAU * hz / sample_rate).cos() + pole * pole).sqrt();
    steep_cut_db::<4>(top_hz(sample_rate) * brightness(s.tension), hz, sample_rate).0
        + steep_cut_db::<1>(s.low_cut_hz, hz, sample_rate).1
        + steep_cut_db::<1>(s.high_cut_hz, hz, sample_rate).0
        + 20.0 * (gain * damped).log10() * echo as f32
}

/// A chain of allpasses, `(a + z^-k) / (1 + a z^-k)`, for the four springs at once. Each is built as
/// a rotation between the sound and what it holds, which keeps the energy exactly, even while `a`
/// moves.
struct Chain {
    /// What each stage holds, `stages` at a time for each of the last `stretch` samples.
    held: Vec<Lanes>,
    stages: usize,
    /// `k`, in samples.
    stretch: usize,
    at: usize,
    /// What each segment passed on, for the next one's next sample. The last one's is the output.
    passed: [Lanes; SEGMENTS],
    /// Each segment's `a` and `sqrt(1 - a^2)`: those of the sample it's working on, so the output is
    /// that of a chain in one piece, even while `a` moves.
    turns: [(f32, f32); SEGMENTS],
}

impl Chain {
    fn new(stages: usize, stretch: usize) -> Self {
        Self {
            held: vec![[0.0; SPRINGS]; stages * stretch],
            stages,
            stretch,
            at: 0,
            passed: [[0.0; SPRINGS]; SEGMENTS],
            turns: [(0.0, 1.0); SEGMENTS],
        }
    }

    fn reset(&mut self) {
        self.held.fill([0.0; SPRINGS]);
        self.at = 0;
        self.passed = [[0.0; SPRINGS]; SEGMENTS];
        self.turns = [(0.0, 1.0); SEGMENTS];
    }

    /// How long the chain holds back the lowest sound, in samples.
    fn delay_at_zero_hz(&self, a: f32) -> f32 {
        (self.stages * self.stretch) as f32 * (1.0 - a) / (1.0 + a)
    }

    /// One sample in, and the one from `SEGMENTS_LATE` samples ago out.
    #[inline]
    fn process(&mut self, x: Lanes, a: f32) -> Lanes {
        // What each segment works on is what the one before it passed on a sample ago.
        self.passed.rotate_right(1);
        self.passed[0] = x;
        self.turns.rotate_right(1);
        self.turns[0] = (a, (1.0 - a * a).max(0.0).sqrt());
        let (mut now, turns) = (self.passed, self.turns);

        let (start, length) = (self.at * self.stages, self.stages / SEGMENTS);
        if let Some(stages) = self.held.get_mut(start..start + self.stages) {
            let (one, rest) = stages.split_at_mut(length);
            let (two, rest) = rest.split_at_mut(length);
            let (three, four) = rest.split_at_mut(length);
            for (((one, two), three), four) in one.iter_mut().zip(two).zip(three).zip(four) {
                for ((x, held), (a, c)) in now.iter_mut().zip([one, two, three, four]).zip(turns) {
                    for (x, held) in x.iter_mut().zip(held) {
                        let (sound, was) = (*x, *held);
                        *x = a * sound + c * was;
                        let keep = c * sound - a * was;
                        *held = if keep.abs() < 1e-20 { 0.0 } else { keep };
                    }
                }
            }
        }
        self.at = if self.at + 1 >= self.stretch { 0 } else { self.at + 1 };
        self.passed = now;
        now[SEGMENTS - 1]
    }
}

/// Four loops of a chain and a delay, coupled in pairs.
struct Loops {
    chain: Chain,
    delays: [DelayLine; SPRINGS],
    /// How long a trip takes the lowest sound, in samples, chain included.
    trips: Lanes,
    gains: Lanes,
    poles: Lanes,
    damped: Lanes,
}

impl Loops {
    fn new(chain: Chain, trips: Lanes, wander: f32) -> Self {
        Self {
            chain,
            delays: trips.map(|trip| DelayLine::new((trip + wander) as usize + 4)),
            trips,
            gains: [0.0; SPRINGS],
            poles: [0.0; SPRINGS],
            damped: [0.0; SPRINGS],
        }
    }

    fn reset(&mut self) {
        self.chain.reset();
        self.delays.iter_mut().for_each(DelayLine::reset);
        self.damped = [0.0; SPRINGS];
    }

    fn set_decay(&mut self, decay_s: f32, sample_rate: f32) {
        for ((gain, pole), &trip) in self.gains.iter_mut().zip(&mut self.poles).zip(&self.trips) {
            *gain = loop_gain(trip, decay_s, sample_rate);
            *pole = damping_pole(loop_gain(trip, HIGH_DECAY * decay_s, sample_rate) / *gain, DAMPING_HZ, sample_rate);
        }
    }

    /// One sample through each loop. Returns what arrives at the far ends, half a trip on.
    #[inline]
    fn process(&mut self, input: Lanes, a: f32, wander: &Lanes) -> Lanes {
        let held_back = self.chain.delay_at_zero_hz(a);
        let (mut heard, mut back) = ([0.0; SPRINGS], [0.0; SPRINGS]);
        for i in 0..SPRINGS {
            // Read before the push, so a length of D samples is D.
            let rest = self.trips[i] - held_back - (1 + SEGMENTS_LATE) as f32 + wander[i];
            heard[i] = self.delays[i].read(rest - 0.5 * self.trips[i]);
            let end = self.delays[i].read(rest);
            self.damped[i] = flush(self.poles[i] * self.damped[i] + (1.0 - self.poles[i]) * end);
            // The far end turns the wave over.
            back[i] = -self.gains[i] * self.damped[i];
        }
        let (sin, cos) = (COUPLING.sin(), COUPLING.cos());
        let into = [
            input[0] + cos * back[0] - sin * back[1],
            input[1] + sin * back[0] + cos * back[1],
            input[2] + cos * back[2] - sin * back[3],
            input[3] + sin * back[2] + cos * back[3],
        ];
        let out = self.chain.process(into, a);
        for (delay, out) in self.delays.iter_mut().zip(out) {
            delay.push(out);
        }
        heard
    }
}

/// Finds where notes start on one side, and pushes their attack into the springs.
struct Drip {
    fast: f32,
    slow: f32,
    fast_attack: f32,
    fast_release: f32,
    follow: f32,
    high_pass: Cut,
    push: DelayLine,
    /// The hardest it has pushed, 0 to 1, for the window.
    peak: f32,
    rattle: [(usize, f32); RATTLE.len()],
}

impl Drip {
    fn new(sample_rate: f32) -> Self {
        let coef = |ms: f32| 1.0 - (-1.0 / (ms * 0.001 * sample_rate)).exp();
        let samples = |ms: f32| (ms * 0.001 * sample_rate).round() as usize;
        let mut high_pass = Cut::default();
        high_pass.set(DRIP_HZ, FRAC_1_SQRT_2, sample_rate);
        Self {
            fast: 0.0,
            slow: 0.0,
            fast_attack: coef(0.5),
            fast_release: coef(25.0),
            follow: coef(40.0),
            high_pass,
            push: DelayLine::new(samples(RATTLE[RATTLE.len() - 1].0) + 1),
            peak: 0.0,
            rattle: RATTLE.map(|(ms, gain)| (samples(ms), gain)),
        }
    }

    fn reset(&mut self) {
        (self.fast, self.slow) = (0.0, 0.0);
        self.high_pass.reset();
        self.push.reset();
    }

    /// What to add to the springs' input for a drip of 1.
    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let level = x.abs();
        let coef = if level > self.fast { self.fast_attack } else { self.fast_release };
        self.fast = flush(self.fast + coef * (level - self.fast));
        self.slow = flush(self.slow + self.follow * (self.fast - self.slow));
        // How far the level has jumped above what it was, 0 to 1: the same for a quiet note as for a
        // loud one, and 0 while a note is held.
        let jump = if self.fast > 1e-5 { (1.0 - 1.5 * self.slow / self.fast).max(0.0) } else { 0.0 };
        self.peak = self.peak.max(jump);
        self.push.push(self.high_pass.high_pass(x) * jump);
        self.rattle.iter().map(|&(back, gain)| gain * self.push.tap(back)).sum::<f32>() * DRIP_GAIN
    }
}

/// The filters on one side's wet sound.
#[derive(Clone, Copy, Default)]
struct Side {
    /// Keeps the springs to their range: above it the chain repeats itself.
    top: SteepCut<4>,
    above: SteepCut<2>,
    low_cut: SteepCut<1>,
    high_cut: SteepCut<1>,
}

pub struct Spring {
    sample_rate: f32,
    /// The top of the springs' range, in Hz.
    top_hz: f32,
    springs: Loops,
    high: Loops,
    drips: [Drip; 2],
    sides: [Side; 2],
    /// The chain's coefficient, on its way to the tension's.
    a: f32,
    glide: f32,
    wander_samples: f32,
    /// Each spring's wander: a sine and a cosine, turned a little each sample.
    wander: [(f32, f32); SPRINGS],
    turns: [(f32, f32); SPRINGS],
    high_level: f32,
    wet_gain: f32,
    /// Samples until the filters and gains follow the settings again, counted across blocks.
    until_control: u32,
    /// The wet sound's peak, for the window.
    peak: f32,
    /// Set by `new` and `reset`: the next sample jumps straight to its settings.
    settle: bool,
}

impl Spring {
    /// Allocates every buffer.
    pub fn new(sample_rate: f32) -> Self {
        let stretch = stretch(sample_rate);
        let high_stretch = (sample_rate / 48_000.0).round().max(1.0) as usize;
        let wander_samples = WANDER_MS * 0.001 * sample_rate;
        let trips = TRIP_MS.map(|ms| ms * 0.001 * sample_rate);
        let mut engine = Self {
            sample_rate,
            top_hz: top_hz(sample_rate),
            springs: Loops::new(Chain::new(STAGES, stretch), trips, wander_samples),
            // Sound above the range travels about twice as fast.
            high: Loops::new(Chain::new(HIGH_STAGES, high_stretch), trips.map(|trip| 0.5 * trip), wander_samples),
            drips: [Drip::new(sample_rate), Drip::new(sample_rate)],
            sides: [Side::default(); 2],
            a: 0.0,
            glide: 1.0 - (-1.0 / (0.03 * sample_rate)).exp(),
            wander_samples,
            wander: [(0.0, 1.0); SPRINGS],
            turns: [0.31, 0.53, 0.43, 0.67].map(|hz| (TAU * hz / sample_rate).sin_cos()),
            high_level: 0.0,
            wet_gain: 0.0,
            until_control: 0,
            peak: 0.0,
            settle: true,
        };
        engine.reset();
        engine
    }

    /// The peak of the springs' sound, and how hard the drip has pushed (0 to 1, before the Drip
    /// setting), since this was last called.
    pub fn take_peaks(&mut self) -> (f32, f32) {
        let push = self.drips.iter_mut().map(|drip| std::mem::take(&mut drip.peak)).fold(0.0, f32::max);
        (std::mem::take(&mut self.peak), push)
    }

    /// Stills the springs, as if the input had always been silent.
    pub fn reset(&mut self) {
        self.springs.reset();
        self.high.reset();
        self.drips.iter_mut().for_each(Drip::reset);
        for side in &mut self.sides {
            side.top.reset();
            side.above.reset();
            side.low_cut.reset();
            side.high_cut.reset();
        }
        self.wander = std::array::from_fn(|i| (i as f32 * TAU / SPRINGS as f32).sin_cos());
        self.until_control = 0;
        self.settle = true;
    }

    /// Sets the filters and gains.
    fn control(&mut self, s: &Settings) {
        let sr = self.sample_rate;
        let decay = s.decay_s.clamp(0.3, 8.0);
        let tension = s.tension.clamp(0.0, 1.0);
        self.springs.set_decay(decay, sr);
        // The sound above the range dies sooner.
        self.high.set_decay(0.5 * decay, sr);
        self.high_level = HIGH_LEVEL.0 + (HIGH_LEVEL.1 - HIGH_LEVEL.0) * tension;
        self.wet_gain = wet_gain(decay);
        for side in &mut self.sides {
            side.top.set(self.top_hz * brightness(tension), sr);
            side.above.set(self.top_hz, sr);
            side.low_cut.set(s.low_cut_hz.clamp(20.0, 1_000.0), sr);
            side.high_cut.set(s.high_cut_hz.clamp(1_000.0, 20_000.0), sr);
        }
        for (sin, cos) in &mut self.wander {
            // Keeps the wander's circle from growing or shrinking with rounding.
            let scale = 1.0 / sin.hypot(*cos).max(0.5);
            (*sin, *cos) = (*sin * scale, *cos * scale);
        }
    }

    /// Processes one frame of one or two channels in place. Input that isn't finite is silence.
    pub fn process(&mut self, s: &Settings, frame: &mut [f32]) {
        for x in frame.iter_mut() {
            if !x.is_finite() {
                *x = 0.0;
            }
        }
        let dry = match *frame {
            [] => return,
            [mono] => [mono; 2],
            [left, right, ..] => [left, right],
        };
        if self.until_control == 0 {
            self.control(s);
            self.until_control = CONTROL_SAMPLES;
        }
        self.until_control -= 1;
        let target = coefficient(s.tension);
        self.a = if self.settle || !self.a.is_finite() { target } else { self.a + self.glide * (target - self.a) };
        self.settle = false;

        let mut wander = [0.0; SPRINGS];
        for (((sin, cos), (ts, tc)), out) in self.wander.iter_mut().zip(self.turns).zip(&mut wander) {
            (*sin, *cos) = (*sin * tc + *cos * ts, *cos * tc - *sin * ts);
            *out = *sin * self.wander_samples;
        }

        // The springs hang in one tank, so each side hears a little of the other.
        let mut x = [0.75 * dry[0] + 0.25 * dry[1], 0.25 * dry[0] + 0.75 * dry[1]].map(|x| x.clamp(-LIMIT, LIMIT));
        let above = [0, 1].map(|c| self.sides[c].above.high_pass(x[c]));
        let drip = s.drip.clamp(0.0, 1.0);
        for (x, state) in x.iter_mut().zip(&mut self.drips) {
            *x = (*x + state.process(*x) * drip).clamp(-LIMIT, LIMIT);
        }
        let springs = self.springs.process([x[0], x[0], x[1], x[1]], self.a, &wander);
        let high = self.high.process([above[0], above[0], above[1], above[1]], HIGH_COEFFICIENT, &wander);

        let mut wet = [0.0; 2];
        for (c, wet) in wet.iter_mut().enumerate() {
            let side = &mut self.sides[c];
            let sum = |lanes: &Lanes| (lanes[2 * c] + lanes[2 * c + 1]) * FRAC_1_SQRT_2;
            let y = side.top.low_pass(sum(&springs)) + self.high_level * sum(&high);
            *wet = flush(side.high_cut.low_pass(side.low_cut.high_pass(y)) * self.wet_gain);
            self.peak = self.peak.max(wet.abs());
        }
        if frame.len() == 1 {
            wet[0] = (wet[0] + wet[1]) * FRAC_1_SQRT_2;
        }
        let (dry_gain, wet_gain) = mix_gains(s.mix);
        for (x, wet) in frame.iter_mut().zip(wet) {
            // At mix 0 the dry sound goes through bit for bit.
            *x = (if wet_gain == 0.0 { *x } else { *x * dry_gain + wet * wet_gain }) * s.output_gain;
        }
    }
}

#[cfg(test)]
mod tests;
