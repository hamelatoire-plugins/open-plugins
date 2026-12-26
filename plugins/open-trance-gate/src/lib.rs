use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;

pub mod gate;

use gate::{step_at, Gate, STRAIGHT};

/// The parameters. `depth` is how far the closed steps drop (0 is a bit-exact bypass) and
/// `edge` the time the gain takes to move between steps.
#[derive(Params)]
pub struct TranceGateParams {
    #[id = "depth"]
    pub depth: FloatParam,
    #[id = "edge"]
    pub edge: FloatParam,
}

impl Default for TranceGateParams {
    fn default() -> Self {
        Self {
            depth: FloatParam::new("Depth", 1.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(30.0))
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
            edge: FloatParam::new("Edge", 3.0, FloatRange::Linear { min: 0.5, max: 20.0 })
                .with_unit(" ms")
                .with_step_size(0.1),
        }
    }
}

pub struct TranceGate {
    params: Arc<TranceGateParams>,
    gates: [Gate; 2],
    sample_rate: f32,
}

impl Default for TranceGate {
    fn default() -> Self {
        Self {
            params: Arc::new(TranceGateParams::default()),
            gates: [Gate::new(48_000.0, 3.0); 2],
            sample_rate: 48_000.0,
        }
    }
}

const fn layout(channels: u32) -> AudioIOLayout {
    AudioIOLayout {
        main_input_channels: NonZeroU32::new(channels),
        main_output_channels: NonZeroU32::new(channels),
        names: PortNames { layout: None, main_input: Some("Input"), main_output: Some("Output"), aux_inputs: &[], aux_outputs: &[] },
        ..AudioIOLayout::const_default()
    }
}

impl Plugin for TranceGate {
    const NAME: &'static str = "Open Trance Gate";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[layout(2), layout(1)];
    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    // No editor yet: the skeleton has no window (see the README).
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
        // Gains and one-pole smoothers only: nothing is delayed (ADR 0006 of Open Tremolo's family).
        context.set_latency_samples(0);
        self.sample_rate = buffer_config.sample_rate;
        let edge = self.params.edge.value();
        for gate in &mut self.gates {
            gate.set_edge(self.sample_rate, edge);
            gate.reset();
        }
        true
    }

    fn reset(&mut self) {
        for gate in &mut self.gates {
            gate.reset();
        }
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let transport = context.transport();
        let playing = transport.playing;
        let edge = self.params.edge.value();
        for gate in &mut self.gates {
            gate.set_edge(self.sample_rate, edge);
        }
        let beats_per_sample = transport.tempo.unwrap_or(120.0) / 60.0 / self.sample_rate as f64;
        let mut pos = transport.pos_beats().unwrap_or(0.0);

        for mut samples in buffer.iter_samples() {
            // The pattern follows the song only while the host plays; stopped, it runs from 0.
            let open = STRAIGHT[step_at(if playing { pos } else { 0.0 })];
            let depth = self.params.depth.smoothed.next();
            let channels = samples.len().min(2);
            for c in 0..channels {
                if let Some(sample) = samples.get_mut(c) {
                    let gain = self.gates[c].next(open, depth);
                    // Non-finite input is silence.
                    *sample = if sample.is_finite() { *sample * gain } else { 0.0 };
                }
            }
            if playing {
                pos += beats_per_sample;
            }
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for TranceGate {
    const CLAP_ID: &'static str = "com.hamelatoire.trance-gate";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("A tempo-synced trance gate for bass");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Gate,
        ClapFeature::Mono,
        ClapFeature::Stereo,
    ];
}

impl Vst3Plugin for TranceGate {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireTGate";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Modulation];
}

nice_export_clap!(TranceGate);
nice_export_vst3!(TranceGate);

#[cfg(test)]
conformance::conforms!(TranceGate);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults() {
        let p = TranceGateParams::default();
        assert_eq!(p.depth.default_plain_value(), 1.0);
        assert_eq!(p.edge.default_plain_value(), 3.0);
    }
}
