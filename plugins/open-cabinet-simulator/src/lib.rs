//! Open Cabinet Simulator: the built-in bass cabinet from Open Bass Pedalboard (ADR 0040), as a
//! plugin of its own. It plays a speaker, enclosure and mic with no impulse response to load.

use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;

use pedal_blocks::Biquad;

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum CabTypeParam {
    #[id = "8x10"]
    #[name = "8x10"]
    EightTen,
    #[id = "4x10"]
    #[name = "4x10"]
    FourTen,
    #[id = "1x15"]
    #[name = "1x15"]
    OneFifteen,
    #[id = "2x12"]
    #[name = "2x12"]
    TwoTwelve,
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum CabEnclosureParam {
    #[id = "ported"]
    #[name = "Ported"]
    Ported,
    #[id = "sealed"]
    #[name = "Sealed"]
    Sealed,
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum CabMicParam {
    #[id = "on-near"]
    #[name = "On-axis near"]
    OnAxisNear,
    #[id = "on-far"]
    #[name = "On-axis far"]
    OnAxisFar,
    #[id = "off-near"]
    #[name = "Off-axis near"]
    OffAxisNear,
    #[id = "off-far"]
    #[name = "Off-axis far"]
    OffAxisFar,
}

/// Maps a parameter's index to its variant. The order matches `cabinet`'s index tables.
fn index_of_type(v: CabTypeParam) -> usize {
    match v {
        CabTypeParam::EightTen => 0,
        CabTypeParam::FourTen => 1,
        CabTypeParam::OneFifteen => 2,
        CabTypeParam::TwoTwelve => 3,
    }
}

fn index_of_enclosure(v: CabEnclosureParam) -> usize {
    match v {
        CabEnclosureParam::Ported => 0,
        CabEnclosureParam::Sealed => 1,
    }
}

fn index_of_mic(v: CabMicParam) -> usize {
    match v {
        CabMicParam::OnAxisNear => 0,
        CabMicParam::OnAxisFar => 1,
        CabMicParam::OffAxisNear => 2,
        CabMicParam::OffAxisFar => 3,
    }
}

#[derive(Params)]
pub struct CabinetParams {
    /// Off, the plugin passes the input through bit-exact.
    #[id = "on"]
    pub on: BoolParam,
    #[id = "cab-type"]
    pub cab_type: EnumParam<CabTypeParam>,
    #[id = "enclosure"]
    pub enclosure: EnumParam<CabEnclosureParam>,
    #[id = "mic"]
    pub mic: EnumParam<CabMicParam>,
    /// From 0 (dry) to 1 (cabinet).
    #[id = "mix"]
    pub mix: FloatParam,
    /// The gain after the mix, in dB.
    #[id = "level"]
    pub level: FloatParam,
}

impl Default for CabinetParams {
    fn default() -> Self {
        Self {
            on: BoolParam::new("Cabinet", true),
            // 4x10 ported, on-axis near: the cabinet the pedalboard plays with no file (ADR 0040).
            cab_type: EnumParam::new("Speaker", CabTypeParam::FourTen),
            enclosure: EnumParam::new("Enclosure", CabEnclosureParam::Ported),
            mic: EnumParam::new("Mic", CabMicParam::OnAxisNear),
            mix: FloatParam::new("Mix", 1.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(20.0))
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
            level: FloatParam::new(
                "Level",
                0.0,
                FloatRange::Linear { min: -24.0, max: 12.0 },
            )
            .with_smoother(SmoothingStyle::Linear(20.0))
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),
        }
    }
}

pub struct CabinetPlugin {
    params: Arc<CabinetParams>,
    sample_rate: f32,
    /// The cabinet's biquads, per channel: fixed arrays, so `process` never allocates.
    stages: [[Biquad; cabinet::MAX_STAGES]; 2],
    stage_count: usize,
    /// The settings the stages were last set to, so they're only recomputed when a choice changes.
    current: Option<(usize, usize, usize)>,
}

impl Default for CabinetPlugin {
    fn default() -> Self {
        let (coeffs, _) = cabinet::stages(
            cabinet::DEFAULT_TYPE,
            cabinet::DEFAULT_ENCLOSURE,
            cabinet::DEFAULT_MIC,
            48_000.0,
        );
        let biquad = Biquad::new(pedal_blocks::Coeffs::PASS);
        let mut stages = [[biquad; cabinet::MAX_STAGES]; 2];
        for channel in stages.iter_mut() {
            for (stage, c) in channel.iter_mut().zip(coeffs.iter()) {
                stage.set(*c);
            }
        }
        Self {
            params: Arc::new(CabinetParams::default()),
            sample_rate: 48_000.0,
            stages,
            stage_count: 0,
            current: None,
        }
    }
}

impl CabinetPlugin {
    /// Recomputes the cabinet's stages when the speaker, enclosure or mic changes. Runs on the
    /// audio thread, but computes into fixed arrays and keeps each biquad's state.
    fn update_stages(&mut self) {
        let key = (
            index_of_type(self.params.cab_type.value()),
            index_of_enclosure(self.params.enclosure.value()),
            index_of_mic(self.params.mic.value()),
        );
        if self.current == Some(key) {
            return;
        }
        let (coeffs, n) = cabinet::stages(key.0, key.1, key.2, self.sample_rate);
        for channel in self.stages.iter_mut() {
            for (stage, c) in channel.iter_mut().zip(coeffs.iter()) {
                stage.set(*c);
            }
        }
        self.stage_count = n;
        self.current = Some(key);
    }
}

impl Plugin for CabinetPlugin {
    const NAME: &'static str = "Open Cabinet Simulator";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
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
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.sample_rate = buffer_config.sample_rate;
        self.current = None;
        self.update_stages();
        true
    }

    fn reset(&mut self) {
        for channel in self.stages.iter_mut() {
            for stage in channel.iter_mut() {
                stage.reset();
            }
        }
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        self.update_stages();
        let on = self.params.on.value();
        for mut samples in buffer.iter_samples() {
            let mix = self.params.mix.smoothed.next();
            let gain = util::db_to_gain(self.params.level.smoothed.next());
            for (i, sample) in samples.iter_mut().enumerate().take(2) {
                // Non-finite input is silence, on or off.
                if !sample.is_finite() {
                    *sample = 0.0;
                }
                if !on {
                    continue;
                }
                let dry = *sample;
                let mut wet = dry;
                for stage in self.stages[i].iter_mut().take(self.stage_count) {
                    wet = stage.process(wet);
                }
                *sample = (dry * (1.0 - mix) + wet * mix) * gain;
            }
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for CabinetPlugin {
    const CLAP_ID: &'static str = "com.hamelatoire.cabinet-simulator";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A built-in bass cabinet: speaker, enclosure and mic, with no impulse response");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::Stereo, ClapFeature::Utility];
}

impl Vst3Plugin for CabinetPlugin {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireCabSm";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Tools];
}

nice_export_clap!(CabinetPlugin);
nice_export_vst3!(CabinetPlugin);

#[cfg(test)]
conformance::conforms!(CabinetPlugin);
