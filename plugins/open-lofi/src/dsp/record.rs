//! A worn record: dust, the groove's surface noise, the turntable's rumble, and scratches that come
//! round once per turn (ADR 0020).
//!
//! Dust is a random train of ticks. Each tick is a short decaying sine with some noise in it, and has
//! its own length, pitch and place between the channels: the bigger, the longer and duller. The turn is
//! split into sectors, some dirtier than others. A scratch is a mark at one angle of the turn: every
//! pass is a tick or a few, a little different each time, and the mark fades in and out over some turns
//! as the groove spirals past it. Big marks also thump, as the arm swings.
//!
//! Everything comes from fixed seeds, so the same settings give the same record after every reset.
//! Nothing here allocates, and all timing counts samples.

use super::delay::{flush, OnePoleLowPass};
use super::noise::MAX_CHANNELS;
use crusher::quantize::Noise;
use std::f32::consts::{FRAC_PI_4, PI, TAU};

/// One turn at 33⅓ rpm.
pub const TURN_S: f32 = 1.8;
/// Ticks per second at the density's bottom and top, on average over the turn.
pub const MIN_TICK_RATE: f32 = 4.0;
pub const MAX_TICK_RATE: f32 = 1_000.0;
/// The shortest and longest tick.
const MIN_TICK_S: f32 = 0.000_05;
const MAX_TICK_S: f32 = 0.004;
/// The parts of the turn that are dirty in their own way.
const SECTORS: usize = 24;
/// The most scratches at once.
const MARKS: usize = 8;
/// How many scratches the knob brings at full.
const MARKS_AT_FULL: f32 = 7.0;
/// The loudest the record can be, and the radio.
pub const CEILING: f32 = 0.9;
/// Up to here the ceiling changes nothing.
const CEILING_KNEE: f32 = 0.6;
const TICK_VOICES: usize = 48;
const PASS_VOICES: usize = 24;
const THUMP_VOICES: usize = 24;
/// The level under which a tick is over.
const SILENT: f32 = 1e-6;
const THUMP_LENGTH_S: f32 = 0.6;

/// The record's settings, each 0 to 1.
#[derive(Debug, Clone, Copy, Default)]
pub struct RecordSettings {
    /// How loud the dust is.
    pub crackle: f32,
    /// How much dust there is.
    pub density: f32,
    /// The groove's own noise.
    pub surface: f32,
    pub rumble: f32,
    pub scratches: f32,
}

/// Random numbers in the shapes the record and the radio need.
#[derive(Debug, Clone)]
pub(super) struct Random(Noise);

impl Random {
    pub(super) fn new(seed: u32) -> Self {
        Self(Noise::new(seed))
    }

    /// Even over 0 to 1.
    #[inline]
    pub(super) fn unit(&mut self) -> f32 {
        self.0.uniform() as f32 + 0.5
    }

    /// Between `low` and `high`, as likely to fall in any octave.
    pub(super) fn log(&mut self, low: f32, high: f32) -> f32 {
        low * (high / low).powf(self.unit())
    }

    /// White noise at an RMS level of 1.
    #[inline]
    pub(super) fn white(&mut self) -> f32 {
        self.0.uniform() as f32 * 3.46
    }

    /// Noise at an RMS level of 1 whose peaks are rare, as real noise's are: up to about 4.2.
    #[inline]
    pub(super) fn normal(&mut self) -> f32 {
        (0..6).map(|_| self.0.uniform() as f32).sum::<f32>() * std::f32::consts::SQRT_2
    }
}

/// One tick: a decaying sine, part noise. Free while its level is zero.
#[derive(Debug, Clone, Copy, Default)]
struct Tick {
    /// Samples until it starts.
    wait: u32,
    level: f32,
    decay: f32,
    phase: f32,
    step: f32,
    grit: f32,
    gains: [f32; MAX_CHANNELS],
}

/// The arm's swing after a big mark. Free while its level is zero.
#[derive(Debug, Clone, Copy, Default)]
struct Thump {
    level: f32,
    /// How long it has rung, in samples.
    age: u32,
    phase: f32,
}

