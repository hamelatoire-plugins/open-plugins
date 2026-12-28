//! The factory presets (ADR 0012).
//!
//! A preset is a list of parameter values by ID, in plain units (switches 0 or 1). Any parameter
//! a preset leaves out goes back to its default, so applying a preset always lands on the same
//! sound. The editor applies them through the host like any other knob move, so they're
//! undoable and automatable, and it shows a preset's name for as long as every parameter still
//! matches it.

use user_presets::Preset;

pub const PRESETS: [Preset; 7] = [
    Preset {
        name: "Safety Peak Catch",
        description: "Leaves the level alone and only catches the odd stray peak just under 0 dBTP",
        values: &[
            ("gain", 0.0),
            ("ceiling", -0.3),
            ("lookahead", 1.5),
            ("release", 50.0),
            ("auto-release", 0.0),
            ("link", 1.0),
            ("true-peak", 1.0),
        ],
    },
    Preset {
        name: "Streaming Master",
        description: "A few dB louder with a -1 dBTP ceiling, which leaves room for lossy encoding",
        values: &[("gain", 3.0), ("ceiling", -1.0), ("lookahead", 5.0), ("auto-release", 1.0), ("link", 1.0), ("true-peak", 1.0)],
    },
    Preset {
        name: "Loud Master",
        description: "Pushes a finished mix hard into a -0.5 dBTP ceiling, with auto release to \
                      keep it from pumping",
        values: &[("gain", 7.0), ("ceiling", -0.5), ("lookahead", 2.5), ("auto-release", 1.0), ("link", 1.0), ("true-peak", 1.0)],
    },
    Preset {
        name: "Drum Bus Smash",
        description: "Short lookahead and a fast release that flatten the hits and bring up the room",
        values: &[
            ("gain", 10.0),
            ("ceiling", -3.0),
            ("lookahead", 1.0),
            ("release", 30.0),
            ("auto-release", 0.0),
            ("link", 1.0),
            ("true-peak", 0.0),
        ],
    },
    Preset {
        name: "Vocal Peak Control",
        description: "Holds the loudest syllables down a few dB so the vocal sits steadily in the mix",
        values: &[
            ("gain", 4.0),
            ("ceiling", -6.0),
            ("lookahead", 3.0),
            ("release", 80.0),
            ("auto-release", 0.0),
            ("link", 1.0),
            ("true-peak", 0.0),
        ],
    },
    Preset {
        name: "Bass Leveler",
        description: "The longest lookahead and a slow release, so low notes are evened out \
                      without distorting",
        values: &[
            ("gain", 6.0),
            ("ceiling", -4.0),
            ("lookahead", 10.0),
            ("release", 250.0),
            ("auto-release", 0.0),
            ("link", 1.0),
            ("true-peak", 0.0),
        ],
    },
    Preset {
        name: "Wide Mix Bus",
        description: "Half-linked channels, so a loud hit on one side doesn't duck the other",
        values: &[
            ("gain", 4.0),
            ("ceiling", -1.0),
            ("lookahead", 4.0),
            ("release", 150.0),
            ("auto-release", 0.0),
            ("link", 0.5),
            ("true-peak", 1.0),
        ],
    },
];

/// The parameters a preset doesn't set itself. None: every control is part of a limiter
/// preset's sound, the ceiling and the gain included.
pub const KEPT: [&str; 0] = [];
