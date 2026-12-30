use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::{Arc, Mutex};

pub mod damping;
pub mod decay;
mod editor;
pub mod filters;
pub mod frames;
pub mod loader;
pub mod predelay;
pub mod rooms;

use convolution::engine::{Engine, MAX_CHANNELS};
use convolution::ir::{MAX_START_MS, MIN_LENGTH_MS};
use decay::DECAY_MIN;
use filters::{Biquad, Coefficients, HIGH_CUT_MAX_HZ, HIGH_CUT_MIN_HZ, LOW_CUT_MAX_HZ, LOW_CUT_MIN_HZ};
use loader::Loader;
use predelay::{PreDelay, MAX_PREDELAY_MS};

/// The most of a response Length can keep: enough for a cathedral (ADR 0003).
pub const MAX_LENGTH_MS: f32 = 10_000.0;
/// How far Size can shrink or stretch the response.
pub const SIZE_RANGE: (f32, f32) = (0.5, 2.0);
/// How long a new response crossfades with the old one, in seconds.
const CROSSFADE_SECONDS: f32 = 0.03;
/// How often the filters' coefficients follow their smoothed cutoffs, in samples.
const FILTER_UPDATE: usize = 16;

/// The plugin's only background task: rebuild the engine from the file and the parameters.
#[derive(Clone, Copy, Debug)]
pub enum Task {
    Load,
}

#[derive(Params)]
pub struct ConvolutionReverbParams {
    /// The impulse response file, or `built-in:` and a built-in room's id (ADR 0014). Saved with the
    /// session and loaded again when it opens.
    #[persist = "ir-path"]
    pub ir_path: Mutex<String>,

    /// The convolved sound over the dry one.
    #[id = "mix"]
    pub mix: FloatParam,
    /// The gain after everything else.
    #[id = "output"]
    pub output: FloatParam,
    /// A high-pass filter on the convolved sound.
    #[id = "lowcut"]
    pub low_cut: FloatParam,
    /// A low-pass filter on the convolved sound.
    #[id = "highcut"]
    pub high_cut: FloatParam,
    /// How much of the response's start to skip.
    #[id = "start"]
    pub start: FloatParam,
    /// How much of the response to keep after Start.
    #[id = "length"]
    pub length: FloatParam,
    /// Scale the response to unit energy, so noise comes out at the level it went in.
    #[id = "normalize"]
    pub normalize: BoolParam,
    /// How long after the dry sound the reverb begins.
    #[id = "predelay"]
    pub predelay: FloatParam,
    /// The reverb time, as a share of the response's own.
    #[id = "decay"]
    pub decay: FloatParam,
    /// How far apart the reverb's left and right are: 0 is mono, 1 leaves them alone.
    #[id = "width"]
    pub width: FloatParam,
    /// How large the room is, as a share of the response's own size.
    #[id = "size"]
    pub size: FloatParam,
    /// How much sooner the highs die away than the lows.
    #[id = "damping"]
    pub damping: FloatParam,
}

/// The parameters the response is prepared with, rather than ones that act on the sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResponseShape {
    pub size: f32,
    pub decay: f32,
    pub damping: f32,
    pub start_ms: f32,
    pub length_ms: f32,
    pub normalize: bool,
}

impl ConvolutionReverbParams {
    /// How the response is to be prepared now. Real-time safe.
    pub fn response_shape(&self) -> ResponseShape {
        ResponseShape {
            size: self.size.value(),
            decay: self.decay.value(),
            damping: self.damping.value(),
            start_ms: self.start.value(),
            length_ms: self.length.value(),
            normalize: self.normalize.value(),
        }
    }
}

/// The text of a frequency. From 999.5 Hz it's in kHz, since it would round to "1000 Hz".
fn hertz_text(hz: f32) -> String {
    if hz >= 999.5 {
        format!("{:.1} kHz", hz / 1000.0)
    } else {
        format!("{hz:.0} Hz")
    }
}

/// The text of a length. From 999.5 ms it's in seconds, since it would round to "1000 ms".
fn length_text(ms: f32) -> String {
    if ms >= 999.5 {
        format!("{:.2} s", ms / 1000.0)
    } else {
        format!("{ms:.0} ms")
    }
}

/// The milliseconds in a text such as "340 ms", "2.5 s" or "340".
fn length_from_text(text: &str) -> Option<f32> {
    let text = text.trim().to_ascii_lowercase();
    if let Some(ms) = text.strip_suffix("ms") {
        return ms.trim().parse().ok();
    }
    match text.strip_suffix('s') {
        Some(seconds) => seconds.trim().parse::<f32>().ok().map(|s| s * 1000.0),
        None => text.parse().ok(),
    }
}

