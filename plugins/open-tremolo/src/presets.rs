//! The factory presets (ADR 0011).
//!
//! A preset is a list of parameter values by ID, in plain units (switches 0 or 1, choices by
//! their index). Any parameter a preset leaves out goes back to its default, so applying a
//! preset always lands on the same sound. The editor applies them through the host like any
//! other knob move, so they're undoable and automatable, and it shows a preset's name for as
//! long as every parameter still matches it.

use user_presets::Preset;

// The choices by index. Mode: 0 tremolo, 1 auto-pan. Shape: 0 sine, 1 triangle, 2 square,
// 3 saw up, 4 saw down, 5 random. Sync rate: 2 = 2 bars, 3 = 1 bar, 8 = 1/4, 10 = 1/8 dotted,
// 11 = 1/8, 12 = 1/8 triplet, 14 = 1/16.
pub const PRESETS: [Preset; 14] = [
    Preset {
        name: "Gentle Sway",
        description: "A slow, shallow sine tremolo that just keeps a sustained part moving",
        values: &[("mode", 0.0), ("shape", 0.0), ("sync", 0.0), ("rate", 2.5), ("depth", 0.3)],
    },
    Preset {
        name: "Valve Throb",
        description: "The classic amp tremolo: a deep sine pulse at a medium speed",
        values: &[("mode", 0.0), ("shape", 0.0), ("sync", 0.0), ("rate", 5.5), ("depth", 0.7)],
    },
    Preset {
        name: "Harmonic Shimmer",
        description: "The lows and highs swap places, for a phasey, vocal wobble on guitar or keys",
        values: &[("mode", 0.0), ("shape", 0.0), ("sync", 0.0), ("rate", 4.5), ("depth", 0.75), ("harmonic", 1.0), ("crossover", 700.0)],
    },
    Preset {
        name: "Stereo Bounce",
        description: "A sine tremolo with the sides in opposition, so the sound bounces left and right",
        values: &[("mode", 0.0), ("shape", 0.0), ("sync", 0.0), ("rate", 3.0), ("depth", 0.8), ("stereo_phase", 180.0)],
    },
    Preset {
        name: "Eighth Chop",
        description: "A tempo-synced square that cuts the sound into eighth notes",
        values: &[("mode", 0.0), ("shape", 2.0), ("sync", 1.0), ("division", 11.0), ("depth", 0.9), ("smooth", 0.2)],
    },
    Preset {
        name: "Sixteenth Stutter",
        description: "A hard, fast, synced gate in sixteenths for pads and held chords",
        values: &[("mode", 0.0), ("shape", 2.0), ("sync", 1.0), ("division", 14.0), ("depth", 1.0), ("smooth", 0.05)],
    },
    Preset {
        name: "Dotted Gate",
        description: "Dotted-eighth chops that play against the beat",
        values: &[("mode", 0.0), ("shape", 2.0), ("sync", 1.0), ("division", 10.0), ("depth", 0.85), ("smooth", 0.15)],
    },
    Preset {
        name: "Quarter Pump",
        description: "A rising saw on every beat, like a kick ducking the track",
        values: &[("mode", 0.0), ("shape", 3.0), ("sync", 1.0), ("division", 8.0), ("depth", 0.8), ("smooth", 0.25)],
    },
    Preset {
        name: "Triplet Swing",
        description: "A triangle in eighth-note triplets that gives straight parts a shuffle",
        values: &[("mode", 0.0), ("shape", 1.0), ("sync", 1.0), ("division", 12.0), ("depth", 0.65)],
    },
    Preset {
        name: "Random Flicker",
        description: "A new level every cycle, rounded off and different on each side, like a failing bulb",
        values: &[("mode", 0.0), ("shape", 5.0), ("sync", 0.0), ("rate", 7.0), ("depth", 0.6), ("smooth", 0.35), ("stereo_phase", 90.0)],
    },
    Preset {
        name: "Slow Drift Pan",
        description: "An auto-pan that drifts across the stereo field over two bars",
        values: &[("mode", 1.0), ("shape", 0.0), ("sync", 1.0), ("division", 2.0), ("depth", 0.6)],
    },
    Preset {
        name: "Ping-Pong Pan",
        description: "A synced auto-pan that jumps between the sides on every beat",
        values: &[("mode", 1.0), ("shape", 2.0), ("sync", 1.0), ("division", 8.0), ("depth", 0.85), ("smooth", 0.3)],
    },
    Preset {
        name: "Opto Pulse",
        description: "A lamp and a photocell, as in an old amp: quick dips and slow swells",
        values: &[("mode", 0.0), ("shape", 0.0), ("sync", 0.0), ("rate", 4.0), ("depth", 0.7), ("optical", 1.0)],
    },
    Preset {
        name: "Steady Bass",
        description: "The top throbs while everything under 250 Hz holds still, so a bass line stays solid",
        values: &[
            ("mode", 0.0),
            ("shape", 0.0),
            ("sync", 0.0),
            ("rate", 4.0),
            ("depth", 0.6),
            ("optical", 1.0),
            ("steady_lows", 1.0),
            ("crossover", 250.0),
        ],
    },
];

