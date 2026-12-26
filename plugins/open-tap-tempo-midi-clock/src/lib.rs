//! Tap a tempo and send it out as MIDI clock. Skeleton: the audio passes through, the tap and
//! clock maths are in `tap` and `clock` and tested, and the MIDI output is not wired yet (see
//! docs/adr/0001-design.md for the open question on how it's sent).

use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;

pub mod clock;
pub mod tap;

pub struct TapTempoClock {
    params: Arc<TapTempoClockParams>,
    tap: tap::TapTempo,
    sample_rate: f32,
}

#[derive(Params)]
pub struct TapTempoClockParams {
    /// The tempo the taps give, or the value typed in when no taps have been made.
    #[id = "tempo"]
    pub tempo: FloatParam,
}

impl Default for TapTempoClockParams {
    fn default() -> Self {
        Self {
            tempo: FloatParam::new(
                "Tempo",
                120.0,
                FloatRange::Linear {
                    min: tap::MIN_BPM as f32,
                    max: tap::MAX_BPM as f32,
                },
            )
            .with_unit(" BPM")
            .with_step_size(0.1),
        }
    }
}

impl Default for TapTempoClock {
    fn default() -> Self {
        Self {
            params: Arc::new(TapTempoClockParams::default()),
            tap: tap::TapTempo::default(),
            sample_rate: 48_000.0,
        }
    }
}

impl Plugin for TapTempoClock {
    const NAME: &'static str = "Tap Tempo Clock";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: NonZeroU32::new(2),
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];

    const MIDI_OUTPUT: MidiConfig = MidiConfig::Basic;
    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type SysExMessage = ();
    type BackgroundTask = ();
    type Editor = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn activate(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.sample_rate = buffer_config.sample_rate;
        self.tap.reset();
        true
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        // Pass-through for now: the clock output is not written yet.
        // Non-finite input is silence.
        for sample in buffer.as_slice().iter_mut().flat_map(|channel| channel.iter_mut()) {
            if !sample.is_finite() {
                *sample = 0.0;
            }
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for TapTempoClock {
    const CLAP_ID: &'static str = "com.hamelatoire.tap-tempo-clock";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Tap a tempo and send it out as MIDI clock");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::AudioEffect, ClapFeature::Utility];
}

impl Vst3Plugin for TapTempoClock {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireTapCk";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Tools];
}

nice_export_clap!(TapTempoClock);
nice_export_vst3!(TapTempoClock);

#[cfg(test)]
conformance::conforms!(TapTempoClock);