/// One scratch.
#[derive(Debug, Clone, Copy, Default)]
struct Mark {
    /// Where on the turn it is, 0 to 1.
    angle: f32,
    size: f32,
    /// How many turns it has been there, and how many it stays.
    age: f32,
    life: f32,
    /// Which way it pushes the stylus, as an angle between the channels.
    direction: f32,
    thumps: bool,
    /// This turn's pass: the sample it comes at, and its level.
    at: u32,
    pass: f32,
}

#[derive(Debug, Clone)]
pub struct Record {
    sample_rate: f32,
    turn: u32,
    /// How far into the turn the stylus is, in samples.
    position: u32,
    sector: usize,
    dirt: [f32; SECTORS],
    marks: [Mark; MARKS],
    ticks: [Tick; TICK_VOICES],
    next_tick: usize,
    passes: [Tick; PASS_VOICES],
    next_pass: usize,
    thumps: [Thump; THUMP_VOICES],
    next_thump: usize,
    thump_decay: f32,
    /// The dust, the scratches and the steady noises, each with a source of its own, so a knob doesn't
    /// change what the others draw.
    dust: Random,
    scratch: Random,
    grain: Random,
    hiss: Random,
    tick_tone: [OnePoleLowPass; MAX_CHANNELS],
    surface: [Playback; MAX_CHANNELS],
    rumble: [Rumble; MAX_CHANNELS],
    /// Keeps the filtered noises at the same level at any sample rate.
    noise_scale: f32,
}

/// The record playback curve: 3180, 318 and 75 µs, and the 7950 µs added in 1976. 0 dB at 1 kHz.
#[derive(Debug, Clone, Copy)]
struct Playback {
    bass: OnePoleLowPass,
    treble: OnePoleLowPass,
    subsonic: OnePoleLowPass,
}

impl Playback {
    fn new(sample_rate: f32) -> Self {
        let pole = |hz| OnePoleLowPass::new(hz, sample_rate);
        Self { bass: pole(50.05), treble: pole(2_122.0), subsonic: pole(20.0) }
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        // The shelf from 50 to 500 Hz: a tenth of the signal, and the rest below 50 Hz.
        let y = 0.1 * x + 0.9 * self.bass.process(x);
        let y = self.treble.process(y);
        9.9 * (y - self.subsonic.process(y))
    }

    fn reset(&mut self) {
        self.bass.reset();
        self.treble.reset();
        self.subsonic.reset();
    }
}

/// Noise between about 25 and 70 Hz.
#[derive(Debug, Clone, Copy)]
struct Rumble {
    high: [OnePoleLowPass; 2],
    low: OnePoleLowPass,
}

impl Rumble {
    fn new(sample_rate: f32) -> Self {
        Self { high: [OnePoleLowPass::new(70.0, sample_rate); 2], low: OnePoleLowPass::new(25.0, sample_rate) }
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.high[0].process(x);
        let y = self.high[1].process(y);
        y - self.low.process(y)
    }

    fn reset(&mut self) {
        self.high.iter_mut().for_each(OnePoleLowPass::reset);
        self.low.reset();
    }
}

/// Keeps a phase that moves less than a turn per sample within one turn.
#[inline]
fn wrap(phase: f32) -> f32 {
    if phase >= TAU {
        phase - TAU
    } else {
        phase
    }
}

/// Leaves `x` alone up to the knee, then bends it so it never passes the ceiling.
#[inline]
pub(super) fn under_the_ceiling(x: f32) -> f32 {
    let level = x.abs();
    if level <= CEILING_KNEE {
        return x;
    }
    let room = CEILING - CEILING_KNEE;
    (CEILING_KNEE + room * ((level - CEILING_KNEE) / room).tanh()).copysign(x)
}

