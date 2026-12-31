//! The factory presets. A preset lists plain values by parameter ID, and anything it leaves out goes
//! back to its default (`crates/presets`).

use user_presets::Preset;

/// Every value of one voice, so a change of a default doesn't change a preset.
macro_rules! preset {
    ($name:literal, $description:literal,
     v1: $on1:literal $delay1:literal $detune1:literal $level1:literal $pan1:literal,
     v2: $on2:literal $delay2:literal $detune2:literal $level2:literal $pan2:literal,
     v3: $on3:literal $delay3:literal $detune3:literal $level3:literal $pan3:literal,
     v4: $on4:literal $delay4:literal $detune4:literal $level4:literal $pan4:literal,
     drift: $timing:literal $pitch:literal, cuts: $low:literal $high:literal) => {
        Preset {
            name: $name,
            description: $description,
            values: &[
                ("v1_on", $on1),
                ("v1_delay", $delay1),
                ("v1_detune", $detune1),
                ("v1_level", $level1),
                ("v1_pan", $pan1),
                ("v2_on", $on2),
                ("v2_delay", $delay2),
                ("v2_detune", $detune2),
                ("v2_level", $level2),
                ("v2_pan", $pan2),
                ("v3_on", $on3),
                ("v3_delay", $delay3),
                ("v3_detune", $detune3),
                ("v3_level", $level3),
                ("v3_pan", $pan3),
                ("v4_on", $on4),
                ("v4_delay", $delay4),
                ("v4_detune", $detune4),
                ("v4_level", $level4),
                ("v4_pan", $pan4),
                ("timing_drift", $timing),
                ("pitch_drift", $pitch),
                ("low_cut", $low),
                ("high_cut", $high),
            ],
        }
    };
}

// Each voice: on, delay in ms, detune in cents, level in dB and pan from -1 to 1.
pub const PRESETS: [Preset; 8] = [
    preset!("Two More Takes", "One copy on each side of the take, a little loose: the starting sound",
        v1: 1.0 17.0 -9.0 -5.0 -0.8, v2: 1.0 26.0 7.0 -5.0 0.8, v3: 0.0 37.0 12.0 -8.0 -0.4, v4: 0.0 49.0 -14.0 -8.0 0.4,
        drift: 3.0 5.0, cuts: 120.0 12_000.0),
    preset!("Lead Voice Thickener", "One quiet copy just off the middle, close and nearly in tune, to fill out a lead",
        v1: 1.0 24.0 -5.0 -9.0 -0.15, v2: 0.0 31.0 5.0 -9.0 0.15, v3: 0.0 37.0 12.0 -8.0 -0.4, v4: 0.0 49.0 -14.0 -8.0 0.4,
        drift: 4.0 6.0, cuts: 180.0 9_000.0),
    preset!("Wide Chorus Vocal", "Four copies from side to side, for the voice in a chorus",
        v1: 1.0 15.0 -11.0 -7.0 -1.0, v2: 1.0 21.0 9.0 -7.0 1.0, v3: 1.0 33.0 6.0 -10.0 -0.5, v4: 1.0 41.0 -7.0 -10.0 0.5,
        drift: 5.0 7.0, cuts: 200.0 10_000.0),
    preset!("Tight Rhythm Guitars", "A copy hard on each side with little drift, for riffs that have to stay tight",
        v1: 1.0 12.0 -6.0 -3.0 -1.0, v2: 1.0 19.0 5.0 -3.0 1.0, v3: 0.0 37.0 12.0 -8.0 -0.4, v4: 0.0 49.0 -14.0 -8.0 0.4,
        drift: 1.5 3.0, cuts: 100.0 9_000.0),
    preset!("Strummed Acoustic Pair", "Two looser copies left and right, bright, with the low strings left to the take",
        v1: 1.0 22.0 -4.0 -4.0 -0.9, v2: 1.0 34.0 6.0 -5.0 0.9, v3: 0.0 37.0 12.0 -8.0 -0.4, v4: 0.0 49.0 -14.0 -8.0 0.4,
        drift: 6.0 4.0, cuts: 220.0 16_000.0),
    preset!("Small Group", "Four loose copies around the take, like friends singing the same line",
        v1: 1.0 28.0 -16.0 -5.0 -0.7, v2: 1.0 39.0 13.0 -5.0 0.7, v3: 1.0 52.0 21.0 -7.0 -0.25, v4: 1.0 67.0 -19.0 -7.0 0.3,
        drift: 14.0 15.0, cuts: 160.0 8_000.0),
    preset!("Old Tape Double", "One dark copy in the middle, late enough to hear",
        v1: 1.0 38.0 -3.0 -4.0 0.0, v2: 0.0 26.0 7.0 -5.0 0.8, v3: 0.0 37.0 12.0 -8.0 -0.4, v4: 0.0 49.0 -14.0 -8.0 0.4,
        drift: 4.0 8.0, cuts: 150.0 4_500.0),
    preset!("Steady Detune Spread", "One copy down and one up with no drift, for a synth or a clean guitar",
        v1: 1.0 11.0 -12.0 -4.0 -1.0, v2: 1.0 16.0 12.0 -4.0 1.0, v3: 0.0 37.0 12.0 -8.0 -0.4, v4: 0.0 49.0 -14.0 -8.0 0.4,
        drift: 0.0 0.0, cuts: 150.0 14_000.0),
];

/// The parameters a preset leaves where the user put them: how loud the take and the voices are.
pub const KEPT: [&str; 2] = ["dry", "voices"];
