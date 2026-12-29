//! One playing sound: a sample read at a pitch through a filter and an amp envelope, for the
//! plugins that play samples. Which voice plays a hit, and what is saved, stay in each plugin.
//!
//! Real-time safe: nothing here allocates or locks. A [`Voice`] holds its sample, and letting go
//! of it doesn't free memory as long as a [`samples::Table`] handed the sample over.

use samples::Sample;
use std::f32::consts::PI;
use std::sync::Arc;

/// How long a [killed](Voice::kill) voice takes to fade out, in ms, so it doesn't click.
pub const DECLICK_MS: f32 = 4.0;
/// How long the end of a trimmed sample fades over, in ms, so cutting it mid-waveform doesn't click.
pub const END_FADE_MS: f32 = 1.5;
/// How many samples pass between two updates of the pitch and the cutoff while an envelope moves
/// them.
const CONTROL_SAMPLES: u32 = 8;
/// The envelope counts as silent below this.
const SILENT: f32 = 1e-4;

/// Makes `assert_no_alloc` see allocations. In a plugin, nice-plug installs it.
#[cfg(test)]
#[global_allocator]
static ALLOCATOR: nice_assert_no_alloc::AllocDisabler = nice_assert_no_alloc::AllocDisabler;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    Off,
    LowPass,
    HighPass,
}

/// How a voice plays its sample. A voice reads the trim, the direction and the envelopes'
/// times when it starts, and the rest at each [`Voice::render`], so changing those moves a sounding voice.
/// The caller keeps every value finite and in its range.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// Transposition from the recorded pitch, in semitones, with the cents as a fraction.
    pub semitones: f32,
    /// How far above that pitch the sound starts, in semitones, or below it when negative.
    pub pitch_env_semitones: f32,
    /// How long the pitch takes to settle: to fall 60 dB, as the decay does.
    pub pitch_env_ms: f32,
    /// The voice's level as a linear gain, with the velocity already in it.
    pub gain: f32,
    /// From -1 (left) to 1 (right). A stereo sample is balanced rather than panned.
    pub pan: f32,
    pub filter: Filter,
    /// The filter's cutoff in Hz.
    pub cutoff_hz: f32,
    /// How far above the cutoff the filter starts, in octaves, or below it when negative.
    pub filter_env_octaves: f32,
    /// How long the cutoff takes to settle: to fall 60 dB, as the decay does.
    pub filter_env_ms: f32,
    /// From 0 (gentle, Q 0.5) to 1 (close to self-oscillation).
    pub resonance: f32,
    pub attack_ms: f32,
    /// How long the decay and the release take to fall 60 dB.
    pub decay_ms: f32,
    /// The envelope's sustain level, from 0 to 1. At 0 the voice ends after its decay.
    pub sustain: f32,
    pub release_ms: f32,
    /// Where playback starts and ends, as fractions of the sample's length.
    pub start: f32,
    pub end: f32,
    pub reverse: bool,
}

