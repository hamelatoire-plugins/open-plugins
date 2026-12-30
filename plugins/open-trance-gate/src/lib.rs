//! Open Trance Gate: the parameters and the plugin. The gate is `gate.rs` (ADR 0001), the slicer
//! `slicer.rs` (ADR 0002), and the window `editor.rs`.

use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::num::NonZeroU32;
use std::sync::Arc;

mod editor;
pub mod gate;
pub mod slicer;
pub mod song;
mod view;

use gate::{Gate, Pattern};
use slicer::{Order, Slicer};
use song::{Block, Song};
use view::Shared;

/// The parameters. `depth` is how far the closed steps drop (0 leaves the level alone, bit for bit)
/// and `edge` the time the gain takes to move between steps.
#[derive(Params)]
pub struct TranceGateParams {
    #[id = "pattern"]
    pub pattern: EnumParam<Pattern>,
    /// The order the bar's eighth notes play in, before the gate (ADR 0002).
    #[id = "slicer"]
    pub slicer: EnumParam<Order>,
    #[id = "depth"]
    pub depth: FloatParam,
    #[id = "edge"]
    pub edge: FloatParam,
}

impl Default for TranceGateParams {
    fn default() -> Self {
        Self {
            pattern: EnumParam::new("Pattern", Pattern::Straight),
            slicer: EnumParam::new("Slicer", Order::Off),
            depth: FloatParam::new("Depth", 1.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(30.0))
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
            edge: FloatParam::new("Edge", 3.0, FloatRange::Linear { min: 0.5, max: 20.0 }).with_unit(" ms").with_step_size(0.1),
        }
    }
}

pub struct TranceGate {
    params: Arc<TranceGateParams>,
    editor_state: Arc<EguiEditorState>,
    shared: Arc<Shared>,
    song: Song,
    /// `None` until `activate` gives the sample rate its buffer is sized for.
    slicer: Option<Slicer>,
    gates: [Gate; 2],
    sample_rate: f32,
}

impl Default for TranceGate {
    fn default() -> Self {
        Self {
            params: Arc::new(TranceGateParams::default()),
            editor_state: editor::default_state(),
            shared: Arc::new(Shared::default()),
            song: Song::default(),
            slicer: None,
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

    type Editor = editor::Editor;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        editor::create(self.editor_state.clone(), self.params.clone(), self.shared.clone())
    }

    fn activate(
        &mut self,
        audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        // The slicer only looks back (ADR 0002): nothing is delayed.
        context.set_latency_samples(0);
        self.shared.levels.set_channels(audio_io_layout.main_input_channels.map_or(2, |c| c.get() as usize));
        self.sample_rate = buffer_config.sample_rate;
        self.slicer = Some(Slicer::new(self.sample_rate));
        self.song.reset();
        let edge = self.params.edge.value();
        for gate in &mut self.gates {
            gate.set_edge(self.sample_rate, edge);
            gate.reset();
        }
        true
    }

    fn reset(&mut self) {
        self.song.reset();
        if let Some(slicer) = &mut self.slicer {
            slicer.reset();
        }
        for gate in &mut self.gates {
            gate.reset();
        }
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        let Some(slicer) = &mut self.slicer else {
            return ProcessStatus::Normal;
        };
        let block = Block::new(context.transport());
        let (pattern, order) = (self.params.pattern.value(), self.params.slicer.value());
        let edge = self.params.edge.value();
        for gate in &mut self.gates {
            gate.set_edge(self.sample_rate, edge);
        }

        let mut frame = [0.0f32; 2];
        let (mut last, mut input, mut output) = (None, [0.0f32; 2], [0.0f32; 2]);
        for (i, mut samples) in buffer.iter_samples().enumerate() {
            let place = self.song.next(&block, i);
            last = place;
            // Stopped, there is no bar to follow, so the sound passes.
            let open = place.is_none_or(|place| pattern.is_open(place.bar_beat));
            let depth = self.params.depth.smoothed.next();
            let channels = samples.len().min(frame.len());
            for (value, sample) in frame.iter_mut().zip(samples.iter_mut()) {
                // Non-finite input is silence.
                *value = if sample.is_finite() { *sample } else { 0.0 };
            }
            input = std::array::from_fn(|c| input[c].max(frame[c].abs()));
            slicer.process(place, block.beats_per_sample(), order, &mut frame[..channels]);
            for (((sample, value), gate), peak) in samples.iter_mut().zip(&frame).zip(&mut self.gates).zip(&mut output) {
                *sample = value * gate.next(open, depth);
                *peak = peak.max(sample.abs());
            }
        }
        self.shared.levels.store(input, output);
        self.shared.tell(last, &block, self.sample_rate, context.transport().tempo.is_some(), self.gates[0].gain(), slicer.missed());
        ProcessStatus::Normal
    }
}

impl ClapPlugin for TranceGate {
    const CLAP_ID: &'static str = "com.hamelatoire.trance-gate";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("A tempo-synced trance gate for bass");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::AudioEffect, ClapFeature::Gate, ClapFeature::Mono, ClapFeature::Stereo];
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
mod tests;
