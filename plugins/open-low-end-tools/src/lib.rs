//! Open Low-End Tools: a rumble filter, a sub generator, harmonics for small speakers and a mono
//! low end. The parameters and the plugin's wiring; the sound is `engine.rs`.

use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::num::NonZeroU32;
use std::sync::atomic::Ordering;
use std::sync::{Arc, RwLock};

mod editor;
pub mod engine;
pub mod presets;
pub mod rumble;
pub mod voice;

use engine::{Engine, Settings};

/// The rumble filter's cutoff range, in Hz.
pub const RUMBLE_HZ: (f32, f32) = (15.0, 40.0);
/// The mono low end's crossover range, in Hz.
pub const MONO_HZ: (f32, f32) = (40.0, 300.0);
/// The range of the two level knobs, in dB.
pub const LEVEL_DB: (f32, f32) = (-24.0, 12.0);

/// The rumble filter's slope.
#[derive(Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slope {
    #[id = "12"]
    #[name = "12 dB/oct"]
    Db12,
    #[id = "24"]
    #[name = "24 dB/oct"]
    Db24,
}

#[derive(Params)]
pub struct LowEndParams {
    #[id = "rumble-on"]
    pub rumble_on: BoolParam,
    /// The rumble filter's cutoff.
    #[id = "rumble-freq"]
    pub rumble_freq: FloatParam,
    #[id = "rumble-slope"]
    pub rumble_slope: EnumParam<Slope>,
    #[id = "sub-on"]
    pub sub_on: BoolParam,
    /// The sub's level beside the note's.
    #[id = "sub-level"]
    pub sub_level: FloatParam,
    #[id = "harmonics-on"]
    pub harmonics_on: BoolParam,
    #[id = "harmonics-level"]
    pub harmonics_level: FloatParam,
    #[id = "mono-on"]
    pub mono_on: BoolParam,
    /// The low end below this is mono.
    #[id = "mono-freq"]
    pub mono_freq: FloatParam,
    /// The user preset last loaded or saved, so the menu still shows it after the editor or
    /// the project is reopened.
    #[persist = "user-preset"]
    pub user_preset: Arc<RwLock<String>>,
}

fn level(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: LEVEL_DB.0, max: LEVEL_DB.1 })
        .with_smoother(SmoothingStyle::Linear(20.0))
        .with_step_size(0.1)
        .with_unit(" dB")
        // Adding 0.0 turns -0.0 into 0.0.
        .with_value_to_string(Arc::new(|db| format!("{:.1}", (db * 10.0).round() / 10.0 + 0.0)))
}

fn frequency(name: &str, default: f32, (min, max): (f32, f32), digits: usize) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Skewed { min, max, factor: FloatRange::skew_factor(-1.0) })
        .with_smoother(SmoothingStyle::Logarithmic(30.0))
        .with_unit(" Hz")
        .with_value_to_string(formatters::v2s_f32_rounded(digits))
}

impl Default for LowEndParams {
    fn default() -> Self {
        let d = Settings::default();
        Self {
            rumble_on: BoolParam::new("Rumble Filter", d.rumble),
            rumble_freq: frequency("Rumble Cutoff", d.rumble_hz, RUMBLE_HZ, 1),
            rumble_slope: EnumParam::new("Rumble Slope", if d.rumble_steep { Slope::Db24 } else { Slope::Db12 }),
            sub_on: BoolParam::new("Sub", d.sub),
            sub_level: level("Sub Level", d.sub_db),
            harmonics_on: BoolParam::new("Harmonics", d.harmonics),
            harmonics_level: level("Harmonics Level", d.harmonics_db),
            mono_on: BoolParam::new("Mono Low End", d.mono),
            mono_freq: frequency("Mono Below", d.mono_hz, MONO_HZ, 0),
            user_preset: Arc::new(RwLock::new(String::new())),
        }
    }
}

