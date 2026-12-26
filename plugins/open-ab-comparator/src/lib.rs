//! Open A/B Comparator: a level-matched A/B switch.
//!
//! Skeleton. The audio passes through unchanged. The plugin measures the loudness of the
//! state that is audible (A or B) and keeps the last loudness it measured for the other one.
//! With level matching on, the audible state is turned by the difference, so switching does
//! not change how loud it sounds. See `docs/design.md`.

use nice_plug::prelude::*;
use std::sync::Arc;

/// The most the matcher will turn a state, either way, in dB.
pub const MATCH_LIMIT_DB: f32 = 24.0;

/// Loudness floor for a measurement, so silence doesn't produce -infinity.
pub const FLOOR_DB: f32 = -120.0;

/// The gain, in dB, that brings the audible state to the other state's loudness.
///
/// `audible_db` is the measured loudness of the state that is heard now, `other_db` the last
/// loudness measured for the state that is not. The result is clamped to `MATCH_LIMIT_DB`.
pub fn match_gain_db(audible_db: f32, other_db: f32) -> f32 {
    (other_db - audible_db).clamp(-MATCH_LIMIT_DB, MATCH_LIMIT_DB)
}

/// Turn a level in dB into a linear gain factor.
pub fn db_to_gain(db: f32) -> f32 {
    10.0_f32.powf(db / 20.0)
}

/// The loudness of a block of samples, as RMS in dB.
pub fn rms_db(sum_of_squares: f64, count: usize) -> f32 {
    if count == 0 {
        return FLOOR_DB;
    }
    let rms = (sum_of_squares / count as f64).sqrt();
    if rms <= 0.0 {
        FLOOR_DB
    } else {
        (20.0 * rms.log10()).max(FLOOR_DB as f64) as f32
    }
}

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
pub enum Compare {
    #[id = "a"]
    #[name = "A"]
    A,
    #[id = "b"]
    #[name = "B"]
    B,
}

#[derive(Params)]
pub struct ComparatorParams {
    /// Which state is audible.
    #[id = "compare"]
    pub compare: EnumParam<Compare>,

    /// Turn the audible state so both states sound equally loud.
    #[id = "match"]
    pub level_match: BoolParam,
}

impl Default for ComparatorParams {
    fn default() -> Self {
        Self {
            compare: EnumParam::new("Compare", Compare::A),
            level_match: BoolParam::new("Level Match", true),
        }
    }
}

pub struct ComparatorPlugin {
    params: Arc<ComparatorParams>,
    /// Last measured loudness of each state, in dB, kept on the audio thread.
    loudness_db: [f32; 2],
}

impl Default for ComparatorPlugin {
    fn default() -> Self {
        Self {
            params: Arc::new(ComparatorParams::default()),
            loudness_db: [FLOOR_DB, FLOOR_DB],
        }
    }
}

impl Plugin for ComparatorPlugin {
    const NAME: &'static str = "Open A/B Comparator";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "https://github.com/hamelatoire-plugins/open-ab-comparator";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: NonZeroU32::new(2),
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];

    const SAMPLE_ACCURATE_AUTOMATION: bool = true;

    type SysExMessage = ();
    type BackgroundTask = ();
    /// No editor yet: the skeleton has no window.
    type Editor = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let index = match self.params.compare.value() {
            Compare::A => 0,
            Compare::B => 1,
        };

        // Measure the audible state's loudness over this block (passthrough, so the input is
        // what is heard).
        let mut sum = 0.0_f64;
        let mut count = 0_usize;
        for channel in buffer.as_slice_immutable() {
            for sample in channel.iter() {
                let s = if sample.is_finite() { *sample as f64 } else { 0.0 };
                sum += s * s;
                count += 1;
            }
        }
        self.loudness_db[index] = rms_db(sum, count);

        let mut gain_db = 0.0;
        if self.params.level_match.value() {
            gain_db = match_gain_db(self.loudness_db[index], self.loudness_db[1 - index]);
        }
        let gain = db_to_gain(gain_db);
        for channel in buffer.as_slice() {
            for sample in channel.iter_mut() {
                // Non-finite input is silence.
                *sample = if sample.is_finite() { *sample * gain } else { 0.0 };
            }
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for ComparatorPlugin {
    const CLAP_ID: &'static str = "com.hamelatoire.open-ab-comparator";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("A level-matched A/B comparator");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Utility,
    ];
}

impl Vst3Plugin for ComparatorPlugin {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireABCmp";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Tools];
}

nice_export_clap!(ComparatorPlugin);
nice_export_vst3!(ComparatorPlugin);

#[cfg(test)]
conformance::conforms!(ComparatorPlugin, except: [
    (Rule::BlockSize, "a skeleton that matches the loudness of each host block, until docs/design.md's question 2 is settled"),
]);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn match_gain_brings_the_audible_state_to_the_other_one() {
        assert_eq!(match_gain_db(-6.0, -9.0), -3.0);
        assert_eq!(match_gain_db(-9.0, -6.0), 3.0);
        assert_eq!(match_gain_db(-9.0, -9.0), 0.0);
    }

    #[test]
    fn match_gain_is_limited() {
        assert_eq!(match_gain_db(FLOOR_DB, 0.0), MATCH_LIMIT_DB);
        assert_eq!(match_gain_db(0.0, FLOOR_DB), -MATCH_LIMIT_DB);
    }

    #[test]
    fn db_to_gain_is_unity_at_zero() {
        assert!((db_to_gain(0.0) - 1.0).abs() < 1e-6);
        assert!((db_to_gain(6.0206) - 2.0).abs() < 1e-3);
    }

    #[test]
    fn rms_of_a_full_scale_sine_is_minus_three_db() {
        // Mean square of a unit sine is 0.5, so RMS is 1/sqrt(2), about -3.01 dB.
        let db = rms_db(0.5 * 1000.0, 1000);
        assert!((db + 3.0103).abs() < 1e-3);
    }

    #[test]
    fn silence_and_empty_blocks_sit_at_the_floor() {
        assert_eq!(rms_db(0.0, 512), FLOOR_DB);
        assert_eq!(rms_db(0.0, 0), FLOOR_DB);
    }
}
