//! The dynamic EQ's DSP, with no plugin types (docs/adr/0001).
//!
//! One band: a bell at `freq` whose gain is not fixed. The band's own level, measured through
//! the same bandpass that makes the bell, moves the gain: a cut when the band is above the
//! threshold (downward), a boost when it is below (upward). At 0 dB of gain the bell is exactly
//! the input, so a band that never acts is a bit-exact bypass.

use std::f32::consts::PI;

/// The lowest band frequency. Bass fundamentals go down to 25 Hz (AGENTS.md).
pub const MIN_FREQ: f32 = 25.0;
pub const MAX_FREQ: f32 = 12_000.0;

/// The detector's mean-square smoothing, in seconds. At 25 Hz the band's power has a ripple at
/// twice the frequency (50 Hz), which this 10 ms follower attenuates to a few per cent.
const DETECT_TAU_S: f32 = 0.010;

/// A floor under the detector so a silent band has a finite level in dB.
const POWER_FLOOR: f32 = 1.0e-12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Turn the band down when it is loud (a dynamic cut, like a de-esser on a band).
    Cut,
    /// Turn the band up when it is quiet (a dynamic boost, like upward compression on a band).
    Boost,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub freq: f32,
    /// The band's width: bandwidth is about `1 / q` octaves.
    pub q: f32,
    pub direction: Direction,
    /// The band's level, in dB, where the gain starts to move.
    pub threshold_db: f32,
    /// How much of each dB over (or under) the threshold is taken off (or added).
    pub ratio: f32,
    /// The most the band's gain ever moves, in dB.
    pub range_db: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            freq: 250.0,
            q: 1.0,
            direction: Direction::Cut,
            threshold_db: -18.0,
            ratio: 3.0,
            range_db: 12.0,
            attack_ms: 10.0,
            release_ms: 120.0,
        }
    }
}

/// The gain the detector asks for, in dB, before the attack and release smoothing.
/// Positive is a boost, negative a cut.
pub fn target_gain_db(settings: &Settings, level_db: f32) -> f32 {
    let ratio = settings.ratio.max(1.0);
    let slope = 1.0 - 1.0 / ratio;
    match settings.direction {
        Direction::Cut => {
            let over = level_db - settings.threshold_db;
            if over <= 0.0 {
                0.0
            } else {
                -(over * slope).min(settings.range_db)
            }
        }
        Direction::Boost => {
            let under = settings.threshold_db - level_db;
            if under <= 0.0 {
                0.0
            } else {
                (under * slope).min(settings.range_db)
            }
        }
    }
}

/// Topology-preserving-transform state-variable filter coefficients (Zavalishin).
#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Coeffs {
    a1: f32,
    a2: f32,
    a3: f32,
    k: f32,
}

impl Coeffs {
    fn new(freq: f32, q: f32, sample_rate: f32) -> Self {
        let g = (PI * freq / sample_rate).tan();
        let k = 1.0 / q;
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        Self { a1, a2, a3, k }
    }
}

/// A filter whose states are both under this (-400 dB) is cleared, so it decays to exact silence
/// and never into subnormals.
const SILENCE: f32 = 1e-20;

/// One channel's state. Its bandpass output has unity gain at the band's centre.
#[derive(Clone, Copy, Default)]
struct Svf {
    ic1: f32,
    ic2: f32,
}

impl Svf {
    /// Returns the bandpass output for one input sample.
    fn bandpass(&mut self, c: &Coeffs, x: f32) -> f32 {
        let v3 = x - self.ic2;
        let v1 = c.a1 * self.ic1 + c.a2 * v3;
        let v2 = self.ic2 + c.a2 * self.ic1 + c.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        // Together: clearing one alone would stop the other's decay and leave a tiny constant.
        if self.ic1.abs() < SILENCE && self.ic2.abs() < SILENCE {
            *self = Self::default();
        }
        // `v1` has a gain of Q at the centre, so `k` (1 / Q) brings it to 1.
        c.k * v1
    }
}

pub struct DynamicBand {
    sample_rate: f32,
    settings: Settings,
    coeffs: Coeffs,
    svf: [Svf; 2],
    /// Smoothed mean-square band level per channel.
    power: [f32; 2],
    /// The band's gain now, in dB.
    gain_db: f32,
    detect_alpha: f32,
    attack_alpha: f32,
    release_alpha: f32,
}

