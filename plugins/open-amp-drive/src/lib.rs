//! Open Amp Drive: an amp-style drive with a tone stack, as a VST3 and CLAP plugin.
//! Ported from the Open Bass Pedalboard's amp drive (ADR 0016).

use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;

pub mod dsp;
pub mod drive;

use drive::{AmpDrive, DriveSettings};

pub const DRIVE_MIN_DB: f32 = -24.0;
pub const DRIVE_MAX_DB: f32 = 24.0;

pub struct AmpDrivePlugin {
    params: Arc<AmpDriveParams>,
    /// Created in `activate()`, once the sample rate is known.
    drive: Option<AmpDrive>,
    sample_rate: f32,
}

#[derive(Params)]
pub struct AmpDriveParams {
    /// Whether the drive is on. Off, the sound passes bit-exact.
    #[id = "on"]
    pub on: BoolParam,
    /// The gain into the clipper, from 0 (1x) to 1 (60x).
    #[id = "drive"]
    pub drive: FloatParam,
    /// How much clean bass runs beside the drive, from 0 to 1.
    #[id = "blend"]
    pub blend: FloatParam,
    /// How much bass is cut before the clipper and put back after it, from 0 to 1.
    #[id = "tight"]
    pub tight: FloatParam,
    #[id = "level"]
    pub level: FloatParam,
    #[id = "bass"]
    pub bass: FloatParam,
    #[id = "mid"]
    pub mid: FloatParam,
    #[id = "treble"]
    pub treble: FloatParam,
    #[id = "presence"]
    pub presence: FloatParam,
    /// The Mid band at 1 kHz instead of 500 Hz.
    #[id = "mid-high"]
    pub mid_high: BoolParam,
    /// The Bass band at 40 Hz instead of 80 Hz.
    #[id = "bass-low"]
    pub bass_low: BoolParam,
}

fn db_string(db: f32) -> String {
    if db.abs() < 0.05 {
        "0.0 dB".to_owned()
    } else {
        format!("{db:+.1} dB")
    }
}

fn parse_db(text: &str) -> Option<f32> {
    text.trim().to_lowercase().trim_end_matches("db").trim().parse().ok()
}

fn unit_string(v: f32) -> String {
    format!("{:.0}%", v * 100.0)
}

impl Default for AmpDriveParams {
    fn default() -> Self {
        let d = DriveSettings::default();
        let db = |name: &str, value: f32| {
            FloatParam::new(name, value, FloatRange::Linear { min: DRIVE_MIN_DB, max: DRIVE_MAX_DB })
                .with_step_size(0.1)
                .with_value_to_string(Arc::new(db_string))
                .with_string_to_value(Arc::new(parse_db))
        };
        let unit = |name: &str, value: f32| {
            FloatParam::new(name, value, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_value_to_string(Arc::new(unit_string))
                .with_string_to_value(formatters::s2v_f32_percentage())
        };
        Self {
            on: BoolParam::new("On", d.on),
            drive: unit("Drive", d.drive),
            blend: unit("Blend", d.blend),
            tight: unit("Tight", d.tight),
            level: db("Level", d.level_db),
            bass: db("Bass", d.bass_db),
            mid: db("Mid", d.mid_db),
            treble: db("Treble", d.treble_db),
            presence: db("Presence", d.presence_db),
            mid_high: BoolParam::new("Mid 1 kHz", d.mid_high),
            bass_low: BoolParam::new("Bass 40 Hz", d.bass_low),
        }
    }
}

impl AmpDriveParams {
    pub fn settings(&self) -> DriveSettings {
        DriveSettings {
            on: self.on.value(),
            drive: self.drive.value(),
            blend: self.blend.value(),
            tight: self.tight.value(),
            level_db: self.level.value(),
            bass_db: self.bass.value(),
            mid_db: self.mid.value(),
            treble_db: self.treble.value(),
            presence_db: self.presence.value(),
            mid_high: self.mid_high.value(),
            bass_low: self.bass_low.value(),
        }
    }
}

impl Default for AmpDrivePlugin {
    fn default() -> Self {
        Self {
            params: Arc::new(AmpDriveParams::default()),
            drive: None,
            sample_rate: 48_000.0,
        }
    }
}

impl Plugin for AmpDrivePlugin {
    const NAME: &'static str = "Open Amp Drive";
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

    // No editor yet: the drive runs with the host's generic view.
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
        self.drive = Some(AmpDrive::new(self.sample_rate));
        true
    }