/// A cutoff that reads "Off" at `off_at`, and wherever its text would be the same as there: that
/// text would otherwise parse back to `off_at` and turn the filter off.
fn hertz(name: &str, default: f32, min: f32, max: f32, off_at: f32) -> FloatParam {
    let off_text = hertz_text(off_at);
    FloatParam::new(name, default, FloatRange::Skewed { min, max, factor: FloatRange::skew_factor(-1.0) })
        .with_smoother(SmoothingStyle::Logarithmic(30.0))
        .with_value_to_string(Arc::new(move |v| {
            let text = hertz_text(v);
            if text == off_text {
                "Off".to_owned()
            } else {
                text
            }
        }))
        .with_string_to_value(Arc::new(move |s| {
            let s = s.trim().trim_end_matches("Hz").trim();
            if s.eq_ignore_ascii_case("off") {
                return Some(off_at);
            }
            let s = s.trim_end_matches(['h', 'H', 'z', 'Z']).trim();
            match s.strip_suffix(['k', 'K']) {
                Some(k) => k.trim().parse::<f32>().ok().map(|v| v * 1000.0),
                None => s.parse().ok(),
            }
        }))
}

impl Default for ConvolutionReverbParams {
    fn default() -> Self {
        Self {
            ir_path: Mutex::new(String::new()),
            mix: FloatParam::new("Mix", 1.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(30.0))
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
            output: FloatParam::new(
                "Output",
                util::db_to_gain(0.0),
                FloatRange::Skewed {
                    min: util::db_to_gain(-24.0),
                    max: util::db_to_gain(24.0),
                    factor: FloatRange::gain_skew_factor(-24.0, 24.0),
                },
            )
            .with_smoother(SmoothingStyle::Logarithmic(30.0))
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_gain_to_db(1))
            .with_string_to_value(formatters::s2v_f32_gain_to_db()),
            low_cut: hertz("Low cut", LOW_CUT_MIN_HZ, LOW_CUT_MIN_HZ, LOW_CUT_MAX_HZ, LOW_CUT_MIN_HZ),
            high_cut: hertz("High cut", HIGH_CUT_MAX_HZ, HIGH_CUT_MIN_HZ, HIGH_CUT_MAX_HZ, HIGH_CUT_MAX_HZ),
            start: FloatParam::new("Start", 0.0, FloatRange::Skewed { min: 0.0, max: MAX_START_MS, factor: FloatRange::skew_factor(-1.5) })
                .with_unit(" ms")
                .with_value_to_string(Arc::new(|v| format!("{v:.1}"))),
            length: FloatParam::new(
                "Length",
                MAX_LENGTH_MS,
                FloatRange::Skewed { min: MIN_LENGTH_MS, max: MAX_LENGTH_MS, factor: FloatRange::skew_factor(-1.5) },
            )
            .with_value_to_string(Arc::new(length_text))
            .with_string_to_value(Arc::new(length_from_text)),
            normalize: BoolParam::new("Normalize", true),
            predelay: FloatParam::new(
                "Pre-delay",
                0.0,
                FloatRange::Skewed { min: 0.0, max: MAX_PREDELAY_MS, factor: FloatRange::skew_factor(-1.5) },
            )
            .with_unit(" ms")
            .with_value_to_string(Arc::new(|v| format!("{v:.1}"))),
            decay: FloatParam::new("Decay", 1.0, FloatRange::Linear { min: DECAY_MIN, max: 1.0 })
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
            width: FloatParam::new("Width", 1.0, FloatRange::Linear { min: 0.0, max: 2.0 })
                .with_smoother(SmoothingStyle::Linear(30.0))
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
            size: FloatParam::new(
                "Size",
                1.0,
                // With 100% in the middle.
                FloatRange::Skewed { min: SIZE_RANGE.0, max: SIZE_RANGE.1, factor: 0.5f32.ln() / (1.0f32 / 3.0).ln() },
            )
            .with_unit("%")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),
            damping: FloatParam::new("Damping", 0.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
        }
    }
}

pub struct ConvolutionReverb {
    params: Arc<ConvolutionReverbParams>,
    editor_state: Arc<EguiEditorState>,
    loader: Arc<Loader>,
    sample_rate: f32,
    /// The engine playing, and the one it replaced while they crossfade.
    engine: Option<Box<Engine>>,
    fading: Option<Box<Engine>>,
    fade_pos: usize,
    fade_len: usize,
    /// An engine done with, waiting for the mailbox's retired slot to be free.
    to_retire: Option<Box<Engine>>,
    /// As last seen, to notice when the engine needs rebuilding.
    shape: ResponseShape,
    predelay: PreDelay,
    /// Samples until the filters next follow their cutoffs, counted across blocks.
    filter_wait: usize,
    low: [Biquad; MAX_CHANNELS],
    high: [Biquad; MAX_CHANNELS],
    low_coefficients: Coefficients,
    high_coefficients: Coefficients,
}

