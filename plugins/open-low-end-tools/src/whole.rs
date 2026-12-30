//! Harmonics from the whole low end (ADR 0003): everything below a frequency is limited and
//! turned into harmonics 2 to 8, however many notes it holds. Nothing here allocates, and nothing
//! adds latency.
//!
//! A bank of narrow bands keeps the notes of a chord apart, and each band's harmonics are made by
//! multiplying its phase, which adds nothing else to a single tone. The bands need tens of
//! milliseconds to hear a note, so the start of each note comes from one wide band instead.

use crate::rumble::RumbleFilter;
use crossover::TwoWay;
use hilbert::Hilbert;
use pedal_blocks::{db_to_gain, one_pole};

/// The range of the frequency the harmonics are made below, in Hz.
pub const BELOW_HZ: (f32, f32) = (40.0, 300.0);
/// The range of the harmonics' own low cut, in Hz. At its lowest it reads "Off", and takes out only
/// what no speaker plays.
pub const CUT_HZ: (f32, f32) = (20.0, 400.0);
/// The range of the original low end's level, in dB. At its lowest there's none.
pub const LOW_DB: (f32, f32) = (-48.0, 0.0);
/// The range of the low end's limiter, in dB below full scale.
pub const LIMIT_DB: (f32, f32) = (-24.0, 0.0);
/// The range of the final low cut, in Hz. At its lowest it's off.
pub const FINAL_CUT_HZ: (f32, f32) = (20.0, 200.0);

/// The bands, a quarter of an octave apart from `LOWEST_BAND_HZ`.
pub const BANDS: usize = 16;
const LOWEST_BAND_HZ: f32 = 27.0;
/// Each band is this many one-pole resonators in a row.
const POLES: usize = 3;
/// The harmonics made: 2 to 8.
pub const ORDERS: usize = 7;
/// What the tone knob moves: each harmonic's level beside the one before, tight and rich.
const TONE: (f32, f32) = (0.35, 0.85);
/// The power of the tracked note's harmonics (`voice::HARMONICS`) at any tone, so both kinds are
/// as loud at the same level.
const POWER: f32 = 0.5 * 0.5 + 0.33 * 0.33 + 0.25 * 0.25;

/// A low end this far over what the bands hold isn't all in them yet.
const CAUGHT: f32 = 1.15;
/// A new note is this much over every peak of the last `PEAKS` slices of `SLICE_S`, but for the
/// newest `RISING`, which are its own start. A chord whose notes are over 15 Hz apart beats faster
/// than that, so its beats aren't new notes.
const NEW_NOTE: f32 = 1.1;
const SLICE_S: f32 = 0.002;
const PEAKS: usize = 35;
const RISING: usize = 5;
/// The start of a note comes from the wide band for this long, then fades to the narrow ones.
const START_S: f32 = 0.05;
const START_FADE_S: f32 = 0.04;
/// How fast the bands' sound falls once the low end has stopped, in seconds.
const STOP_S: f32 = 0.05;

/// The limiter holds a peak for longer than half a cycle of the lowest note, so it doesn't bend
/// the wave, then lets go.
const LIMIT_HOLD_S: f32 = 0.02;
const LIMIT_RELEASE_S: f32 = 0.15;
/// A steady note's peaks differ by less than this, since they fall between samples.
const SAME_PEAK: f32 = 0.995;
/// The expander compares the low end's level with its recent peak: how fast each falls.
const EXPAND_LEVEL_S: f32 = 0.04;
const EXPAND_PEAK_S: f32 = 1.5;
/// How many dB the harmonics fall for each dB between the two, with the knob full up.
const EXPAND_RATIO: f32 = 2.0;

/// Samples between two flushes of denormals.
const FLUSH_SAMPLES: u32 = 64;
/// Below this, a level is silence.
const SILENCE: f32 = 1e-6;

/// What this kind of harmonics is set to. Frequencies in Hz.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WholeSettings {
    /// The harmonics are made from everything below this.
    pub below_hz: f32,
    /// From 0, tight, to 1, rich.
    pub tone: f32,
    pub cut_hz: f32,
    /// How much further the harmonics fall as a note does, from 0 to 1.
    pub expand: f32,
    /// The harmonics' polarity is flipped.
    pub invert: bool,
    /// The original low end's level. At `LOW_DB.0`, there's none.
    pub low_db: f32,
    pub limit_db: f32,
    /// A low cut over everything, off at `FINAL_CUT_HZ.0`.
    pub final_cut_hz: f32,
}