/// The whole sample as recorded, at full level, until it ends.
impl Default for Settings {
    fn default() -> Self {
        Self {
            semitones: 0.0,
            pitch_env_semitones: 0.0,
            pitch_env_ms: 60.0,
            gain: 1.0,
            pan: 0.0,
            filter: Filter::Off,
            cutoff_hz: 2_000.0,
            filter_env_octaves: 0.0,
            filter_env_ms: 200.0,
            resonance: 0.2,
            attack_ms: 0.0,
            decay_ms: 200.0,
            sustain: 1.0,
            release_ms: 60.0,
            start: 0.0,
            end: 1.0,
            reverse: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Attack,
    Decay,
    Sustain,
    Release,
    Done,
}

/// A linear attack, then exponential decay and release. The decay and release times are how
/// long they take to fall 60 dB.
#[derive(Clone, Copy, Debug)]
struct Envelope {
    stage: Stage,
    level: f32,
    attack_step: f32,
    decay_coef: f32,
    sustain: f32,
    release_coef: f32,
}

fn sixty_db_coef(ms: f32, sample_rate: f32) -> f32 {
    let samples = (ms * sample_rate / 1000.0).max(1.0);
    (0.001f32.ln() / samples).exp()
}

impl Envelope {
    fn new(settings: &Settings, sample_rate: f32) -> Self {
        let attack_samples = settings.attack_ms * sample_rate / 1000.0;
        let (stage, level, attack_step) =
            if attack_samples < 1.0 { (Stage::Decay, 1.0, 1.0) } else { (Stage::Attack, 0.0, 1.0 / attack_samples) };
        Self {
            stage,
            level,
            attack_step,
            decay_coef: sixty_db_coef(settings.decay_ms, sample_rate),
            sustain: settings.sustain,
            release_coef: sixty_db_coef(settings.release_ms, sample_rate),
        }
    }

    fn release(&mut self) {
        if self.stage != Stage::Done {
            self.stage = Stage::Release;
        }
    }

    #[inline]
    fn next(&mut self) -> f32 {
        match self.stage {
            Stage::Attack => {
                self.level += self.attack_step;
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = Stage::Decay;
                }
            }
            Stage::Decay => {
                self.level = self.sustain + (self.level - self.sustain) * self.decay_coef;
                if (self.level - self.sustain).abs() < SILENT {
                    self.level = self.sustain;
                    self.stage = if self.sustain < SILENT { Stage::Done } else { Stage::Sustain };
                }
            }
            Stage::Sustain => {}
            Stage::Release => {
                self.level *= self.release_coef;
                if self.level < SILENT {
                    self.level = 0.0;
                    self.stage = Stage::Done;
                }
            }
            Stage::Done => self.level = 0.0,
        }
        self.level
    }
}

/// What the pitch and the filter envelopes follow: full at the start of the sound, then an
/// exponential fall. It moves every [`CONTROL_SAMPLES`].
#[derive(Clone, Copy, Debug, Default)]
struct Fall {
    level: f32,
    coef: f32,
}

impl Fall {
    fn new(ms: f32, sample_rate: f32) -> Self {
        Self { level: 1.0, coef: sixty_db_coef(ms, sample_rate / CONTROL_SAMPLES as f32) }
    }

    /// Moves on, and returns whether that changed the level.
    fn next(&mut self) -> bool {
        let before = self.level;
        self.level *= self.coef;
        if self.level < SILENT {
            self.level = 0.0;
        }
        self.level != before
    }
}

/// A state-variable filter in the topology-preserving form: stable at any cutoff and smooth to
/// sweep.
#[derive(Clone, Copy, Debug, Default)]
struct StateVariable {
    g: f32,
    k: f32,
    a1: f32,
    a2: f32,
    a3: f32,
    state: [[f32; 2]; 2],
}

impl StateVariable {
    fn set(&mut self, cutoff: f32, resonance: f32, sample_rate: f32) {
        let cutoff = cutoff.clamp(10.0, sample_rate * 0.49);
        self.g = (PI * cutoff / sample_rate).tan();
        // Q from 0.5 to about 25.
        self.k = 2.0 - 1.92 * resonance.clamp(0.0, 1.0);
        self.a1 = 1.0 / (1.0 + self.g * (self.g + self.k));
        self.a2 = self.g * self.a1;
        self.a3 = self.g * self.a2;
    }

