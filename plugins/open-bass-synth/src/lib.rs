//! Open Bass Synth: a monophonic bass synth ported from the Open Bass Pedalboard's synth pedal
//! (ADR 0018, tracking and sound from ADR 0034). It follows the note's pitch and plays one of
//! eleven voices through an envelope-swept filter, at the note's own dynamics.

use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;

pub mod synth;

use synth::{Synth, SynthSettings, MAX_CHANNELS};

#[derive(Params)]
pub struct SynthParams {
    #[id = "on"]
    pub on: BoolParam,
    #[id = "dry"]
    pub dry: FloatParam,
    #[id = "level"]
    pub level: FloatParam,
    #[id = "sens"]
    pub sens: FloatParam,
    #[id = "ctrl"]
    pub ctrl: FloatParam,
    #[id = "voice"]
    pub voice: EnumParam<SynthVoice>,
}

/// The synth's voices (ADR 0018). The variant ids are saved in sessions; add new ones at the end,
/// in the same order as `synth::VOICES`.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum SynthVoice {
    #[id = "saw"]
    #[name = "Saw"]
    Saw,
    #[id = "square"]
    #[name = "Square"]
    Square,
    #[id = "sub_pulse"]
    #[name = "Sub pulse"]
    SubPulse,
    #[id = "twin_saw"]
    #[name = "Twin saw"]
    TwinSaw,
    #[id = "octave_stack"]
    #[name = "Octave stack"]
    OctaveStack,
    #[id = "squelch"]
    #[name = "Squelch"]
    Squelch,
    #[id = "wobble"]
    #[name = "Wobble"]
    Wobble,
    #[id = "chip"]
    #[name = "Chip"]
    Chip,
    #[id = "sweep_down"]
    #[name = "Sweep down"]
    SweepDown,
    #[id = "glide"]
    #[name = "Glide"]
    Glide,
    #[id = "ghost"]
    #[name = "Ghost"]
    Ghost,
}

fn percent(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_unit(" %")
        .with_value_to_string(formatters::v2s_f32_percentage(0))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

impl SynthParams {
    fn new() -> Self {
        // The defaults the pedalboard's `Settings` gives the synth (ADR 0018).
        Self {
            on: BoolParam::new("Synth", false),
            dry: percent("Synth dry", 0.0),
            level: percent("Synth level", 1.0),
            sens: percent("Synth sensitivity", 0.5),
            ctrl: percent("Synth control", 0.5),
            voice: EnumParam::new("Synth voice", SynthVoice::Saw),
        }
    }

    pub fn settings(&self) -> SynthSettings {
        SynthSettings {
            on: self.on.value(),
            dry: self.dry.value(),
            synth: self.level.value(),
            sens: self.sens.value(),
            ctrl: self.ctrl.value(),
            voice: self.voice.value() as usize,
        }
    }
}

#[derive(Params)]
pub struct BassSynthParams {
    #[nested(id_prefix = "synth", group = "Synth")]
    pub synth: SynthParams,
}

impl Default for BassSynthParams {
    fn default() -> Self {
        Self { synth: SynthParams::new() }
    }
}

/// A stereo or mono main bus. The synth is mixed into the input, as the pedalboard's pedal is.
const fn layout(channels: u32) -> AudioIOLayout {
    AudioIOLayout {
        main_input_channels: NonZeroU32::new(channels),
        main_output_channels: NonZeroU32::new(channels),
        names: PortNames { layout: None, main_input: Some("Input"), main_output: Some("Output"), aux_inputs: &[], aux_outputs: &[] },
        ..AudioIOLayout::const_default()
    }
}

pub struct OpenBassSynth {
    params: Arc<BassSynthParams>,
    /// Created in `activate()`, once the sample rate is known: no allocation in `process`.
    engine: Option<Synth>,
}

impl Default for OpenBassSynth {
    fn default() -> Self {
        Self { params: Arc::new(BassSynthParams::default()), engine: None }
    }
}

impl Plugin for OpenBassSynth {
    const NAME: &'static str = "Open Bass Synth";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[layout(2), layout(1)];

    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type Editor = ();
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn activate(
        &mut self,
        audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        // The synth adds no latency: its pitch check only reads past samples (ADR 0034).
        context.set_latency_samples(0);
        let _ = audio_io_layout;
        self.engine = Some(Synth::new(buffer_config.sample_rate));
        true
    }

    fn reset(&mut self) {
        if let Some(engine) = self.engine.as_mut() {
            engine.reset();
        }
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, _context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        let Some(engine) = self.engine.as_mut() else {
            return ProcessStatus::Normal;
        };
        engine.set(&self.params.synth.settings());
        for mut samples in buffer.iter_samples() {
            let channels = samples.len().min(MAX_CHANNELS);
            let mut frame = [0.0f32; MAX_CHANNELS];
            for (c, slot) in frame.iter_mut().enumerate().take(channels) {
                // Non-finite input is silence.
                *slot = samples.get_mut(c).copied().filter(|x| x.is_finite()).unwrap_or(0.0);
            }
            engine.process(&mut frame, channels);
            for (sample, out) in samples.into_iter().zip(frame) {
                *sample = out;
            }
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for OpenBassSynth {
    const CLAP_ID: &'static str = "com.hamelatoire.bass-synth";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("A bass synth that follows the note's pitch");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    // An effect, not an instrument: it plays from the audio it gets, and hosts may give an instrument none.
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::AudioEffect, ClapFeature::Synthesizer, ClapFeature::Mono];
}

impl Vst3Plugin for OpenBassSynth {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireBSyn1";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Synth];
}

nice_export_clap!(OpenBassSynth);
nice_export_vst3!(OpenBassSynth);

#[cfg(test)]
conformance::conforms!(OpenBassSynth);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_registers_as_an_effect_because_it_plays_from_audio() {
        assert_eq!(OpenBassSynth::MIDI_INPUT, MidiConfig::None, "an instrument would take notes");
        assert!(OpenBassSynth::AUDIO_IO_LAYOUTS.iter().all(|layout| layout.main_input_channels.is_some()));
        assert!(OpenBassSynth::CLAP_FEATURES.contains(&ClapFeature::AudioEffect));
        assert!(!OpenBassSynth::CLAP_FEATURES.contains(&ClapFeature::Instrument));
        assert!(OpenBassSynth::VST3_SUBCATEGORIES.contains(&Vst3SubCategory::Fx));
        assert!(!OpenBassSynth::VST3_SUBCATEGORIES.contains(&Vst3SubCategory::Instrument));
    }
}