impl Default for WholeSettings {
    fn default() -> Self {
        Self {
            below_hz: 120.0,
            tone: 0.5,
            cut_hz: CUT_HZ.0,
            expand: 0.0,
            invert: false,
            low_db: LOW_DB.1,
            limit_db: LIMIT_DB.1,
            final_cut_hz: FINAL_CUT_HZ.0,
        }
    }
}

impl WholeSettings {
    pub fn final_cut(&self) -> bool {
        // As it's shown, in whole hertz.
        self.final_cut_hz.round() > FINAL_CUT_HZ.0
    }

    /// The original low end's level as a gain.
    pub fn low_gain(&self) -> f32 {
        if self.low_db > LOW_DB.0 {
            db_to_gain(self.low_db)
        } else {
            0.0
        }
    }
}

/// The level of each harmonic beside its note's, from the second, for a tone from 0 to 1.
pub fn harmonic_levels(tone: f32) -> [f32; ORDERS] {
    let ratio = TONE.0 + tone.clamp(0.0, 1.0) * (TONE.1 - TONE.0);
    let mut levels = [1.0; ORDERS];
    for n in 1..ORDERS {
        levels[n] = levels[n - 1] * ratio;
    }
    let scale = (POWER / levels.iter().map(|a| a * a).sum::<f32>()).sqrt();
    levels.map(|a| scale * a)
}

/// The gain at `freq` of the sound that isn't harmonics, in dB, for the window's curve: the low end
/// at its level under the untouched rest, without the limiter.
pub fn original_db(s: &WholeSettings, freq: f32) -> f32 {
    // Linkwitz-Riley halves are in phase, so their gains add.
    let ratio = (freq / s.below_hz).powi(4);
    20.0 * ((s.low_gain() + ratio) / (1.0 + ratio)).max(1e-6).log10()
}

/// The centre of a band, in Hz.
pub fn band_hz(band: usize) -> f32 {
    LOWEST_BAND_HZ * 2f32.powf(band as f32 / 4.0)
}

/// The harmonics of a tone, from the two parts of its analytic signal. `gain` is on its level.
#[inline]
fn harmonics(levels: &[f32; ORDERS], (re, im): (f32, f32), magnitude: f32, gain: f32) -> f32 {
    if magnitude < SILENCE {
        return 0.0;
    }
    let (c, s) = (re / magnitude, im / magnitude);
    let (mut re, mut im) = (c, s);
    let mut sum = 0.0;
    for level in levels {
        (re, im) = (re * c - im * s, re * s + im * c);
        sum += level * im;
    }
    gain * magnitude * sum
}

/// The narrow bands: complex resonators, whose output is a band's analytic signal.
#[derive(Clone, Debug)]
struct Bank {
    pole_re: [f32; BANDS],
    pole_im: [f32; BANDS],
    gain: [f32; BANDS],
    /// Turns each band so that neighbours are in phase halfway between them.
    turn: [(f32, f32); BANDS],
    /// Makes the levels right for a tone at a band's centre.
    scale: f32,
    re: [[f32; BANDS]; POLES],
    im: [[f32; BANDS]; POLES],
}

impl Bank {
    fn new(sample_rate: f32) -> Self {
        // A pole's half-width is one spacing of the bands.
        let spacing = 2f32.powf(0.125) - 2f32.powf(-0.125);
        let width = |band: usize| spacing * band_hz(band);
        let phase = |band: usize, hz: f32| -(POLES as f32) * ((hz - band_hz(band)) / width(band)).atan();
        let mut turns = [0.0f32; BANDS];
        for band in 1..BANDS {
            let between = (band_hz(band) * band_hz(band - 1)).sqrt();
            turns[band] = turns[band - 1] + phase(band - 1, between) - phase(band, between);
        }
        let radius = |band: usize| (-std::f64::consts::TAU * width(band) as f64 / sample_rate as f64).exp();
        let angle = |band: usize| std::f64::consts::TAU * band_hz(band) as f64 / sample_rate as f64;
        // The power of a tone in its own band and the two beside it. A real tone is half as high
        // in its analytic signal.
        let power = 1.0 + 2.0 * 0.5f32.powi(POLES as i32);
        Self {
            pole_re: std::array::from_fn(|b| (radius(b) * angle(b).cos()) as f32),
            pole_im: std::array::from_fn(|b| (radius(b) * angle(b).sin()) as f32),
            gain: std::array::from_fn(|b| (1.0 - radius(b)) as f32),
            turn: turns.map(|t| (t.cos(), t.sin())),
            scale: 2.0 / power.sqrt(),
            re: [[0.0; BANDS]; POLES],
            im: [[0.0; BANDS]; POLES],
        }
    }

