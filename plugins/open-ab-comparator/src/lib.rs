//! Open A/B Comparator: a level-matched switch between two sounds. A is the plugin's own input and B
//! its sidechain. B is turned to A's loudness, so switching between them doesn't change how loud it
//! sounds (ADR 0001).

use look::Peak;
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use pedal_blocks::Fade;
use std::sync::Arc;

mod editor;
pub mod loudness;
use loudness::{Matcher, Shared};

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
pub enum Compare {
    #[id = "a"]
    #[name = "A"]
    A,
    #[id = "b"]
    #[name = "B"]
    B,
}

#[derive(Params)]
pub struct ComparatorParams {
    /// Which of the two is heard.
    #[id = "compare"]
    pub compare: EnumParam<Compare>,

    /// Turn B so it sounds as loud as A.
    #[id = "match"]
    pub level_match: BoolParam,
}

impl Default for ComparatorParams {
    fn default() -> Self {
        Self { compare: EnumParam::new("Compare", Compare::A), level_match: BoolParam::new("Level Match", true) }
    }
}

/// What the audio thread tells the window.
#[derive(Default)]
pub struct View {
    loudness: Shared,
    /// The peaks of what is heard, left and right.
    output: [Peak; 2],
}

pub struct ComparatorPlugin {
    params: Arc<ComparatorParams>,
    editor_state: Arc<EguiEditorState>,
    view: Arc<View>,
    /// How far the switch is towards B.
    fade: Fade,
    matcher: Matcher,
}

impl Default for ComparatorPlugin {
    fn default() -> Self {
        Self {
            params: Arc::new(ComparatorParams::default()),
            editor_state: editor::default_state(),
            view: Arc::new(View::default()),
            fade: Fade::new(false, 48_000.0),
            matcher: Matcher::new(48_000.0),
        }
    }
}

impl ComparatorPlugin {
    fn wants_b(&self) -> bool {
        self.params.compare.value() == Compare::B
    }
}

/// A value the audio can use: NaN and infinities become silence.
#[inline]
fn finite(x: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

impl Plugin for ComparatorPlugin {
    const NAME: &'static str = "Open A/B Comparator";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "https://github.com/hamelatoire-plugins/open-ab-comparator";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: NonZeroU32::new(2),
        main_output_channels: NonZeroU32::new(2),
        aux_input_ports: &[new_nonzero_u32(2)],
        names: PortNames {
            layout: None,
            main_input: Some("A"),
            main_output: Some("Output"),
            aux_inputs: &["B (sidechain)"],
            aux_outputs: &[],
        },
        ..AudioIOLayout::const_default()
    }];

    const SAMPLE_ACCURATE_AUTOMATION: bool = true;

    type SysExMessage = ();
    type BackgroundTask = ();
    type Editor = editor::Editor;

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        editor::create(self.editor_state.clone(), self.params.clone(), self.view.clone())
    }

    fn activate(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.fade = Fade::new(self.wants_b(), buffer_config.sample_rate);
        self.matcher = Matcher::new(buffer_config.sample_rate);
        self.view.loudness.store(self.matcher.readings());
        true
    }

    /// Keeps the match: a host can call this each time playback starts.
    fn reset(&mut self) {
        self.matcher.clear_filters();
    }

    fn process(&mut self, buffer: &mut Buffer, aux: &mut AuxiliaryBuffers, _context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        self.fade.set(self.wants_b());
        let level_match = self.params.level_match.value();
        // A host can leave the sidechain out. B is then silent.
        let sidechain = aux.inputs.first().map_or(&[][..], |b| b.as_slice_immutable());
        let mut peaks = [0.0f32; 2];
        for (i, mut frame) in buffer.iter_samples().enumerate() {
            let a: [f32; 2] = std::array::from_fn(|c| frame.get_mut(c).map_or(0.0, |x| finite(*x)));
            let b: [f32; 2] = std::array::from_fn(|c| sidechain.get(c).and_then(|x| x.get(i)).map_or(0.0, |x| finite(*x)));
            let gain = self.matcher.process(a, b, level_match);
            let towards_b = self.fade.next();
            for (c, (a, b)) in a.into_iter().zip(b).enumerate() {
                if let Some(x) = frame.get_mut(c) {
                    // At rest on A nothing is added, so A stays exact.
                    *x = if towards_b == 0.0 { a } else { a + (b * gain - a) * towards_b };
                    peaks[c] = peaks[c].max(x.abs());
                }
            }
        }
        self.view.loudness.store(self.matcher.readings());
        self.view.output.iter().zip(peaks).for_each(|(shown, peak)| shown.store(peak));
        ProcessStatus::Normal
    }
}

