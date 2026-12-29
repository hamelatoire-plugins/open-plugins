//! An amp-style drive with a tone stack, ported from the Open Bass Pedalboard's amp drive
//! (ADR 0016, ADR 0035). Gain into a soft clipper, a fixed speaker-like low-pass, then bass,
//! mid, treble and presence, with clean bass blended beside it.
//!
//! The clipper runs at twice the sample rate (ADR 0053 there), so the drive is always
//! `OVERSAMPLE_LATENCY` samples late, on or off (ADR 0001 here).

use pedal_blocks::{db_to_gain, ln_cosh, Aligned, Biquad, Coeffs, Fade, Oversampler};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DriveSettings {
    pub on: bool,
    /// From 0 to 1: the gain into the clipper, 1x at 0 and 60x at 1.
    pub drive: f32,
    /// How much clean bass runs beside the drive, 0 to 1.
    pub blend: f32,
    /// How much bass is cut before the clipper and put back after it, 0 to 1 (ADR 0035).
    pub tight: f32,
    pub level_db: f32,
    pub bass_db: f32,
    pub mid_db: f32,
    pub treble_db: f32,
    pub presence_db: f32,
    /// The Mid band at 1 kHz instead of 500 Hz.
    pub mid_high: bool,
    /// The Bass band at 40 Hz instead of 80 Hz.
    pub bass_low: bool,
}

impl Default for DriveSettings {
    fn default() -> Self {
        Self {
            on: true,
            drive: 0.4,
            blend: 0.35,
            tight: 1.0,
            level_db: 0.0,
            bass_db: 0.0,
            mid_db: 0.0,
            treble_db: 0.0,
            presence_db: 0.0,
            mid_high: false,
            bass_low: false,
        }
    }
}

/// The clipper's gain for a Drive setting.
pub fn drive_gain(drive: f32) -> f32 {
    60f32.powf(drive.clamp(0.0, 1.0))
}

/// The bias in the clipper: it makes the curve lopsided, so it adds even harmonics.
pub const DRIVE_BIAS: f32 = 0.15;
/// The Tight tilt (ADR 0035): a low shelf this many dB at full Tight, at this frequency, cut
/// before the clipper and boosted back after it.
pub const DRIVE_TIGHT_DB: f32 = 6.0;
pub const DRIVE_TIGHT_HZ: f32 = 200.0;
/// Full Tight lifts the bass under drive by about 5 dB; this takes that back, at full Tight.
pub const DRIVE_TIGHT_MAKEUP_DB: f32 = -5.0;

/// The clipper: a slightly biased `tanh`, so it adds even harmonics.
pub fn drive_curve(x: f32) -> f32 {
    (x + DRIVE_BIAS).tanh() - DRIVE_BIAS.tanh()
}

/// An antiderivative of `drive_curve` that is 0 at 0, for anti-aliasing.
pub fn drive_antiderivative(x: f32) -> f32 {
    ln_cosh(x + DRIVE_BIAS) - ln_cosh(DRIVE_BIAS) - x * DRIVE_BIAS.tanh()
}

pub const DRIVE_CAB_HZ: f32 = 6_000.0;
pub const DRIVE_TREBLE_HZ: f32 = 2_500.0;
pub const DRIVE_PRESENCE_HZ: f32 = 5_000.0;

pub fn drive_bass_hz(bass_low: bool) -> f32 {
    if bass_low {
        40.0
    } else {
        80.0
    }
}

pub fn drive_mid_hz(mid_high: bool) -> f32 {
    if mid_high {
        1_000.0
    } else {
        500.0
    }
}

/// The tone stack's four filters, in order: bass shelf, mid peak, treble shelf, presence.
pub fn drive_tone_stack(sample_rate: f32, s: &DriveSettings) -> [Coeffs; 4] {
    [
        Coeffs::low_shelf(sample_rate, drive_bass_hz(s.bass_low), s.bass_db),
        Coeffs::peaking(sample_rate, drive_mid_hz(s.mid_high), 0.9, s.mid_db),
        Coeffs::high_shelf(sample_rate, DRIVE_TREBLE_HZ, s.treble_db),
        Coeffs::peaking(sample_rate, DRIVE_PRESENCE_HZ, 0.7, s.presence_db),
    ]
}

