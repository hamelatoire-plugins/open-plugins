//! The four tools in the order they run (ADR 0001): the rumble filter, the sub, the harmonics for
//! small speakers and the mono low end. The harmonics come from one tracked note, or from the whole
//! low end (ADR 0003). Nothing here allocates, and nothing adds latency.
//!
//! A tool that's off isn't run, and one that's switched fades over 10 ms. With all four off, the
//! output is the input bit for bit.

use crate::rumble::RumbleFilter;
use crate::voice::NoteVoice;
use crate::whole::{WholeLowEnd, WholeSettings};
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
    /// The harmonics come from the whole low end, not from one tracked note.
    pub from_whole: bool,
    /// What only the harmonics from the whole low end use.
    pub whole: WholeSettings,
    pub mono: bool,
    pub mono_hz: f32,
}

impl Settings {
    /// Harmonics of the tracked note.
    fn note_harmonics(&self) -> bool {
        self.harmonics && !self.from_whole
    }

    /// Harmonics of the whole low end.
    pub fn whole_harmonics(&self) -> bool {
        self.harmonics && self.from_whole
    }

    fn final_cut(&self) -> bool {
        self.whole_harmonics() && self.whole.final_cut()
    }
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
            from_whole: false,
            whole: WholeSettings::default(),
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
    whole_fade: Fade,
    final_cut_fade: Fade,
    mono_fade: Fade,
    rumble: RumbleFilter,
    voice: NoteVoice,
    whole: WholeLowEnd,
    final_cut: RumbleFilter,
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
            harmonics_fade: Fade::new(s.note_harmonics(), sample_rate),
            whole_fade: Fade::new(s.whole_harmonics(), sample_rate),
            final_cut_fade: Fade::new(s.final_cut(), sample_rate),
            mono_fade: Fade::new(s.mono, sample_rate),
            rumble: RumbleFilter::new(sample_rate, s.rumble_hz),
            voice: NoteVoice::new(sample_rate),
            whole: WholeLowEnd::new(sample_rate, &s.whole),
            final_cut: RumbleFilter::new(sample_rate, s.whole.final_cut_hz),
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

    /// The harmonics from the whole low end, for the window, or `None` while they're off.
    pub fn whole(&self) -> Option<&WholeLowEnd> {
        (!self.whole_fade.off()).then_some(&self.whole)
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
        if (s.sub || s.note_harmonics()) && self.sub_fade.off() && self.harmonics_fade.off() {
            self.voice.reset();
        }
        if s.whole_harmonics() && self.whole_fade.off() {
            self.whole.reset(&s.whole);
        }
        if s.final_cut() && self.final_cut_fade.off() {
            self.final_cut.reset();
        }
        if s.mono && self.mono_fade.off() {
            self.split.reset();
            (self.power_in, self.power_out) = (0.0, 0.0);
        }
        self.rumble_fade.set(s.rumble);
        self.steep_fade.set(s.rumble_steep);
        self.sub_fade.set(s.sub);
        self.harmonics_fade.set(s.note_harmonics());
        self.whole_fade.set(s.whole_harmonics());
        self.final_cut_fade.set(s.final_cut());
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
        // The sines follow the note as it came, whatever becomes of the low end.
        let mut sines = 0.0;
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
            sines = sub + harmonics;
        }
        if !self.whole_fade.off() {
            touched = true;
            let fade = self.whole_fade.next();
            let mut wet = [0.0; 2];
            let wet = &mut wet[..frame.len().min(2)];
            wet.copy_from_slice(&frame[..wet.len()]);
            let harmonics = db_to_gain(s.harmonics_db) * self.whole.process(&s.whole, wet);
            for (x, wet) in frame.iter_mut().zip(wet) {
                *x += fade * (*wet + harmonics - *x);
            }
        }
        if touched {
            for x in frame.iter_mut() {
                *x += sines;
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
        // Last of all, so nothing puts back the weight it takes away. The gentle slope: the steep one
        // turns the phase so far that peaks rise (ADR 0003).
        if !self.final_cut_fade.off() {
            self.final_cut.set_hz(s.whole.final_cut_hz);
            let fade = self.final_cut_fade.next();
            for (c, x) in frame.iter_mut().enumerate().take(2) {
                *x += fade * (self.final_cut.process(c, *x, 0.0) - *x);
            }
        }
        if touched {
            for x in frame.iter_mut() {
                *x = flush(*x);
            }
        }
    }
}
