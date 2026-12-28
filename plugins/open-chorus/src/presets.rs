//! The factory presets (ADR 0011).
//!
//! A preset is a list of parameter values by ID, in plain units (switches 0 or 1, choices by
//! their index, the voice count as a number). Any parameter a preset leaves out goes back to
//! its default, so applying a preset always lands on the same sound. The editor applies them
//! through the host like any other knob move, so they're undoable and automatable, and it shows
//! a preset's name for as long as every parameter still matches it.

use user_presets::Preset;

// Mode: 0 Classic, 1 Ensemble, 2 Lush. Division: 2 is 2 bars (see `DivisionParam`).
pub const PRESETS: [Preset; 8] = [
    Preset {
        name: "Subtle Doubler",
        description: "A slow, shallow second voice that thickens a part without sounding like an effect",
        values: &[
            ("mode", 0.0),
            ("voices", 2.0),
            ("sync", 0.0),
            ("rate", 0.35),
            ("depth", 1.2),
            ("delay", 12.0),
            ("spread", 90.0),
            ("feedback", 0.0),
            ("low_cut", 120.0),
            ("width", 1.2),
            ("mix", 0.35),
        ],
    },
    Preset {
        name: "Clean 80s Guitar",
        description: "One bright voice swirling between the speakers, with a touch of feedback",
        values: &[
            ("mode", 0.0),
            ("voices", 1.0),
            ("sync", 0.0),
            ("rate", 0.9),
            ("depth", 3.0),
            ("delay", 6.0),
            ("spread", 180.0),
            ("feedback", 0.1),
            ("low_cut", 150.0),
            ("width", 1.0),
            ("mix", 0.5),
        ],
    },
    Preset {
        name: "String Ensemble",
        description: "Three voices with the ensemble shimmer, wide and slightly dark, for strings and organs",
        values: &[
            ("mode", 1.0),
            ("voices", 3.0),
            ("sync", 0.0),
            ("rate", 0.6),
            ("depth", 2.5),
            ("delay", 5.0),
            ("spread", 180.0),
            ("feedback", 0.0),
            ("low_cut", 80.0),
            ("width", 1.5),
            ("mix", 0.6),
        ],
    },
    Preset {
        name: "Wide Vocal",
        description: "A gentle ensemble that spreads a lead vocal out while its low end stays centred",
        values: &[
            ("mode", 1.0),
            ("voices", 2.0),
            ("sync", 0.0),
            ("rate", 0.45),
            ("depth", 1.5),
            ("delay", 14.0),
            ("spread", 180.0),
            ("feedback", 0.0),
            ("low_cut", 250.0),
            ("width", 1.8),
            ("mix", 0.3),
        ],
    },
    Preset {
        name: "Lush Pad",
        description: "Four slow, staggered voices for a thick, wide wash on pads and keys",
        values: &[
            ("mode", 2.0),
            ("voices", 4.0),
            ("sync", 0.0),
            ("rate", 0.25),
            ("depth", 4.0),
            ("delay", 10.0),
            ("spread", 120.0),
            ("feedback", 0.15),
            ("low_cut", 100.0),
            ("width", 1.6),
            ("mix", 0.55),
        ],
    },
    Preset {
        name: "Tempo Swirl",
        description: "Three staggered voices sweeping over two bars, with negative feedback for a hollow, flanged edge",
        values: &[
            ("mode", 2.0),
            ("voices", 3.0),
            ("sync", 1.0),
            ("division", 2.0),
            ("depth", 3.5),
            ("delay", 8.0),
            ("spread", 90.0),
            ("feedback", -0.35),
            ("low_cut", 150.0),
            ("width", 1.3),
            ("mix", 0.5),
        ],
    },
    Preset {
        name: "Bass Chorus",
        description: "A modest chorus that leaves everything below 250 Hz dry and mono, so the bass stays solid",
        values: &[
            ("mode", 0.0),
            ("voices", 2.0),
            ("sync", 0.0),
            ("rate", 0.5),
            ("depth", 2.0),
            ("delay", 7.0),
            ("spread", 90.0),
            ("feedback", 0.0),
            ("low_cut", 250.0),
            ("width", 1.0),
            ("mix", 0.5),
        ],
    },
    Preset {
        name: "Seasick Vibrato",
        description: "Fully wet and deep: a wobbling pitch with no dry signal, like a warped tape",
        values: &[
            ("mode", 0.0),
            ("voices", 1.0),
            ("sync", 0.0),
            ("rate", 1.2),
            ("depth", 6.0),
            ("delay", 2.0),
            ("spread", 0.0),
            ("feedback", 0.0),
            ("low_cut", 20.0),
            ("width", 1.0),
            ("mix", 1.0),
        ],
    },
];

/// The parameters a preset doesn't set itself, which stay where the user put them. Only the
/// output level: unlike most effects, a chorus's mix is part of its sound (fully wet is
/// vibrato), so presets set it (ADR 0011).
pub const KEPT: [&str; 1] = ["output"];