impl DynamicBand {
    pub fn new(sample_rate: f32, settings: Settings) -> Self {
        let mut band = Self {
            sample_rate,
            settings,
            coeffs: Coeffs::default(),
            svf: [Svf::default(); 2],
            power: [0.0; 2],
            gain_db: 0.0,
            detect_alpha: 0.0,
            attack_alpha: 0.0,
            release_alpha: 0.0,
        };
        band.set(settings);
        band
    }

    /// Applies new settings. Call once per block: the coefficients are recomputed here, which
    /// is cheap, but a change jumps rather than glides (see docs/adr/0001, open questions).
    pub fn set(&mut self, settings: Settings) {
        self.settings = settings;
        let sr = self.sample_rate;
        self.coeffs = Coeffs::new(settings.freq.clamp(MIN_FREQ, MAX_FREQ), settings.q.clamp(0.1, 20.0), sr);
        self.detect_alpha = 1.0 - (-1.0 / (DETECT_TAU_S * sr)).exp();
        self.attack_alpha = smoothing_alpha(settings.attack_ms, sr);
        self.release_alpha = smoothing_alpha(settings.release_ms, sr);
    }

    pub fn reset(&mut self) {
        self.svf = [Svf::default(); 2];
        self.power = [0.0; 2];
        self.gain_db = 0.0;
    }

    /// The band's gain now, in dB (negative when cutting).
    pub fn gain_db(&self) -> f32 {
        self.gain_db
    }

    /// Processes one frame of one or two channels in place. The detector takes the louder
    /// channel, so the stereo image stays put. Returns the gain in dB used for this frame.
    pub fn process(&mut self, frame: &mut [f32]) -> f32 {
        let n = frame.len().min(2);
        let mut bp = [0.0f32; 2];
        let mut dry = [0.0f32; 2];
        let mut power = 0.0f32;
        for ch in 0..n {
            let x = if frame[ch].is_finite() { frame[ch] } else { 0.0 };
            dry[ch] = x;
            bp[ch] = self.svf[ch].bandpass(&self.coeffs, x);
            self.power[ch] += self.detect_alpha * (bp[ch] * bp[ch] - self.power[ch]);
            power = power.max(self.power[ch]);
        }

        let level_db = 10.0 * (power + POWER_FLOOR).log10();
        let target = target_gain_db(&self.settings, level_db);
        // Moving toward more gain or more cut is an attack; moving back is a release.
        let alpha = if target.abs() > self.gain_db.abs() { self.attack_alpha } else { self.release_alpha };
        self.gain_db += alpha * (target - self.gain_db);

        // A bell with unity bandpass at the centre: 1 + (G - 1) * bp hits G there and 1 far away.
        // At 0 dB, G - 1 is exactly zero, so the frame comes back unchanged.
        let g_minus_one = 10f32.powf(self.gain_db / 20.0) - 1.0;
        for ch in 0..n {
            frame[ch] = dry[ch] + g_minus_one * bp[ch];
        }
        self.gain_db
    }
}

