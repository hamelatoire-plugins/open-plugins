//! Auto gain: keeps the level after a pedal as loud as the bass going into it, so turning a
//! drive, an amp or a fuzz on changes the tone and not the volume. It compares the two loudnesses
//! slowly, over about half a second, and moves its gain more slowly still, so it never pumps on
//! a note. It measures the chain's output before its own gain, so it can't chase itself.

use crate::dsp::{db_to_gain, flush, one_pole};

/// How far auto gain will lift or cut, in dB.
pub const AUTO_GAIN_RANGE_DB: f32 = 18.0;
/// How long the slow readings average over, in seconds: what the quick ones are compared with
/// to tell a level falling.
const MEASURE_SECONDS: f32 = 0.4;
/// How long the gain takes to follow, in seconds.
const FOLLOW_SECONDS: f32 = 0.25;
/// The fastest the gain may cut, and boost, in dB a second. Cutting quickly tames a loud pedal
/// coming on; boosting is limited so a mute, a tail or a misreading can only nudge the level.
const CUT_DB_PER_SECOND: f32 = 24.0;
const BOOST_DB_PER_SECOND: f32 = 6.0;
/// The quick readings, which set the target: both levels over the same short window, so they
/// line up in time. 200 ms is about eleven cycles of a low E, long enough that a plucked note's
/// ripple doesn't reach the gain.
const QUICK_SECONDS: f32 = 0.2;
/// Below this input loudness (-50 dBFS, as a mean square) nothing is being played: the gain
/// holds, so delay and reverb tails, and a held Freeze, don't get pumped up.
const PLAYING_MS: f32 = 1e-5;
/// An output this far under the input (-40 dB) is the chain going quiet on purpose (the tuner
/// muting, a volume swell): the gain holds instead of boosting it.
const MUTED_RATIO: f32 = 1e-4;
/// A quick reading more than 6 dB under its slow one means the level is falling fast.
const FALLING_RATIO: f32 = 0.25;

pub struct AutoGain {
    on: bool,
    in_ms: f32,
    out_ms: f32,
    in_quick: f32,
    out_quick: f32,
    measure: f32,
    quick: f32,
    max_cut: f32,
    max_boost: f32,
    follow: f32,
    target_db: f32,
    gain_db: f32,
}

impl AutoGain {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            on: false,
            in_ms: 0.0,
            out_ms: 0.0,
            in_quick: 0.0,
            out_quick: 0.0,
            measure: one_pole(sample_rate, MEASURE_SECONDS),
            quick: one_pole(sample_rate, QUICK_SECONDS),
            max_cut: CUT_DB_PER_SECOND / sample_rate,
            max_boost: BOOST_DB_PER_SECOND / sample_rate,
            follow: one_pole(sample_rate, FOLLOW_SECONDS),
            target_db: 0.0,
            gain_db: 0.0,
        }
    }

    pub fn set(&mut self, on: bool) {
        self.on = on;
    }

    /// The gain it's applying, in dB.
    pub fn gain_db(&self) -> f32 {
        self.gain_db
    }

    /// One frame of what goes into the chain.
    #[inline]
    pub fn listen_in(&mut self, frame: &[f32]) {
        let ms = frame.iter().map(|x| x * x).sum::<f32>() / frame.len().max(1) as f32;
        self.in_ms = flush(self.in_ms + self.measure * (ms - self.in_ms));
        self.in_quick = flush(self.in_quick + self.quick * (ms - self.in_quick));
    }

    /// One frame of what comes out of the pedals. Returns the gain to apply:
    /// exactly 1 while auto gain is off and settled.
    #[inline]
    pub fn listen_out(&mut self, frame: &[f32]) -> f32 {
        let ms = frame.iter().map(|x| x * x).sum::<f32>() / frame.len().max(1) as f32;
        self.out_ms = flush(self.out_ms + self.measure * (ms - self.out_ms));
        self.out_quick = flush(self.out_quick + self.quick * (ms - self.out_quick));
        if self.on {
            // Follow only while the bass is playing through the chain. Either level falling fast
            // (a note ending, the tuner muting, a tail ringing on) means the two don't compare
            // fairly, so it holds; so does a chain that's gone quiet on purpose.
            let playing = self.in_quick > PLAYING_MS;
            let muted = self.out_quick < self.in_quick * MUTED_RATIO;
            let falling = self.in_quick < self.in_ms * FALLING_RATIO || self.out_quick < self.out_ms * FALLING_RATIO;
            if playing && !muted && !falling {
                self.target_db = (10.0 * (self.in_quick / self.out_quick).log10()).clamp(-AUTO_GAIN_RANGE_DB, AUTO_GAIN_RANGE_DB);
                self.step();
            }
        } else {
            self.target_db = 0.0;
            self.step();
        }
        if !self.on && self.gain_db.abs() < 1e-3 {
            // Settled back at 0 dB: exactly unity, so the bypass stays bit-exact.
            self.gain_db = 0.0;
        }
        if self.gain_db == 0.0 {
            1.0
        } else {
            db_to_gain(self.gain_db)
        }
    }

    /// Moves the gain one sample towards the target, no faster than the cut and boost limits.
    #[inline]
    fn step(&mut self) {
        let step = ((self.target_db - self.gain_db) * self.follow).clamp(-self.max_cut, self.max_boost);
        self.gain_db += step;
    }

    pub fn reset(&mut self) {
        self.in_ms = 0.0;
        self.out_ms = 0.0;
        self.in_quick = 0.0;
        self.out_quick = 0.0;
        self.target_db = 0.0;
        self.gain_db = 0.0;
    }
}

