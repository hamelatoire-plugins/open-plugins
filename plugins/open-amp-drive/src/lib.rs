//! Open Amp Drive: an amp-style drive with a tone stack, as a VST3 and CLAP plugin.
//! Ported from the Open Bass Pedalboard's amp drive (ADR 0016).

use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;

pub mod drive;

use drive::{AmpDrive, DriveSettings};
use pedal_blocks::OVERSAMPLE_LATENCY;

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
        Self { params: Arc::new(AmpDriveParams::default()), drive: None, sample_rate: 48_000.0 }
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
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.sample_rate = buffer_config.sample_rate;
        // The same whether the drive is on or off, so it never changes (ADR 0001).
        context.set_latency_samples(OVERSAMPLE_LATENCY as u32);
        self.drive = Some(AmpDrive::new(self.sample_rate));
        true
    }

    fn reset(&mut self) {
        if let Some(drive) = self.drive.as_mut() {
            drive.reset();
        }
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, _context: &mut impl ProcessContext<Self>) -> ProcessStatus {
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
    const CLAP_DESCRIPTION: Option<&'static str> = Some("An amp-style drive with a bass, mid, treble and presence tone stack");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::Stereo, ClapFeature::Mono, ClapFeature::Distortion];
}

impl Vst3Plugin for AmpDrivePlugin {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireAmpD_";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Distortion];
}

nice_export_clap!(AmpDrivePlugin);
nice_export_vst3!(AmpDrivePlugin);

#[cfg(test)]
conformance::conforms!(AmpDrivePlugin);

#[cfg(test)]
mod tests {
    use super::drive::*;
    use super::*;
    use nice_plug::context::PluginApi;
    use pedal_blocks::Coeffs;
    use std::cell::Cell;

    const SR: f32 = 48_000.0;

    /// Plays `input` in both channels and returns the left output.
    fn play(settings: DriveSettings, input: &[f32]) -> Vec<f32> {
        let mut d = AmpDrive::new(SR);
        d.set(SR, &settings);
        let left = |&x: &f32| {
            let mut frame = [x, x];
            d.process(&mut frame);
            frame[0]
        };
        input.iter().map(left).collect()
    }

    #[test]
    fn off_is_a_bit_exact_bypass_delayed_by_the_latency() {
        let input: Vec<f32> = (0..500).map(|i| (i as f32 * 0.1).sin()).collect();
        let output = play(DriveSettings { on: false, ..DriveSettings::default() }, &input);
        assert_eq!(output[..OVERSAMPLE_LATENCY], [0.0; OVERSAMPLE_LATENCY]);
        assert_eq!(output[OVERSAMPLE_LATENCY..], input[..input.len() - OVERSAMPLE_LATENCY]);
    }

    struct Host(Cell<Option<u32>>);