    fn reset(&mut self) {
        self.re = [[0.0; BANDS]; POLES];
        self.im = [[0.0; BANDS]; POLES];
    }

    fn flush(&mut self) {
        for x in self.re.iter_mut().chain(&mut self.im).flatten() {
            if x.abs() < 1e-20 {
                *x = 0.0;
            }
        }
    }

    #[inline]
    fn process(&mut self, x: f32) {
        let mut in_re = [x; BANDS];
        let mut in_im = [0.0; BANDS];
        for (re, im) in self.re.iter_mut().zip(&mut self.im) {
            for b in 0..BANDS {
                let next_re = self.pole_re[b] * re[b] - self.pole_im[b] * im[b] + self.gain[b] * in_re[b];
                let next_im = self.pole_re[b] * im[b] + self.pole_im[b] * re[b] + self.gain[b] * in_im[b];
                (re[b], im[b]) = (next_re, next_im);
            }
            (in_re, in_im) = (*re, *im);
        }
    }

    /// The harmonics of every band, and the sum of the bands' levels. `heard` gets each level.
    #[inline]
    fn harmonics(&self, levels: &[f32; ORDERS], heard: &mut [f32; BANDS]) -> (f32, f32) {
        let (re, im) = (&self.re[POLES - 1], &self.im[POLES - 1]);
        // A silent band on each side.
        let mut power = [0.0f32; BANDS + 2];
        for b in 0..BANDS {
            power[b + 1] = re[b] * re[b] + im[b] * im[b];
        }
        let (mut sum, mut caught) = (0.0, 0.0);
        for b in 0..BANDS {
            let [below, here, above] = [power[b], power[b + 1], power[b + 2]];
            if here < SILENCE * SILENCE {
                heard[b] = 0.0;
                continue;
            }
            // A band beside a stronger one mostly hears that one's note, or two notes at once, so
            // it counts for little.
            let weight = here * here / (below * below + here * here + above * above);
            let level = self.scale * weight * (below + here + above).sqrt();
            heard[b] = level;
            caught += level;
            let turned = (re[b] * self.turn[b].0 - im[b] * self.turn[b].1, re[b] * self.turn[b].1 + im[b] * self.turn[b].0);
            let magnitude = here.sqrt();
            sum += harmonics(levels, turned, magnitude, level / magnitude);
        }
        (sum, caught)
    }
}

/// The most [`WideBand`] thins its signal out: down to 48 kHz from 384.
const MOST_PARTS: usize = 8;

/// The whole low end as one analytic signal, at once. Above 48 kHz its filters would turn the
/// lowest notes too little, so they take turns, each hearing every second sample, or fewer.
#[derive(Clone, Debug)]
struct WideBand {
    parts: [Hilbert; MOST_PARTS],
    used: usize,
    next: usize,
}

impl WideBand {
    fn new(sample_rate: f32) -> Self {
        let used = ((sample_rate / 48_000.0).round() as usize).clamp(1, MOST_PARTS);
        Self { parts: [Hilbert::default(); MOST_PARTS], used, next: 0 }
    }

    #[inline]
    fn process(&mut self, x: f32) -> (f32, f32) {
        self.next = (self.next + 1) % self.used;
        let (i, q) = self.parts[self.next].process(x);
        (i, -q)
    }
}

/// Hears where notes start.
#[derive(Clone, Debug)]
struct Starts {
    peaks: [f32; PEAKS],
    slice: usize,
    peak: f32,
    /// The highest of the older peaks.
    before: f32,
    samples: f32,
}