impl Record {
    pub fn new(sample_rate: f32) -> Self {
        let mut record = Self {
            sample_rate,
            turn: (TURN_S * sample_rate).round().max(1.0) as u32,
            position: 0,
            sector: 0,
            dirt: [1.0; SECTORS],
            marks: [Mark::default(); MARKS],
            ticks: [Tick::default(); TICK_VOICES],
            next_tick: 0,
            passes: [Tick::default(); PASS_VOICES],
            next_pass: 0,
            thumps: [Thump::default(); THUMP_VOICES],
            next_thump: 0,
            thump_decay: (-1.0 / (0.07 * sample_rate)).exp(),
            dust: Random::new(1),
            scratch: Random::new(1),
            grain: Random::new(1),
            hiss: Random::new(1),
            tick_tone: [OnePoleLowPass::new(9_000.0, sample_rate); MAX_CHANNELS],
            surface: [Playback::new(sample_rate); MAX_CHANNELS],
            rumble: [Rumble::new(sample_rate); MAX_CHANNELS],
            noise_scale: (sample_rate / 48_000.0).sqrt(),
        };
        record.reset();
        record
    }

    /// Puts the needle back where it always starts.
    pub fn reset(&mut self) {
        self.dust = Random::new(0x2545_f491);
        self.scratch = Random::new(0x6c07_8965);
        self.grain = Random::new(0x0bad_5eed);
        self.hiss = Random::new(0x3f84_d5b5);
        self.position = 0;
        self.sector = 0;
        self.dirt = std::array::from_fn(|_| self.dust.log(0.25, 2.5));
        self.ticks = [Tick::default(); TICK_VOICES];
        self.passes = [Tick::default(); PASS_VOICES];
        self.thumps = [Thump::default(); THUMP_VOICES];
        // The voices share the grain in their order, so that starts again too.
        (self.next_tick, self.next_pass, self.next_thump) = (0, 0, 0);
        for c in 0..MAX_CHANNELS {
            self.tick_tone[c].reset();
            self.surface[c].reset();
            self.rumble[c].reset();
        }
        // The marks start part of the way through their lives, not all new at once.
        for i in 0..MARKS {
            self.marks[i] = self.new_mark();
            self.marks[i].age = (self.scratch.unit() * self.marks[i].life).floor();
        }
        self.plan_passes();
    }

    fn new_mark(&mut self) -> Mark {
        let r = &mut self.scratch;
        Mark {
            angle: r.unit(),
            size: r.log(0.12, 0.8),
            life: r.log(5.0, 25.0).round(),
            direction: r.unit() * 1.4 + 0.1,
            thumps: r.unit() < 0.35,
            ..Mark::default()
        }
    }

    /// Decides when each mark passes in the coming turn, and how hard.
    fn plan_passes(&mut self) {
        for m in &mut self.marks {
            // It fades in and out as the groove spirals past, and no two passes are the same.
            let fade = (PI * (m.age + 0.7) / (m.life + 0.4)).sin().max(0.0).sqrt();
            m.pass = m.size * fade * self.scratch.log(0.6, 1.3);
            let jitter = (self.scratch.unit() - 0.5) * 0.004 * self.sample_rate;
            m.at = ((m.angle * self.turn as f32 + jitter).max(0.0) as u32).min(self.turn - 1);
        }
    }

    fn new_turn(&mut self) {
        for i in 0..MARKS {
            self.marks[i].age += 1.0;
            if self.marks[i].age >= self.marks[i].life {
                self.marks[i] = self.new_mark();
            }
        }
        self.plan_passes();
    }

    /// A tick of `size` (0 to 1) pushing the stylus in `direction`.
    fn tick(r: &mut Random, sample_rate: f32, size: f32, direction: f32, wait: u32) -> Tick {
        let length = (r.log(0.6, 1.7) * 0.002 * size.powf(0.6)).clamp(MIN_TICK_S, MAX_TICK_S);
        let hz = (r.log(0.5, 1.1) / length).clamp(250.0, 14_000.0);
        Tick {
            wait,
            level: size,
            decay: (-4.0 / (length * sample_rate)).exp(),
            phase: r.unit() * TAU,
            step: TAU * hz / sample_rate,
            grit: r.unit() * 0.5,
            gains: [direction.cos(), direction.sin()],
        }
    }

