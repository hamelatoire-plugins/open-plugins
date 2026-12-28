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

/// The gain, in dB, for the state at `index`, given the loudness measured for each. It is 0 until
/// both have been heard: with nothing to compare with, the state is left alone.
pub fn state_gain_db(loudness_db: &[Option<f32>; 2], index: usize) -> f32 {
    match (loudness_db[index], loudness_db[1 - index]) {
        (Some(audible), Some(other)) => match_gain_db(audible, other),
        _ => 0.0,
    }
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
        Self { compare: EnumParam::new("Compare", Compare::A), level_match: BoolParam::new("Level Match", true) }
    }
}

pub struct ComparatorPlugin {
    params: Arc<ComparatorParams>,
    /// Last measured loudness of each state, in dB, kept on the audio thread. `None` until the
    /// state has been heard.
    loudness_db: [Option<f32>; 2],
}

impl Default for ComparatorPlugin {
    fn default() -> Self {
        Self { params: Arc::new(ComparatorParams::default()), loudness_db: [None, None] }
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

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, _context: &mut impl ProcessContext<Self>) -> ProcessStatus {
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
        let loudness = rms_db(sum, count);
        // A pause says nothing about how loud the state is, so it keeps its last loudness.
        if loudness > FLOOR_DB {
            self.loudness_db[index] = Some(loudness);
        }

        let mut gain_db = 0.0;
        if self.params.level_match.value() {
            gain_db = state_gain_db(&self.loudness_db, index);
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
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::AudioEffect, ClapFeature::Stereo, ClapFeature::Utility];
}

impl Vst3Plugin for ComparatorPlugin {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireABCmp";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Tools];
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
    use nice_plug::context::process::{SendEventError, Transport};
    use nice_plug::context::PluginApi;

    const SR: f32 = 48_000.0;

    /// What the plugin sees of the host.
    struct Context {
        transport: Transport,
    }

    impl Context {
        fn new() -> Self {
            Self { transport: Transport::new(SR) }
        }
    }

    impl ActivateContext<ComparatorPlugin> for Context {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Clap
        }
        fn execute(&self, _: ()) {}
        fn set_latency_samples(&self, _: u32) {}
        fn set_current_voice_capacity(&self, _: u32) {}
    }

    impl ProcessContext<ComparatorPlugin> for Context {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Clap
        }
        fn execute_background(&self, _: ()) {}
        fn execute_gui(&self, _: ()) {}
        fn transport(&self) -> &Transport {
            &self.transport
        }
        fn next_event(&mut self) -> Option<NoteEvent<()>> {
            None
        }
        fn try_send_event(&mut self, _: NoteEvent<()>) -> Result<(), (NoteEvent<()>, SendEventError)> {
            Ok(())
        }
        fn set_latency_samples(&self, _: u32) {}
        fn request_restart(&self) {}
        fn set_current_voice_capacity(&self, _: u32) {}
    }

    /// Plays one block of `samples`, the same in both channels, and returns the left output.
    fn play(plugin: &mut ComparatorPlugin, context: &mut Context, samples: &[f32]) -> Vec<f32> {
        let (mut left, mut right) = (samples.to_vec(), samples.to_vec());
        let mut buffer = Buffer::default();
        // SAFETY: both channels are `samples.len()` long and outlive the buffer.
        unsafe {
            buffer.set_slices(samples.len(), |slices| {
                slices.clear();
                slices.extend([&mut left[..], &mut right[..]]);
            })
        };
        plugin.process(&mut buffer, &mut AuxiliaryBuffers { inputs: &mut [], outputs: &mut [] }, context);
        left
    }

    /// Sets a parameter as the host's automation does.
    fn set<T: Param>(param: &T, value: T::Plain) {
        // SAFETY: the parameter outlives the call, and nothing else uses it.
        unsafe { param.as_ptr()._internal_set_normalized_value(param.preview_normalized(value)) };
    }

    fn level(samples: &[f32]) -> f32 {
        rms_db(samples.iter().map(|x| (x * x) as f64).sum(), samples.len())
    }

    #[test]
    fn a_state_never_heard_leaves_the_other_alone() {
        let (mut plugin, mut context) = (ComparatorPlugin::default(), Context::new());
        assert_eq!(play(&mut plugin, &mut context, &[0.5; 256]), [0.5; 256]);
        set(&plugin.params.compare, Compare::B);
        let b = play(&mut plugin, &mut context, &[0.25; 256]);
        assert!((level(&b) - level(&[0.5; 256])).abs() < 0.01, "B came out at {} dB", level(&b));
    }

    #[test]
    fn a_pause_does_not_count_as_a_states_loudness() {
        let (mut plugin, mut context) = (ComparatorPlugin::default(), Context::new());
        play(&mut plugin, &mut context, &[0.5; 256]);
        play(&mut plugin, &mut context, &[0.0; 256]);
        set(&plugin.params.compare, Compare::B);
        let b = play(&mut plugin, &mut context, &[0.25; 256]);
        assert!((level(&b) - level(&[0.5; 256])).abs() < 0.01, "B came out at {} dB", level(&b));
    }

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
