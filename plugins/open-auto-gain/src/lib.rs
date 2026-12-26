//! Open Auto Gain: keeps the level after a pedal as loud as the bass going into it (the
//! pedalboard's auto gain, ADR 0022 and ADR 0050 there). The main input is the signal after the
//! effects; the sidechain is the same signal before them, so the plugin can compare the two.

use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;

pub mod auto_gain;
pub mod dsp;

use auto_gain::AutoGain;

#[derive(Params)]
pub struct AutoGainParams {
    /// Whether the gain follows the level. Off, the plugin is a bit-exact bypass.
    #[id = "on"]
    pub on: BoolParam,
}

impl Default for AutoGainParams {
    fn default() -> Self {
        Self { on: BoolParam::new("Auto gain", true) }
    }
}

pub struct OpenAutoGain {
    params: Arc<AutoGainParams>,
    /// Created in `activate()`, once the sample rate is known.
    engine: Option<AutoGain>,
}

impl Default for OpenAutoGain {
    fn default() -> Self {
        Self { params: Arc::new(AutoGainParams::default()), engine: None }
    }
}

/// The main input and output with a sidechain input of the same width.
const fn layout(channels: u32, sidechain: &'static [NonZeroU32]) -> AudioIOLayout {
    AudioIOLayout {
        main_input_channels: NonZeroU32::new(channels),
        main_output_channels: NonZeroU32::new(channels),
        aux_input_ports: sidechain,
        names: PortNames {
            layout: None,
            main_input: Some("Input"),
            main_output: Some("Output"),
            aux_inputs: &["Dry reference"],
            aux_outputs: &[],
        },
        ..AudioIOLayout::const_default()
    }
}

impl Plugin for OpenAutoGain {
    const NAME: &'static str = "Open Auto Gain";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        layout(2, &[new_nonzero_u32(2)]),
        layout(1, &[new_nonzero_u32(1)]),
    ];

    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type Editor = ();
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        None
    }

    fn activate(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.engine = Some(AutoGain::new(buffer_config.sample_rate));
        true
    }

    fn reset(&mut self) {
        if let Some(engine) = self.engine.as_mut() {
            engine.reset();
        }
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let Some(engine) = self.engine.as_mut() else {
            return ProcessStatus::Normal;
        };
        engine.set(self.params.on.value());

        // Without a dry reference of the same width there's nothing to match, so the gain
        // stays at unity: the signal passes through unchanged.
        let reference = aux.inputs.first().map(|b| b.as_slice_immutable());
        let Some(reference) = reference.filter(|r| r.len() == buffer.channels()) else {
            return ProcessStatus::Normal;
        };

        let mut dry = [0.0f32; 2];
        let mut wet = [0.0f32; 2];
        for (i, mut samples) in buffer.iter_samples().enumerate() {
            let channels = samples.len().min(2);
            for c in 0..channels {
                // Non-finite input is silence.
                dry[c] = reference[c].get(i).copied().filter(|x| x.is_finite()).unwrap_or(0.0);
                wet[c] = samples.get_mut(c).copied().filter(|x| x.is_finite()).unwrap_or(0.0);
            }
            engine.listen_in(&dry[..channels]);
            let gain = engine.listen_out(&wet[..channels]);
            for c in 0..channels {
                if let Some(sample) = samples.get_mut(c) {
                    *sample = wet[c] * gain;
                }
            }
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for OpenAutoGain {
    const CLAP_ID: &'static str = "com.hamelatoire.auto-gain";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Keeps the level after a pedal as loud as the signal before it");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Utility,
        ClapFeature::Mono,
        ClapFeature::Stereo,
    ];
}

impl Vst3Plugin for OpenAutoGain {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireAGan_";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Tools];
}

nice_export_clap!(OpenAutoGain);
nice_export_vst3!(OpenAutoGain);

#[cfg(test)]
conformance::conforms!(OpenAutoGain);

#[cfg(test)]
mod tests {
    use super::auto_gain::{AutoGain, AUTO_GAIN_RANGE_DB};
    use std::f32::consts::TAU;

    const SR: f32 = 48_000.0;

    fn note(i: usize, gain: f32) -> (f32, f32) {
        let x = gain * (0.2 * (TAU * 55.0 * i as f32 / SR).sin() + 0.08 * (TAU * 110.0 * i as f32 / SR).sin());
        (x, x)
    }

    /// Runs the law over `seconds` with the wet signal `gain` times the dry one; returns the final gain in dB.
    fn settle(auto: &mut AutoGain, seconds: f32, wet_gain: f32) -> f32 {
        let n = (seconds * SR) as usize;
        for i in 0..n {
            let (dry, _) = note(i, 1.0);
            let (wet, _) = note(i, wet_gain);
            auto.listen_in(&[dry]);
            auto.listen_out(&[wet]);
        }
        auto.gain_db()
    }

    #[test]
    fn a_loud_signal_is_cut_back_towards_the_dry_level() {
        let mut auto = AutoGain::new(SR);
        auto.set(true);
        // The wet signal sits 12 dB too loud, so the gain should settle near -12 dB.
        let db = settle(&mut auto, 3.0, 10f32.powf(12.0 / 20.0));
        assert!((db + 12.0).abs() < 1.0, "{db}");
    }

    #[test]
    fn it_boosts_no_faster_than_six_db_a_second() {
        let mut auto = AutoGain::new(SR);
        auto.set(true);
        // The wet signal is 12 dB too quiet: after one second the gain is at most 6 dB up.
        let db = settle(&mut auto, 1.0, 10f32.powf(-12.0 / 20.0));
        assert!(db > 0.5 && db <= 6.0 + 1e-3, "{db}");
    }

    #[test]
    fn the_gain_stays_in_its_range() {
        let mut auto = AutoGain::new(SR);
        auto.set(true);
        let db = settle(&mut auto, 12.0, 10f32.powf(-60.0 / 20.0));
        assert!(db >= -AUTO_GAIN_RANGE_DB - 1e-3 && db <= AUTO_GAIN_RANGE_DB + 1e-3, "{db}");
    }

    #[test]
    fn off_is_a_bit_exact_unity_gain() {
        let mut auto = AutoGain::new(SR);
        auto.set(false);
        for i in 0..SR as usize {
            let (dry, _) = note(i, 1.0);
            let (wet, _) = note(i, 0.5);
            auto.listen_in(&[dry]);
            assert_eq!(auto.listen_out(&[wet]), 1.0);
        }
    }

    #[test]
    fn non_finite_input_is_flushed_not_propagated() {
        let mut auto = AutoGain::new(SR);
        auto.set(true);
        auto.listen_in(&[f32::NAN]);
        let g = auto.listen_out(&[f32::INFINITY]);
        assert!(g.is_finite());
    }
}