    impl ActivateContext<AmpDrivePlugin> for Host {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Clap
        }
        fn execute(&self, _: ()) {}
        fn set_latency_samples(&self, samples: u32) {
            self.0.set(Some(samples));
        }
        fn set_current_voice_capacity(&self, _: u32) {}
    }

    #[test]
    fn activate_reports_the_oversamplers_latency() {
        let mut plugin = AmpDrivePlugin::default();
        let mut host = Host(Cell::new(None));
        let config = BufferConfig { sample_rate: SR, min_buffer_size: None, max_buffer_size: 512, process_mode: ProcessMode::Realtime };
        assert!(plugin.activate(&AmpDrivePlugin::AUDIO_IO_LAYOUTS[0], &config, &mut host));
        assert_eq!(host.0.get(), Some(OVERSAMPLE_LATENCY as u32));
    }

    /// The driven sound is as late as the clean bass beside it. The speaker low-pass adds its own
    /// phase shift, as it would at any sample rate, so this looks at the oversampler alone.
    #[test]
    fn the_clipper_is_as_late_as_the_clean_bass() {
        let mut os = pedal_blocks::Oversampler::new();
        let out: Vec<f32> =
            (0..200).map(|i| os.process(if i == 100 { 0.01 } else { 0.0 }, drive_curve, drive_antiderivative).abs()).collect();
        let peak = (0..out.len()).max_by(|&a, &b| out[a].total_cmp(&out[b])).unwrap();
        assert_eq!(peak - 100, OVERSAMPLE_LATENCY);
    }

    /// The level of a tone that ends on an exact bin of a `y.len()` point transform.
    fn bin_power(y: &[f32], bin: usize) -> f64 {
        let w = std::f64::consts::TAU * bin as f64 / y.len() as f64;
        let (re, im) = y.iter().enumerate().fold((0.0, 0.0), |(re, im), (i, &v)| {
            let (sin, cos) = (w * i as f64).sin_cos();
            (re + f64::from(v) * cos, im + f64::from(v) * sin)
        });
        2.0 * (re * re + im * im) / (y.len() * y.len()) as f64
    }

    /// Everything in `y` that is neither DC nor a harmonic of `bin`, in dB below the tone itself.
    fn alias_db(y: &[f32], bin: usize) -> f64 {
        let mean = y.iter().map(|&v| f64::from(v)).sum::<f64>() / y.len() as f64;
        let total = y.iter().map(|&v| (f64::from(v) - mean).powi(2)).sum::<f64>() / y.len() as f64;
        let harmonics: f64 = (1..).map(|h| h * bin).take_while(|&k| k < y.len() / 2).map(|k| bin_power(y, k)).sum();
        10.0 * ((total - harmonics).max(1e-20) / bin_power(y, bin)).log10()
    }

    #[test]
    fn a_hard_driven_high_note_aliases_far_less_than_the_bare_clipper() {
        // 4,995 Hz, on an exact bin that shares no factor with the length, into a hard drive.
        const N: usize = 4_096;
        const BIN: usize = 427;
        let tone = |i: usize| 10.0 * (std::f64::consts::TAU * (BIN * i) as f64 / N as f64).sin() as f32;
        let mut os = pedal_blocks::Oversampler::new();
        let bare: Vec<f32> = (0..2 * N).map(|i| drive_curve(tone(i))).collect();
        let oversampled: Vec<f32> = (0..2 * N).map(|i| os.process(tone(i), drive_curve, drive_antiderivative)).collect();
        let (bare, oversampled) = (alias_db(&bare[N..], BIN), alias_db(&oversampled[N..], BIN));
        assert!(oversampled < bare - 10.0, "oversampled {oversampled:.1} dB, bare {bare:.1} dB");
    }

    #[test]
    fn switching_on_or_off_does_not_click() {
        let mut d = AmpDrive::new(SR);
        let mut last = 0.0_f32;
        let mut jump = 0.0_f32;
        for i in 0..48_000 {
            // A 50 Hz sine, switched near its peaks.
            let x = 0.5 * (std::f32::consts::TAU * 50.0 * i as f32 / SR).sin();
            let on = !(20_250..30_250).contains(&i);
            d.set(SR, &DriveSettings { on, drive: 0.0, blend: 0.0, ..DriveSettings::default() });
            let mut frame = [x, x];
            d.process(&mut frame);
            if i > 10_000 {
                jump = jump.max((frame[0] - last).abs());
            }
            last = frame[0];
        }
        assert!(jump < 0.02, "a jump of {jump}");
    }

    #[test]
    fn tone_stack_moves_its_bands() {
        let d = DriveSettings::default();
        let at = |s: DriveSettings, band: usize, f: f32| drive_tone_stack(SR, &s)[band].magnitude_db(SR, f);
        assert!(at(DriveSettings { bass_db: 12.0, ..d }, 0, 25.0) > 10.0);
        assert!(
            at(DriveSettings { bass_db: 12.0, bass_low: true, ..d }, 0, 100.0) < at(DriveSettings { bass_db: 12.0, ..d }, 0, 100.0) - 2.0
        );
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
        d.set(SR, &DriveSettings { drive: 1.0, blend: 1.0, tight: 1.0, level_db: 12.0, bass_db: 12.0, ..DriveSettings::default() });
        for i in 0..SR as usize {
            let x = ((i as f32) * 0.01).sin() * 4.0;
            let mut frame = [x, -x];
            d.process(&mut frame);
            assert!(frame.iter().all(|v| v.is_finite()));
        }
    }
}