impl Default for ConvolutionReverb {
    fn default() -> Self {
        let params = Arc::new(ConvolutionReverbParams::default());
        Self {
            loader: Arc::new(Loader::new(params.clone())),
            editor_state: editor::default_state(),
            sample_rate: 48_000.0,
            engine: None,
            fading: None,
            fade_pos: 0,
            fade_len: 1,
            to_retire: None,
            shape: params.response_shape(),
            predelay: PreDelay::new(48_000.0, 1),
            filter_wait: 0,
            low: [Biquad::default(); MAX_CHANNELS],
            high: [Biquad::default(); MAX_CHANNELS],
            low_coefficients: Coefficients::IDENTITY,
            high_coefficients: Coefficients::IDENTITY,
            params,
        }
    }
}

impl ConvolutionReverb {
    fn update_filters(&mut self) {
        let sr = self.sample_rate;
        self.low_coefficients = Coefficients::low_cut(self.params.low_cut.smoothed.next_step(FILTER_UPDATE as u32), sr);
        self.high_coefficients = Coefficients::high_cut(self.params.high_cut.smoothed.next_step(FILTER_UPDATE as u32), sr);
    }

    /// Hands a finished engine back to the loader, or keeps it until the mailbox has room.
    fn retire(&mut self, engine: Box<Engine>) {
        if let Err(engine) = self.loader.mailbox.retire(engine) {
            self.to_retire = Some(engine);
        }
    }

    /// Picks up a new engine, unless one is still fading out or waiting to be retired.
    fn swap_engine(&mut self) {
        if let Some(engine) = self.to_retire.take() {
            self.retire(engine);
        }
        if self.fading.is_some() || self.to_retire.is_some() {
            return;
        }
        if let Some(new) = self.loader.mailbox.take() {
            if let Some(old) = self.engine.replace(new) {
                self.fading = Some(old);
                self.fade_pos = 0;
            }
        }
    }
}

impl Plugin for ConvolutionReverb {
    const NAME: &'static str = "Open Convolution Reverb";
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

    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type Editor = editor::Editor;
    type SysExMessage = ();
    type BackgroundTask = Task;

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn task_executor(&mut self) -> TaskExecutor<Self> {
        let loader = self.loader.clone();
        Box::new(move |task| match task {
            Task::Load => loader.run(),
        })
    }

    fn editor(&mut self, async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        editor::create(self.editor_state.clone(), self.params.clone(), self.loader.clone(), async_executor)
    }

    fn activate(
        &mut self,
        audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.sample_rate = buffer_config.sample_rate;
        self.fade_len = ((CROSSFADE_SECONDS * self.sample_rate) as usize).max(1);
        let channels = audio_io_layout.main_output_channels.map_or(2, NonZeroU32::get) as usize;
        self.loader.sample_rate.store(self.sample_rate, std::sync::atomic::Ordering::Relaxed);
        self.loader.bus_channels.store(channels, std::sync::atomic::Ordering::Relaxed);
        // Not on the audio thread, so build the engine here and start with it: a session that's
        // opening (whose state was restored before this) plays its response from the first block.
        self.loader.build();
        self.shape = self.params.response_shape();
        if let Some(engine) = self.loader.mailbox.take() {
            self.engine = Some(engine);
        }
        self.fading = None;
        self.to_retire = None;
        self.loader.mailbox.collect();
        self.predelay = PreDelay::new(self.sample_rate, self.fade_len);
        self.filter_wait = 0;
        self.params.low_cut.smoothed.reset(self.params.low_cut.value());
        self.params.high_cut.smoothed.reset(self.params.high_cut.value());
        self.update_filters();
        true
    }

