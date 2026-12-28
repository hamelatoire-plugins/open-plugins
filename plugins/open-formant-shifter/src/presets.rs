//! The factory presets (ADR 0011).
//!
//! A preset is a list of parameter values by ID, in plain units (switches 0 or 1). Any
//! parameter a preset leaves out goes back to its default, so applying a preset always lands on
//! the same sound. The editor applies them through the host like any other knob move, so
//! they're undoable and automatable, and it shows a preset's name for as long as every
//! parameter still matches it.

use nice_plug::context::gui::GuiContext;
use nice_plug::prelude::*;

pub struct Preset {
    pub name: &'static str,
    pub description: &'static str,
    pub values: &'static [(&'static str, f32)],
}

pub const PRESETS: [Preset; 13] = [
    Preset {
        name: "Heavier Body",
        description: "The same note from a bigger bass, with the low end untouched",
        values: &[("formant", -15.0)],
    },
    Preset { name: "Lighter Body", description: "The same note from a smaller, tighter bass", values: &[("formant", 15.0)] },
    Preset {
        name: "Fifth Above",
        description: "A perfect fifth over the bass, tucked under it",
        values: &[("v1_on", 1.0), ("v1_interval", 7.0), ("v1_level", -8.0)],
    },
    Preset {
        name: "Octave Above",
        description: "An octave over the bass, for lines that need to cut through",
        values: &[("v1_on", 1.0), ("v1_interval", 12.0), ("v1_level", -6.0)],
    },
    Preset {
        name: "Power Chord",
        description: "A fifth and an octave over single notes",
        values: &[("v1_on", 1.0), ("v1_interval", 7.0), ("v1_level", -6.0), ("v2_on", 1.0), ("v2_interval", 12.0), ("v2_level", -8.0)],
    },
    Preset {
        name: "Third In Key",
        description: "A third above that stays in the key. Set Key and Scale to your song",
        values: &[("v1_on", 1.0), ("v1_interval", 4.0), ("v1_level", -6.0), ("snap", 1.0)],
    },
    Preset {
        name: "Triad In Key",
        description: "A third and a fifth above, both in the key, one on each side",
        values: &[
            ("v1_on", 1.0),
            ("v1_interval", 4.0),
            ("v1_level", -8.0),
            ("v1_pan", -0.6),
            ("v2_on", 1.0),
            ("v2_interval", 7.0),
            ("v2_level", -8.0),
            ("v2_pan", 0.6),
            ("snap", 1.0),
        ],
    },
    Preset {
        name: "Wide Double",
        description: "Two copies a few cents apart, left and right of a solid middle",
        values: &[
            ("v1_on", 1.0),
            ("v1_interval", 0.0),
            ("v1_cents", 9.0),
            ("v1_level", -7.0),
            ("v1_pan", -1.0),
            ("v2_on", 1.0),
            ("v2_interval", 0.0),
            ("v2_cents", -9.0),
            ("v2_level", -7.0),
            ("v2_pan", 1.0),
        ],
    },
    Preset {
        name: "Drop Tuning",
        description: "Everything two semitones down, the low end too",
        values: &[("pitch", -2.0), ("keep_low", 0.0)],
    },
    Preset {
        name: "Bass To Baritone",
        description: "An octave up with a small body, low end included",
        values: &[("pitch", 12.0), ("formant", 10.0), ("keep_low", 0.0)],
    },
    Preset {
        name: "Deeper Voice",
        description: "A voice from a larger throat, on the same notes",
        values: &[("formant", -18.0), ("keep_low", 0.0)],
    },
    Preset {
        name: "Smaller Voice",
        description: "A voice from a smaller throat, on the same notes",
        values: &[("formant", 20.0), ("keep_low", 0.0)],
    },
    Preset {
        name: "Backing Singers",
        description: "A third and a fifth over a voice, in the key and to the sides",
        values: &[
            ("keep_low", 0.0),
            ("v1_on", 1.0),
            ("v1_interval", 4.0),
            ("v1_level", -7.0),
            ("v1_pan", -0.5),
            ("v2_on", 1.0),
            ("v2_interval", 7.0),
            ("v2_level", -9.0),
            ("v2_pan", 0.5),
            ("snap", 1.0),
        ],
    },
];

/// The parameters a preset doesn't set itself: the MIDI control, which belongs to how the plugin
/// is played, and the key and scale, which belong to the song.
pub const KEPT: [&str; 4] = ["midi", "root", "key", "scale"];

