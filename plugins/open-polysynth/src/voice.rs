//! One voice: an oscillator, an ADSR and a resonant low-pass filter (ADR 0001).
//! Nothing here allocates, so it can run on the audio thread.

use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Waveform {
    Sine,
    Saw,
    Square,
}

impl Waveform {
    /// The waveform for a parameter's index, 0 to 2.
    pub fn from_index(index: i32) -> Self {
        match index {
            1 => Waveform::Saw,
            2 => Waveform::Square,
            _ => Waveform::Sine,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Idle,
    Attack,
    Decay,
    Sustain,
    Release,
}

/// The sound settings a voice reads for each block.
#[derive(Clone, Copy, Debug)]
pub struct VoiceSettings {
    pub waveform: Waveform,
    /// Seconds for the envelope's segments.
    pub attack: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
    /// Filter cutoff in Hz and resonance from 0 to 1.
    pub cutoff: f32,
    pub resonance: f32,
}

/// The envelope never ends a note with a click: a release always takes at least this long.
pub const MIN_RELEASE: f32 = 0.005;

#[derive(Clone, Copy, Debug)]
pub struct Voice {
    pub note: u8,
    pub stage: Stage,
    /// Where the envelope is, from 0 to 1.
    pub level: f32,
    /// Level when the release started, so a release from the attack fades from there.
    release_from: f32,
    velocity: f32,
    phase: f32,
    increment: f32,
    /// Counts up for each note played, so the oldest voice is the one stolen.
    pub age: u64,
    // The state-variable filter's integrators (zero-delay form).
    ic1: f32,
    ic2: f32,
}

impl Voice {
    pub const fn new() -> Self {
        Self {
            note: 0,
            stage: Stage::Idle,
            level: 0.0,
            release_from: 0.0,
            velocity: 0.0,
            phase: 0.0,
            increment: 0.0,
            age: 0,
            ic1: 0.0,
            ic2: 0.0,
        }
    }

    pub fn is_active(&self) -> bool {
        self.stage != Stage::Idle
    }

    pub fn is_releasing(&self) -> bool {
        self.stage == Stage::Release
    }

    /// Starts a note. The filter state carries over, so a stolen voice doesn't click.
    pub fn start(&mut self, note: u8, velocity: f32, sample_rate: f32, age: u64) {
        self.note = note;
        self.velocity = velocity;
        self.increment = midi_to_hz(note) / sample_rate;
        self.stage = Stage::Attack;
        self.age = age;
    }

    pub fn release(&mut self) {
        if self.is_active() && self.stage != Stage::Release {
            self.release_from = self.level;
            self.stage = Stage::Release;
        }
    }

    /// Renders one sample of this voice, before the output level.
    pub fn next_sample(&mut self, settings: &VoiceSettings, sample_rate: f32) -> f32 {
        if !self.is_active() {
            return 0.0;
        }
        self.advance_envelope(settings, sample_rate);
        if self.stage == Stage::Idle {
            return 0.0;
        }
        let raw = self.oscillate(settings.waveform);
        let filtered = self.filter(raw, settings, sample_rate);
        filtered * self.level * self.velocity
    }

    fn advance_envelope(&mut self, s: &VoiceSettings, sample_rate: f32) {
        let step = |seconds: f32| 1.0 / (seconds.max(MIN_RELEASE) * sample_rate);
        match self.stage {
            Stage::Idle | Stage::Sustain => {}
            Stage::Attack => {
                self.level += step(s.attack);
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = Stage::Decay;
                }
            }
            Stage::Decay => {
                self.level -= (1.0 - s.sustain) * step(s.decay);
                if self.level <= s.sustain {
                    self.level = s.sustain;
                    self.stage = Stage::Sustain;
                }
            }
            Stage::Release => {
                self.level -= self.release_from * step(s.release);
                if self.level <= 0.0 {
                    self.level = 0.0;
                    self.stage = Stage::Idle;
                }
            }
        }
    }

    fn oscillate(&mut self, waveform: Waveform) -> f32 {
        let t = self.phase;
        let dt = self.increment;
        let out = match waveform {
            Waveform::Sine => (t * TAU).sin(),
            Waveform::Saw => 2.0 * t - 1.0 - poly_blep(t, dt),
            Waveform::Square => {
                let naive = if t < 0.5 { 1.0 } else { -1.0 };
                naive + poly_blep(t, dt) - poly_blep((t + 0.5) % 1.0, dt)
            }
        };
        self.phase = (self.phase + dt) % 1.0;
        out
    }

    /// A zero-delay state-variable low-pass (Zavalishin's TPT form), stable at any cutoff.
    fn filter(&mut self, input: f32, s: &VoiceSettings, sample_rate: f32) -> f32 {
        let nyquist_limit = 0.45 * sample_rate;
        let cutoff = s.cutoff.clamp(20.0, nyquist_limit);
        let g = (std::f32::consts::PI * cutoff / sample_rate).tan();
        let k = 2.0 - 2.0 * s.resonance.clamp(0.0, 0.98);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let v3 = input - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + g * v1;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        v2
    }
}

impl Default for Voice {
    fn default() -> Self {
        Self::new()
    }
}

/// Equal temperament with A4 (note 69) at 440 Hz.
pub fn midi_to_hz(note: u8) -> f32 {
    440.0 * 2f32.powf((note as f32 - 69.0) / 12.0)
}

/// The PolyBLEP correction that softens a waveform's edges to cut aliasing.
fn poly_blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt;
        2.0 * x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + 2.0 * x + 1.0
    } else {
        0.0
    }
}
