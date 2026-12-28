//! The factory presets (ADR 0011).
//!
//! A preset is a list of parameter values by ID, in plain units (switches 0 or 1, the curve by
//! its index: 0 Soft, 1 Hard, 2 Tube, 3 Tape, 4 Foldback, 5 Sine Fold). Any parameter a preset
//! leaves out goes back to its default, so applying a preset always lands on the same sound.
//! The editor applies them through the host like any other control, so they're undoable and
//! automatable, and it shows a preset's name for as long as every parameter still matches it.

use user_presets::Preset;

pub const PRESETS: [Preset; 8] = [
    Preset {
        name: "Tape Warmth",
        description: "The gentle tape knee with a little lopsidedness, leaning on the lows: thickens anything without sounding distorted",
        values: &[("curve", 3.0), ("drive", 8.0), ("bias", 0.05), ("tilt", -3.0), ("tilt_freq", 300.0)],
    },
    Preset {
        name: "Tube Vocal",
        description: "Tube with a touch of bias and the presence range pushed into the curve, for vocals that sit forward",
        values: &[("curve", 2.0), ("drive", 10.0), ("bias", 0.1), ("tilt", 4.0), ("tilt_freq", 2_000.0)],
    },
    Preset {
        name: "Drum Crunch",
        description: "Hard clipping that flattens transients into crunch, blended with the dry kit to keep the punch",
        values: &[("curve", 1.0), ("drive", 14.0), ("tilt", 3.0), ("tilt_freq", 1_500.0), ("mix", 0.7)],
    },
    Preset {
        name: "Bass Grit",
        description: "Soft saturation driven by the lows, with bias for even harmonics that make the bass heard on small speakers",
        values: &[("curve", 0.0), ("drive", 18.0), ("bias", 0.15), ("tilt", -6.0), ("tilt_freq", 250.0), ("mix", 0.8)],
    },
    Preset {
        name: "Fuzz",
        description: "Hard clipping driven all the way with heavy bias: a gated, splattering fuzz for guitars and synths",
        values: &[("curve", 1.0), ("drive", 30.0), ("bias", 0.3), ("tilt", 2.0), ("tilt_freq", 800.0)],
    },
    Preset {
        name: "Parallel Harmonics",
        description: "Heavily driven tube blended in low under the dry signal: adds harmonics and density without touching the transients",
        values: &[("curve", 2.0), ("drive", 20.0), ("bias", 0.2), ("mix", 0.3)],
    },
    Preset {
        name: "Master Glue",
        description: "A few dB of tape on the whole mix: rounds off peaks and ties the parts together",
        values: &[("curve", 3.0), ("drive", 3.0), ("tilt", -1.0), ("tilt_freq", 200.0)],
    },
    Preset {
        name: "Wavefolder",
        description: "Sine folding for metallic, shifting overtones on synths, half blended with the dry signal",
        values: &[("curve", 5.0), ("drive", 15.0), ("bias", 0.1), ("mix", 0.6)],
    },
];

/// The parameters a preset doesn't set itself: the output level and the oversampling, which
/// stay where the user put them. The mix is part of a preset's sound here (parallel presets
/// rely on it), so presets set it.
pub const KEPT: [&str; 2] = ["output", "oversampling"];