    /// The low-pass and high-pass outputs for channel `ch`.
    #[inline]
    fn process(&mut self, ch: usize, x: f32) -> (f32, f32) {
        let [ic1, ic2] = &mut self.state[ch];
        let v3 = x - *ic2;
        let v1 = self.a1 * *ic1 + self.a2 * v3;
        let v2 = *ic2 + self.a2 * *ic1 + self.a3 * v3;
        *ic1 = 2.0 * v1 - *ic1;
        *ic2 = 2.0 * v2 - *ic2;
        let low = v2;
        let high = x - self.k * v1 - v2;
        (low, high)
    }
}

/// 4-point Hermite interpolation of `data` at `pos`, clamped to its ends.
#[inline]
fn hermite(data: &[f32], pos: f64) -> f32 {
    let last = data.len() as isize - 1;
    let i = pos.floor() as isize;
    let t = (pos - i as f64) as f32;
    let at = |n: isize| data[n.clamp(0, last) as usize];
    let (xm1, x0, x1, x2) = (at(i - 1), at(i), at(i + 1), at(i + 2));
    let c1 = 0.5 * (x1 - xm1);
    let c2 = xm1 - 2.5 * x0 + 2.0 * x1 - 0.5 * x2;
    let c3 = 0.5 * (x2 - xm1) + 1.5 * (x0 - x1);
    ((c3 * t + c2) * t + c1) * t + x0
}

/// One sample playing. Make as many as may sound at once, and start them again as they fall silent.
#[derive(Default)]
pub struct Voice {
    active: bool,
    sample: Option<Arc<Sample>>,
    pos: f64,
    /// The first frame played and the frame after the last one.
    from: f64,
    to: f64,
    reverse: bool,
    /// Frames before the end over which a cut end fades out. 0 when the end is the sample's own.
    end_fade: f64,
    env: Option<Envelope>,
    pitch_env: Fall,
    filter_env: Fall,
    /// Samples until the pitch and filter envelopes move, counted across blocks.
    until_control: u32,
    filter: StateVariable,
    /// 1 while playing. Falls to 0 once the voice is killed.
    fade: f32,
    fade_step: f32,
    sample_rate: f32,
}

/// The values a voice reads each block.
#[derive(Clone, Copy)]
struct Block {
    step: f64,
    left: f32,
    right: f32,
    filter: Filter,
}

impl Voice {
    /// Starts `sample` at an output rate of `sample_rate` Hz, in place of whatever the voice was
    /// playing, which stops dead. Returns `false`, and changes nothing, when the trim leaves
    /// nothing to play.
    pub fn start(&mut self, sample: Arc<Sample>, settings: &Settings, sample_rate: f32) -> bool {
        let frames = sample.frames() as f64;
        let from = (settings.start as f64 * frames).round().clamp(0.0, frames);
        let to = (settings.end as f64 * frames).round().clamp(from, frames);
        if to - from < 1.0 {
            return false;
        }
        let cut = if settings.reverse { from > 0.0 } else { to < frames };
        let end_fade = if cut { (END_FADE_MS as f64 * sample.sample_rate as f64 / 1000.0).min((to - from) / 4.0) } else { 0.0 };
        *self = Voice {
            active: true,
            sample: Some(sample),
            pos: if settings.reverse { to - 1.0 } else { from },
            from,
            to,
            reverse: settings.reverse,
            end_fade,
            env: Some(Envelope::new(settings, sample_rate)),
            pitch_env: Fall::new(settings.pitch_env_ms, sample_rate),
            filter_env: Fall::new(settings.filter_env_ms, sample_rate),
            until_control: CONTROL_SAMPLES,
            filter: StateVariable::default(),
            fade: 1.0,
            fade_step: 0.0,
            sample_rate,
        };
        true
    }

    /// Whether it still makes sound, on its way out or not.
    pub fn active(&self) -> bool {
        self.active
    }

    /// Whether it is active and not on its way out.
    pub fn sounding(&self) -> bool {
        self.active && self.fade_step == 0.0
    }

    /// Fades the voice out over [`DECLICK_MS`]: a choke, a steal or a stop.
    pub fn kill(&mut self) {
        if self.active && self.fade_step == 0.0 {
            self.fade_step = 1.0 / (DECLICK_MS * self.sample_rate / 1000.0).max(1.0);
        }
    }

    /// How much of the fade-out is left, from 0 to 1.
    pub fn fade(&self) -> f32 {
        self.fade
    }

    /// Lets the envelope's release end the voice.
    pub fn release(&mut self) {
        if let Some(env) = &mut self.env {
            env.release();
        }
    }

    /// The play position as a fraction of the sample's length.
    pub fn position(&self) -> f32 {
        match &self.sample {
            Some(s) => (self.pos / s.frames() as f64) as f32,
            None => 0.0,
        }
    }

    /// Stops the voice at once, which clicks if it is sounding.
    pub fn stop(&mut self) {
        self.active = false;
        self.sample = None;
        self.env = None;
    }

    /// How many of the sample's frames one output sample moves by, with the pitch envelope.
    fn step(&self, settings: &Settings, sample: &Sample) -> f64 {
        let semitones = settings.semitones + settings.pitch_env_semitones * self.pitch_env.level;
        let direction = if self.reverse { -1.0 } else { 1.0 };
        2f64.powf(semitones as f64 / 12.0) * sample.sample_rate as f64 / self.sample_rate as f64 * direction
    }

    /// Sets the filter's cutoff, with the filter envelope, and its resonance.
    fn set_filter(&mut self, settings: &Settings) {
        let cutoff_hz = settings.cutoff_hz * (settings.filter_env_octaves * self.filter_env.level).exp2();
        self.filter.set(cutoff_hz, settings.resonance, self.sample_rate);
    }

