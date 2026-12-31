//! The engine: the take in, the take and up to four copies of it out. It's free of the plugin
//! framework, and nothing here allocates after construction.
//!
//! The dry sound is multiplied by its level and nothing else, so it has no latency and passes bit
//! for bit at 0 dB. The copies are made from the take in mono, through the low and the high cut, and
//! each has a [`Voice`] and a place in the stereo field.

use crate::line::Line;
use crate::voice::{Pace, Voice, CONTROL_SAMPLES, FADE_MS, HARD_MS};
use pedal_blocks::{db_to_gain, Coeffs, Svf2};
use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_4};

pub const VOICES: usize = 4;
pub const MAX_DELAY_MS: f32 = 100.0;
/// A voice may slip this far towards the input before it jumps back, with room for the jump.
pub const MIN_DELAY_MS: f32 = 10.0;
pub const MAX_DETUNE_CENTS: f32 = 100.0;
pub const MAX_TIMING_DRIFT_MS: f32 = 20.0;
pub const MAX_PITCH_DRIFT_CENTS: f32 = 30.0;
/// At this level or below, the dry sound is off.
pub const DRY_OFF_DB: f32 = -40.0;

/// How long a level or a place takes to follow its knob, as a time constant.
const GLIDE_S: f32 = 0.01;
/// How long the cuts take to follow their knobs, and how close is there, as a ratio.
const CUT_GLIDE_S: f32 = 0.02;
const CUT_THERE: f32 = 1.001;
/// How far the host's position may be from ours before it's a jump.
const SAME_PLACE_S: f64 = 0.005;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VoiceSettings {
    pub on: bool,
    pub delay_ms: f32,
    pub detune_cents: f32,
    pub level_db: f32,
    /// From -1, hard left, to 1, hard right.
    pub pan: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub voices: [VoiceSettings; VOICES],
    pub timing_drift_ms: f32,
    pub pitch_drift_cents: f32,
    pub low_cut_hz: f32,
    pub high_cut_hz: f32,
    pub dry_db: f32,
    /// The level of all the voices together.
    pub voices_db: f32,
}

impl Default for Settings {
    fn default() -> Self {
        let voice = |on, delay_ms, detune_cents, level_db, pan| VoiceSettings { on, delay_ms, detune_cents, level_db, pan };
        Self {
            voices: [
                voice(true, 17.0, -9.0, -5.0, -0.8),
                voice(true, 26.0, 7.0, -5.0, 0.8),
                voice(false, 37.0, 12.0, -8.0, -0.4),
                voice(false, 49.0, -14.0, -8.0, 0.4),
            ],
            timing_drift_ms: 3.0,
            pitch_drift_cents: 5.0,
            low_cut_hz: 120.0,
            high_cut_hz: 12_000.0,
            dry_db: 0.0,
            voices_db: 0.0,
        }
    }
}

impl Settings {
    /// The low and the high cut.
    pub fn cut_hz(&self) -> [f32; 2] {
        [self.low_cut_hz, self.high_cut_hz]
    }
}

/// The response of the two cuts the voices share, 12 dB an octave each, for the window. The sound goes
/// through state-variable filters, which have the same response and don't click while they move.
pub fn cuts(sample_rate: f32, [low_hz, high_hz]: [f32; 2]) -> [Coeffs; 2] {
    [Coeffs::highpass(sample_rate, low_hz, FRAC_1_SQRT_2), Coeffs::lowpass(sample_rate, high_hz, FRAC_1_SQRT_2)]
}

/// A voice's gain on the left and on the right: the same power wherever it is.
pub fn place(level_db: f32, pan: f32) -> [f32; 2] {
    let angle = (pan.clamp(-1.0, 1.0) + 1.0) * FRAC_PI_4;
    [angle.cos(), angle.sin()].map(|side| db_to_gain(level_db) * side)
}

/// What a voice is doing, for the window.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Playing {
    pub delay_ms: f32,
    pub cents: f32,
}

/// A gain on its way to where its knob is.
#[derive(Debug, Clone, Copy, Default)]
struct Glide {
    now: f32,
    to: f32,
}

impl Glide {
    fn next(&mut self, step: f32) -> f32 {
        self.now += (self.to - self.now) * step;
        if (self.to - self.now).abs() < 1e-5 {
            self.now = self.to;
        }
        self.now
    }

    fn off(&self) -> bool {
        self.now == 0.0 && self.to == 0.0
    }
}

pub struct Doubler {
    sample_rate: f32,
    settings: Settings,
    line: Line,
    cuts: [Svf2; 2],
    /// Where the low and the high cut are now, in Hz.
    cut_hz: [f32; 2],
    cut_glide: f32,
    voices: [Voice; VOICES],
    gains: [[Glide; 2]; VOICES],
    dry: Glide,
    glide: f32,
    /// Where in the song the next sample is.
    clock: i64,
    /// Whether the voices have to be steered before the next sample.
    steer: bool,
}