    fn thump(&mut self, level: f32) {
        self.thumps[self.next_thump] = Thump { level, ..Thump::default() };
        self.next_thump = (self.next_thump + 1) % THUMP_VOICES;
    }

    /// Whether a tick or a thump is still sounding, so stopping now would click.
    pub fn is_ringing(&self) -> bool {
        self.ticks.iter().chain(&self.passes).any(|t| t.level > 0.0) || self.thumps.iter().any(|t| t.level > 0.0)
    }

    /// The next frame of the record.
    #[inline]
    pub fn next(&mut self, s: &RecordSettings, out: &mut [f32]) {
        self.turn_the_record(s);
        let mut frame = [0.0f32; MAX_CHANNELS];
        for tick in self.ticks.iter_mut().chain(&mut self.passes) {
            if tick.level == 0.0 {
                continue;
            }
            if tick.wait > 0 {
                tick.wait -= 1;
                continue;
            }
            let noise = 2.0 * self.grain.unit() - 1.0;
            let x = tick.level * ((1.0 - tick.grit) * tick.phase.sin() + tick.grit * noise);
            tick.phase = wrap(tick.phase + tick.step);
            tick.level *= tick.decay;
            if tick.level < SILENT {
                tick.level = 0.0;
            }
            for (y, gain) in frame.iter_mut().zip(tick.gains) {
                *y += x * gain;
            }
        }
        for (y, tone) in frame.iter_mut().zip(&mut self.tick_tone) {
            *y = 1.7 * tone.process(*y);
        }
        let swing = self.swing();
        self.steady(s, &mut frame);
        for (y, x) in out.iter_mut().zip(frame) {
            *y = under_the_ceiling(flush(x + swing));
        }
    }

    /// Moves the stylus one sample on, and starts what it meets there.
    #[inline]
    fn turn_the_record(&mut self, s: &RecordSettings) {
        let sector = (self.position as usize * SECTORS / self.turn as usize).min(SECTORS - 1);
        if sector != self.sector {
            // The sector just played is a little different the next time round.
            let dirt = &mut self.dirt[self.sector];
            *dirt = (*dirt * self.dust.log(0.8, 1.25)).clamp(0.2, 3.0);
            self.sector = sector;
        }
        if s.crackle > 0.0 && s.density > 0.0 {
            let rate = MIN_TICK_RATE * (MAX_TICK_RATE / MIN_TICK_RATE).powf(s.density.min(1.0)) * self.dirt[sector];
            if self.dust.unit() < rate / self.sample_rate {
                self.meet_dust(s.crackle.min(1.0));
            }
        }
        if s.scratches > 0.0 {
            for i in 0..MARKS {
                if self.marks[i].at == self.position {
                    self.meet_mark(i, s.scratches.min(1.0));
                }
            }
        }
        self.position += 1;
        if self.position >= self.turn {
            self.position = 0;
            self.new_turn();
        }
    }

    fn meet_dust(&mut self, level: f32) {
        // Mostly tiny, with a long tail of bigger ones.
        let size = (0.022 * self.dust.unit().max(1e-6).powf(-1.0 / 1.25)).min(0.8);
        // Mostly sideways, which is alike on both channels, and some up and down.
        let direction = FRAC_PI_4 + (self.dust.unit() + self.dust.unit() - 1.0) * 1.4;
        let mut tick = Self::tick(&mut self.dust, self.sample_rate, size, direction, 0);
        tick.level *= level;
        self.ticks[self.next_tick] = tick;
        self.next_tick = (self.next_tick + 1) % TICK_VOICES;
        if size > 0.4 {
            self.thump(level * size * 0.18);
        }
    }