    /// Adds the voice's next `left.len()` samples to `left` and `right`.
    pub fn render(&mut self, settings: &Settings, left: &mut [f32], right: &mut [f32]) {
        let Some(sample) = self.sample.clone() else {
            self.stop();
            return;
        };
        let Some(mut env) = self.env else {
            self.stop();
            return;
        };
        // Equal-power pan; for a stereo sample it's a balance that keeps the centre at unity.
        let angle = (settings.pan + 1.0) * PI / 4.0;
        let (pan_l, pan_r) = if sample.stereo {
            ((1.0 - settings.pan).min(1.0), (1.0 + settings.pan).min(1.0))
        } else {
            (angle.cos() * std::f32::consts::SQRT_2, angle.sin() * std::f32::consts::SQRT_2)
        };
        let mut block = Block {
            step: self.step(settings, &sample),
            left: settings.gain * pan_l,
            right: settings.gain * pan_r,
            filter: settings.filter,
        };
        if block.filter != Filter::Off {
            self.set_filter(settings);
        }

        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            if self.until_control == 0 {
                self.until_control = CONTROL_SAMPLES;
                if self.pitch_env.next() && settings.pitch_env_semitones != 0.0 {
                    block.step = self.step(settings, &sample);
                }
                if self.filter_env.next() && settings.filter_env_octaves != 0.0 && block.filter != Filter::Off {
                    self.set_filter(settings);
                }
            }
            self.until_control -= 1;
            let remaining = if self.reverse { self.pos - self.from + 1.0 } else { self.to - self.pos };
            if remaining <= 0.0 {
                self.stop();
                break;
            }
            let mut x_l = hermite(&sample.left, self.pos);
            let mut x_r = if sample.stereo { hermite(&sample.right, self.pos) } else { x_l };
            match block.filter {
                Filter::Off => {}
                Filter::LowPass => {
                    x_l = self.filter.process(0, x_l).0;
                    x_r = if sample.stereo { self.filter.process(1, x_r).0 } else { x_l };
                }
                Filter::HighPass => {
                    x_l = self.filter.process(0, x_l).1;
                    x_r = if sample.stereo { self.filter.process(1, x_r).1 } else { x_l };
                }
            }
            let mut amp = env.next() * self.fade;
            if remaining < self.end_fade {
                amp *= (remaining / self.end_fade) as f32;
            }
            *l += x_l * amp * block.left;
            *r += x_r * amp * block.right;

            self.pos += block.step;
            if self.fade_step > 0.0 {
                self.fade -= self.fade_step;
                if self.fade <= 0.0 {
                    self.fade = 0.0;
                    self.stop();
                    break;
                }
            }
            if env.stage == Stage::Done {
                self.stop();
                break;
            }
        }
        self.env = Some(env);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nice_assert_no_alloc::assert_no_alloc;

    const RATE: f32 = 48_000.0;

    fn sine(hz: f32, rate: f32, frames: usize) -> Arc<Sample> {
        let left = (0..frames).map(|n| (2.0 * PI * hz * n as f32 / rate).sin()).collect();
        Arc::new(Sample::from_frames("sine", rate, left, None))
    }

    fn constant(frames: usize) -> Arc<Sample> {
        Arc::new(Sample::from_frames("dc", RATE, vec![1.0; frames], None))
    }

    /// The left channel of `len` samples, rendered in blocks of `block`.
    fn render(voice: &mut Voice, settings: &Settings, len: usize, block: usize) -> Vec<f32> {
        let (mut left, mut right) = (vec![0.0; len], vec![0.0; len]);
        for (l, r) in left.chunks_mut(block).zip(right.chunks_mut(block)) {
            voice.render(settings, l, r);
        }
        left
    }

    #[test]
    fn envelope_attacks_decays_sustains_and_releases() {
        let v = Settings { attack_ms: 1.0, decay_ms: 10.0, sustain: 0.5, release_ms: 10.0, ..Settings::default() };
        let mut env = Envelope::new(&v, 1000.0 * 100.0);
        // 1 ms at 100 kHz is 100 samples of linear attack.
        for _ in 0..50 {
            env.next();
        }
        assert!((env.level - 0.5).abs() < 0.02);
        for _ in 0..51 {
            env.next();
        }
        assert_eq!(env.stage, Stage::Decay);
        for _ in 0..2000 {
            env.next();
        }
        assert_eq!(env.stage, Stage::Sustain);
        assert_eq!(env.level, 0.5);
        env.release();
        // 10 ms to fall 60 dB: after 1000 samples it's at -60 dB of 0.5.
        for _ in 0..1000 {
            env.next();
        }
        assert!(env.level < 0.5 * 0.0011);
        for _ in 0..600 {
            env.next();
        }
        assert_eq!(env.stage, Stage::Done);
    }

