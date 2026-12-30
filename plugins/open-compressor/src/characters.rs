//! The characters: ways to compress in the manner of the classic kinds, beside the clean one
//! (ADR 0023). A character is a [`Profile`] of numbers, which the curve, the envelope and the
//! saturation read, so nothing else asks which character it is.

use crate::dynamics::detector::Detection;
use crate::dynamics::feedback::Feedback;
use crate::dynamics::gain_computer::GainComputer;
use crate::dynamics::programme::{Attack, Release, Timing};

/// The kinds of compressor. The plugin's `CharacterParam` holds the saved IDs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Character {
    /// The compressor as it always was (ADR 0003).
    Clean,
    /// A light and a light-dependent resistor: soft, and its release remembers.
    Optical,
    /// A transistor as the volume control: fast, firm and gritty.
    Fet,
    /// A voltage-controlled amplifier: tight, and exact in decibels.
    Vca,
    /// A valve whose gain falls as it's pushed: gentle at first, firmer the louder it gets.
    Valve,
}

/// What sets a character apart. Its numbers are part of how saved sessions sound.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Profile {
    /// Whether it measures its own output instead of what comes in.
    pub feedback: bool,
    /// The detector it always uses, or `None` to follow the Detection setting.
    pub detection: Option<Detection>,
    /// The knee is the Knee setting times the first, plus the second, in dB.
    pub knee: (f32, f32),
    /// Its attack and release, or `None` for the clean envelope.
    pub timing: Option<Timing>,
    /// The release Auto release gives it, in ms, in place of the Release setting.
    pub auto_release_ms: f32,
    /// The saturation curve's drive at full amount, and its share of even harmonics (0 to 0.5).
    pub max_drive: f32,
    pub even: f32,
}

impl Character {
    pub const ALL: [Character; 5] = [Character::Clean, Character::Optical, Character::Fet, Character::Vca, Character::Valve];

    pub fn profile(self) -> Profile {
        match self {
            Character::Clean => Profile {
                feedback: false,
                detection: None,
                knee: (1.0, 0.0),
                timing: None,
                auto_release_ms: 0.0,
                max_drive: 4.0,
                even: 0.0,
            },
            Character::Optical => Profile {
                feedback: true,
                detection: Some(Detection::Rms),
                knee: (1.0, 6.0),
                timing: Some(Timing {
                    attack: Attack::Steady,
                    release: Release::Tail { share: 0.5, scale: 4.0, stretch: 16.0, build_ms: 2_000.0, fade_ms: 4_000.0 },
                }),
                auto_release_ms: 60.0,
                max_drive: 2.5,
                even: 0.3,
            },
            Character::Fet => Profile {
                feedback: true,
                detection: Some(Detection::Peak),
                knee: (0.25, 0.0),
                timing: Some(Timing {
                    attack: Attack::Steady,
                    release: Release::Tail { share: 0.3, scale: 1.0, stretch: 5.0, build_ms: 300.0, fade_ms: 300.0 },
                }),
                auto_release_ms: 100.0,
                max_drive: 5.0,
                even: 0.12,
            },
            Character::Vca => Profile {
                feedback: false,
                detection: Some(Detection::Rms),
                knee: (0.5, 0.0),
                timing: Some(Timing { attack: Attack::FasterWhenFar { double_db: 10.0 }, release: Release::Steady }),
                auto_release_ms: 150.0,
                max_drive: 1.5,
                even: 0.1,
            },
            Character::Valve => Profile {
                feedback: true,
                detection: Some(Detection::Rms),
                knee: (1.0, 12.0),
                timing: Some(Timing {
                    attack: Attack::Steady,
                    release: Release::Tail { share: 1.0, scale: 1.0, stretch: 3.0, build_ms: 1_000.0, fade_ms: 2_000.0 },
                }),
                auto_release_ms: 300.0,
                max_drive: 3.5,
                even: 0.45,
            },
        }
    }

    /// The static curve it applies for the knobs' one.
    pub fn curve(self, knobs: GainComputer) -> Curve {
        let profile = self.profile();
        let (scale, extra) = profile.knee;
        let curve = GainComputer { knee_db: knobs.knee_db * scale + extra, ..knobs };
        if profile.feedback {
            Curve::Output(Feedback::new(curve))
        } else {
            Curve::Input(curve)
        }
    }
}

/// A static curve, from a level to the gain reduction it settles on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Curve {
    /// Measured on what comes in.
    Input(GainComputer),
    /// Measured on what comes out.
    Output(Feedback),
}

impl Curve {
    /// The gain change it settles on for a steady input level, in dB. Zero or negative.
    pub fn gain_reduction(&self, input_db: f32) -> f32 {
        match self {
            Curve::Input(curve) => curve.gain_reduction(input_db),
            Curve::Output(curve) => curve.solve(input_db, 0.0, 1.0),
        }
    }

    /// The output level for a steady input level, both in dB.
    pub fn output_level(&self, input_db: f32) -> f32 {
        match self {
            Curve::Input(curve) => curve.output_level(input_db),
            Curve::Output(_) => input_db + self.gain_reduction(input_db),
        }
    }

    /// The input levels its knee starts and ends at, in dB.
    pub fn knee(&self) -> (f32, f32) {
        match self {
            Curve::Input(curve) => (curve.threshold_db - curve.knee_db / 2.0, curve.threshold_db + curve.knee_db / 2.0),
            Curve::Output(curve) => curve.knee(),
        }
    }
}
