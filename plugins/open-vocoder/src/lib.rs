//! Open Vocoder: the parameters and the plugin. The engine is in `vocoder.rs` (ADR 0001), and the
//! window in `editor.rs`.

use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::Arc;

mod editor;
mod view;
pub mod vocoder;

use view::Shared;
use vocoder::{Settings, Vocoder, Wave, MAX_CHANNELS};

/// What the carrier is made of. The ids are saved in sessions.
#[derive(Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum CarrierWave {
    #[id = "saw"]
    #[name = "Saw"]
    Saw,
    #[id = "noise"]
    #[name = "Noise"]
    Noise,
    #[id = "saw-and-noise"]
    #[name = "Saw and noise"]
    SawAndNoise,
}

impl From<CarrierWave> for Wave {
    fn from(wave: CarrierWave) -> Self {
        match wave {
            CarrierWave::Saw => Wave::Saw,
            CarrierWave::Noise => Wave::Noise,
            CarrierWave::SawAndNoise => Wave::SawAndNoise,
        }
    }
}

#[derive(Params)]
pub struct VocoderParams {
    /// Dry/wet mix, above the clean lows. Zero is bit-transparent (ADR 0001).
    #[id = "mix"]
    pub mix: FloatParam,

    /// Output gain.
    #[id = "output"]
    pub output: FloatParam,

    #[id = "carrier-wave"]
    pub carrier_wave: EnumParam<CarrierWave>,

    /// The saw's pitch, in Hz. Noise has none.
    #[id = "carrier-pitch"]
    pub carrier_pitch: FloatParam,

    /// How fast each band opens, in ms.
    #[id = "attack"]
    pub attack: FloatParam,

    /// How fast each band closes, in ms.
    #[id = "release"]
    pub release: FloatParam,

    /// The crossover the input's own lows are kept below, in Hz (ADR 0001).
    #[id = "clean-lows"]
    pub clean_lows: FloatParam,
}

/// A control in Hz or ms whose middle is the geometric mean of its ends.
fn logarithmic(name: &'static str, default: f32, min: f32, max: f32) -> FloatParam {
    let factor = 0.5f32.ln() / (((min * max).sqrt() - min) / (max - min)).ln();
    FloatParam::new(name, default, FloatRange::Skewed { min, max, factor })
}

impl Default for VocoderParams {
    fn default() -> Self {
        Self {
            mix: FloatParam::new("Mix", 1.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(30.0))
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
            output: FloatParam::new(
                "Output",
                util::db_to_gain(0.0),
                FloatRange::Skewed {
                    min: util::db_to_gain(-30.0),
                    max: util::db_to_gain(12.0),
                    factor: FloatRange::gain_skew_factor(-30.0, 12.0),
                },
            )
            .with_smoother(SmoothingStyle::Logarithmic(50.0))
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_gain_to_db(1))
            .with_string_to_value(formatters::s2v_f32_gain_to_db()),
            carrier_wave: EnumParam::new("Carrier", CarrierWave::Saw),
            carrier_pitch: logarithmic("Carrier pitch", 110.0, 40.0, 400.0)
                .with_smoother(SmoothingStyle::Logarithmic(30.0))
                .with_unit(" Hz")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
            attack: logarithmic("Attack", 5.0, 1.0, 50.0).with_unit(" ms").with_value_to_string(formatters::v2s_f32_rounded(1)),
            release: logarithmic("Release", 40.0, 5.0, 500.0).with_unit(" ms").with_value_to_string(formatters::v2s_f32_rounded(0)),
            clean_lows: logarithmic("Clean lows", 150.0, 80.0, 250.0)
                .with_smoother(SmoothingStyle::Logarithmic(30.0))
                .with_unit(" Hz")
                .with_value_to_string(formatters::v2s_f32_rounded(0)),
        }
    }
}

pub struct OpenVocoder {
    params: Arc<VocoderParams>,
    editor_state: Arc<EguiEditorState>,
    shared: Arc<Shared>,
    engine: Option<Vocoder>,
}

impl Default for OpenVocoder {
    fn default() -> Self {
        Self {
            params: Arc::new(VocoderParams::default()),
            editor_state: editor::default_state(),
            shared: Arc::new(Shared::default()),
            engine: None,
        }
    }
}

impl Plugin for OpenVocoder {
    const NAME: &'static str = "Open Vocoder";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "https://github.com/hamelatoire-plugins/open-vocoder";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(1),
            ..AudioIOLayout::const_default()
        },
    ];

    const MIDI_INPUT: MidiConfig = MidiConfig::None;
    const SAMPLE_ACCURATE_AUTOMATION: bool = true;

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
        // Nothing looks ahead, so there is no latency to report (ADR 0001).
        context.set_latency_samples(0);
        self.shared.levels.set_channels(audio_io_layout.main_input_channels.map_or(2, |c| c.get() as usize));
        self.engine = Some(Vocoder::new(buffer_config.sample_rate));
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
        let params = &*self.params;
        let (mut input, mut output) = ([0.0f32; MAX_CHANNELS], [0.0f32; MAX_CHANNELS]);
        for mut channels in buffer.iter_samples() {
            let settings = Settings {
                mix: params.mix.smoothed.next(),
                output_gain: params.output.smoothed.next(),
                wave: params.carrier_wave.value().into(),
                pitch_hz: params.carrier_pitch.smoothed.next(),
                attack_ms: params.attack.value(),
                release_ms: params.release.value(),
                clean_lows_hz: params.clean_lows.smoothed.next(),
            };
            let count = channels.len().min(MAX_CHANNELS);
            let mut frame = [0.0; MAX_CHANNELS];
            for (x, sample) in frame.iter_mut().zip(channels.iter_mut()) {
                *x = *sample;
            }
            input = std::array::from_fn(|c| input[c].max(frame[c].abs()));
            engine.process(&settings, &mut frame[..count]);
            output = std::array::from_fn(|c| output[c].max(frame[c].abs()));
            for (x, sample) in frame.iter().zip(channels) {
                *sample = *x;
            }
        }
        self.shared.levels.store(input, output);
        self.shared.tell(engine);
        // The bands go on closing after the input stops, so never report silence.
        ProcessStatus::KeepAlive
    }
}

impl ClapPlugin for OpenVocoder {
    const CLAP_ID: &'static str = "com.hamelatoire.open-vocoder";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("A bass vocoder");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::AudioEffect, ClapFeature::Stereo, ClapFeature::Mono];
}

impl Vst3Plugin for OpenVocoder {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireVocod";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx];
}

nice_export_clap!(OpenVocoder);
nice_export_vst3!(OpenVocoder);

#[cfg(test)]
conformance::conforms!(OpenVocoder);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parameters_start_where_the_engine_does() {
        let params = VocoderParams::default();
        let from_params = Settings {
            mix: params.mix.value(),
            output_gain: params.output.value(),
            wave: params.carrier_wave.value().into(),
            pitch_hz: params.carrier_pitch.value(),
            attack_ms: params.attack.value(),
            release_ms: params.release.value(),
            clean_lows_hz: params.clean_lows.value(),
        };
        assert_eq!(from_params, Settings::default());
    }

    #[test]
    fn the_saved_ids_never_change() {
        let ids: Vec<String> = VocoderParams::default().param_map().into_iter().map(|(id, _, _)| id).collect();
        assert_eq!(ids, ["mix", "output", "carrier-wave", "carrier-pitch", "attack", "release", "clean-lows"]);
        assert_eq!(CarrierWave::ids(), Some(&["saw", "noise", "saw-and-noise"][..]));
    }
}
