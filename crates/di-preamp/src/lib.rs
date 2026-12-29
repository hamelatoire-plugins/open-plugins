//! A bass DI preamp: an optional low cut, a clipper in one of two voicings, four tone bands and
//! the clean bass blended back in. Used by Open Bass Pedalboard, for its DI preamp pedal, and by
//! Open Bass DI Preamp. ADR numbers in this crate are Open Bass Pedalboard's: ADR 0055 is the
//! design, and ADR 0025 the anti-aliasing.
//!
//! No latency, and nothing here allocates, not even `DiPreamp::new`.

pub use pedal_blocks::drive_gain;
use pedal_blocks::{db_to_gain, ln_cosh, Adaa, Biquad, Coeffs, Fade};

/// The most channels a [`DiPreamp`] runs.
pub const MAX_CHANNELS: usize = 2;

/// The preamp's controls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// The footswitch. It fades, and off is a bit-exact bypass.
    pub on: bool,
    /// The clean bass mixed back in after the tone, 0 to 1: at 1 the bass is untouched.
    pub blend: f32,
    /// Drive into the clipper, 0 to 1, through `drive_gain`.
    pub drive: f32,
    /// Valve: an asymmetric clipper, so even harmonics. Off is Tight: a symmetric clipper.
    pub valve: bool,
    /// A high-pass before the clipper, in Hz; 0 is off.
    pub low_cut_hz: f32,
    /// A low shelf at `GRUNT_HZ`, in dB.
    pub grunt_db: f32,
    /// A peak at `mid_hz`, in dB.
    pub mid_db: f32,
    /// The Mid band's frequency, in Hz.
    pub mid_hz: f32,
    /// A peak at `ATTACK_HZ`, in dB.
    pub attack_db: f32,
    /// A high shelf at `PRESENCE_HZ`, in dB.
    pub presence_db: f32,
    /// The level of the driven sound, before the blend, in dB.
    pub level_db: f32,
}

/// The Valve clipper's bias: it makes the curve lopsided, so it adds even harmonics (ADR 0055).
pub const VALVE_BIAS: f32 = 0.3;
/// The cabinet stand-in's low-pass after the clipper, in Hz.
pub const CAB_HZ: f32 = 6_000.0;
/// The Grunt shelf's frequency, in Hz.
pub const GRUNT_HZ: f32 = 100.0;
/// The Mid peak's width.
pub const MID_Q: f32 = 0.9;
/// The Attack peak's frequency, in Hz.
pub const ATTACK_HZ: f32 = 1_800.0;
/// The Presence shelf's frequency, in Hz.
pub const PRESENCE_HZ: f32 = 3_000.0;

/// The clipper's bias in each voicing.
pub fn bias(valve: bool) -> f32 {
    if valve {
        VALVE_BIAS
    } else {
        0.0
    }
}

/// The clipper: a `tanh` with a bias, zero at zero input.
pub fn curve(x: f32, bias: f32) -> f32 {
    (x + bias).tanh() - bias.tanh()
}

/// An antiderivative of `curve` that is 0 at 0, for anti-aliasing (ADR 0025).
fn antiderivative(x: f32, bias: f32) -> f32 {
    ln_cosh(x + bias) - ln_cosh(bias) - x * bias.tanh()
}

/// The high-pass before the clipper. At 0 Hz it passes everything.
pub fn low_cut(sample_rate: f32, hz: f32) -> Coeffs {
    if hz > 0.0 {
        Coeffs::highpass(sample_rate, hz, 0.707)
    } else {
        Coeffs::PASS
    }
}

/// The four tone bands after the clipper: grunt (low shelf), mid (peak), attack (peak), presence
/// (high shelf).
pub fn tone_stack(sample_rate: f32, s: &Settings) -> [Coeffs; 4] {
    [
        Coeffs::low_shelf(sample_rate, GRUNT_HZ, s.grunt_db),
        Coeffs::peaking(sample_rate, s.mid_hz, MID_Q, s.mid_db),
        Coeffs::peaking(sample_rate, ATTACK_HZ, 1.2, s.attack_db),
        Coeffs::high_shelf(sample_rate, PRESENCE_HZ, s.presence_db),
    ]
}

#[derive(Clone, Copy)]
struct Channel {
    /// The low cut before the clipper.
    cut: Biquad,
    cab: Biquad,
    dc: Biquad,
    tone: [Biquad; 4],
    /// Anti-aliases the clipper without oversampling, so it adds no latency (ADR 0025).
    adaa: Adaa,
}