    fn reset(&mut self) {
        if let Some(engine) = self.engine.as_mut() {
            engine.reset();
        }
        if let Some(old) = self.fading.take() {
            self.retire(old);
        }
        for f in self.low.iter_mut().chain(self.high.iter_mut()) {
            f.reset();
        }
        self.predelay.reset();
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        let shape = self.params.response_shape();
        if shape != self.shape {
            self.shape = shape;
            self.loader.request(|| context.execute_background(Task::Load));
        }
        self.swap_engine();
        let Some(mut engine) = self.engine.take() else {
            return ProcessStatus::Normal;
        };
        let mut fading = self.fading.take();

        let delay = (self.params.predelay.value() / 1000.0 * self.sample_rate).round() as usize;

        for mut samples in buffer.iter_samples() {
            if self.filter_wait == 0 {
                self.update_filters();
                self.filter_wait = FILTER_UPDATE;
            }
            self.filter_wait -= 1;
            let width = self.params.width.smoothed.next();
            self.predelay.advance(delay);
            let mix = self.params.mix.smoothed.next();
            let gain = self.params.output.smoothed.next();
            let fade = if fading.is_some() {
                self.fade_pos += 1;
                self.fade_pos as f32 / self.fade_len as f32
            } else {
                1.0
            };
            let channels = samples.len().min(MAX_CHANNELS);
            let mut dry = [0.0; MAX_CHANNELS];
            let mut wet = [0.0; MAX_CHANNELS];
            for c in 0..channels {
                let Some(sample) = samples.get_mut(c) else { continue };
                // Non-finite input is silence, on the dry path too.
                let dry = &mut dry[c];
                *dry = if sample.is_finite() { *sample } else { 0.0 };
                let late = self.predelay.process(c, *dry);
                // With no response loaded the sound passes through, so it isn't delayed either.
                let play = |engine: &mut Engine| engine.process(c, if engine.is_empty() { *dry } else { late });
                let wet = &mut wet[c];
                *wet = play(&mut engine);
                if let Some(old) = fading.as_mut() {
                    let old_wet = play(old);
                    *wet = old_wet + (*wet - old_wet) * fade;
                }
                if !engine.is_empty() {
                    *wet = self.low[c].process(&self.low_coefficients, *wet);
                    *wet = self.high[c].process(&self.high_coefficients, *wet);
                }
            }
            if channels == 2 && !engine.is_empty() {
                // At a width of 1 nothing is added, so the channels stay exact.
                let more = 0.5 * (wet[0] - wet[1]) * (width - 1.0);
                wet[0] += more;
                wet[1] -= more;
            }
            for c in 0..channels {
                if let Some(sample) = samples.get_mut(c) {
                    *sample = (dry[c] + (wet[c] - dry[c]) * mix) * gain;
                }
            }
            if self.fade_pos >= self.fade_len {
                if let Some(old) = fading.take() {
                    self.retire(old);
                }
                self.fade_pos = 0;
            }
        }

        let tail = if engine.is_empty() { 0 } else { (engine.tail() + delay) as u32 };
        self.engine = Some(engine);
        self.fading = fading;
        if tail > 0 {
            ProcessStatus::Tail(tail)
        } else {
            ProcessStatus::Normal
        }
    }
}

impl ClapPlugin for ConvolutionReverb {
    const CLAP_ID: &'static str = "com.hamelatoire.convolution-reverb";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A convolution reverb with rooms, halls and plates built in, or your own impulse responses, with zero latency");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::AudioEffect, ClapFeature::Reverb, ClapFeature::Mono, ClapFeature::Stereo];
}

impl Vst3Plugin for ConvolutionReverb {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireCnvRv";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Reverb];
}

nice_export_clap!(ConvolutionReverb);
nice_export_vst3!(ConvolutionReverb);

