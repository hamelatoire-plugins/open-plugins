//! A phase and polarity alignment plugin (VST3 and CLAP): the skeleton. It holds channel B
//! back behind channel A by a set delay, and can flip B's polarity. The analysis that finds
//! the delay and the polarity for you comes next; see `docs/design.md`.

use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;

pub mod alignment;
use alignment::Delay;

/// The most channel B can be held back, in ms. The plugin reports this as its latency, and the
/// latency never changes (`docs/design.md`, "Latency").
pub const MAX_DELAY_MS: f32 = 10.0;

#[derive(Params)]
pub struct PhaseParams {
    /// How far channel B is held back behind channel A, in ms.
    #[id = "delay"]
    pub delay: FloatParam,
    /// Flips channel B's polarity.
    #[id = "invert"]
    pub invert: BoolParam,
}

impl Default for PhaseParams {
    fn default() -> Self {
        Self {
            delay: FloatParam::new("Delay", 0.0, FloatRange::Linear { min: 0.0, max: MAX_DELAY_MS })
                .with_unit(" ms")
                .with_value_to_string(formatters::v2s_f32_rounded(2)),
            invert: BoolParam::new("Invert B", false),
        }
    }
}

pub struct PhaseAlignment {
    params: Arc<PhaseParams>,
    sample_rate: f32,
    /// Both delay lines are sized to `max_delay` when the plugin activates, so the audio thread
    /// never allocates.
    max_delay: usize,
    delay_a: Delay,
    delay_b: Delay,
}

impl Default for PhaseAlignment {
    fn default() -> Self {
        Self {
            params: Arc::new(PhaseParams::default()),
            sample_rate: 48_000.0,
            max_delay: 0,
            delay_a: Delay::new(0),
            delay_b: Delay::new(0),
        }
    }
}

/// Converts a delay in ms to whole samples, clamped to the most the plugin can hold back.
pub fn delay_samples(ms: f32, sample_rate: f32, max_delay: usize) -> usize {
    ((ms * sample_rate / 1000.0).round().max(0.0) as usize).min(max_delay)
}

/// A value the audio can use: NaN and infinities become silence.
#[inline]
fn finite(x: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

const fn stereo() -> AudioIOLayout {
    AudioIOLayout {
        main_input_channels: NonZeroU32::new(2),
        main_output_channels: NonZeroU32::new(2),
        aux_input_ports: &[],
        aux_output_ports: &[],
        names: PortNames { layout: None, main_input: None, main_output: None, aux_inputs: &[], aux_outputs: &[] },
    }
}

impl Plugin for PhaseAlignment {
    const NAME: &'static str = "Phase Alignment";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[stereo()];

    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    // No editor yet: the window comes in milestone 3 (docs/design.md).
    type Editor = ();
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn activate(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.sample_rate = buffer_config.sample_rate;
        self.max_delay = delay_samples(MAX_DELAY_MS, self.sample_rate, usize::MAX);
        self.delay_a = Delay::new(self.max_delay);
        self.delay_b = Delay::new(self.max_delay);
        // Reported once, here, and never again: a footswitch-style change would need a
        // restart in CLAP hosts (docs/design.md, "Latency").
        context.set_latency_samples(self.max_delay as u32);
        true
    }

    fn reset(&mut self) {
        self.delay_a.clear();
        self.delay_b.clear();
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let max = self.max_delay;
        let held_back = delay_samples(self.params.delay.value(), self.sample_rate, max);
        // Both channels are delayed by the full latency, and A by less of it, so B comes out
        // `held_back` samples behind A whatever the delay is set to.
        let delay_a = max - held_back;
        let delay_b = max;
        let invert = self.params.invert.value();

        for mut frame in buffer.iter_samples() {
            let a_in = finite(frame.get_mut(0).map_or(0.0, |s| *s));
            let b_in = finite(frame.get_mut(1).map_or(0.0, |s| *s));
            let b_in = if invert { -b_in } else { b_in };

            let a_out = self.delay_a.process(a_in, delay_a);
            let b_out = self.delay_b.process(b_in, delay_b);

            if let Some(s) = frame.get_mut(0) {
                *s = a_out;
            }
            if let Some(s) = frame.get_mut(1) {
                *s = b_out;
            }
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for PhaseAlignment {
    const CLAP_ID: &'static str = "com.hamelatoire.phase-alignment";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A phase and polarity alignment plugin for two mics or a DI and an amp");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::Utility, ClapFeature::Stereo];
}

impl Vst3Plugin for PhaseAlignment {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoirePhAl_";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Tools];
}

nice_export_clap!(PhaseAlignment);
nice_export_vst3!(PhaseAlignment);

#[cfg(test)]
conformance::conforms!(PhaseAlignment);
