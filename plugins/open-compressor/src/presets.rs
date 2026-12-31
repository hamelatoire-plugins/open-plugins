//! The factory presets (ADR 0013).
//!
//! A preset is a list of parameter values by ID, in plain units (switches 0 or 1, choices by
//! their index). Any parameter a preset leaves out goes back to its default, so applying a
//! preset always lands on the same sound. The editor applies them through the host like any
//! other knob move, so they're undoable and automatable, and it shows a preset's name for as
//! long as every parameter still matches it.

use user_presets::Preset;

pub const PRESETS: [Preset; 11] = [
    Preset {
        name: "Vocal Leveler",
        description: "Evens out a voice: RMS detection, a wide knee and auto release ride the phrases without grabbing the consonants",
        values: &[
            ("threshold", -24.0),
            ("ratio", 3.0),
            ("knee", 10.0),
            ("attack", 8.0),
            ("release", 120.0),
            ("auto_release", 1.0),
            ("detection", 1.0),
            ("makeup", 5.0),
            ("sc_hpf", 1.0),
            ("sc_hpf_freq", 100.0),
        ],
    },
    Preset {
        name: "Drum Bus Glue",
        description:
            "A couple of dB of slow, gentle compression that pulls a kit together; the sidechain filter stops the kick from pumping it",
        values: &[
            ("threshold", -20.0),
            ("ratio", 2.0),
            ("knee", 6.0),
            ("attack", 30.0),
            ("release", 200.0),
            ("auto_release", 1.0),
            ("makeup", 2.0),
            ("sc_hpf", 1.0),
            ("sc_hpf_freq", 90.0),
        ],
    },
    Preset {
        name: "Punchy Snare",
        description: "A slow attack lets the stick through and a fast release brings the body back up, for more crack and snap",
        values: &[("threshold", -24.0), ("ratio", 5.0), ("knee", 3.0), ("attack", 15.0), ("release", 60.0), ("makeup", 4.0)],
    },
    Preset {
        name: "Parallel Smash",
        description: "Crushes hard and fast, then blends a third of it under the dry sound: thicker drums that keep their transients",
        values: &[
            ("threshold", -40.0),
            ("ratio", 20.0),
            ("knee", 0.0),
            ("attack", 1.0),
            ("release", 80.0),
            ("makeup", 12.0),
            ("mix", 0.35),
        ],
    },
    Preset {
        name: "Bass Control",
        description: "Steadies a bass line's level with RMS detection and a release slow enough not to distort the low notes",
        values: &[
            ("threshold", -22.0),
            ("ratio", 4.0),
            ("knee", 6.0),
            ("attack", 20.0),
            ("release", 180.0),
            ("detection", 1.0),
            ("makeup", 4.0),
        ],
    },
    Preset {
        name: "Gentle Master",
        description: "A low ratio with a very soft knee and auto release for a mix: a dB or two of control you barely hear",
        values: &[
            ("threshold", -12.0),
            ("ratio", 1.5),
            ("knee", 12.0),
            ("attack", 30.0),
            ("release", 300.0),
            ("auto_release", 1.0),
            ("detection", 1.0),
            ("makeup", 1.5),
            ("sc_hpf", 1.0),
            ("sc_hpf_freq", 60.0),
        ],
    },
    Preset {
        name: "Peak Catcher",
        description:
            "Leaves everything alone except the loudest peaks, which a fast attack and 2 ms of lookahead catch before they get through",
        values: &[("threshold", -6.0), ("ratio", 20.0), ("knee", 2.0), ("attack", 0.1), ("release", 50.0), ("lookahead", 2.0)],
    },
    // The characters (ADR 0023), each with the times and the ratio its kind is known for.
    Preset {
        name: "Optical Voice",
        description: "A soft optical compressor that levels a voice and lets go slowly after long phrases, with a little warmth",
        values: &[
            ("character", 1.0),
            ("threshold", -28.0),
            ("ratio", 3.0),
            ("attack", 10.0),
            ("release", 80.0),
            ("makeup", 8.0),
            ("sc_hpf", 1.0),
            ("sc_hpf_freq", 90.0),
            ("saturation", 0.25),
        ],
    },
    Preset {
        name: "FET Drums",
        description: "A fast, gritty FET compressor that grabs every hit and brings the room up, blended with the dry kit",
        values: &[
            ("character", 2.0),
            ("threshold", -24.0),
            ("ratio", 8.0),
            ("attack", 0.5),
            ("release", 70.0),
            ("makeup", 9.0),
            ("mix", 0.7),
            ("saturation", 0.35),
        ],
    },
    Preset {
        name: "VCA Punch",
        description: "A tight VCA compressor with an attack slow enough for the front of each hit, for drums, bass and guitars",
        values: &[
            ("character", 3.0),
            ("threshold", -24.0),
            ("ratio", 4.0),
            ("attack", 20.0),
            ("release", 100.0),
            ("makeup", 5.0),
            ("saturation", 0.2),
        ],
    },
    Preset {
        name: "Valve Glue",
        description: "A valve compressor that barely touches the quiet parts and leans on the loud ones, to hold a mix together",
        values: &[
            ("character", 4.0),
            ("threshold", -20.0),
            ("ratio", 3.0),
            ("attack", 25.0),
            ("release", 250.0),
            ("makeup", 4.0),
            ("sc_hpf", 1.0),
            ("sc_hpf_freq", 60.0),
            ("saturation", 0.3),
        ],
    },
];

/// The parameters a preset doesn't set itself: the sidechain routing, which depends on what
/// the session sends to the plugin, and SC listen, which is for monitoring, not the sound.
pub const KEPT: [&str; 2] = ["sidechain", "sc_listen"];