impl Doubler {
    pub fn new(sample_rate: f32) -> Self {
        // The furthest a voice reads, the two places it compares, and a little more.
        let longest_ms = (MAX_DELAY_MS + MAX_TIMING_DRIFT_MS) as f64 + 2.0 * HARD_MS + 2.0 * FADE_MS;
        let settings = Settings::default();
        let mut doubler = Self {
            sample_rate,
            settings,
            line: Line::new((longest_ms / 1000.0 * sample_rate as f64) as usize),
            cuts: Default::default(),
            cut_hz: [0.0; 2],
            cut_glide: pedal_blocks::one_pole(sample_rate / CONTROL_SAMPLES as f32, CUT_GLIDE_S),
            voices: std::array::from_fn(|i| Voice::new(i, sample_rate)),
            gains: Default::default(),
            dry: Glide::default(),
            glide: pedal_blocks::one_pole(sample_rate, GLIDE_S),
            clock: 0,
            steer: true,
        };
        doubler.reset();
        doubler
    }

    /// Forgets the sound and starts again at the current settings.
    pub fn reset(&mut self) {
        self.line.reset();
        self.cut_hz = self.settings.cut_hz();
        self.cuts.iter_mut().for_each(Svf2::reset);
        self.clock = 0;
        self.aim();
        for glide in self.gains.iter_mut().flatten().chain([&mut self.dry]) {
            glide.now = glide.to;
        }
        self.steer_voices();
        self.voices.iter_mut().for_each(Voice::settle);
    }

    pub fn set(&mut self, settings: &Settings) {
        if self.settings != *settings {
            self.settings = *settings;
            self.aim();
            self.steer = true;
        }
    }

    /// Says where in the song the next sample is, while it plays. When it isn't where the last one
    /// left off, every voice goes back to its delay, so the song sounds the same each time it's
    /// played from there.
    pub fn locate(&mut self, position: i64) {
        if (position - self.clock).unsigned_abs() as f64 > SAME_PLACE_S * self.sample_rate as f64 {
            self.clock = position;
            self.steer_voices();
            for voice in &mut self.voices {
                voice.come_home(&self.line);
            }
        }
    }

    /// Points the levels at their settings.
    fn aim(&mut self) {
        let settings = &self.settings;
        self.dry.to = if settings.dry_db <= DRY_OFF_DB { 0.0 } else { db_to_gain(settings.dry_db) };
        for (gains, voice) in self.gains.iter_mut().zip(&settings.voices) {
            let sides = if voice.on { place(voice.level_db + settings.voices_db, voice.pan) } else { [0.0; 2] };
            gains.iter_mut().zip(sides).for_each(|(gain, to)| gain.to = to);
        }
    }

    /// Moves the cuts towards their knobs.
    fn glide_cuts(&mut self) {
        let to = self.settings.cut_hz();
        if self.cut_hz == to {
            return;
        }
        for (now, to) in self.cut_hz.iter_mut().zip(to) {
            *now *= (to / *now).powf(self.cut_glide);
            if (to / *now).max(*now / to) < CUT_THERE {
                *now = to;
            }
        }
    }

    fn steer_voices(&mut self) {
        self.steer = false;
        for (voice, settings) in self.voices.iter_mut().zip(&self.settings.voices) {
            let pace = Pace {
                delay_ms: settings.delay_ms as f64,
                detune_cents: settings.detune_cents as f64,
                timing_drift_ms: self.settings.timing_drift_ms as f64,
                pitch_drift_cents: self.settings.pitch_drift_cents as f64,
            };
            voice.steer(&pace, self.clock);
        }
    }

    /// How long the voices go on after the input stops, in samples.
    pub fn tail(&self) -> u32 {
        let longest = (MAX_DELAY_MS + MAX_TIMING_DRIFT_MS) as f64 + HARD_MS + FADE_MS;
        (longest / 1000.0 * self.sample_rate as f64) as u32
    }

    /// What each voice is doing now.
    pub fn playing(&self) -> [Playing; VOICES] {
        std::array::from_fn(|i| {
            let (delay_ms, cents) = self.voices[i].now();
            Playing { delay_ms: delay_ms as f32, cents: cents as f32 }
        })
    }

    /// Takes the left and right input, the same twice for a mono track, and returns the left and
    /// right output. A mono output is the mean of the two.
    pub fn process(&mut self, input: [f32; 2]) -> [f32; 2] {
        let tick = self.clock.rem_euclid(CONTROL_SAMPLES) == 0;
        if tick {
            self.glide_cuts();
        }
        let take = 0.5 * (input[0] + input[1]);
        let ([low_cut, high_cut], [low_hz, high_hz]) = (&mut self.cuts, self.cut_hz);
        let (low, band) = low_cut.tick(take, self.sample_rate, low_hz, FRAC_1_SQRT_2);
        let (kept, _) = high_cut.tick(take - low - band, self.sample_rate, high_hz, FRAC_1_SQRT_2);
        self.line.push(kept);
        if self.steer || tick {
            self.steer_voices();
        }

        let dry = self.dry.next(self.glide);
        let mut out = input.map(|x| x * dry);
        for (voice, gains) in self.voices.iter_mut().zip(&mut self.gains) {
            if gains.iter().all(Glide::off) {
                // It starts from its delay when it's turned on.
                voice.settle();
                continue;
            }
            let x = voice.process(&self.line, self.clock);
            for (out, gain) in out.iter_mut().zip(gains) {
                *out += x * gain.next(self.glide);
            }
        }
        self.clock += 1;
        out
    }
}
