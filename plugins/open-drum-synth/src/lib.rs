use nice_plug::midi::Key;
use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;

pub mod kick;

use kick::Kick;

/// The MIDI note that plays the kick: C1 with middle C as C3, as most drum maps print it.
pub const KICK_NOTE: u8 = 36;

#[derive(Params)]
pub struct DrumSynthParams {
    /// The level of the output.
    #[id = "volume"]
    pub volume: FloatParam,
}

impl Default for DrumSynthParams {
    fn default() -> Self {
        Self {
            volume: FloatParam::new(
                "Volume",
                util::db_to_gain(0.0),
                FloatRange::Skewed {
                    min: util::db_to_gain(-60.0),
                    max: util::db_to_gain(6.0),
                    factor: FloatRange::gain_skew_factor(-60.0, 6.0),
                },
            )
            .with_smoother(SmoothingStyle::Logarithmic(20.0))
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_gain_to_db(1))
            .with_string_to_value(formatters::s2v_f32_gain_to_db()),
        }
    }
}

pub struct DrumSynth {
    params: Arc<DrumSynthParams>,
    kick: Kick,
}

impl Default for DrumSynth {
    fn default() -> Self {
        Self { params: Arc::new(DrumSynthParams::default()), kick: Kick::new(48_000.0) }
    }
}

impl DrumSynth {
    /// Writes the voices into the output from `from` to `to`, one sample at a time so the volume
    /// smoothes per sample. Allocates nothing.
    fn render(&mut self, buffer: &mut Buffer, from: usize, to: usize) {
        let channels = buffer.as_slice();
        for i in from..to {
            let gain = self.params.volume.smoothed.next();
            let sample = self.kick.next_sample() * gain;
            for channel in channels.iter_mut() {
                channel[i] = sample;
            }
        }
    }
}

impl Plugin for DrumSynth {
    const NAME: &'static str = "Open Drum Synth";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "https://github.com/hamelatoire-plugins/open-drum-synth";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: None,
        main_output_channels: NonZeroU32::new(2),
        aux_input_ports: &[],
        aux_output_ports: &[],
        names: PortNames {
            layout: Some("Stereo"),
            main_input: None,
            main_output: Some("Main"),
            aux_inputs: &[],
            aux_outputs: &[],
        },
    }];

    const MIDI_INPUT: MidiConfig = MidiConfig::Basic;
    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type Editor = ();
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        // No window yet: the first editor comes with the voices' controls (docs/design.md).
        None
    }

    fn activate(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.kick.set_sample_rate(buffer_config.sample_rate);
        true
    }

    fn reset(&mut self) {
        self.kick.reset();
        self.params.volume.smoothed.reset(self.params.volume.value());
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let block_len = buffer.samples();

        // Split the block at each event so a note lands on its exact sample.
        let mut from = 0;
        while let Some(event) = context.next_event() {
            let timing = (event.timing() as usize).min(block_len);
            if timing > from {
                self.render(buffer, from, timing);
                from = timing;
            }
            match event {
                NoteEvent::NoteOn { key: Key::Number(note), velocity, .. }
                    if note == KICK_NOTE =>
                {
                    self.kick.trigger(velocity);
                }
                _ => {}
            }
        }
        if block_len > from {
            self.render(buffer, from, block_len);
        }

        if self.kick.is_active() {
            ProcessStatus::KeepAlive
        } else {
            ProcessStatus::Normal
        }
    }
}

impl ClapPlugin for DrumSynth {
    const CLAP_ID: &'static str = "com.hamelatoire.drum-synth";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A drum synth with synthesised drum voices played from MIDI");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::Instrument, ClapFeature::DrumMachine, ClapFeature::Stereo];
}

impl Vst3Plugin for DrumSynth {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireDrms_";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Instrument, Vst3SubCategory::Drum];
}

nice_export_clap!(DrumSynth);
nice_export_vst3!(DrumSynth);

#[cfg(test)]
conformance::conforms!(DrumSynth);
