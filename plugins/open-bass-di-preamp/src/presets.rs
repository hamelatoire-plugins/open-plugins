//! The factory presets.
//!
//! A preset is a list of parameter values by ID, in plain units (the voicing by its index: 0 Tight,
//! 1 Valve; the low cut too: 0 Off, 1 90 Hz, 2 120 Hz, 3 160 Hz). Any parameter a preset leaves out
//! goes back to its default. Each sets the level, so that a preset is about as loud as the bass it
//! is given
//! (`the_defaults_and_every_preset_are_about_as_loud_as_the_bass_they_are_given`).

use user_presets::Preset;

pub const PRESETS: [Preset; 7] = [
    Preset {
        name: "Clean DI",
        description: "Hardly any drive and no low cut, with a little body and attack: the bass as played, tidied up",
        values: &[("drive", 0.0), ("voicing", 1.0), ("low_cut", 0.0), ("grunt", 2.0), ("attack", 2.0), ("blend", 0.3), ("level", 0.0)],
    },
    Preset {
        name: "Warm Fingers",
        description: "Valve with a gentle drive and a low mid lift: rounds off finger playing without a fuzzy edge",
        values: &[
            ("drive", 0.3),
            ("voicing", 1.0),
            ("low_cut", 0.0),
            ("grunt", 1.5),
            ("mid", 2.5),
            ("mid_freq", 320.0),
            ("presence", -3.0),
            ("blend", 0.25),
            ("level", -10.0),
        ],
    },
    Preset {
        name: "Mid Push",
        description: "Valve with a strong lift at 700 Hz, so the bass is heard among guitars and on small speakers",
        values: &[("drive", 0.4), ("voicing", 1.0), ("low_cut", 1.0), ("mid", 6.0), ("mid_freq", 700.0), ("blend", 0.35), ("level", -6.5)],
    },
    Preset {
        name: "Pick Attack",
        description: "Tight, with the low mids scooped and the pick's edge brought up, over a clean low end",
        values: &[
            ("drive", 0.45),
            ("low_cut", 2.0),
            ("grunt", 3.0),
            ("mid", -4.0),
            ("mid_freq", 400.0),
            ("attack", 4.0),
            ("presence", 3.0),
            ("blend", 0.4),
            ("level", -7.5),
        ],
    },
    Preset {
        name: "Tight Grind",
        description: "Tight, driven hard with the lows kept out of the clipper and brought back clean underneath",
        values: &[("drive", 0.75), ("low_cut", 3.0), ("mid", 3.0), ("mid_freq", 900.0), ("attack", 2.0), ("blend", 0.45), ("level", -10.5)],
    },
    Preset {
        name: "Valve Breakup",
        description: "Valve pushed until every note breaks up, darker on top, with some clean bass for the fundamental",
        values: &[
            ("drive", 0.7),
            ("voicing", 1.0),
            ("low_cut", 1.0),
            ("mid", 2.0),
            ("mid_freq", 500.0),
            ("presence", -4.0),
            ("blend", 0.3),
            ("level", -12.5),
        ],
    },
    Preset {
        name: "Old Radio",
        description: "All drive and a narrow band of mids, with no clean bass: an effect for a fill or an intro",
        values: &[
            ("drive", 0.8),
            ("low_cut", 3.0),
            ("grunt", -12.0),
            ("mid", 12.0),
            ("mid_freq", 1_100.0),
            ("presence", -12.0),
            ("level", -16.0),
        ],
    },
];

/// The parameter a preset doesn't set: the bypass stays where the user put it.
pub const KEPT: [&str; 1] = ["bypass"];
