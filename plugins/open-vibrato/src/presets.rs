//! The factory presets (ADR 0011).
//!
//! A preset is a list of parameter values by ID, in plain units (switches 0 or 1, choices by
//! their index, the depth in cents). Any parameter a preset leaves out goes back to
//! its default, so applying a preset always lands on the same sound. The editor applies them
//! through the host like any other knob move, so they're undoable and automatable, and it shows
//! a preset's name for as long as every parameter still matches it.

use user_presets::Preset;

// Shape: 0 Sine, 1 Triangle. Character: 0 Clean, 1 Bucket brigade. Division: 11 is 1/8 (see `DivisionParam`).
pub const PRESETS: [Preset; 9] = [
    Preset {
        name: "Gentle Vocal",
        description: "A slight, steady wobble that keeps a sustained note alive without sounding like an effect",
        values: &[("shape", 0.0), ("sync", 0.0), ("rate", 5.0), ("depth", 12.0), ("spread", 0.0)],
    },
    Preset {
        name: "Rotary Wobble",
        description: "A fast, medium-deep wobble that runs in opposite directions on the two sides",
        values: &[("shape", 0.0), ("sync", 0.0), ("rate", 6.8), ("depth", 35.0), ("spread", 180.0)],
    },
    Preset {
        name: "Surf Warble",
        description: "A triangle sweep that flips the pitch between sharp and flat, a quick, watery shake",
        values: &[("shape", 1.0), ("sync", 0.0), ("rate", 6.5), ("depth", 40.0), ("spread", 0.0)],
    },
    Preset {
        name: "Tape Wow",
        description: "A slow, shallow drift, like a tape machine whose capstan isn't quite round",
        values: &[("shape", 0.0), ("sync", 0.0), ("rate", 0.7), ("depth", 20.0), ("spread", 0.0)],
    },
    Preset {
        name: "Wide Shimmer",
        description: "A light, quick vibrato with the right side a third of a cycle behind, for width without a mix control",
        values: &[("shape", 0.0), ("sync", 0.0), ("rate", 4.5), ("depth", 18.0), ("spread", 120.0)],
    },
    Preset {
        name: "Eighth Pulse",
        description: "A medium vibrato locked to the tempo at eight cycles per bar of 4/4, in time with the groove",
        values: &[("shape", 0.0), ("sync", 1.0), ("division", 11.0), ("depth", 30.0), ("spread", 90.0)],
    },
    Preset {
        name: "Slow Drunk",
        description: "Deep and lazy: the pitch lurches up and down over a couple of seconds",
        values: &[("shape", 0.0), ("sync", 0.0), ("rate", 0.55), ("depth", 70.0), ("spread", 0.0)],
    },
    Preset {
        name: "Seasick",
        description: "Very deep at a moderate speed, a warped tape that never settles",
        values: &[("shape", 0.0), ("sync", 0.0), ("rate", 1.3), ("depth", 90.0), ("spread", 0.0)],
    },
    Preset {
        name: "Old Pedal",
        description: "A steady wobble through a bucket-brigade chip, darker and softer at the top, like a vibrato pedal",
        values: &[("shape", 0.0), ("sync", 0.0), ("rate", 5.5), ("depth", 28.0), ("spread", 0.0), ("character", 1.0)],
    },
];

/// The parameters a preset doesn't set itself, which stay where the user put them. Only the
/// output level: unlike most effects, a chorus's mix is part of its sound (fully wet is
/// vibrato), so presets set it (ADR 0011).
pub const KEPT: [&str; 1] = ["output"];