    fn reset(&mut self) {
        if let Some(drive) = self.drive.as_mut() {
            drive.reset();
        }
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let Some(drive) = self.drive.as_mut() else {
            return ProcessStatus::Normal;
        };
        // The parameters change the settings once per block; the coefficients are not
        // recomputed for each sample.
        drive.set(self.sample_rate, &self.params.settings());
        for mut samples in buffer.iter_samples() {
            let mut frame = [0.0_f32; 2];
            let channels = samples.len().min(2);
            for (i, slot) in frame.iter_mut().enumerate().take(channels) {
                if let Some(sample) = samples.get_mut(i) {
                    *slot = *sample;
                }
            }
            drive.process(&mut frame[..channels]);
            for (i, value) in frame.iter().enumerate().take(channels) {
                if let Some(sample) = samples.get_mut(i) {
                    *sample = *value;
                }
            }
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for AmpDrivePlugin {
    const CLAP_ID: &'static str = "com.hamelatoire.amp-drive";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("An amp-style drive with a bass, mid, treble and presence tone stack");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Mono,
        ClapFeature::Distortion,
    ];
}

impl Vst3Plugin for AmpDrivePlugin {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireAmpD_";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Distortion];
}

nice_export_clap!(AmpDrivePlugin);
nice_export_vst3!(AmpDrivePlugin);

#[cfg(test)]
mod tests {
    use super::drive::*;
    use super::dsp::Coeffs;

    const SR: f32 = 48_000.0;

    #[test]
    fn off_is_a_bit_exact_bypass() {
        let mut d = AmpDrive::new(SR);
        d.set(SR, &DriveSettings { on: false, ..DriveSettings::default() });
        let mut frame = [0.3_f32, -0.7];
        d.process(&mut frame);
        assert_eq!(frame, [0.3, -0.7]);
    }

    #[test]
    fn tone_stack_moves_its_bands() {
        let d = DriveSettings::default();
        let at = |s: DriveSettings, band: usize, f: f32| drive_tone_stack(SR, &s)[band].magnitude_db(SR, f);
        assert!(at(DriveSettings { bass_db: 12.0, ..d }, 0, 25.0) > 10.0);
        assert!(at(DriveSettings { bass_db: 12.0, bass_low: true, ..d }, 0, 100.0)
            < at(DriveSettings { bass_db: 12.0, ..d }, 0, 100.0) - 2.0);
        assert!((at(DriveSettings { mid_db: 9.0, ..d }, 1, 500.0) - 9.0).abs() < 0.2);
        assert!((at(DriveSettings { mid_db: 9.0, mid_high: true, ..d }, 1, 1_000.0) - 9.0).abs() < 0.2);
        assert!(at(DriveSettings { treble_db: 9.0, ..d }, 2, 10_000.0) > 8.0);
        assert!((at(DriveSettings { presence_db: 9.0, ..d }, 3, DRIVE_PRESENCE_HZ) - 9.0).abs() < 0.2);
    }

    #[test]
    fn a_pass_filter_is_flat() {
        assert!(Coeffs::PASS.magnitude_db(SR, 100.0).abs() < 1e-3);
    }

    #[test]
    fn stays_finite_at_the_extremes() {
        let mut d = AmpDrive::new(SR);
        d.set(
            SR,
            &DriveSettings { drive: 1.0, blend: 1.0, tight: 1.0, level_db: 12.0, bass_db: 12.0, ..DriveSettings::default() },
        );
        for i in 0..SR as usize {
            let x = ((i as f32) * 0.01).sin() * 4.0;
            let mut frame = [x, -x];
            d.process(&mut frame);
            assert!(frame.iter().all(|v| v.is_finite()));
        }
    }

    /// clap-validator's `param-conversions`, over more values.
    #[test]
    fn every_parameter_text_round_trips() {
        use super::AmpDriveParams;
        use nice_plug::prelude::*;

        let params = AmpDriveParams::default();
        for (id, ptr, _) in params.param_map() {
            for i in 0..=1000 {
                // SAFETY: the pointers point into `params`, which outlives this loop.
                let text = unsafe { ptr.normalized_value_to_string(i as f32 / 1000.0, true) };
                let back = unsafe { ptr.string_to_normalized_value(&text) }
                    .unwrap_or_else(|| panic!("{id} doesn't parse its own text {text:?}"));
                let again = unsafe { ptr.normalized_value_to_string(back, true) };
                assert_eq!(again, text, "{id} at {i}/1000");
            }
        }
    }
}