impl LowEndParams {
    /// The parameters as the engine takes them, without their smoothing.
    pub fn settings(&self) -> Settings {
        Settings {
            rumble: self.rumble_on.value(),
            rumble_hz: self.rumble_freq.value(),
            rumble_steep: self.rumble_slope.value() == Slope::Db24,
            sub: self.sub_on.value(),
            sub_db: self.sub_level.value(),
            harmonics: self.harmonics_on.value(),
            harmonics_db: self.harmonics_level.value(),
            mono: self.mono_on.value(),
            mono_hz: self.mono_freq.value(),
        }
    }

    /// Moves the smoothed knobs one sample on.
    fn smooth(&self, s: &mut Settings) {
        s.rumble_hz = self.rumble_freq.smoothed.next();
        s.sub_db = self.sub_level.smoothed.next();
        s.harmonics_db = self.harmonics_level.smoothed.next();
        s.mono_hz = self.mono_freq.smoothed.next();
    }
}

/// What the audio thread hands to the editor, at the end of each block.
#[derive(Default)]
pub struct Shared {
    pub sample_rate: AtomicF32,
    /// The note the sub and the harmonics follow, in Hz, or 0 in a rest.
    pub note_hz: AtomicF32,
    /// Its peak level, in dB.
    pub note_db: AtomicF32,
    /// What the mono sum cancels of the low end, in dB, 0 or less.
    pub mono_loss_db: AtomicF32,
}

pub struct LowEndTools {
    params: Arc<LowEndParams>,
    editor_state: Arc<EguiEditorState>,
    shared: Arc<Shared>,
    /// Created in `activate`, once the sample rate is known.
    engine: Option<Engine>,
}

impl Default for LowEndTools {
    fn default() -> Self {
        Self {
            params: Arc::new(LowEndParams::default()),
            editor_state: editor::default_state(),
            shared: Arc::new(Shared::default()),
            engine: None,
        }
    }
}

const fn layout(channels: u32) -> AudioIOLayout {
    AudioIOLayout {
        main_input_channels: NonZeroU32::new(channels),
        main_output_channels: NonZeroU32::new(channels),
        ..AudioIOLayout::const_default()
    }
}

impl Plugin for LowEndTools {
    const NAME: &'static str = "Open Low-End Tools";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[layout(2), layout(1)];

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
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        // Every tool is a filter or an oscillator: nothing is delayed (ADR 0001).
        context.set_latency_samples(0);
        self.shared.sample_rate.store(buffer_config.sample_rate, Ordering::Relaxed);
        self.engine = Some(Engine::new(buffer_config.sample_rate, &self.params.settings()));
        true
    }

    fn reset(&mut self) {
        if let Some(engine) = self.engine.as_mut() {
            engine.reset(&self.params.settings());
        }
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, _context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        let Some(engine) = self.engine.as_mut() else {
            return ProcessStatus::Normal;
        };
        let mut settings = self.params.settings();
        for mut samples in buffer.iter_samples() {
            self.params.smooth(&mut settings);
            let channels = samples.len().min(2);
            let mut frame = [0.0; 2];
            for (x, sample) in frame.iter_mut().zip(samples.iter_mut()) {
                *x = *sample;
            }
            engine.process(&settings, &mut frame[..channels]);
            for (x, sample) in frame.iter().zip(samples.iter_mut()) {
                *sample = *x;
            }
        }
        if self.editor_state.is_open() {
            let (hz, db) = engine.note().unwrap_or_default();
            self.shared.note_hz.store(hz, Ordering::Relaxed);
            self.shared.note_db.store(db, Ordering::Relaxed);
            self.shared.mono_loss_db.store(engine.mono_loss_db(), Ordering::Relaxed);
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for LowEndTools {
    const CLAP_ID: &'static str = "com.hamelatoire.low-end-tools";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A rumble filter, a sub generator, harmonics for small speakers and a mono low end");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::AudioEffect, ClapFeature::Stereo, ClapFeature::Mono];
}

impl Vst3Plugin for LowEndTools {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireLowEn";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Tools];
}

nice_export_clap!(LowEndTools);
nice_export_vst3!(LowEndTools);

#[cfg(test)]
conformance::conforms!(LowEndTools);

#[cfg(test)]
mod tests;