impl Preset {
    /// The normalized value this preset gives the parameter, or `None` for one it keeps.
    ///
    /// # Safety
    ///
    /// `param` must point into parameters that are still alive.
    pub unsafe fn target(&self, id: &str, param: ParamPtr) -> Option<f32> {
        if KEPT.contains(&id) {
            return None;
        }
        unsafe {
            Some(match self.values.iter().find(|(i, _)| *i == id) {
                Some(&(_, plain)) => param.preview_normalized(plain),
                None => param.default_normalized_value(),
            })
        }
    }

    /// Whether every parameter matches this preset.
    pub fn matches(&self, params: &dyn Params) -> bool {
        params
            .param_map()
            .into_iter()
            .all(|(id, ptr, _)| unsafe { self.target(&id, ptr).is_none_or(|t| (ptr.unmodulated_normalized_value() - t).abs() < 1e-4) })
    }

    /// Sets every parameter through the host, as one gesture per parameter.
    pub fn apply(&self, params: &dyn Params, gui: &GuiContext) {
        for (id, ptr, _) in params.param_map() {
            unsafe {
                if let Some(t) = self.target(&id, ptr) {
                    gui.raw_begin_set_parameter(ptr);
                    gui.raw_set_parameter_normalized(ptr, t);
                    gui.raw_end_set_parameter(ptr);
                }
            }
        }
    }
}

/// The preset the parameters match, if any.
pub fn current(params: &dyn Params) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.matches(params))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Engine;
    use crate::FormantShifterParams;

    /// Sets the parameters the way the host would once the editor applies `preset`.
    fn load(params: &FormantShifterParams, preset: &Preset) {
        for (id, ptr, _) in params.param_map() {
            unsafe {
                if let Some(t) = preset.target(&id, ptr) {
                    ptr._internal_set_normalized_value(t);
                }
            }
        }
    }

    fn set_plain(params: &FormantShifterParams, id: &str, plain: f32) {
        let (_, ptr, _) = params.param_map().into_iter().find(|(i, _, _)| i == id).unwrap();
        unsafe { ptr._internal_set_normalized_value(ptr.preview_normalized(plain)) };
    }

    #[test]
    fn presets_name_real_parameters_in_range() {
        let params = FormantShifterParams::default();
        let map = params.param_map();
        for preset in &PRESETS {
            for &(id, plain) in preset.values {
                assert!(!KEPT.contains(&id), "{}: sets {id}, which presets keep", preset.name);
                let (_, ptr, _) = map.iter().find(|(i, _, _)| i == id).unwrap_or_else(|| panic!("{}: no parameter {id}", preset.name));
                let back = unsafe { ptr.preview_plain(ptr.preview_normalized(plain)) };
                assert!((back - plain).abs() <= plain.abs() * 1e-3 + 1e-3, "{}: {id} = {plain} comes back as {back}", preset.name);
            }
        }
        let mut names: Vec<_> = PRESETS.iter().map(|p| p.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), PRESETS.len(), "preset names repeat");
    }

    #[test]
    fn an_applied_preset_is_recognised_until_a_knob_moves() {
        let params = FormantShifterParams::default();
        assert!(current(&params).is_none());
        for preset in &PRESETS {
            load(&params, preset);
            assert_eq!(current(&params).map(|p| p.name), Some(preset.name));
            // The MIDI settings, the key and the scale don't count.
            set_plain(&params, "midi", 1.0);
            set_plain(&params, "root", 48.0);
            set_plain(&params, "key", 4.0);
            set_plain(&params, "scale", 1.0);
            assert_eq!(current(&params).map(|p| p.name), Some(preset.name));
        }
        set_plain(&params, "fine", 37.0);
        assert!(current(&params).is_none());
    }

    #[test]
    fn every_preset_plays_a_note_at_a_sane_level() {
        const SR: f32 = 48_000.0;
        for preset in &PRESETS {
            let params = FormantShifterParams::default();
            load(&params, preset);
            let settings = params.settings();
            let mut engine = Engine::new(SR);
            let mut energy = 0.0;
            for i in 0..SR as usize {
                let phase = std::f32::consts::TAU * 110.0 * i as f32 / SR;
                let x = 0.2 * (1..=6).map(|h| (phase * h as f32).sin() / h as f32).sum::<f32>();
                let y = engine.process([x, x], &settings);
                assert!(y.iter().all(|y| y.is_finite() && y.abs() < 2.0), "{}: {y:?}", preset.name);
                energy += y[0] * y[0];
            }
            assert!(energy > 100.0, "{} is nearly silent", preset.name);
        }
    }
}