impl Starts {
    fn new() -> Self {
        Self { peaks: [0.0; PEAKS], slice: 0, peak: 0.0, before: 0.0, samples: 0.0 }
    }

    /// Takes the low end's level, and says whether a note is starting.
    #[inline]
    fn process(&mut self, level: f32, slice_samples: f32) -> bool {
        self.peak = self.peak.max(level);
        self.samples += 1.0;
        if self.samples >= slice_samples {
            self.samples = 0.0;
            self.slice = (self.slice + 1) % PEAKS;
            self.peaks[self.slice] = self.peak;
            self.peak = 0.0;
            self.before = (RISING..PEAKS).fold(0.0, |most: f32, ago| most.max(self.peaks[(self.slice + PEAKS - ago) % PEAKS]));
        }
        level > SILENCE && level > NEW_NOTE * self.before
    }
}

/// A limiter with no look-ahead (ADR 0003).
#[derive(Clone, Debug, Default)]
struct Limiter {
    peak: f32,
    held: f32,
}

/// The harmonics and the low end they come from, for one or two channels.
#[derive(Clone, Debug)]
pub struct WholeLowEnd {
    sample_rate: f32,
    split: TwoWay<2>,
    limiter: Limiter,
    limit_release: f32,
    limit_gain: f32,
    bank: Bank,
    wide: WideBand,
    starts: Starts,
    /// Seconds of the wide band left for the note that has just started.
    start: f32,
    /// How much of the sound is the wide band's, and how fast that moves.
    from_wide: f32,
    from_wide_smoothing: f32,
    /// The low end's level, falling slowly, which the bands may not ring on over.
    ceiling: f32,
    stop: f32,
    /// The expander's level and recent peak.
    level: f32,
    peak: f32,
    level_fall: f32,
    peak_fall: f32,
    expander_gain: f32,
    cut: RumbleFilter,
    /// 1, or -1 with the polarity flipped.
    sign: f32,
    sign_smoothing: f32,
    tone: f32,
    levels: [f32; ORDERS],
    heard: [f32; BANDS],
    until_flush: u32,
}

impl WholeLowEnd {
    pub fn new(sample_rate: f32, s: &WholeSettings) -> Self {
        Self {
            sample_rate,
            split: TwoWay::new(sample_rate, s.below_hz),
            limiter: Limiter::default(),
            limit_release: one_pole(sample_rate, LIMIT_RELEASE_S),
            limit_gain: 1.0,
            bank: Bank::new(sample_rate),
            wide: WideBand::new(sample_rate),
            starts: Starts::new(),
            start: 0.0,
            from_wide: 0.0,
            from_wide_smoothing: one_pole(sample_rate, 0.002),
            ceiling: 0.0,
            stop: one_pole(sample_rate, STOP_S),
            level: 0.0,
            peak: 0.0,
            level_fall: one_pole(sample_rate, EXPAND_LEVEL_S),
            peak_fall: one_pole(sample_rate, EXPAND_PEAK_S),
            expander_gain: 1.0,
            cut: RumbleFilter::new(sample_rate, s.cut_hz),
            sign: if s.invert { -1.0 } else { 1.0 },
            sign_smoothing: one_pole(sample_rate, 0.005),
            tone: s.tone,
            levels: harmonic_levels(s.tone),
            heard: [0.0; BANDS],
            until_flush: 0,
        }
    }

    /// Clears everything, with the knobs where `s` has them.
    pub fn reset(&mut self, s: &WholeSettings) {
        self.split.reset();
        self.split.set_freq(s.below_hz);
        self.limiter = Limiter::default();
        self.limit_gain = 1.0;
        self.bank.reset();
        self.wide = WideBand::new(self.sample_rate);
        self.starts = Starts::new();
        self.cut.reset();
        (self.start, self.from_wide, self.ceiling, self.level, self.peak) = (0.0, 0.0, 0.0, 0.0, 0.0);
        self.expander_gain = 1.0;
        self.sign = if s.invert { -1.0 } else { 1.0 };
        self.heard = [0.0; BANDS];
    }

    /// The level of each band of the low end after the limiter, for the window.
    pub fn heard(&self) -> &[f32; BANDS] {
        &self.heard
    }