    #[test]
    fn zero_sustain_ends_after_the_decay() {
        let v = Settings { attack_ms: 0.0, decay_ms: 5.0, sustain: 0.0, ..Settings::default() };
        let mut env = Envelope::new(&v, 48_000.0);
        assert!(env.next() > 0.9);
        for _ in 0..48_000 {
            env.next();
        }
        assert_eq!(env.stage, Stage::Done);
    }

    #[test]
    fn hermite_is_exact_on_whole_frames() {
        let data = [0.0, 1.0, -0.5, 0.25, 0.75];
        for (i, x) in data.iter().enumerate() {
            assert_eq!(hermite(&data, i as f64), *x);
        }
        let mid = hermite(&data, 1.5);
        assert!(mid < 1.0 && mid > -0.5);
    }

    #[test]
    fn low_pass_passes_dc_and_high_pass_blocks_it() {
        let mut f = StateVariable::default();
        f.set(1000.0, 0.2, 48_000.0);
        let (mut low, mut high) = (0.0, 0.0);
        for _ in 0..10_000 {
            (low, high) = f.process(0, 1.0);
        }
        assert!((low - 1.0).abs() < 1e-3);
        assert!(high.abs() < 1e-3);
    }

    #[test]
    fn the_pitch_follows_the_semitones_and_the_files_sample_rate() {
        for (file_rate, semitones) in [(48_000.0, 0.0), (44_100.0, 7.0), (44_100.0, -12.0), (96_000.0, 0.5)] {
            let settings = Settings { semitones, ..Settings::default() };
            let mut voice = Voice::default();
            assert!(voice.start(sine(440.0, file_rate, 200_000), &settings, RATE));
            let out = render(&mut voice, &settings, 48_000, 64);
            // Rising zero crossings, placed between samples by a straight line.
            let crossings: Vec<f64> = (1..out.len())
                .filter(|&n| out[n - 1] < 0.0 && out[n] >= 0.0)
                .map(|n| n as f64 - out[n] as f64 / (out[n] - out[n - 1]) as f64)
                .collect();
            let period = (crossings.last().unwrap() - crossings[0]) / (crossings.len() - 1) as f64;
            let expected = 440.0 * 2f64.powf(semitones as f64 / 12.0);
            let cents = 1200.0 * (RATE as f64 / period / expected).log2();
            assert!(cents.abs() < 0.5, "{cents} cents off at {file_rate} Hz, {semitones} semitones");
        }
    }

    #[test]
    fn the_pitch_envelope_starts_away_from_the_pitch_and_settles_on_it() {
        for semitones in [24.0, -12.0] {
            let settings = Settings { pitch_env_semitones: semitones, pitch_env_ms: 100.0, ..Settings::default() };
            let mut voice = Voice::default();
            voice.start(constant(100_000), &settings, RATE);
            let mut moved = |len: usize| {
                let before = voice.pos;
                render(&mut voice, &settings, len, 64);
                (voice.pos - before) / len as f64
            };
            let start = moved(CONTROL_SAMPLES as usize);
            assert!((start - 2f64.powf(semitones as f64 / 12.0)).abs() < 1e-6, "{start} at the start");
            // At 50 ms it's 30 dB down, and past 60 dB down it's gone.
            moved(2_400 - CONTROL_SAMPLES as usize);
            let half = 12.0 * moved(8).log2() / semitones as f64;
            assert!((half - 0.0316).abs() < 0.002, "{half} of the way at half the time");
            moved(10_000);
            assert_eq!(moved(64), 1.0);
        }
    }