/// The preamp: the low cut, the clipper, a DC block and a cabinet stand-in, then the tone bands,
/// with the clean bass blended back in (ADR 0055). A copy carries on from the same state, so two
/// can be faded between.
#[derive(Clone, Copy)]
pub struct DiPreamp {
    fade: Fade,
    sample_rate: f32,
    channels: [Channel; MAX_CHANNELS],
    gain: f32,
    bias: f32,
    blend: f32,
    level: f32,
}

impl DiPreamp {
    /// A preamp that is off, with a flat tone.
    pub fn new(sample_rate: f32) -> Self {
        let c = Channel {
            cut: Biquad::new(Coeffs::PASS),
            cab: Biquad::new(Coeffs::lowpass(sample_rate, CAB_HZ, 0.707)),
            dc: Biquad::new(Coeffs::highpass(sample_rate, 25.0, 0.707)),
            tone: [Biquad::new(Coeffs::PASS); 4],
            adaa: Adaa::default(),
        };
        Self {
            fade: Fade::new(false, sample_rate),
            sample_rate,
            channels: [c; MAX_CHANNELS],
            gain: drive_gain(0.5),
            bias: 0.0,
            blend: 0.0,
            level: 1.0,
        }
    }

    /// Takes every setting at once, as a pedal does once a block. The footswitch fades and the
    /// filters keep their state. A change of voicing can click, since the anti-aliasing goes on
    /// from the old curve: see [`Self::set_switches`].
    pub fn set(&mut self, s: &Settings) {
        self.set_on(s.on);
        self.set_amounts(s.drive, s.blend, s.level_db);
        self.bias = bias(s.valve);
        self.set_low_cut(s.low_cut_hz);
        self.set_tone(s);
    }

    /// The footswitch, which fades over 10 ms.
    pub fn set_on(&mut self, on: bool) {
        self.fade.set(on);
    }

    /// Drive and blend, 0 to 1, and the level in dB. Cheap enough to call for every sample.
    pub fn set_amounts(&mut self, drive: f32, blend: f32, level_db: f32) {
        self.gain = drive_gain(drive);
        self.blend = blend.clamp(0.0, 1.0);
        self.level = db_to_gain(level_db);
    }

    /// The four tone bands of `s`.
    pub fn set_tone(&mut self, s: &Settings) {
        let stack = tone_stack(self.sample_rate, s);
        for c in &mut self.channels {
            for (b, k) in c.tone.iter_mut().zip(stack) {
                b.set(k);
            }
        }
    }

    /// The voicing and the low cut, which jump. The anti-aliasing moves to the new curve with
    /// them, so a copy that switches can be faded in without a click.
    pub fn set_switches(&mut self, valve: bool, low_cut_hz: f32) {
        let bias = bias(valve);
        self.bias = bias;
        for c in &mut self.channels {
            c.adaa.change_curve(|v| antiderivative(v, bias));
        }
        self.set_low_cut(low_cut_hz);
    }

    fn set_low_cut(&mut self, hz: f32) {
        let cut = low_cut(self.sample_rate, hz);
        for c in &mut self.channels {
            c.cut.set(cut);
        }
    }

    /// True while the preamp is fully off, so its processing can be skipped.
    pub fn off(&self) -> bool {
        self.fade.off()
    }

    /// Ends the footswitch's fade at once.
    pub fn settle(&mut self) {
        self.fade = Fade::new(self.fade.wants_on(), self.sample_rate);
    }

    /// Runs one sample of each channel, up to `MAX_CHANNELS`.
    #[inline]
    pub fn process(&mut self, frame: &mut [f32]) {
        let fade = self.fade.next();
        if fade == 0.0 {
            return;
        }
        let bias = self.bias;
        for (x, c) in frame.iter_mut().zip(&mut self.channels) {
            let dry = *x;
            let driven = c.cut.process(dry) * self.gain;
            let clipped = c.adaa.process(driven, |v| curve(v, bias), |v| antiderivative(v, bias));
            let shaped = c.cab.process(c.dc.process(clipped));
            let toned = c.tone.iter_mut().fold(shaped, |v, b| b.process(v));
            // Blend at 1 returns the dry bass exactly.
            let wet = (1.0 - self.blend) * (toned * self.level) + self.blend * dry;
            *x += (wet - *x) * fade;
        }
    }

    /// Clears the memory, as if the input had always been silent. The settings stay.
    pub fn reset(&mut self) {
        for c in &mut self.channels {
            c.cut.reset();
            c.cab.reset();
            c.dc.reset();
            c.adaa.reset();
            for b in &mut c.tone {
                b.reset();
            }
        }
    }
}

