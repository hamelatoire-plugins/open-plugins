//! The factory presets (ADR 0011).
//!
//! A preset is a list of parameter values by ID, in plain units (switches 0 or 1, choices by
//! their index, a band's parameters with `_1`, `_2` or `_3` appended, low to high). Any
//! parameter a preset leaves out goes back to its default, so applying a preset always lands on
//! the same sound. The editor applies them through the host like any other knob move, so
//! they're undoable and automatable, and it shows a preset's name for as long as every
//! parameter still matches it.
//!
//! The thresholds are in dB on the detector's level: peak by default, RMS where a preset picks
//! it, which reads about 3 dB under the peak of a sine.

use user_presets::Preset;

pub const PRESETS: [Preset; 7] = [
    Preset {
        name: "Gentle Master Glue",
        description: "A dB or two of slow, soft-kneed RMS compression in each band, for a mix that holds together without sounding compressed",
        values: &[
            ("xover_low", 150.0), ("xover_high", 4_000.0), ("detection", 1.0),
            ("threshold_1", -22.0), ("ratio_1", 1.5), ("knee_1", 10.0), ("attack_1", 30.0), ("release_1", 300.0), ("makeup_1", 1.0),
            ("threshold_2", -20.0), ("ratio_2", 1.5), ("knee_2", 10.0), ("attack_2", 25.0), ("release_2", 250.0), ("makeup_2", 1.0),
            ("threshold_3", -22.0), ("ratio_3", 1.5), ("knee_3", 10.0), ("attack_3", 15.0), ("release_3", 200.0), ("makeup_3", 1.0),
        ],
    },
    Preset {
        name: "Broadcast Loudness",
        description: "Firm RMS compression in every band with plenty of makeup: a dense, even, loud sound for speech or a finished mix",
        values: &[
            ("xover_low", 200.0), ("xover_high", 3_000.0), ("detection", 1.0),
            ("threshold_1", -28.0), ("ratio_1", 4.0), ("knee_1", 6.0), ("attack_1", 15.0), ("release_1", 200.0), ("makeup_1", 6.0),
            ("threshold_2", -26.0), ("ratio_2", 4.0), ("knee_2", 6.0), ("attack_2", 8.0), ("release_2", 150.0), ("makeup_2", 6.0),
            ("threshold_3", -28.0), ("ratio_3", 4.0), ("knee_3", 6.0), ("attack_3", 3.0), ("release_3", 100.0), ("makeup_3", 6.0),
        ],
    },
    Preset {
        name: "De-Mud Low Mids",
        description: "Only the 200–600 Hz band compresses, and only when it builds up: clears boxy, muddy low mids while the lows and highs pass untouched",
        values: &[
            ("xover_low", 200.0), ("xover_high", 600.0),
            ("threshold_1", 0.0), ("ratio_1", 1.0),
            ("threshold_2", -30.0), ("ratio_2", 3.0), ("knee_2", 8.0), ("attack_2", 10.0), ("release_2", 120.0),
            ("threshold_3", 0.0), ("ratio_3", 1.0),
        ],
    },
    Preset {
        name: "Bass Tightener",
        description: "Holds everything under 150 Hz to a steady level with a release slow enough not to distort the low notes; the rest passes untouched",
        values: &[
            ("xover_low", 150.0), ("xover_high", 2_500.0), ("detection", 1.0),
            ("threshold_1", -26.0), ("ratio_1", 4.0), ("knee_1", 6.0), ("attack_1", 25.0), ("release_1", 180.0), ("makeup_1", 3.0),
            ("threshold_2", 0.0), ("ratio_2", 1.0),
            ("threshold_3", 0.0), ("ratio_3", 1.0),
        ],
    },
    Preset {
        name: "Vocal Smoother",
        description: "Calms a voice's proximity boom, evens out its body and catches harsh or sibilant peaks above 5 kHz with a fast attack",
        values: &[
            ("xover_low", 250.0), ("xover_high", 5_000.0),
            ("threshold_1", -28.0), ("ratio_1", 2.0), ("knee_1", 6.0), ("attack_1", 15.0), ("release_1", 150.0),
            ("threshold_2", -24.0), ("ratio_2", 2.5), ("knee_2", 8.0), ("attack_2", 8.0), ("release_2", 120.0), ("makeup_2", 2.0),
            ("threshold_3", -32.0), ("ratio_3", 4.0), ("knee_3", 4.0), ("attack_3", 0.5), ("release_3", 60.0),
        ],
    },
    Preset {
        name: "Drum Bus Punch",
        description: "Slow attacks let the kick, snare and cymbal hits through before each band clamps down, and fast releases bring the room back up",
        values: &[
            ("xover_low", 100.0), ("xover_high", 5_000.0),
            ("threshold_1", -22.0), ("ratio_1", 3.0), ("knee_1", 4.0), ("attack_1", 30.0), ("release_1", 120.0), ("makeup_1", 3.0),
            ("threshold_2", -22.0), ("ratio_2", 3.0), ("knee_2", 4.0), ("attack_2", 15.0), ("release_2", 80.0), ("makeup_2", 3.0),
            ("threshold_3", -24.0), ("ratio_3", 2.0), ("knee_3", 4.0), ("attack_3", 5.0), ("release_3", 60.0), ("makeup_3", 2.0),
        ],
    },
    Preset {
        name: "Parallel Squash",
        description: "Crushes every band hard and fast, then blends 40% of it under the dry sound: an exaggerated, detailed, in-your-face texture",
        values: &[
            ("xover_low", 90.0), ("xover_high", 2_500.0), ("mix", 0.4),
            ("threshold_1", -40.0), ("ratio_1", 10.0), ("knee_1", 0.0), ("attack_1", 3.0), ("release_1", 80.0), ("makeup_1", 14.0),
            ("threshold_2", -36.0), ("ratio_2", 10.0), ("knee_2", 0.0), ("attack_2", 2.0), ("release_2", 60.0), ("makeup_2", 12.0),
            ("threshold_3", -40.0), ("ratio_3", 10.0), ("knee_3", 0.0), ("attack_3", 1.0), ("release_3", 40.0), ("makeup_3", 14.0),
        ],
    },
];

/// The parameters a preset doesn't set itself: the output gain, which matches the plugin's
/// level to the session, and each band's solo and mute, which are for listening to one band.
pub const KEPT: [&str; 7] = ["output", "solo_1", "solo_2", "solo_3", "mute_1", "mute_2", "mute_3"];