    #[test]
    fn the_filter_envelope_opens_the_filter_then_lets_it_settle() {
        // The level of a 2 kHz tone through a 200 Hz low-pass.
        let level = |filter_env_octaves, from: usize| {
            let settings =
                Settings { filter: Filter::LowPass, cutoff_hz: 200.0, filter_env_octaves, filter_env_ms: 200.0, ..Settings::default() };
            let mut voice = Voice::default();
            voice.start(sine(2_000.0, RATE, 48_000), &settings, RATE);
            let out = render(&mut voice, &settings, 24_000, 64);
            20.0 * out[from..from + 480].iter().map(|x| x.abs()).fold(1e-9, f32::max).log10()
        };
        assert!(level(5.0, 0) > level(0.0, 0) + 20.0, "{} dB open, {} dB closed", level(5.0, 0), level(0.0, 0));
        assert!((level(5.0, 23_000) - level(0.0, 23_000)).abs() < 0.1);
    }

    #[test]
    fn the_block_size_never_changes_the_sound() {
        let settings = Settings {
            semitones: 3.3,
            pitch_env_semitones: 12.0,
            filter: Filter::LowPass,
            filter_env_octaves: 3.0,
            attack_ms: 3.0,
            end: 0.4,
            ..Settings::default()
        };
        let play = |block| {
            let mut voice = Voice::default();
            voice.start(sine(200.0, 44_100.0, 20_000), &settings, RATE);
            render(&mut voice, &settings, 9_000, block)
        };
        let whole = play(9_000);
        for block in [1, 37, 512] {
            assert_eq!(play(block), whole, "blocks of {block}");
        }
    }

    #[test]
    fn a_killed_voice_fades_out_without_a_click() {
        let settings = Settings::default();
        let mut voice = Voice::default();
        voice.start(constant(48_000), &settings, RATE);
        render(&mut voice, &settings, 100, 100);
        voice.kill();
        assert!(voice.active() && !voice.sounding());
        let out = render(&mut voice, &settings, 400, 100);
        let fade = (DECLICK_MS * RATE / 1000.0) as usize;
        assert!(out.windows(2).all(|w| (w[1] - w[0]).abs() <= 1.01 / fade as f32));
        assert!(out[fade + 1..].iter().all(|x| *x == 0.0));
        assert!(!voice.active());
    }

    #[test]
    fn an_empty_trim_doesnt_start_and_leaves_the_voice_alone() {
        let mut voice = Voice::default();
        assert!(voice.start(constant(1000), &Settings::default(), RATE));
        assert!(!voice.start(constant(1000), &Settings { start: 0.5, end: 0.5, ..Settings::default() }, RATE));
        assert!(voice.sounding());
    }

    #[test]
    fn extreme_settings_stay_finite() {
        for filter in [Filter::Off, Filter::LowPass, Filter::HighPass] {
            for (semitones, cutoff_hz, envelope) in [(-72.0, 20.0, -1.0), (72.0, 20_000.0, 1.0)] {
                for reverse in [false, true] {
                    let settings = Settings {
                        semitones,
                        pitch_env_semitones: 48.0 * envelope,
                        pitch_env_ms: 1.0,
                        cutoff_hz,
                        filter_env_octaves: 8.0 * envelope,
                        filter_env_ms: 1.0,
                        filter,
                        reverse,
                        resonance: 1.0,
                        gain: 4.0,
                        pan: 1.0,
                        attack_ms: 0.0,
                        decay_ms: 1.0,
                        release_ms: 1.0,
                        start: 0.001,
                        end: 0.999,
                        ..Settings::default()
                    };
                    let mut voice = Voice::default();
                    voice.start(sine(15_000.0, 192_000.0, 5_000), &settings, 44_100.0);
                    assert!(render(&mut voice, &settings, 20_000, 128).iter().all(|x| x.is_finite()));
                }
            }
        }
    }

    #[test]
    fn processing_never_allocates() {
        let sample = sine(440.0, 44_100.0, 4_000);
        let settings = Settings { filter: Filter::HighPass, filter_env_octaves: 2.0, pitch_env_semitones: 24.0, ..Settings::default() };
        let mut voice = Voice::default();
        let (mut left, mut right) = ([0.0; 128], [0.0; 128]);
        assert_no_alloc(|| {
            for _ in 0..4 {
                voice.start(sample.clone(), &settings, RATE);
                voice.render(&settings, &mut left, &mut right);
                voice.release();
                voice.render(&settings, &mut left, &mut right);
                voice.kill();
                voice.render(&settings, &mut left, &mut right);
            }
            voice.stop();
        });
    }
}