/// The parameters a preset doesn't set itself: the global ones, which stay where the user
/// put them.
pub const KEPT: [&str; 1] = ["output"];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lfo::Rate;
    use crate::{DivisionParam, ModeParam, ShapeParam, TremoloParams};
    use nice_plug::prelude::*;
    use user_presets::current;

    /// Sets every parameter a preset sets, the way the host does when the editor applies it.
    fn load(params: &TremoloParams, preset: &Preset) {
        for (ptr, t) in preset.targets(params, &KEPT) {
            unsafe { ptr._internal_set_normalized_value(t) };
        }
    }

    fn set_plain<P: Param>(param: &P, value: P::Plain) {
        // SAFETY: the parameter outlives the call, and nothing else reads it meanwhile.
        unsafe { param.as_ptr()._internal_set_normalized_value(param.preview_normalized(value)) };
    }

    #[test]
    fn presets_name_real_parameters_in_range() {
        let params = TremoloParams::default();
        let map = params.param_map();
        let mut names: Vec<_> = PRESETS.iter().map(|p| p.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), PRESETS.len(), "preset names must be unique");
        for preset in &PRESETS {
            for &(id, plain) in preset.values {
                assert!(!KEPT.contains(&id), "{}: sets the kept parameter {id}", preset.name);
                let (_, ptr, _) = map.iter().find(|(i, _, _)| i == id).unwrap_or_else(|| panic!("{}: no parameter {id}", preset.name));
                let back = unsafe { ptr.preview_plain(ptr.preview_normalized(plain)) };
                assert!((back - plain).abs() <= plain.abs() * 1e-3 + 1e-3, "{}: {id} = {plain} comes back as {back}", preset.name);
            }
        }
    }

    #[test]
    fn applying_a_preset_sets_the_parameters() {
        let params = TremoloParams::default();
        let by_name = |name: &str| PRESETS.iter().find(|p| p.name == name).unwrap();

        set_plain(&params.output, -6.0);
        load(&params, by_name("Eighth Chop"));
        assert_eq!(params.shape.value(), ShapeParam::Square);
        assert_eq!(params.lfo_rate(), Rate::Sync(DivisionParam::Eighth.division()));
        assert!((params.depth.value() - 0.9).abs() < 1e-4);
        assert_eq!(params.output.value(), -6.0, "a preset keeps the output");

        load(&params, by_name("Ping-Pong Pan"));
        assert_eq!(params.mode.value(), ModeParam::Pan);
        assert_eq!(params.lfo_rate(), Rate::Sync(DivisionParam::Quarter.division()));

        // What a preset leaves out goes back to its default.
        load(&params, by_name("Harmonic Shimmer"));
        assert_eq!(params.mode.value(), ModeParam::Tremolo);
        assert!(params.harmonic.value());
        assert_eq!(params.stereo_phase.value(), 0.0);
        assert!((params.smooth.value() - 0.1).abs() < 1e-4);
        match params.lfo_rate() {
            Rate::Hz(hz) => assert!((hz - 4.5).abs() < 1e-3, "rate {hz}"),
            rate => panic!("expected a free rate, got {rate:?}"),
        }
    }

    #[test]
    fn the_presets_from_before_the_optical_response_and_steady_lows_leave_them_off() {
        // Sessions and user presets do too: an ID they don't hold keeps its default, which `defaults` checks.
        let params = TremoloParams::default();
        for preset in &PRESETS[..12] {
            set_plain(&params.optical, true);
            set_plain(&params.steady_lows, true);
            load(&params, preset);
            assert!(!params.optical.value() && !params.steady_lows.value(), "{}", preset.name);
        }
    }

    #[test]
    fn an_applied_preset_is_recognised_until_a_knob_moves() {
        let params = TremoloParams::default();
        assert!(current(&PRESETS, &params, &KEPT).is_none(), "the defaults are \"Custom\"");
        for preset in &PRESETS {
            load(&params, preset);
            assert_eq!(current(&PRESETS, &params, &KEPT).map(|p| p.name), Some(preset.name));
            // The output doesn't count.
            set_plain(&params.output, 3.0);
            assert_eq!(current(&PRESETS, &params, &KEPT).map(|p| p.name), Some(preset.name));
        }
        set_plain(&params.depth, 0.42);
        assert!(current(&PRESETS, &params, &KEPT).is_none());
    }
}