fn smoothing_alpha(ms: f32, sample_rate: f32) -> f32 {
    let seconds = (ms / 1000.0).max(1.0e-4);
    1.0 - (-1.0 / (seconds * sample_rate)).exp()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn sine(freq: f32, amp: f32, seconds: f32) -> Vec<f32> {
        (0..(SR * seconds) as usize).map(|n| amp * (2.0 * PI * freq * n as f32 / SR).sin()).collect()
    }

    fn rms(samples: &[f32]) -> f32 {
        (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
    }

    fn run(band: &mut DynamicBand, input: &[f32]) -> Vec<f32> {
        input
            .iter()
            .map(|&x| {
                let mut frame = [x];
                band.process(&mut frame);
                frame[0]
            })
            .collect()
    }

    #[test]
    fn bandpass_is_unity_at_the_centre() {
        // The bell is 1 + (G - 1) * bandpass, so its peak is exactly G only if the bandpass has
        // unity gain at its centre, whatever its width.
        for q in [0.3, 1.0, 4.0, 8.0] {
            let c = Coeffs::new(250.0, q, SR);
            let mut svf = Svf::default();
            let input = sine(250.0, 1.0, 1.0);
            let output: Vec<f32> = input.iter().map(|&x| svf.bandpass(&c, x)).collect();
            // Steady state after a second: the output's peak is the input's peak.
            let peak = output[output.len() - 4800..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!((peak - 1.0).abs() < 0.02, "bandpass peak {peak} at Q {q}");
        }
    }

    #[test]
    fn the_gain_at_the_centre_is_the_same_at_every_q() {
        // A sine at -9 dB RMS, 12 dB over (or under) the threshold at 2:1: 6 dB either way. The
        // range is wider than that, so a wrong detector level shows too.
        for q in [0.3, 1.0, 4.0, 8.0] {
            for (direction, threshold_db, expected_db) in [(Direction::Cut, -21.03, -6.0), (Direction::Boost, 2.97, 6.0)] {
                let settings = Settings { q, direction, threshold_db, ratio: 2.0, range_db: 24.0, ..Settings::default() };
                let mut band = DynamicBand::new(SR, settings);
                let input = sine(250.0, 0.5, 2.0);
                let output = run(&mut band, &input);
                let tail = input.len() - 9600;
                let gain_db = 20.0 * (rms(&output[tail..]) / rms(&input[tail..])).log10();
                assert!((gain_db - expected_db).abs() < 0.2, "{direction:?} at Q {q}: {gain_db} dB, not {expected_db}");
            }
        }
    }

    #[test]
    fn a_band_that_never_acts_is_bit_exact() {
        // With the threshold far above the signal, the gain stays at 0 dB and the output is
        // the input, sample for sample.
        let mut band = DynamicBand::new(SR, Settings { threshold_db: 0.0, ..Settings::default() });
        let input = sine(60.0, 0.5, 0.5);
        let output = run(&mut band, &input);
        assert_eq!(input, output);
    }

    #[test]
    fn cuts_a_loud_bass_note_at_25_hz() {
        let settings = Settings {
            freq: 25.0,
            q: 1.0,
            direction: Direction::Cut,
            threshold_db: -30.0,
            ratio: 4.0,
            range_db: 12.0,
            attack_ms: 5.0,
            release_ms: 100.0,
        };
        let mut band = DynamicBand::new(SR, settings);
        let input = sine(25.0, 0.5, 3.0);
        let output = run(&mut band, &input);
        let tail = input.len() - 9600;
        let reduction_db = 20.0 * (rms(&output[tail..]) / rms(&input[tail..])).log10();
        assert!(reduction_db < -6.0, "reduction {reduction_db} dB");
        assert!(reduction_db > -12.5, "reduction {reduction_db} dB exceeds the range");
    }

    #[test]
    fn boosts_a_quiet_note_upward() {
        let settings = Settings {
            freq: 60.0,
            q: 1.0,
            direction: Direction::Boost,
            threshold_db: -30.0,
            ratio: 2.0,
            range_db: 12.0,
            attack_ms: 5.0,
            release_ms: 100.0,
        };
        let mut band = DynamicBand::new(SR, settings);
        let input = sine(60.0, 0.01, 3.0);
        let output = run(&mut band, &input);
        let tail = input.len() - 9600;
        let boost_db = 20.0 * (rms(&output[tail..]) / rms(&input[tail..])).log10();
        assert!(boost_db > 4.0, "boost {boost_db} dB");
    }

    #[test]
    fn target_gain_follows_the_ratio_and_the_range() {
        let cut = Settings { threshold_db: -20.0, ratio: 2.0, range_db: 6.0, ..Settings::default() };
        assert_eq!(target_gain_db(&cut, -25.0), 0.0);
        assert!((target_gain_db(&cut, -16.0) + 2.0).abs() < 1e-5);
        assert_eq!(target_gain_db(&cut, 0.0), -6.0);
        let boost = Settings { direction: Direction::Boost, ..cut };
        assert!((target_gain_db(&boost, -24.0) - 2.0).abs() < 1e-5);
        assert_eq!(target_gain_db(&boost, -60.0), 6.0);
    }

    #[test]
    fn stays_finite_at_the_extremes() {
        for &freq in &[MIN_FREQ, 250.0, MAX_FREQ] {
            for &direction in &[Direction::Cut, Direction::Boost] {
                let settings = Settings {
                    freq,
                    q: 20.0,
                    direction,
                    threshold_db: -60.0,
                    ratio: 20.0,
                    range_db: 24.0,
                    attack_ms: 0.05,
                    release_ms: 1000.0,
                };
                let mut band = DynamicBand::new(SR, settings);
                let mut input = sine(freq, 1.0, 0.5);
                input[10] = f32::NAN;
                input[20] = f32::INFINITY;
                for y in run(&mut band, &input) {
                    assert!(y.is_finite());
                }
            }
        }
    }
}
