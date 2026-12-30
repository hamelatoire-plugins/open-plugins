use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::num::NonZeroU32;
use std::sync::Arc;

mod editor;
pub mod freeze;
mod view;

use freeze::{Freeze, Settings, MAX_CHANNELS};
use view::{Shared, Watch};

#[derive(Params)]
pub struct FreezeParams {
    #[id = "on"]
    pub on: BoolParam,
    #[id = "level"]
    pub level: FloatParam,
    #[id = "dry"]
    pub dry: FloatParam,
    #[id = "swell"]
    pub swell: FloatParam,
    #[id = "octave"]
    pub octave: FloatParam,
    #[id = "octave_up"]
    pub octave_up: BoolParam,
}

fn percent(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_smoother(SmoothingStyle::Linear(30.0))
        .with_unit("%")
        .with_value_to_string(formatters::v2s_f32_percentage(0))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

impl Default for FreezeParams {
    fn default() -> Self {
        let d = Settings::default();
        Self {
            on: BoolParam::new("Freeze", d.on),
            level: percent("Freeze level", d.level),
            dry: percent("Freeze dry", d.dry),
            swell: FloatParam::new(
                "Freeze swell",
                d.swell_ms,
                FloatRange::Skewed { min: 10.0, max: 2_000.0, factor: FloatRange::skew_factor(-1.0) },
            )
            .with_smoother(SmoothingStyle::Linear(30.0))
            .with_unit(" ms")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),
            octave: percent("Freeze octave", d.octave),
            octave_up: BoolParam::new("Freeze octave up", d.octave_up),
        }
    }
}

impl FreezeParams {
    fn settings(&self) -> Settings {
        Settings {
            on: self.on.value(),
            level: self.level.value(),
            dry: self.dry.value(),
            swell_ms: self.swell.value(),
            octave: self.octave.value(),
            octave_up: self.octave_up.value(),
        }
    }
}

#[derive(Default, Params)]
pub struct FreezeBoard {
    #[nested(id_prefix = "freeze", group = "Freeze")]
    pub freeze: FreezeParams,
}

pub struct OpenFreeze {
    params: Arc<FreezeBoard>,
    editor_state: Arc<EguiEditorState>,
    shared: Arc<Shared>,
    /// What the window is told about.
    watch: Watch,
    /// Created in `activate()`, once the sample rate is known.
    engine: Option<Freeze>,
}

impl Default for OpenFreeze {
    fn default() -> Self {
        Self {
            params: Arc::new(FreezeBoard::default()),
            editor_state: editor::default_state(),
            shared: Arc::new(Shared::default()),
            watch: Watch::default(),
            engine: None,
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

impl Plugin for OpenFreeze {
    const NAME: &'static str = "Open Freeze";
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
        // Nothing is delayed: the freeze holds sound it has already heard (ADR 0045).
        context.set_latency_samples(0);
        let mut engine = Freeze::new(buffer_config.sample_rate);
        engine.set(&self.params.freeze.settings());
        engine.reset();
        self.engine = Some(engine);
        self.shared.levels.set_channels(audio_io_layout.main_output_channels.map_or(2, |c| c.get() as usize));
        self.watch = Watch::new(buffer_config.sample_rate);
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
        for mut samples in buffer.iter_samples() {
            let settings = params.freeze.settings();
            engine.set(&settings);
            let n = samples.len().min(MAX_CHANNELS);
            let mut frame = [0.0f32; MAX_CHANNELS];
            for (c, f) in frame.iter_mut().enumerate().take(n) {
                // Non-finite input is silence.
                *f = samples.get_mut(c).copied().filter(|x| x.is_finite()).unwrap_or(0.0);
            }
            input = std::array::from_fn(|c| input[c].max(frame[c].abs()));
            self.watch.hear(&self.shared, frame[0]);
            engine.process(&mut frame, n);
            output = std::array::from_fn(|c| output[c].max(frame[c].abs()));
            for (c, f) in frame.iter().enumerate().take(n) {
                *samples.get_mut(c).expect("channel within the layout") = *f;
            }
        }
        if self.editor_state.is_open() {
            self.shared.levels.store(input, output);
            self.watch.tell(&self.shared, engine);
        } else {
            self.watch.forget();
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for OpenFreeze {
    const CLAP_ID: &'static str = "com.hamelatoire.freeze";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("A bass freeze that loops whole periods of the note, with an octave layer");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::AudioEffect, ClapFeature::Stereo, ClapFeature::Mono];
}

impl Vst3Plugin for OpenFreeze {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireFreez";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx];
}

nice_export_clap!(OpenFreeze);
nice_export_vst3!(OpenFreeze);

#[cfg(test)]
conformance::conforms!(OpenFreeze);

#[cfg(test)]
mod tests {
    use super::freeze::{Freeze, PeriodFinder, Settings};

    const SR: f32 = 48_000.0;

    /// A sustained bass note: harmonics 1/k^1.3 for k = 1..8.
    fn bass_note(hz: f32, i: usize) -> f32 {
        let t = i as f32 / SR;
        (1..=8).map(|k| (std::f32::consts::TAU * hz * k as f32 * t).sin() / (k as f32).powf(1.3)).sum::<f32>() * 0.3
    }

    fn on(octave: f32, octave_up: bool) -> Settings {
        Settings { on: true, level: 1.0, dry: 0.0, swell_ms: 300.0, octave, octave_up }
    }

    #[test]
    fn period_finder_finds_bass_notes() {
        for hz in [30.0f32, 41.2, 55.0, 110.0] {
            let mut finder = PeriodFinder::new(SR);
            for (i, w) in finder.window.iter_mut().enumerate() {
                *w = bass_note(hz, i);
            }
            let period = finder.estimate();
            let expected = SR / hz;
            assert!((period - expected).abs() < 0.5, "{hz} Hz: period {period}, expected {expected}");
        }
    }

    #[test]
    fn held_loop_is_steady_at_bass_notes() {
        for hz in [30.0f32, 41.2, 55.0, 110.0] {
            let mut fr = Freeze::new(SR);
            fr.set(&Settings { on: false, ..on(0.0, false) });
            let listen = (0.5 * SR) as usize;
            for i in 0..listen {
                let mut f = [bass_note(hz, i), 0.0];
                fr.process(&mut f, 1);
            }
            fr.set(&on(0.0, false));
            // Let the swell finish, then measure the held sound's per-cycle level.
            let period = (SR / hz) as usize;
            let mut cycles = Vec::new();
            let start = (0.4 * SR) as usize;
            let mut acc = 0.0f32;
            let mut count = 0usize;
            for i in 0..(0.5 * SR) as usize {
                let mut f = [0.0f32, 0.0];
                fr.process(&mut f, 1);
                if i >= start {
                    acc += f[0] * f[0];
                    count += 1;
                    if count == period {
                        cycles.push((acc / period as f32).sqrt());
                        acc = 0.0;
                        count = 0;
                    }
                }
            }
            let (lo, hi) = cycles.iter().fold((f32::MAX, 0.0f32), |(l, h), &c| (l.min(c), h.max(c)));
            let ripple_db = 20.0 * (hi / lo.max(1e-9)).log10();
            assert!(ripple_db < 1.0, "{hz} Hz: held cycles ripple {ripple_db} dB");
        }
    }

    #[test]
    fn off_is_a_bit_exact_bypass() {
        let mut fr = Freeze::new(SR);
        fr.set(&Settings::default());
        for i in 0..10_000 {
            let x = bass_note(55.0, i);
            let mut f = [x, x];
            fr.process(&mut f, 2);
            assert_eq!(f, [x, x]);
        }
    }
}
