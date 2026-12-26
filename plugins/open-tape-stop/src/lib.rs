use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;

pub mod tape;

use tape::{Settings, TapeTransport, MAX_CHANNELS, MAX_SPIN_S, MAX_STOP_S, MIN_SPIN_S, MIN_STOP_S};

/// The controls, saved with the session. The footswitch is `stop`: on stops the tape, off
/// spins it back up, and off at rest is a bit-exact bypass (ADR 0001).
#[derive(Params)]
pub struct TapeStopParams {
    #[id = "stop"]
    pub stop: BoolParam,

    #[id = "stop_time"]
    pub stop_time: FloatParam,

    #[id = "curve"]
    pub curve: FloatParam,

    #[id = "spin_time"]
    pub spin_time: FloatParam,

    #[id = "output"]
    pub output: FloatParam,
}

impl Default for TapeStopParams {
    fn default() -> Self {
        let defaults = Settings::default();
        Self {
            stop: BoolParam::new("Stop", defaults.stopped),
            stop_time: FloatParam::new(
                "Stop time",
                defaults.stop_s,
                FloatRange::Linear { min: MIN_STOP_S, max: MAX_STOP_S },
            )
            .with_unit(" s")
            .with_step_size(0.01),
            curve: FloatParam::new("Curve", defaults.curve, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_step_size(0.01),
            spin_time: FloatParam::new(
                "Spin-up time",
                defaults.spin_s,
                FloatRange::Linear { min: MIN_SPIN_S, max: MAX_SPIN_S },
            )
            .with_unit(" s")
            .with_step_size(0.01),
            output: FloatParam::new("Output", 0.0, FloatRange::Linear { min: -24.0, max: 12.0 })
                .with_step_size(0.1)
                .with_unit(" dB")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
        }
    }
}

impl TapeStopParams {
    pub fn settings(&self) -> Settings {
        Settings {
            stopped: self.stop.value(),
            stop_s: self.stop_time.value(),
            spin_s: self.spin_time.value(),
            curve: self.curve.value(),
            output_gain: util::db_to_gain(self.output.value()),
        }
    }
}

pub struct TapeStop {
    params: Arc<TapeStopParams>,
    transport: Option<TapeTransport>,
}

impl Default for TapeStop {
    fn default() -> Self {
        Self { params: Arc::new(TapeStopParams::default()), transport: None }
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

impl Plugin for TapeStop {
    const NAME: &'static str = "Tape Stop";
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
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        // The tape reads what it has just recorded: nothing is delayed (ADR 0001).
        context.set_latency_samples(0);
        self.transport = Some(TapeTransport::new(buffer_config.sample_rate as f64));
        true
    }

    fn reset(&mut self) {
        if let Some(transport) = self.transport.as_mut() {
            transport.reset();
        }
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let Some(transport) = self.transport.as_mut() else {
            return ProcessStatus::Normal;
        };
        let settings = self.params.settings();
        let mut input = [0.0f32; MAX_CHANNELS];
        let mut output = [0.0f32; MAX_CHANNELS];
        for mut samples in buffer.iter_samples() {
            let channels = samples.len().min(MAX_CHANNELS);
            for c in 0..channels {
                input[c] = samples.get_mut(c).copied().unwrap_or(0.0);
            }
            transport.process(&settings, &input[..channels], &mut output[..channels]);
            for c in 0..channels {
                if let Some(sample) = samples.get_mut(c) {
                    *sample = output[c];
                }
            }
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for TapeStop {
    const CLAP_ID: &'static str = "com.hamelatoire.tape-stop";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A tape stop for bass: the transport slows to a halt, pitch falling with it, and spins back up");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Mono,
        ClapFeature::Stereo,
    ];
}

impl Vst3Plugin for TapeStop {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireTapeS";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx];
}

nice_export_clap!(TapeStop);
nice_export_vst3!(TapeStop);

#[cfg(test)]
conformance::conforms!(TapeStop);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_engine_defaults() {
        let params = TapeStopParams::default();
        let defaults = Settings::default();
        assert_eq!(params.settings(), Settings { output_gain: 1.0, ..defaults });
    }

    #[test]
    fn the_output_is_unity_at_zero_db() {
        assert_eq!(util::db_to_gain(0.0), 1.0);
    }
}