#[derive(Clone, Copy)]
struct DriveChannel {
    pre: Biquad,
    tight_pre: Biquad,
    tight_post: Biquad,
    cab: Biquad,
    tone: [Biquad; 4],
    /// Runs the clipper at twice the sample rate, so the wet path is `OVERSAMPLE_LATENCY` late.
    os: Oversampler,
    /// The dry path, as late as the wet one, for the blend, the fade and the bypass.
    dry: Aligned,
}

/// The drive for up to two channels. Nothing here allocates after construction.
#[derive(Clone, Copy)]
pub struct AmpDrive {
    channels: [DriveChannel; 2],
    gain: f32,
    blend: f32,
    level: f32,
    sample_rate: f32,
    on: bool,
    /// The fade of the On switch. `None` until the first frame, which starts it at rest.
    fade: Option<Fade>,
}

impl AmpDrive {
    pub fn new(sample_rate: f32) -> Self {
        let c = DriveChannel {
            pre: Biquad::new(Coeffs::highpass(sample_rate, 30.0, 0.707)),
            tight_pre: Biquad::new(Coeffs::PASS),
            tight_post: Biquad::new(Coeffs::PASS),
            cab: Biquad::new(Coeffs::lowpass(sample_rate, DRIVE_CAB_HZ, 0.707)),
            tone: [Biquad::new(Coeffs::PASS); 4],
            os: Oversampler::new(),
            dry: Aligned::default(),
        };
        let mut drive = Self { channels: [c; 2], gain: 1.0, blend: 0.0, level: 1.0, sample_rate, on: true, fade: None };
        drive.set(sample_rate, &DriveSettings::default());
        drive
    }

    pub fn set(&mut self, sample_rate: f32, s: &DriveSettings) {
        self.on = s.on;
        self.gain = drive_gain(s.drive);
        self.blend = s.blend.clamp(0.0, 1.0);
        self.level = db_to_gain(s.level_db + DRIVE_TIGHT_MAKEUP_DB * s.tight) * 0.7;
        // At Tight 0 both shelves are exact pass-throughs, so the drive is what it was.
        let (pre, post) = if s.tight > 0.0 {
            let db = DRIVE_TIGHT_DB * s.tight;
            (Coeffs::low_shelf(sample_rate, DRIVE_TIGHT_HZ, -db), Coeffs::low_shelf(sample_rate, DRIVE_TIGHT_HZ, db))
        } else {
            (Coeffs::PASS, Coeffs::PASS)
        };
        let stack = drive_tone_stack(sample_rate, s);
        for c in &mut self.channels {
            c.tight_pre.set(pre);
            c.tight_post.set(post);
            for (b, coeffs) in c.tone.iter_mut().zip(stack) {
                b.set(coeffs);
            }
        }
    }

    pub fn reset(&mut self) {
        self.fade = None;
        for c in &mut self.channels {
            c.pre.reset();
            c.tight_pre.reset();
            c.tight_post.reset();
            c.cab.reset();
            c.os.reset();
            c.dry.reset();
            for b in &mut c.tone {
                b.reset();
            }
        }
    }

    /// Processes one frame of `channels` samples (1 or 2). When the drive is off the frame
    /// passes through bit-exact, once the 10 ms fade of the switch is over. Either way it comes out
    /// `OVERSAMPLE_LATENCY` samples late, so the latency never changes. Non-finite input is silence.
    pub fn process(&mut self, frame: &mut [f32]) {
        for x in frame.iter_mut().filter(|x| !x.is_finite()) {
            *x = 0.0;
        }
        let fade = self.fade.get_or_insert(Fade::new(self.on, self.sample_rate));
        fade.set(self.on);
        if fade.off() {
            for (x, c) in frame.iter_mut().zip(&mut self.channels) {
                *x = c.dry.process(*x);
            }
            return;
        }
        let on = fade.next();
        for (x, c) in frame.iter_mut().zip(&mut self.channels) {
            let driven = c.tight_pre.process(*x) * self.gain;
            let clipped = c.os.process(driven, drive_curve, drive_antiderivative);
            let dry = c.dry.process(*x);
            let hot = c.tight_post.process(c.cab.process(c.pre.process(clipped)));
            let toned = c.tone.iter_mut().fold(hot, |v, b| b.process(v));
            let wet = toned * self.level + dry * self.blend;
            let wet = if wet.is_finite() { wet } else { 0.0 };
            *x = if on == 1.0 { wet } else { dry + (wet - dry) * on };
        }
    }
}
