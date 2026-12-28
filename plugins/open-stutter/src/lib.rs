use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;

pub mod stutter;

use stutter::{Settings, Stutter, MAX_CHANNELS};

/// The rhythm's grid, as a length in beats (a quarter note is one beat).
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum DivisionParam {
    #[id = "4"]
    #[name = "1/4"]
    Quarter,
    #[id = "8"]
    #[name = "1/8"]
    Eighth,
    #[id = "16"]
    #[name = "1/16"]
    Sixteenth,
    #[id = "32"]
    #[name = "1/32"]
    ThirtySecond,
}

impl DivisionParam {
    pub fn beats(self) -> f32 {
        match self {
            Self::Quarter => 1.0,
            Self::Eighth => 0.5,
            Self::Sixteenth => 0.25,
            Self::ThirtySecond => 0.125,
        }
    }
}

#[derive(Params)]
pub struct StutterParams {
    #[id = "on"]
    pub on: BoolParam,

    #[id = "division"]
    pub division: EnumParam<DivisionParam>,

    /// The slice length as a fraction of the step.
    #[id = "slice"]
    pub slice: FloatParam,

    /// How much of each step stutters.
    #[id = "gate"]
    pub gate: FloatParam,

    /// How much of the highs the stutter replaces.
    #[id = "mix"]
    pub mix: FloatParam,
}