#[cfg(test)]
conformance::conforms!(ConvolutionReverb);

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use convolution::convolver::{Convolver, Kernel};
    use convolution::engine::{block_for, Mailbox};
    use nice_plug::context::process::{SendEventError, Transport};
    use nice_plug::context::PluginApi;

    pub const SR: f32 = 48_000.0;

    /// What the plugin sees of the host.
    struct Context(Transport);

    impl ActivateContext<ConvolutionReverb> for Context {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Clap
        }
        fn execute(&self, _: Task) {}
        fn set_latency_samples(&self, samples: u32) {
            assert_eq!(samples, 0);
        }
        fn set_current_voice_capacity(&self, _: u32) {}
    }

    impl ProcessContext<ConvolutionReverb> for Context {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Clap
        }
        fn execute_background(&self, _: Task) {}
        fn execute_gui(&self, _: Task) {}
        fn transport(&self) -> &Transport {
            &self.0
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

    struct Host {
        plugin: ConvolutionReverb,
        context: Context,
        blocks: &'static [usize],
    }

    const BLOCKS: &[usize] = &[512];

    impl Host {
        /// A stereo plugin playing `response`, with the fade from no response already over.
        fn new(response: &[Vec<f32>], blocks: &'static [usize]) -> Self {
            let mut host = Self { plugin: ConvolutionReverb::default(), context: Context(Transport::new(SR)), blocks };
            host.activate();
            host.plugin.loader.mailbox.post(Box::new(Engine::new(response, 2, block_for(SR))));
            host.play(&[vec![0.0; 4_096], vec![0.0; 4_096]]);
            host
        }

        /// Starts the smoothers and the plugin, as nice-plug's wrappers do.
        fn activate(&mut self) {
            for (_, param, _) in self.plugin.params.param_map() {
                // SAFETY: the plugin keeps its parameters alive, and nothing else uses them.
                unsafe { param._internal_update_smoother(SR, true) };
            }
            let config = BufferConfig { sample_rate: SR, min_buffer_size: None, max_buffer_size: 512, process_mode: ProcessMode::Realtime };
            assert!(self.plugin.activate(&ConvolutionReverb::AUDIO_IO_LAYOUTS[0], &config, &mut self.context));
        }

        /// Plays both channels in the host's block sizes, and returns what comes out.
        fn play(&mut self, input: &[Vec<f32>; 2]) -> [Vec<f32>; 2] {
            let [mut left, mut right] = input.clone();
            let mut at = 0;
            for &size in self.blocks.iter().cycle() {
                let end = (at + size).min(left.len());
                let mut buffer = Buffer::default();
                // SAFETY: both slices are `end - at` long and outlive the buffer.
                unsafe { buffer.set_slices(end - at, |slices| slices.extend([&mut left[at..end], &mut right[at..end]])) };
                let mut aux = AuxiliaryBuffers { inputs: &mut [], outputs: &mut [] };
                nice_assert_no_alloc::assert_no_alloc(|| self.plugin.process(&mut buffer, &mut aux, &mut self.context));
                at = end;
                if at == left.len() {
                    return [left, right];
                }
            }
            unreachable!("the block sizes repeat for ever")
        }
    }

    /// Sets a parameter as the host's automation does, but at once and not smoothed.
    fn set<T: Param>(param: &T, value: T::Plain) {
        // SAFETY: the parameter outlives the call, and nothing else uses it.
        unsafe {
            param.as_ptr()._internal_set_normalized_value(param.preview_normalized(value));
            param.as_ptr()._internal_update_smoother(SR, true);
        }
    }

    fn click(len: usize) -> Vec<f32> {
        let mut x = vec![0.0; len];
        x[0] = 1.0;
        x
    }

    #[test]
    fn predelay_holds_back_the_reverb_and_not_the_dry_sound() {
        let mut host = Host::new(&[vec![1.0]], BLOCKS);
        set(&host.plugin.params.predelay, 100.0);
        set(&host.plugin.params.mix, 0.5);
        host.play(&[vec![0.0; 8_192], vec![0.0; 8_192]]);
        let [left, right] = host.play(&[click(8_192), vec![0.0; 8_192]]);
        let heard: Vec<(usize, f32)> = left.iter().copied().enumerate().filter(|(_, x)| x.abs() > 1e-4).collect();
        assert_eq!(heard.iter().map(|h| h.0).collect::<Vec<_>>(), [0, 4_800]);
        assert!(heard.iter().all(|h| (h.1 - 0.5).abs() < 1e-3), "{heard:?}");
        assert!(right.iter().all(|&x| x == 0.0));
    }

    #[test]
    fn with_no_response_no_control_delays_or_narrows_the_sound() {
        let mut host = Host::new(&[], BLOCKS);
        set(&host.plugin.params.predelay, 100.0);
        set(&host.plugin.params.width, 0.0);
        let input = [noise(4_096), vec![0.25; 4_096]];
        assert_eq!(host.play(&input), input);
    }

    #[test]
    fn width_goes_from_mono_through_untouched_to_twice_as_wide() {
        let input = [vec![0.5; 4_096], vec![0.1; 4_096]];
        for (width, expected) in [(0.0, [0.3, 0.3]), (1.0, [0.5, 0.1]), (2.0, [0.7, -0.1])] {
            let mut host = Host::new(&[vec![1.0]], BLOCKS);
            set(&host.plugin.params.width, width);
            let [left, right] = host.play(&input);
            assert!((left[4_095] - expected[0]).abs() < 1e-5 && (right[4_095] - expected[1]).abs() < 1e-5, "at {width}: {}", left[4_095]);
        }
    }

    #[test]
    fn the_block_size_never_changes_the_sound() {
        let response = [noise(5_000), noise(3_000)];
        let input = [noise(20_000), noise(20_000).into_iter().rev().collect()];
        let [long, mixed] = [BLOCKS, &[37, 100, 1, 64, 256]].map(|blocks| {
            let mut host = Host::new(&response, blocks);
            set(&host.plugin.params.predelay, 33.0);
            // Moving through the whole of what's played, so the filters follow them.
            host.plugin.params.low_cut.smoothed.reset(400.0);
            host.plugin.params.low_cut.smoothed.set_target(SR, 50.0);
            host.plugin.params.high_cut.smoothed.reset(2_000.0);
            host.plugin.params.high_cut.smoothed.set_target(SR, 9_000.0);
            host.plugin.params.width.smoothed.reset(0.0);
            host.plugin.params.width.smoothed.set_target(SR, 2.0);
            host.play(&input)
        });
        for (long, mixed) in long.iter().zip(&mixed) {
            let apart = long.iter().zip(mixed).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(apart < 1e-5, "{apart} apart");
        }
    }

    /// Writes a 32-bit float WAV at `SR`.
    pub fn write_wav(path: &std::path::Path, channels: &[Vec<f32>]) {
        let count = channels.len() as u32;
        let bytes = channels[0].len() as u32 * count * 4;
        let mut wav = Vec::from(*b"RIFF");
        wav.extend((36 + bytes).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend(3u16.to_le_bytes());
        wav.extend((count as u16).to_le_bytes());
        wav.extend((SR as u32).to_le_bytes());
        wav.extend((SR as u32 * count * 4).to_le_bytes());
        wav.extend((count as u16 * 4).to_le_bytes());
        wav.extend(32u16.to_le_bytes());
        wav.extend(b"data");
        wav.extend(bytes.to_le_bytes());
        for i in 0..channels[0].len() {
            wav.extend(channels.iter().flat_map(|c| c[i].to_le_bytes()));
        }
        std::fs::write(path, wav).expect("the temporary folder can be written to");
    }

    /// Noise that fades by 60 dB in `seconds`, which is also its length.
    pub fn hall(seconds: f32) -> Vec<f32> {
        noise((seconds * SR) as usize).iter().enumerate().map(|(i, x)| x * 10f32.powf(-3.0 * i as f32 / SR / seconds)).collect()
    }

    #[test]
    fn length_reads_in_milliseconds_and_then_seconds() {
        for (ms, text) in [(10.0, "10 ms"), (340.0, "340 ms"), (999.6, "1.00 s"), (2_500.0, "2.50 s"), (MAX_LENGTH_MS, "10.00 s")] {
            assert_eq!(length_text(ms), text);
            assert!((length_from_text(text).unwrap() - ms).abs() < 0.5, "{text}");
        }
        assert_eq!(length_from_text("750"), Some(750.0));
        assert_eq!(length_from_text("3S"), Some(3_000.0));
        assert_eq!(length_from_text("long"), None);
    }

    #[test]
    fn a_ten_second_response_rings_to_its_end() {
        let path = std::env::temp_dir().join(format!("convolution-reverb-long-{}.wav", std::process::id()));
        let mut response = vec![0.0; 10 * SR as usize];
        for at in [0, 5 * SR as usize, response.len() - 1] {
            response[at] = 0.5;
        }
        write_wav(&path, std::slice::from_ref(&response));
        let mut host = Host { plugin: ConvolutionReverb::default(), context: Context(Transport::new(SR)), blocks: BLOCKS };
        *host.plugin.params.ir_path.lock().unwrap() = path.to_string_lossy().into_owned();
        set(&host.plugin.params.normalize, false);
        host.activate();
        std::fs::remove_file(&path).ok();
        assert!(!host.plugin.loader.status.lock().unwrap().file_truncated);
        let len = response.len() + 512;
        let [left, _] = host.play(&[click(len), click(len)]);
        for (i, y) in left.iter().enumerate() {
            let expected = response.get(i).copied().unwrap_or(0.0);
            assert!((y - expected).abs() < 1e-6, "{y} at {i}");
        }
    }

    #[test]
    fn a_session_opens_with_its_response_at_its_decay() {
        let path = std::env::temp_dir().join(format!("convolution-reverb-test-{}.wav", std::process::id()));
        write_wav(&path, &[hall(1.0)]);
        let [full, half] = [1.0, 0.5].map(|decay| {
            let mut host = Host { plugin: ConvolutionReverb::default(), context: Context(Transport::new(SR)), blocks: BLOCKS };
            *host.plugin.params.ir_path.lock().unwrap() = path.to_string_lossy().into_owned();
            set(&host.plugin.params.decay, decay);
            host.activate();
            let [left, _] = host.play(&[click(30_000), click(30_000)]);
            // How far the reverb falls in the half second from its start.
            let level = |x: &[f32]| 10.0 * x.iter().map(|v| v * v).sum::<f32>().log10();
            level(&left[..2_400]) - level(&left[24_000..26_400])
        });
        std::fs::remove_file(&path).ok();
        assert!((full - 30.0).abs() < 2.0, "at 100% it falls by {full} dB");
        assert!((half - 60.0).abs() < 4.0, "at 50% it falls by {half} dB");
    }

    /// Loads `channels` as a file and gives the response as it's played on the left, prepared with `prepare`.
    fn response_of(name: &str, channels: &[Vec<f32>], prepare: impl Fn(&ConvolutionReverbParams)) -> Vec<f32> {
        let path = std::env::temp_dir().join(format!("convolution-reverb-{name}-{}.wav", std::process::id()));
        write_wav(&path, channels);
        let mut host = Host { plugin: ConvolutionReverb::default(), context: Context(Transport::new(SR)), blocks: BLOCKS };
        *host.plugin.params.ir_path.lock().unwrap() = path.to_string_lossy().into_owned();
        set(&host.plugin.params.normalize, false);
        prepare(&host.plugin.params);
        host.activate();
        std::fs::remove_file(&path).ok();
        let [left, _] = host.play(&[click(96_000), click(96_000)]);
        left
    }

    /// What a response does to a frequency is the same whatever the session's rate, and its file's.
    #[test]
    fn the_level_is_the_same_at_every_sample_rate() {
        let path = std::env::temp_dir().join(format!("convolution-reverb-level-{}.wav", std::process::id()));
        // A room, with little at the very top. Normalize counts what's there, and the lower rates cut it off.
        write_wav(&path, &rooms::find("built-in:concert-hall").unwrap().response().channels);
        for normalize in [false, true] {
            let levels = [44_100.0, 48_000.0, 88_200.0, 96_000.0, 192_000.0].map(|rate: f32| {
                let plugin = ConvolutionReverb::default();
                *plugin.params.ir_path.lock().unwrap() = path.to_string_lossy().into_owned();
                set(&plugin.params.normalize, normalize);
                plugin.loader.sample_rate.store(rate, std::sync::atomic::Ordering::Relaxed);
                plugin.loader.build();
                let response = plugin.loader.status.lock().unwrap().response.clone();
                // From 200 Hz to 10 kHz, which every rate has.
                let points: Vec<f32> = (0..response.len())
                    .filter(|&i| (200.0..10_000.0).contains(&convolution::ir::response_frequency(i, response.len())))
                    .map(|i| response[i])
                    .collect();
                points.iter().sum::<f32>() / points.len() as f32
            });
            println!("Normalize {normalize}: {levels:.2?} dB");
            for level in levels {
                assert!((level - levels[1]).abs() < 0.1, "with Normalize {normalize}: {levels:.2?} dB");
            }
        }
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_session_opens_with_its_built_in_room() {
        let mut host = Host { plugin: ConvolutionReverb::default(), context: Context(Transport::new(SR)), blocks: BLOCKS };
        *host.plugin.params.ir_path.lock().unwrap() = "built-in:wooden-room".to_owned();
        host.activate();
        let room = rooms::find("built-in:wooden-room").unwrap().response();
        let len = room.len() + 512;
        let played = host.play(&[click(len), click(len)]);
        // Normalize leaves its level alone, since every built-in room has an energy of 1.
        for (played, room) in played.iter().zip(&room.channels) {
            let apart = played.iter().zip(room).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(apart < 1e-4, "{apart} apart");
        }
        let status = host.plugin.loader.status.lock().unwrap().clone();
        assert_eq!((status.name.as_str(), status.built_in, status.error), ("Wooden room", true, None));

        *host.plugin.params.ir_path.lock().unwrap() = "built-in:from-a-later-version".to_owned();
        host.plugin.loader.build();
        assert!(host.plugin.loader.status.lock().unwrap().error.is_some());
    }

    #[test]
    fn a_session_opens_with_its_built_in_room() {
        let mut host = Host { plugin: ConvolutionReverb::default(), context: Context(Transport::new(SR)), blocks: BLOCKS };
        *host.plugin.params.ir_path.lock().unwrap() = "built-in:wooden-room".to_owned();
        host.activate();
        let room = rooms::find("built-in:wooden-room").unwrap().response();
        let len = room.len() + 512;
        let played = host.play(&[click(len), click(len)]);
        // Normalize leaves its level alone, since every built-in room has an energy of 1.
        for (played, room) in played.iter().zip(&room.channels) {
            let apart = played.iter().zip(room).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(apart < 1e-4, "{apart} apart");
        }
        let status = host.plugin.loader.status.lock().unwrap().clone();
        assert_eq!((status.name.as_str(), status.built_in, status.error), ("Wooden room", true, None));

        *host.plugin.params.ir_path.lock().unwrap() = "built-in:from-a-later-version".to_owned();
        host.plugin.loader.build();
        assert!(host.plugin.loader.status.lock().unwrap().error.is_some());
    }

    #[test]
    fn size_and_damping_change_nothing_at_their_defaults() {
        let file = hall(1.0);
        let played = response_of("defaults", std::slice::from_ref(&file), |_| ());
        for (i, x) in file.iter().enumerate() {
            assert!((played[i] - x).abs() < 1e-5, "{} at {i}, not {x}", played[i]);
        }
    }

    #[test]
    fn size_stretches_the_echoes_and_the_decay_at_the_same_loudness() {
        // An echo 100 ms in, of a click wide enough to stay itself at any size.
        let mut echo = vec![0.0; 24_000];
        for i in 0..64 {
            echo[4_768 + i] = 0.5 - 0.5 * (i as f32 / 64.0 * std::f32::consts::TAU).cos();
        }
        let energy = |x: &[f32]| x.iter().map(|v| v * v).sum::<f32>();
        for size in [0.5, 0.8, 1.5, 2.0] {
            let played = response_of(&format!("echo-{size}"), std::slice::from_ref(&echo), |p| set(&p.size, size));
            let peak = (0..played.len()).max_by(|&a, &b| played[a].total_cmp(&played[b])).unwrap();
            assert!((peak as f32 - 4_800.0 * size).abs() <= 1.0, "at {size} the echo comes at {peak}");
            assert!((energy(&played) / energy(&echo) - 1.0).abs() < 0.01, "at {size} its energy is {}", energy(&played) / energy(&echo));

            let room = response_of(&format!("hall-{size}"), &[hall(0.5)], |p| set(&p.size, size));
            let measured = decay::reverb_seconds(&convolution::ir::Ir { channels: vec![room], sample_rate: SR });
            assert!((measured / (0.5 * size) - 1.0).abs() < 0.07, "at {size} the hall rings for {measured} s");
        }
    }

    /// How long the loader takes to prepare ten seconds of stereo again when a knob turns. Run with
    /// `cargo test -p convolution_reverb --release --lib -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn time_to_prepare_ten_seconds() {
        let path = std::env::temp_dir().join(format!("convolution-reverb-time-{}.wav", std::process::id()));
        write_wav(&path, &[hall(10.0), hall(10.0)]);
        let plugin = ConvolutionReverb::default();
        *plugin.params.ir_path.lock().unwrap() = path.to_string_lossy().into_owned();
        for sample_rate in [48_000.0, 192_000.0] {
            plugin.loader.sample_rate.store(sample_rate, std::sync::atomic::Ordering::Relaxed);
            let time = |what: &str| {
                let start = std::time::Instant::now();
                plugin.loader.build();
                println!("{sample_rate} Hz, {what}: {:.0} ms", start.elapsed().as_secs_f32() * 1000.0);
            };
            set(&plugin.params.size, 1.0);
            time("loading");
            set(&plugin.params.decay, 0.9);
            time("Decay");
            set(&plugin.params.damping, 0.5);
            time("Damping");
            set(&plugin.params.size, 1.1);
            time("Size");
        }
        std::fs::remove_file(&path).ok();
    }

    fn noise(len: usize) -> Vec<f32> {
        let mut state = 0x1234_5678u32;
        (0..len)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                state as f32 / u32::MAX as f32 * 2.0 - 1.0
            })
            .collect()
    }

    /// Everything the audio thread does, under the allocator check: convolving with a long and a
    /// short response, filtering, swapping engines through the mailbox and retiring the old one.
    #[test]
    fn processing_never_allocates() {
        let sr = 48_000.0;
        let long = noise(96_000);
        let input = noise(20_000);
        let block = block_for(sr);
        let mailbox = Mailbox::default();
        let mut engine = Box::new(Engine::new(&[long.clone(), long.clone()], 2, block));
        mailbox.post(Box::new(Engine::new(&[vec![1.0]], 2, block)));
        let kernel = Kernel::new(&long[..3000], block);
        let mut convolver = Convolver::new(&kernel);
        let coefficients = Coefficients::low_cut(100.0, sr);
        let mut biquad = Biquad::default();
        let mut sum = 0.0;

        nice_assert_no_alloc::assert_no_alloc(|| {
            for &x in &input {
                sum += engine.process(0, x) + engine.process(1, x);
                sum += biquad.process(&coefficients, convolver.process(&kernel, x));
            }
            let new = mailbox.take().expect("posted");
            let old = std::mem::replace(&mut engine, new);
            assert!(mailbox.retire(old).is_ok());
            for &x in &input[..1000] {
                sum += engine.process(0, x);
            }
            engine.reset();
        });
        assert!(sum.is_finite());
    }
}
