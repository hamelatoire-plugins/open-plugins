//! The factory presets (ADR 0013).
//!
//! A preset is a list of parameter values by ID, in plain units (switches 0 or 1, choices by
//! their index). Any parameter a preset leaves out goes back to its default, except the ones in
//! `KEPT`, which stay where the user put them unless the preset names them. The editor applies
//! presets through the host like any other knob move, so they're undoable and automatable, and
//! it shows a preset's name for as long as every parameter still matches it.

use user_presets::Preset;

// Channel modes by index: 0 Stereo, 1 Left, 2 Right, 3 Mid, 4 Side.
pub const PRESETS: [Preset; 12] = [
    Preset {
        name: "Init",
        description: "Unity: everything back to its default, so the signal passes through untouched",
        values: &[("gain", 0.0), ("pan", 0.0), ("pan-law", 0.0), ("mute", 0.0), ("split-pan", 0.0), ("pan-left", -1.0), ("pan-right", 1.0)],
    },
    Preset {
        name: "Mono Check",
        description: "Sums to mono, to hear what cancels and what disappears on a mono speaker",
        values: &[("mono", 1.0)],
    },
    Preset { name: "Mid Only", description: "Only what's common to both sides, (L + R) / 2", values: &[("channel-mode", 3.0)] },
    Preset {
        name: "Side Only",
        description: "Only the difference between the sides, to hear the reverb, the wideners and any phase trouble",
        values: &[("channel-mode", 4.0)],
    },
    Preset { name: "Left Only", description: "The left channel on both sides", values: &[("channel-mode", 1.0)] },
    Preset { name: "Right Only", description: "The right channel on both sides", values: &[("channel-mode", 2.0)] },
    Preset { name: "Swap L/R", description: "Exchanges the left and right channels", values: &[("swap", 1.0)] },
    Preset {
        name: "Polarity Flip",
        description: "Inverts both channels' polarity, to check a track against another one",
        values: &[("invert-left", 1.0), ("invert-right", 1.0)],
    },
    Preset {
        name: "Bass Mono 120 Hz",
        description: "Makes everything below 120 Hz mono and cleans off any DC offset, for a tight low end",
        values: &[("bass-mono", 1.0), ("bass-mono-freq", 120.0), ("dc-filter", 1.0)],
    },
    Preset {
        name: "Headroom -6 dB",
        description: "Turns the track down 6 dB, to leave room on a bus or before a hot plugin",
        values: &[("gain", -6.0)],
    },
    Preset {
        name: "Wide 150%",
        description: "Raises the side by half, for a wider stereo image that keeps the centre",
        values: &[("width", 1.5)],
    },
    Preset { name: "Narrow 50%", description: "Halves the side, to pull a wide part in towards the centre", values: &[("width", 0.5)] },
];

/// The parameters a preset leaves where they are unless it names them: the track's level,
/// position and mute, which a "Mono Check" shouldn't undo.
pub const KEPT: [&str; 7] = ["gain", "pan", "pan-law", "mute", "split-pan", "pan-left", "pan-right"];