    /// What the limiter takes off now, in dB, 0 or less.
    pub fn limited_db(&self) -> f32 {
        20.0 * self.limit_gain.log10()
    }

    /// What the expander takes off the harmonics now, in dB, 0 or less.
    pub fn expanded_db(&self) -> f32 {
        20.0 * self.expander_gain.max(1e-6).log10()
    }

    /// The gain that keeps the low end under the limit.
    #[inline]
    fn limit(&mut self, x: f32, limit: f32) -> f32 {
        let limiter = &mut self.limiter;
        if x >= limiter.peak {
            *limiter = Limiter { peak: x, held: 0.0 };
        } else if x >= SAME_PEAK * limiter.peak {
            limiter.held = 0.0;
        } else if limiter.held < LIMIT_HOLD_S {
            limiter.held += 1.0 / self.sample_rate;
        } else {
            limiter.peak += self.limit_release * (x - limiter.peak);
        }
        if limiter.peak > limit {
            limit / limiter.peak
        } else {
            1.0
        }
    }

    /// Makes the harmonics of one sample of the limited low end.
    #[inline]
    fn make(&mut self, s: &WholeSettings, low: f32) -> f32 {
        if s.tone != self.tone {
            self.tone = s.tone;
            self.levels = harmonic_levels(s.tone);
        }
        self.bank.process(low);
        let (narrow, caught) = self.bank.harmonics(&self.levels, &mut self.heard);
        let whole = self.wide.process(low);
        let level = (whole.0 * whole.0 + whole.1 * whole.1).sqrt();

        if self.starts.process(level, SLICE_S * self.sample_rate) {
            self.start = START_S + START_FADE_S;
        }
        self.start = (self.start - 1.0 / self.sample_rate).max(0.0);
        let missing = ((level - CAUGHT * caught) / level.max(SILENCE)).clamp(0.0, 1.0);
        let from_wide = missing.max((self.start / START_FADE_S).min(1.0));
        self.from_wide += self.from_wide_smoothing * (from_wide - self.from_wide);
        self.ceiling = level.max(self.ceiling - self.stop * self.ceiling);
        let narrow = narrow * (self.ceiling / caught.max(SILENCE)).min(1.0);
        let wide = harmonics(&self.levels, whole, level, 1.0);

        // The expander hears the low end before the limiter, which would hide how it falls.
        let before = level / self.limit_gain;
        self.level = before.max(self.level - self.level_fall * self.level);
        self.peak = self.level.max(self.peak - self.peak_fall * self.peak);
        self.expander_gain =
            if s.expand > 0.0 && self.peak > SILENCE { (self.level / self.peak).powf(EXPAND_RATIO * s.expand) } else { 1.0 };
        self.expander_gain * (narrow + self.from_wide * (wide - narrow))
    }

    /// Limits the low end of one frame and puts it at its level, in place. Returns the harmonics to
    /// add to every channel, without their level knob.
    #[inline]
    pub fn process(&mut self, s: &WholeSettings, frame: &mut [f32]) -> f32 {
        self.split.set_freq(s.below_hz);
        let mut low = [0.0; 2];
        let mut high = [0.0; 2];
        for (c, x) in frame.iter().enumerate().take(2) {
            [low[c], high[c]] = self.split.split(c, *x);
        }
        self.limit_gain = self.limit(low[0].abs().max(low[1].abs()), db_to_gain(s.limit_db));
        let low = low.map(|x| self.limit_gain * x);
        let mid = if frame.len() > 1 { 0.5 * (low[0] + low[1]) } else { low[0] };
        let gain = s.low_gain();
        for ((x, low), high) in frame.iter_mut().zip(low).zip(high) {
            *x = gain * low + high;
        }

        let made = self.make(s, mid);
        self.cut.set_hz(s.cut_hz);
        let made = self.cut.process(0, made, 1.0);
        self.sign += self.sign_smoothing * (if s.invert { -1.0 } else { 1.0 } - self.sign);
        if self.until_flush == 0 {
            self.until_flush = FLUSH_SAMPLES;
            self.split.flush();
            self.bank.flush();
        }
        self.until_flush -= 1;
        self.sign * made
    }
}