/// Makes `assert_no_alloc` see allocations. In a plugin, nice-plug installs it.
#[cfg(test)]
#[global_allocator]
static ALLOCATOR: nice_assert_no_alloc::AllocDisabler = nice_assert_no_alloc::AllocDisabler;

/// Ported from the research prototype (ADR 0055), and run on the real preamp.
#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    const SR: f32 = 48_000.0;
    const LEN: usize = 96_000;
    const SETTLE: usize = 24_000;

    fn flat(valve: bool) -> Settings {
        Settings {
            on: true,
            blend: 0.0,
            drive: 0.5,
            valve,
            low_cut_hz: 0.0,
            grunt_db: 0.0,
            mid_db: 0.0,
            mid_hz: 500.0,
            attack_db: 0.0,
            presence_db: 0.0,
            level_db: 0.0,
        }
    }

    fn sines(parts: &[(f32, f32)], n: usize) -> Vec<f32> {
        (0..n).map(|i| parts.iter().map(|&(f, a)| a * (TAU * f * i as f32 / SR).sin()).sum()).collect()
    }

    fn play(d: &mut DiPreamp, input: &[f32]) -> Vec<f32> {
        input
            .iter()
            .map(|&x| {
                let mut f = [x];
                d.process(&mut f);
                f[0]
            })
            .collect()
    }

    fn run(s: Settings, input: &[f32]) -> Vec<f32> {
        let mut d = DiPreamp::new(SR);
        d.set(&s);
        play(&mut d, input)
    }

    /// The amplitude of one frequency in a Hann-windowed block, by a single-bin DFT.
    fn amp_at(y: &[f32], freq: f32) -> f32 {
        let n = y.len();
        let (mut re, mut im, mut wsum) = (0f64, 0f64, 0f64);
        for (i, &s) in y.iter().enumerate() {
            let w = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / (n - 1) as f64).cos();
            let ph = 2.0 * std::f64::consts::PI * freq as f64 * i as f64 / SR as f64;
            re += s as f64 * w * ph.cos();
            im += s as f64 * w * ph.sin();
            wsum += w;
        }
        (2.0 * (re * re + im * im).sqrt() / wsum) as f32
    }

    /// Harmonics 2 and 3 in dB relative to the fundamental.
    fn harmonics(s: Settings, f0: f32, amp: f32) -> (f32, f32) {
        let y = run(s, &sines(&[(f0, amp)], LEN));
        let y = &y[SETTLE..];
        let fund = amp_at(y, f0);
        let db = |a: f32| 20.0 * (a / fund).log10();
        (db(amp_at(y, 2.0 * f0)), db(amp_at(y, 3.0 * f0)))
    }

    /// The 109 Hz product of a 55 and 82 Hz pair at 0.15 each, in dB relative to 0.15.
    fn intermod(s: Settings) -> f32 {
        let a = 0.15;
        let y = run(s, &sines(&[(55.0, a), (82.0, a)], LEN));
        20.0 * (amp_at(&y[SETTLE..], 109.0) / a).max(1e-9).log10()
    }

    #[test]
    fn full_blend_is_the_bass_untouched() {
        // Blend at 1 returns the input bit for bit, whatever the other controls are.
        let s = Settings {
            blend: 1.0,
            drive: 1.0,
            grunt_db: 12.0,
            mid_db: -12.0,
            presence_db: 9.0,
            low_cut_hz: 160.0,
            valve: true,
            ..flat(true)
        };
        let input = sines(&[(55.0, 0.2), (220.0, 0.05)], 4_096);
        assert_eq!(run(s, &input), input);
    }

    #[test]
    fn valve_is_the_even_harmonic_voicing() {
        let (valve_h2, _) = harmonics(Settings { drive: 0.3, ..flat(true) }, 55.0, 0.15);
        let (tight_h2, tight_h3) = harmonics(Settings { drive: 0.3, ..flat(false) }, 55.0, 0.15);
        assert!(valve_h2 > tight_h2 + 5.0, "valve H2 {valve_h2} vs tight H2 {tight_h2}");
        assert!(tight_h3 > tight_h2, "tight should be odd-dominated: H2 {tight_h2}, H3 {tight_h3}");
    }

    #[test]
    fn the_low_cut_takes_the_109_hz_product_down() {
        // Absolute levels: the cut also lowers the fundamentals linearly (ADR 0055), so this only
        // checks that the product falls by more than 3 dB.
        let open = intermod(Settings { drive: 0.7, ..flat(false) });
        let cut = intermod(Settings { drive: 0.7, low_cut_hz: 120.0, ..flat(false) });
        assert!(cut < open - 3.0, "109 Hz open {open} dB, with the cut {cut} dB");
    }

    #[test]
    fn the_mid_band_peaks_where_it_is_set() {
        // Measured through the whole preamp, quiet enough that the clipper is linear: the gain
        // with the band up, over the gain with it flat.
        let gain = |s: Settings, hz: f32| amp_at(&run(s, &sines(&[(hz, 1e-3)], LEN))[SETTLE..], hz);
        for mid_hz in [250.0, 500.0, 800.0, 1_500.0] {
            let low = Settings { drive: 0.0, ..flat(false) };
            let boost = |hz: f32| 20.0 * (gain(Settings { mid_db: 9.0, mid_hz, ..low }, hz) / gain(low, hz)).log10();
            let at = boost(mid_hz);
            assert!((at - 9.0).abs() < 0.1, "{at} dB at {mid_hz} Hz");
            // A third of an octave either side is lower.
            assert!(boost(mid_hz / 1.26) < at - 0.5 && boost(mid_hz * 1.26) < at - 0.5, "the peak isn't at {mid_hz} Hz");
        }
    }

    #[test]
    fn every_control_at_its_extremes_stays_finite() {
        for valve in [false, true] {
            for low_cut_hz in [0.0, 200.0] {
                let s = Settings {
                    on: true,
                    blend: 0.0,
                    drive: 1.0,
                    valve,
                    low_cut_hz,
                    grunt_db: 12.0,
                    mid_db: 12.0,
                    mid_hz: 800.0,
                    attack_db: 12.0,
                    presence_db: 12.0,
                    level_db: 12.0,
                };
                let out = run(s, &sines(&[(27.0, 1.0), (1_000.0, 1.0)], 20_000));
                assert!(out.iter().all(|v| v.is_finite()), "valve {valve} cut {low_cut_hz} produced a non-finite sample");
            }
        }
    }

    #[test]
    fn off_is_a_bit_exact_bypass() {
        let input = sines(&[(110.0, 0.4)], 4_800);
        let out = run(Settings { on: false, drive: 1.0, valve: true, ..flat(false) }, &input);
        for (y, x) in out.iter().zip(&input) {
            assert_eq!(y.to_bits(), x.to_bits());
        }
    }

    #[test]
    fn setting_the_parts_one_by_one_is_the_same_as_setting_them_together() {
        let s = Settings { valve: true, low_cut_hz: 90.0, mid_db: 6.0, mid_hz: 700.0, level_db: -9.0, blend: 0.2, ..flat(true) };
        let input = sines(&[(55.0, 0.3), (700.0, 0.1)], 4_800);
        let mut parts = DiPreamp::new(SR);
        parts.set_on(s.on);
        parts.set_amounts(s.drive, s.blend, s.level_db);
        parts.set_switches(s.valve, s.low_cut_hz);
        parts.set_tone(&s);
        assert_eq!(play(&mut parts, &input), run(s, &input));
    }

    #[test]
    fn a_new_voicing_starts_from_its_own_curve() {
        // Without `change_curve`, the anti-aliasing divides the gap between the two curves'
        // antiderivatives by one sample's step, and the clipper puts out a spike.
        // It shows at high drive, where the note turns round, so every sample of a cycle is tried.
        let from = Settings { drive: 0.8, low_cut_hz: 120.0, ..flat(false) };
        let input = sines(&[(55.0, 0.1)], 6_000);
        let mut playing = DiPreamp::new(SR);
        playing.set(&from);
        play(&mut playing, &input[..4_800]);
        for at in 4_800..5_700 {
            let mut switched = playing;
            switched.set_switches(true, 120.0);
            // The note peaks at 0.5 in either voicing, and the spike was at 7.
            let peak = play(&mut switched, &input[at..at + 200]).iter().fold(0f32, |a, v| a.max(v.abs()));
            assert!(peak < 0.7, "switching at {at} reaches {peak}");
            play(&mut playing, &input[at..=at]);
        }
    }

    #[test]
    fn processing_never_allocates() {
        let input = sines(&[(82.0, 0.3)], 4_800);
        nice_assert_no_alloc::assert_no_alloc(|| {
            let mut d = DiPreamp::new(SR);
            for (i, &x) in input.iter().enumerate() {
                if i % 16 == 0 {
                    d.set(&Settings { on: i < 3_000, mid_hz: 250.0 + i as f32 * 0.2, ..flat(i % 1_000 < 500) });
                }
                let mut next = d;
                next.set_switches(i % 2 == 0, 120.0);
                next.process(&mut [x, x]);
                d.process(&mut [x, x]);
            }
            d.settle();
            d.reset();
        });
    }
}