    fn meet_mark(&mut self, i: usize, scratches: f32) {
        // The knob brings more marks as well as louder ones.
        if i as f32 >= scratches * MARKS_AT_FULL {
            return;
        }
        let mark = self.marks[i];
        let size = scratches.sqrt() * mark.pass;
        let ticks = 1 + (self.scratch.unit() * 3.0) as u32;
        for k in 0..ticks {
            let part = if k == 0 { 1.0 } else { self.scratch.log(0.15, 0.6) };
            let wait = (k as f32 * self.scratch.log(0.002, 0.009) * self.sample_rate) as u32;
            let tick = Self::tick(&mut self.scratch, self.sample_rate, (size * part).min(1.0), mark.direction, wait);
            self.passes[self.next_pass] = tick;
            self.next_pass = (self.next_pass + 1) % PASS_VOICES;
        }
        if mark.thumps {
            self.thump(size * 0.35);
        }
    }

    /// The thumps: the arm swinging, from 66 down to 26 Hz.
    #[inline]
    fn swing(&mut self) -> f32 {
        let mut sum = 0.0;
        for t in &mut self.thumps {
            if t.level == 0.0 {
                continue;
            }
            let seconds = t.age as f32 / self.sample_rate;
            t.phase = wrap(t.phase + TAU * (26.0 + 40.0 * (-seconds / 0.03).exp()) / self.sample_rate);
            sum += t.level * t.phase.sin();
            t.level *= self.thump_decay;
            t.age += 1;
            if seconds > THUMP_LENGTH_S {
                t.level = 0.0;
            }
        }
        sum
    }

