//! The factory presets.
//!
//! A preset is a list of parameter values by ID, in plain units (switches 0 or 1, choices by
//! their index). Any parameter a preset leaves out goes back to its default. The editor applies
//! presets through the host like any other knob move, so they're undoable and automatable, and
//! it shows a preset's name for as long as every parameter still matches it.

use user_presets::Preset;

pub const PRESETS: [Preset; 10] = [
    Preset { name: "Init", description: "All four tools off: the sound passes through untouched", values: &[] },
    Preset {
        name: "Clean Rumble",
        description: "Takes the rumble under a bass away and leaves its lowest notes",
        values: &[("rumble-on", 1.0)],
    },
    Preset {
        name: "Sub Octave",
        description: "A sine an octave below the note, under it, with the rumble filtered out first",
        values: &[("rumble-on", 1.0), ("sub-on", 1.0), ("sub-level", -6.0)],
    },
    Preset {
        name: "Phone and Laptop",
        description: "Harmonics that carry the bass line on small speakers",
        values: &[("harmonics-on", 1.0), ("harmonics-level", 3.0)],
    },
    Preset {
        name: "Chords and Fast Lines",
        description: "Harmonics of the whole low end, with each note's attack kept clear",
        values: &[("harmonics-on", 1.0), ("harmonics-from", 1.0), ("harmonics-expand", 0.3)],
    },
    Preset {
        name: "Bass Without the Weight",
        description: "The bass line as harmonics alone, for small speakers and crowded mixes",
        values: &[
            ("harmonics-on", 1.0),
            ("harmonics-from", 1.0),
            ("harmonics-level", 3.0),
            ("harmonics-tone", 0.7),
            ("harmonics-low-cut", 60.0),
            ("low-end-level", -48.0),
        ],
    },
    Preset {
        name: "Full Mix",
        description: "Holds the low end down and brings its harmonics up, for more bass on small speakers and more headroom",
        values: &[
            ("harmonics-on", 1.0),
            ("harmonics-from", 1.0),
            ("harmonics-level", 3.0),
            ("harmonics-tone", 0.7),
            ("harmonics-low-cut", 120.0),
            ("low-end-level", -3.0),
            ("low-end-limit", -15.0),
            ("final-low-cut", 40.0),
        ],
    },
    Preset {
        name: "Mono Below 120 Hz",
        description: "Puts the low end in the centre and leaves the stereo above it",
        values: &[("mono-on", 1.0), ("mono-freq", 120.0)],
    },
    Preset {
        name: "Club System",
        description: "A steep rumble filter, a quiet sub and a mono low end",
        values: &[
            ("rumble-on", 1.0),
            ("rumble-freq", 25.0),
            ("rumble-slope", 1.0),
            ("sub-on", 1.0),
            ("sub-level", -12.0),
            ("mono-on", 1.0),
            ("mono-freq", 100.0),
        ],
    },
    Preset {
        name: "Every Speaker",
        description: "A little of everything: a sub for large speakers, harmonics for small ones, and a mono low end",
        values: &[
            ("rumble-on", 1.0),
            ("sub-on", 1.0),
            ("sub-level", -12.0),
            ("harmonics-on", 1.0),
            ("harmonics-level", -3.0),
            ("mono-on", 1.0),
        ],
    },
];

/// The parameters a preset leaves where they are: none.
pub const KEPT: [&str; 0] = [];