impl Default for StutterParams {
    fn default() -> Self {
        let d = Settings::default();
        Self {
            on: BoolParam::new("On", d.on),
            division: EnumParam::new("Division", DivisionParam::Sixteenth),
            slice: FloatParam::new("Slice", d.slice, FloatRange::Linear { min: 0.05, max: 1.0 })
                .with_value_to_string(formatters::v2s_f32_rounded(2)),
            gate: FloatParam::new("Gate", d.gate, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_value_to_string(formatters::v2s_f32_rounded(2)),
            mix: FloatParam::new("Mix", d.mix, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_value_to_string(formatters::v2s_f32_rounded(2)),
        }
    }
}

impl StutterParams {
    /// The engine's settings for one block, with the grid taken from the host's tempo (120 BPM
    /// when the host gives none).
    pub fn settings(&self, tempo: Option<f64>, sample_rate: f32) -> Settings {
        let bpm = tempo.filter(|t| *t > 0.0).unwrap_or(120.0) as f32;
        let beats = self.division.value().beats();
        Settings {
            on: self.on.value(),
            step_samples: beats * 60.0 / bpm * sample_rate,
            slice: self.slice.value(),
            gate: self.gate.value(),
            mix: self.mix.value(),
        }
    }
}

pub struct OpenStutter {
    params: Arc<StutterParams>,
    engine: Option<Stutter>,
    sample_rate: f32,
}

impl Default for OpenStutter {
    fn default() -> Self {
        Self { params: Arc::new(StutterParams::default()), engine: None, sample_rate: 48_000.0 }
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

impl Plugin for OpenStutter {
    const NAME: &'static str = "Open Stutter";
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
        // The stutter looks back at what has already played: nothing is delayed (ADR 0001).
        context.set_latency_samples(0);
        self.sample_rate = buffer_config.sample_rate;
        self.engine = Some(Stutter::new(self.sample_rate));
        true
    }

    fn reset(&mut self) {
        if let Some(engine) = self.engine.as_mut() {
            engine.reset();
        }
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        let Some(engine) = self.engine.as_mut() else {
            return ProcessStatus::Normal;
        };
        let transport = context.transport();
        let settings = self.params.settings(transport.tempo, self.sample_rate);
        // While the host plays, the steps are the song's. Otherwise they run on from where they are.
        if let Some(beats) = transport.pos_beats().filter(|_| transport.playing) {
            engine.follow(&settings, beats / self.params.division.value().beats() as f64);
        }

        let mut frame = [0.0f32; MAX_CHANNELS];
        for mut samples in buffer.iter_samples() {
            let channels = samples.len().min(MAX_CHANNELS);
            for (value, sample) in frame.iter_mut().zip(samples.iter_mut()) {
                // Non-finite input is silence.
                *value = if sample.is_finite() { *sample } else { 0.0 };
            }
            engine.process_frame(&settings, &mut frame[..channels]);
            for (sample, value) in samples.iter_mut().zip(&frame) {
                *sample = *value;
            }
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for OpenStutter {
    const CLAP_ID: &'static str = "com.hamelatoire.stutter";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A stutter and glitch for bass: repeats the highs on a rhythm, leaves the lows alone");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::AudioEffect, ClapFeature::Stereo, ClapFeature::Mono, ClapFeature::Glitch];
}

impl Vst3Plugin for OpenStutter {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireStut_";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Modulation];
}

nice_export_clap!(OpenStutter);
nice_export_vst3!(OpenStutter);

#[cfg(test)]
conformance::conforms!(OpenStutter);

#[cfg(test)]
mod tests {
    use super::*;
    use nice_plug::context::process::{SendEventError, Transport};
    use nice_plug::context::PluginApi;

    const SR: f32 = 48_000.0;
    /// 1/16 at 120 BPM.
    const STEP: usize = 6_000;

    /// What the plugin sees of the host.
    struct Context {
        transport: Transport,
    }

    impl Context {
        fn new() -> Self {
            Self { transport: Transport::new(SR) }
        }
    }

    impl ActivateContext<OpenStutter> for Context {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Clap
        }
        fn execute(&self, _: ()) {}
        fn set_latency_samples(&self, _: u32) {}
        fn set_current_voice_capacity(&self, _: u32) {}
    }

    impl ProcessContext<OpenStutter> for Context {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Clap
        }
        fn execute_background(&self, _: ()) {}
        fn execute_gui(&self, _: ()) {}
        fn transport(&self) -> &Transport {
            &self.transport
        }
        fn next_event(&mut self) -> Option<NoteEvent<()>> {
            None
        }
        fn try_send_event(&mut self, _: NoteEvent<()>) -> Result<(), (NoteEvent<()>, SendEventError)> {
            Ok(())
        }
        fn set_latency_samples(&self, _: u32) {}
        fn request_restart(&self) {}
        fn set_current_voice_capacity(&self, _: u32) {}
    }

    /// Plays one block of `samples`, the same in both channels, and returns the left output.
    fn play(plugin: &mut OpenStutter, context: &mut Context, samples: &[f32]) -> Vec<f32> {
        let (mut left, mut right) = (samples.to_vec(), samples.to_vec());
        let mut buffer = Buffer::default();
        // SAFETY: both channels are `samples.len()` long and outlive the buffer.
        unsafe {
            buffer.set_slices(samples.len(), |slices| {
                slices.clear();
                slices.extend([&mut left[..], &mut right[..]]);
            })
        };
        plugin.process(&mut buffer, &mut AuxiliaryBuffers { inputs: &mut [], outputs: &mut [] }, context);
        left
    }

    /// Sets a parameter as the host's automation does.
    fn set<T: Param>(param: &T, value: T::Plain) {
        // SAFETY: the parameter outlives the call, and nothing else uses it.
        unsafe { param.as_ptr()._internal_set_normalized_value(param.preview_normalized(value)) };
    }

    /// Noise through the plugin in 480-sample blocks, from `start` samples into the song.
    fn stutter(plugin: &mut OpenStutter, context: &mut Context, start: usize, blocks: usize) -> Vec<f32> {
        let mut noise = 1u32;
        let mut out = Vec::new();
        for block in 0..blocks {
            context.transport.playing = true;
            context.transport.tempo = Some(120.0);
            context.transport.pos_beats = Some((start + block * 480) as f64 / (4 * STEP) as f64);
            let input: Vec<f32> = (0..480)
                .map(|_| {
                    noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (noise >> 8) as f32 / (1 << 24) as f32 - 0.5
                })
                .collect();
            out.extend(play(plugin, context, &input));
        }
        out
    }

    fn ready(mix: f32) -> (OpenStutter, Context) {
        let (mut plugin, mut context) = (OpenStutter::default(), Context::new());
        let config = BufferConfig { sample_rate: SR, min_buffer_size: None, max_buffer_size: 480, process_mode: ProcessMode::Realtime };
        assert!(plugin.activate(&layout(2), &config, &mut context));
        set(&plugin.params.on, true);
        set(&plugin.params.mix, mix);
        (plugin, context)
    }

    #[test]
    fn the_steps_fall_on_the_songs_beats_wherever_playback_starts() {
        // The gate is open for the first half of each step, then shut after its 2 ms fade.
        let shut = STEP / 2 + 100;
        let ((mut wet, mut a), (mut dry, mut b)) = (ready(1.0), ready(0.0));
        for start in [2_000, 100_500, 6_000, 0] {
            let stuttered = stutter(&mut wet, &mut a, start, 60);
            let plain = stutter(&mut dry, &mut b, start, 60);
            let changed = |i: &usize| stuttered[*i] != plain[*i];
            // The fade that was running when playback jumped takes 2 ms too.
            let late = (100..stuttered.len()).filter(changed).filter(|i| (start + i) % STEP >= shut).count();
            assert_eq!(late, 0, "from sample {start}, {late} samples stuttered while the gate should be shut");
            assert!((0..stuttered.len()).filter(changed).count() > 5_000, "nothing stuttered from sample {start}");
        }
    }

    #[test]
    fn the_stutter_goes_on_through_a_tempo_change() {
        // The tempo climbs from 90 to 150 BPM a little every block, as a host's tempo ramp does.
        let ((mut wet, mut a), (mut dry, mut b)) = (ready(1.0), ready(0.0));
        let (mut beats, mut stuttered, mut late) = (0.0, 0, 0);
        for block in 0..400 {
            let tempo = 90.0 + block as f64 * 0.15;
            let input: Vec<f32> = (0..480).map(|i| ((block * 480 + i) as f32 * 0.3).sin()).collect();
            for context in [&mut a, &mut b] {
                context.transport.playing = true;
                context.transport.tempo = Some(tempo);
                context.transport.pos_beats = Some(beats);
            }
            let (x, y) = (play(&mut wet, &mut a, &input), play(&mut dry, &mut b, &input));
            for i in (0..480).filter(|&i| x[i] != y[i]) {
                stuttered += 1;
                // The gate is open for half a step, then takes up to 2 ms (0.03 of a step) to shut.
                late += (((beats + i as f64 * tempo / 60.0 / SR as f64) * 4.0).fract() > 0.55) as usize;
            }
            beats += 480.0 * tempo / 60.0 / SR as f64;
        }
        assert_eq!(late, 0, "samples stuttered while the gate should be shut");
        assert!(stuttered > 400 * 480 * 2 / 5, "only {stuttered} samples stuttered");
    }

    #[test]
    fn the_grid_follows_the_tempo() {
        let params = StutterParams { division: EnumParam::new("Division", DivisionParam::Quarter), ..Default::default() };
        let s = params.settings(Some(120.0), 48_000.0);
        assert!((s.step_samples - 24_000.0).abs() < 1.0);
        assert!(!s.on);
    }

    #[test]
    fn the_grid_falls_back_to_120_bpm() {
        let params = StutterParams { division: EnumParam::new("Division", DivisionParam::Eighth), ..Default::default() };
        let s = params.settings(None, 48_000.0);
        assert!((s.step_samples - 12_000.0).abs() < 1.0);
    }
}