    /// The surface noise and the rumble.
    #[inline]
    fn steady(&mut self, s: &RecordSettings, frame: &mut [f32; MAX_CHANNELS]) {
        if s.surface <= 0.0 && s.rumble <= 0.0 {
            return;
        }
        let surface = 0.02 * s.surface.clamp(0.0, 1.0).powi(2) * self.noise_scale;
        // It swells a little once per turn.
        let swell = 1.0 + 0.3 * (TAU * self.position as f32 / self.turn as f32).sin();
        let rumble = 1.6 * s.rumble.clamp(0.0, 1.0).powi(2) * self.noise_scale * swell;
        let shared = self.hiss.white();
        for (c, y) in frame.iter_mut().enumerate() {
            let own = self.hiss.white();
            *y += self.surface[c].process(own) * surface;
            // Mostly alike on both channels.
            *y += self.rumble[c].process(0.8 * shared + 0.6 * own) * rumble;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DUSTY: RecordSettings = RecordSettings { crackle: 0.6, density: 0.62, surface: 0.5, rumble: 0.45, scratches: 0.4 };
    const FULL: RecordSettings = RecordSettings { crackle: 1.0, density: 1.0, surface: 1.0, rumble: 1.0, scratches: 1.0 };

    fn play(s: &RecordSettings, sample_rate: f32, seconds: f32) -> Vec<[f32; 2]> {
        let mut record = Record::new(sample_rate);
        (0..(seconds * sample_rate) as usize)
            .map(|_| {
                let mut out = [0.0; 2];
                record.next(s, &mut out);
                out
            })
            .collect()
    }

    fn rms_db(frames: &[[f32; 2]]) -> f32 {
        let energy: f64 = frames.iter().flatten().map(|&x| (x as f64).powi(2)).sum();
        10.0 * (energy / (2 * frames.len()) as f64).log10() as f32
    }

    #[test]
    fn every_knob_at_zero_is_silent() {
        assert!(play(&RecordSettings::default(), 48_000.0, 4.0).iter().all(|x| *x == [0.0; 2]));
    }

    #[test]
    fn every_part_is_heard_alone() {
        let parts: [fn(&mut RecordSettings); 4] = [
            |s| {
                s.crackle = 1.0;
                s.density = 0.5;
            },
            |s| s.surface = 1.0,
            |s| s.rumble = 1.0,
            |s| s.scratches = 1.0,
        ];
        for (i, turn_up) in parts.iter().enumerate() {
            let mut s = RecordSettings::default();
            turn_up(&mut s);
            assert!(rms_db(&play(&s, 48_000.0, 4.0)) > -60.0, "part {i}");
        }
    }

    #[test]
    fn the_record_never_passes_its_ceiling() {
        let loudest = play(&FULL, 48_000.0, 60.0).iter().flatten().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(loudest <= CEILING && loudest > CEILING_KNEE, "{loudest}");
        // Below its knee the ceiling changes nothing.
        assert_eq!(under_the_ceiling(-0.55), -0.55);
    }

    /// The level of each 20 ms of a turn, for turns that follow each other.
    fn turns(frames: &[[f32; 2]], turn: usize) -> Vec<Vec<f32>> {
        let part = turn / 90;
        frames
            .chunks_exact(turn)
            .map(|t| t.chunks_exact(part).map(|p| p.iter().fold(0.0f32, |m, x| m.max(x[0].abs() + x[1].abs()))).collect())
            .collect()
    }

    /// Whether the parts of the turn where `a` is loud are loud in `b`, from -1 to 1.
    fn alike(a: &[f32], b: &[f32]) -> f32 {
        let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
        let (ma, mb) = (mean(a), mean(b));
        let dot = |x: &[f32], mx: f32, y: &[f32], my: f32| x.iter().zip(y).map(|(p, q)| (p - mx) * (q - my)).sum::<f32>();
        dot(a, ma, b, mb) / (dot(a, ma, a, ma) * dot(b, mb, b, mb)).sqrt().max(1e-9)
    }

    #[test]
    fn scratches_come_round_once_per_turn_and_change_over_time() {
        let s = RecordSettings { scratches: 0.4, ..RecordSettings::default() };
        let frames = play(&s, 48_000.0, 60.0 * TURN_S);
        let average = |turn: f32, apart: usize| {
            let t = turns(&frames, (turn * 48_000.0) as usize);
            let pairs: Vec<f32> = t.iter().zip(&t[apart..]).map(|(a, b)| alike(a, b)).collect();
            pairs.iter().sum::<f32>() / pairs.len() as f32
        };
        // 33⅓ turns a minute are 1.8 s each. One turn is much like the next, not the same, and forty
        // turns on the marks are others.
        let next = average(1.8, 1);
        assert!((0.5..0.98).contains(&next), "{next}");
        assert!(average(1.5, 1) < 0.3, "{}", average(1.5, 1));
        assert!(average(1.8, 40) < 0.3, "{}", average(1.8, 40));
    }

    #[test]
    fn density_brings_more_ticks() {
        let ticks = |density: f32| {
            let mut record = Record::new(48_000.0);
            let s = RecordSettings { crackle: 1.0, density, ..RecordSettings::default() };
            let mut count = 0;
            for _ in 0..(48_000 * 20) {
                let before = record.next_tick;
                record.next(&s, &mut [0.0; 2]);
                count += usize::from(record.next_tick != before);
            }
            count as f32 / 20.0
        };
        // The dirt makes some turns dustier, so the rate is only near the knob's.
        for (density, rate) in [(0.5, 63.0), (1.0, 1_000.0)] {
            let heard = ticks(density);
            assert!((rate * 0.6..rate * 1.7).contains(&heard), "{density}: {heard} a second");
        }
    }

    #[test]
    fn it_sounds_as_loud_at_any_sample_rate() {
        let at_48k = rms_db(&play(&DUSTY, 48_000.0, 20.0));
        for sample_rate in [44_100.0, 96_000.0, 192_000.0] {
            let db = rms_db(&play(&DUSTY, sample_rate, 20.0));
            assert!((db - at_48k).abs() < 2.0, "{sample_rate}: {db} dB, not {at_48k} dB");
        }
    }

    #[test]
    fn a_reset_puts_the_needle_back_at_the_start() {
        let mut record = Record::new(48_000.0);
        let mut run = || {
            record.reset();
            (0..200_000)
                .map(|_| {
                    let mut out = [0.0; 2];
                    record.next(&DUSTY, &mut out);
                    out
                })
                .collect::<Vec<_>>()
        };
        let first = run();
        assert!(first == run());
    }
}