impl ClapPlugin for ComparatorPlugin {
    const CLAP_ID: &'static str = "com.hamelatoire.open-ab-comparator";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Switches between a track and its sidechain at matched loudness");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::AudioEffect, ClapFeature::Stereo, ClapFeature::Utility];
}

impl Vst3Plugin for ComparatorPlugin {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireABCmp";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Tools];
}

nice_export_clap!(ComparatorPlugin);
nice_export_vst3!(ComparatorPlugin);

#[cfg(test)]
conformance::conforms!(ComparatorPlugin);

#[cfg(test)]
mod tests {
    use super::*;
    use nice_plug::context::process::{SendEventError, Transport};
    use nice_plug::context::PluginApi;

    const SR: f32 = 48_000.0;

    /// What the plugin sees of the host.
    struct Context {
        transport: Transport,
    }

    impl Context {
        fn new() -> Self {
            Self { transport: Transport::new(SR) }
        }
    }

    impl ActivateContext<ComparatorPlugin> for Context {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Clap
        }
        fn execute(&self, _: ()) {}
        fn set_latency_samples(&self, _: u32) {}
        fn set_current_voice_capacity(&self, _: u32) {}
    }

    impl ProcessContext<ComparatorPlugin> for Context {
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

    struct Host {
        plugin: ComparatorPlugin,
        context: Context,
        blocks: &'static [usize],
    }

    const BLOCKS: &[usize] = &[512];

    impl Host {
        fn new(blocks: &'static [usize]) -> Self {
            let (mut plugin, mut context) = (ComparatorPlugin::default(), Context::new());
            let config = BufferConfig { sample_rate: SR, min_buffer_size: None, max_buffer_size: 512, process_mode: ProcessMode::Realtime };
            assert!(plugin.activate(&ComparatorPlugin::AUDIO_IO_LAYOUTS[0], &config, &mut context));
            Self { plugin, context, blocks }
        }

        /// Plays `a` into the track and `b` into the sidechain, the same in both channels, in the
        /// host's block sizes. Returns the left output. With no `b`, the host leaves the sidechain out.
        fn play(&mut self, a: &[f32], b: Option<&[f32]>) -> Vec<f32> {
            let (mut left, mut right) = (a.to_vec(), a.to_vec());
            let mut side = b.map(|b| [b.to_vec(), b.to_vec()]);
            let mut at = 0;
            for &size in self.blocks.iter().cycle() {
                let end = (at + size).min(a.len());
                let mut main = Buffer::default();
                // SAFETY: every slice is `end - at` long and outlives its buffer, here and below.
                unsafe { main.set_slices(end - at, |slices| slices.extend([&mut left[at..end], &mut right[at..end]])) };
                let mut inputs: Vec<Buffer> = side
                    .iter_mut()
                    .map(|side| {
                        let mut buffer = Buffer::default();
                        unsafe { buffer.set_slices(end - at, |slices| slices.extend(side.iter_mut().map(|c| &mut c[at..end]))) };
                        buffer
                    })
                    .collect();
                let mut aux = AuxiliaryBuffers { inputs: &mut inputs, outputs: &mut [] };
                nice_assert_no_alloc::assert_no_alloc(|| self.plugin.process(&mut main, &mut aux, &mut self.context));
                at = end;
                if at == a.len() {
                    return left;
                }
            }
            unreachable!("the block sizes repeat for ever")
        }
    }

    /// Sets a parameter as the host's automation does.
    fn set<T: Param>(param: &T, value: T::Plain) {
        // SAFETY: the parameter outlives the call, and nothing else uses it.
        unsafe { param.as_ptr()._internal_set_normalized_value(param.preview_normalized(value)) };
    }

    fn tone(hz: f32, level: f32, len: usize) -> Vec<f32> {
        (0..len).map(|i| level * (std::f32::consts::TAU * hz * i as f32 / SR).sin()).collect()
    }

    fn level_db(x: &[f32]) -> f32 {
        10.0 * (x.iter().map(|x| x * x).sum::<f32>() / x.len() as f32).log10()
    }

    #[test]
    fn a_is_the_track_bit_for_bit_whatever_the_sidechain_does() {
        let a = tone(110.0, 0.5, 48_000);
        let mut host = Host::new(BLOCKS);
        assert_eq!(host.play(&a, Some(&tone(300.0, 0.05, 48_000))), a);
        assert_eq!(host.play(&a, None), a);
    }

    #[test]
    fn b_is_the_sidechain_at_the_tracks_loudness() {
        let mut host = Host::new(BLOCKS);
        let a = tone(1_000.0, 0.5, 48_000);
        for b in [0.05, 0.9] {
            let b = tone(1_000.0, b, 48_000);
            set(&host.plugin.params.compare, Compare::A);
            // Several seconds, for the average to follow the change of level.
            for _ in 0..25 {
                host.play(&a, Some(&b));
            }
            set(&host.plugin.params.compare, Compare::B);
            let heard = host.play(&a, Some(&b));
            let difference = level_db(&heard[4_800..]) - level_db(&a);
            assert!(difference.abs() < 0.1, "B is {difference} dB from A");
            // And back: A is still itself.
            set(&host.plugin.params.compare, Compare::A);
            assert_eq!(host.play(&a, Some(&b))[4_800..], a[4_800..]);
        }
    }

    #[test]
    fn without_level_match_b_is_the_sidechain_bit_for_bit() {
        let mut host = Host::new(BLOCKS);
        set(&host.plugin.params.level_match, false);
        set(&host.plugin.params.compare, Compare::B);
        let (a, b) = (tone(1_000.0, 0.5, 48_000), tone(1_000.0, 0.05, 48_000));
        let heard = host.play(&a, Some(&b));
        assert!(heard[4_800..].iter().zip(&b[4_800..]).all(|(x, y)| (x - y).abs() < 1e-7));
    }

    #[test]
    fn b_with_nothing_routed_to_it_is_silent() {
        let mut host = Host::new(BLOCKS);
        set(&host.plugin.params.compare, Compare::B);
        let heard = host.play(&tone(110.0, 0.5, 48_000), None);
        assert!(heard[4_800..].iter().all(|&x| x == 0.0));
    }

    #[test]
    fn switching_does_not_click() {
        let mut host = Host::new(BLOCKS);
        let (a, b) = (vec![0.5; 5_120], vec![-0.5; 5_120]);
        let mut heard = host.play(&a, Some(&b));
        set(&host.plugin.params.compare, Compare::B);
        heard.extend(host.play(&a, Some(&b)));
        let jump = heard.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        // A full swing of 1 over the 480 samples of the fade.
        assert!(jump < 0.0025, "a jump of {jump}");
    }

    #[test]
    fn the_block_size_never_changes_the_sound() {
        let (a, b) = (tone(110.0, 0.5, 60_000), tone(700.0, 0.1, 60_000));
        let [long, mixed] = [BLOCKS, &[37, 100, 1, 64, 256]].map(|blocks| {
            let mut host = Host::new(blocks);
            let mut heard = host.play(&a, Some(&b));
            set(&host.plugin.params.compare, Compare::B);
            heard.extend(host.play(&a, Some(&b)));
            heard
        });
        assert_eq!(long, mixed);
    }
}
