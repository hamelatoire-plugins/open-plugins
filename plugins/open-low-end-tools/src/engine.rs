//! The four tools in the order they run (ADR 0001): the rumble filter, the sub, the harmonics for
//! small speakers and the mono low end. Nothing here allocates, and nothing adds latency.
//!
//! A tool that's off isn't run, and one that's switched fades over 10 ms. With all four off, the
//! output is the input bit for bit.

use crate::rumble::RumbleFilter;
use crate::voice::NoteVoice;
use crossover::TwoWay;
use pedal_blocks::{db_to_gain, flush, one_pole, Fade};

/// Samples between two flushes of the crossover's denormals.
const FLUSH_SAMPLES: u32 = 64;
/// How long the mono low end's loss takes to settle, in seconds.
const LOSS_S: f32 = 0.2;
/// The bottom of the scale for the loss, in dB.
pub const LOSS_FLOOR_DB: f32 = -60.0;

/// What the four tools are set to. Frequencies in Hz.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub rumble: bool,
    pub rumble_hz: f32,
    /// 24 dB per octave rather than 12.
    pub rumble_steep: bool,
    pub sub: bool,
    /// The sub's level beside the note's.
    pub sub_db: f32,
    pub harmonics: bool,
    /// The harmonics' level: at 0 dB, the first of them is 6 dB below the note.
    pub harmonics_db: f32,
    pub mono: bool,
    pub mono_hz: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            rumble: false,
            rumble_hz: 20.0,
            rumble_steep: false,
            sub: false,
            sub_db: -6.0,
            harmonics: false,
            harmonics_db: 0.0,
            mono: false,
            mono_hz: 120.0,
        }
    }
}

/// The tools for one or two channels.
pub struct Engine {
    sample_rate: f32,
    rumble_fade: Fade,
    steep_fade: Fade,
    sub_fade: Fade,
    harmonics_fade: Fade,
    mono_fade: Fade,
    rumble: RumbleFilter,
    voice: NoteVoice,
    split: TwoWay<2>,
    until_flush: u32,
    /// The power of the low end before the mono sum, and after it.
    loss_smoothing: f32,
    power_in: f32,
    power_out: f32,
}

impl Engine {
    /// A silent engine whose switches are already where `s` has them.
    pub fn new(sample_rate: f32, s: &Settings) -> Self {
        Self {
            sample_rate,
            rumble_fade: Fade::new(s.rumble, sample_rate),
            steep_fade: Fade::new(s.rumble_steep, sample_rate),
            sub_fade: Fade::new(s.sub, sample_rate),
            harmonics_fade: Fade::new(s.harmonics, sample_rate),
            mono_fade: Fade::new(s.mono, sample_rate),
            rumble: RumbleFilter::new(sample_rate, s.rumble_hz),
            voice: NoteVoice::new(sample_rate),
            split: TwoWay::new(sample_rate, s.mono_hz),
            until_flush: 0,
            loss_smoothing: one_pole(sample_rate, LOSS_S),
            power_in: 0.0,
            power_out: 0.0,
        }
    }

    /// Clears everything, with the switches where `s` has them.
    pub fn reset(&mut self, s: &Settings) {
        *self = Self::new(self.sample_rate, s);
    }

    /// The note in Hz and its peak level in dB, or `None` in a rest or with no tool that needs it.
    pub fn note(&self) -> Option<(f32, f32)> {
        let listening = !(self.sub_fade.off() && self.harmonics_fade.off());
        let (period, level) = (self.voice.period(), self.voice.level());
        (listening && period > 0.0 && level > 1e-4).then(|| (self.sample_rate / period, 20.0 * level.log10()))
    }

    /// How much of the low end the mono sum cancels, in dB: 0 for channels in phase, -3 for
    /// unrelated ones, down to [`LOSS_FLOOR_DB`]. 0 while there's nothing to measure.
    pub fn mono_loss_db(&self) -> f32 {
        if self.mono_fade.off() || self.power_in < 1e-10 {
            return 0.0;
        }
        (10.0 * (self.power_out / self.power_in).max(1e-9).log10()).max(LOSS_FLOOR_DB)
    }

    /// Runs the tools on one frame of one or two channels, in place.
    #[inline]
    pub fn process(&mut self, s: &Settings, frame: &mut [f32]) {
        // Non-finite input is silence.
        for x in frame.iter_mut() {
            if !x.is_finite() {
                *x = 0.0;
            }
        }
        // A tool starts from silence, not from what it heard before it was switched off.
        if s.rumble && self.rumble_fade.off() {
            self.rumble.reset();
        }
        if (s.sub || s.harmonics) && self.sub_fade.off() && self.harmonics_fade.off() {
            self.voice.reset();
        }
        if s.mono && self.mono_fade.off() {
            self.split.reset();
            (self.power_in, self.power_out) = (0.0, 0.0);
        }
        self.rumble_fade.set(s.rumble);
        self.steep_fade.set(s.rumble_steep);
        self.sub_fade.set(s.sub);
        self.harmonics_fade.set(s.harmonics);
        self.mono_fade.set(s.mono);

        let steep = self.steep_fade.next();
        let mut touched = false;
        if !self.rumble_fade.off() {
            touched = true;
            self.rumble.set_hz(s.rumble_hz);
            let fade = self.rumble_fade.next();
            for (c, x) in frame.iter_mut().enumerate().take(2) {
                *x += fade * (self.rumble.process(c, *x, steep) - *x);
            }
        }
        if !(self.sub_fade.off() && self.harmonics_fade.off()) {
            touched = true;
            let mid = match *frame {
                [l, r, ..] => 0.5 * (l + r),
                [x] => x,
                [] => 0.0,
            };
            let added = self.voice.process(mid);
            let sub = self.sub_fade.next() * db_to_gain(s.sub_db) * added.sub;
            let harmonics = self.harmonics_fade.next() * db_to_gain(s.harmonics_db) * added.harmonics;
            for x in frame.iter_mut() {
                *x += sub + harmonics;
            }
        }
        // One channel is mono already.
        if let ([l, r, ..], false) = (&mut *frame, self.mono_fade.off()) {
            touched = true;
            self.split.set_freq(s.mono_hz);
            let fade = self.mono_fade.next();
            let [low_l, high_l] = self.split.split(0, *l);
            let [low_r, high_r] = self.split.split(1, *r);
            let low = 0.5 * (low_l + low_r);
            *l += fade * (low + high_l - *l);
            *r += fade * (low + high_r - *r);
            self.power_in += self.loss_smoothing * (0.5 * (low_l * low_l + low_r * low_r) - self.power_in);
            self.power_out += self.loss_smoothing * (low * low - self.power_out);
            if self.until_flush == 0 {
                self.until_flush = FLUSH_SAMPLES;
                self.split.flush();
                (self.power_in, self.power_out) = (flush(self.power_in), flush(self.power_out));
            }
            self.until_flush -= 1;
        }
        if touched {
            for x in frame.iter_mut() {
                *x = flush(*x);
            }
        }
    }
}
