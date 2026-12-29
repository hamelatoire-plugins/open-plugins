use super::*;
use nice_plug::context::process::{SendEventError, Transport};
use nice_plug::context::PluginApi;
use std::cell::Cell;

const SR: f32 = 48_000.0;
/// The plugin's latency at `SR`.
const MAX: usize = 480;

/// What the plugin sees of the host.
struct Context {
    transport: Transport,
    latency: Cell<Option<u32>>,
}

impl ActivateContext<PhaseAlignment> for Context {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Clap
    }
    fn execute(&self, _: ()) {}
    fn set_latency_samples(&self, samples: u32) {
        self.latency.set(Some(samples));
    }
    fn set_current_voice_capacity(&self, _: u32) {}
}

impl ProcessContext<PhaseAlignment> for Context {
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
    fn set_latency_samples(&self, _: u32) {
        panic!("the latency is only reported from activate");
    }
    fn request_restart(&self) {}
    fn set_current_voice_capacity(&self, _: u32) {}
}

struct Host {
    plugin: PhaseAlignment,
    context: Context,
    blocks: &'static [usize],
}

impl Host {
    /// A plugin not yet activated, so a session can be loaded into it first.
    fn new(blocks: &'static [usize]) -> Self {
        Self { plugin: PhaseAlignment::default(), context: Context { transport: Transport::new(SR), latency: Cell::new(None) }, blocks }
    }

    fn active(blocks: &'static [usize]) -> Self {
        let mut host = Self::new(blocks);
        host.activate();
        host
    }

    fn activate(&mut self) {
        let config = BufferConfig { sample_rate: SR, min_buffer_size: None, max_buffer_size: 512, process_mode: ProcessMode::Realtime };
        assert!(self.plugin.activate(&stereo(), &config, &mut self.context));
        self.plugin.reset();
    }

    /// Plays both channels in the host's block sizes, and returns what comes out.
    fn play(&mut self, a: &[f32], b: &[f32]) -> [Vec<f32>; 2] {
        let (mut a, mut b) = (a.to_vec(), b.to_vec());
        let mut at = 0;
        for &size in self.blocks.iter().cycle() {
            let end = (at + size).min(a.len());
            let mut buffer = Buffer::default();
            // SAFETY: both slices are `end - at` long and outlive the buffer.
            unsafe { buffer.set_slices(end - at, |slices| slices.extend([&mut a[at..end], &mut b[at..end]])) };
            let mut aux = AuxiliaryBuffers { inputs: &mut [], outputs: &mut [] };
            nice_assert_no_alloc::assert_no_alloc(|| self.plugin.process(&mut buffer, &mut aux, &mut self.context));
            at = end;
            if at == a.len() {
                return [a, b];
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

fn noise(len: usize, mut seed: u32) -> Vec<f32> {
    (0..len)
        .map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((seed >> 8) as f32 / (1u32 << 23) as f32 - 1.0) * 0.5
        })
        .collect()
}

/// `x` arriving `by` samples late, times `gain`.
fn late(x: &[f32], by: usize, gain: f32) -> Vec<f32> {
    std::iter::repeat_n(0.0, by).chain(x.iter().map(|x| x * gain)).take(x.len()).collect()
}

fn largest_gap(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
}

const BLOCKS: &[usize] = &[512];

#[test]
fn auto_lines_up_two_channels_whichever_is_late() {
    let source = noise(80_000, 1);
    for (by_a, by_b) in [(0, 100), (100, 0), (0, 0)] {
        let mut host = Host::active(BLOCKS);
        set(&host.plugin.params.auto, true);
        let [a, b] = host.play(&late(&source, by_a, 1.0), &late(&source, by_b, -1.0));
        let end = 60_000..;
        assert_eq!(largest_gap(&a[end.clone()], &b[end]), 0.0, "A {by_a} late and B {by_b} late");
        assert!(host.plugin.params.found.get().is_some_and(|f| f.invert));
        // The earlier of the two comes out at the latency the host was told, and the later one with it.
        assert_eq!(a[60_000..], late(&source, MAX, 1.0)[60_000..]);
    }
}

#[test]
fn until_it_finds_something_auto_leaves_the_channels_alone() {
    let (a, b) = (noise(120_000, 2), noise(120_000, 99_999));
    let mut host = Host::active(BLOCKS);
    set(&host.plugin.params.auto, true);
    set(&host.plugin.params.delay, 5.0);
    assert_eq!(host.play(&a, &b), [late(&a, MAX, 1.0), late(&b, MAX, 1.0)]);
    assert_eq!(host.plugin.params.found.get(), None);
}

#[test]
fn the_block_size_never_changes_the_search_or_the_sound() {
    let source = noise(80_000, 3);
    let mut heard = [BLOCKS, &[37, 100, 1, 64, 256]].map(|blocks| {
        let mut host = Host::active(blocks);
        set(&host.plugin.params.auto, true);
        host.play(&source, &late(&source, 77, -0.5))
    });
    let mixed = heard[1].each_mut().map(std::mem::take);
    assert_eq!(heard[0], mixed);
}

#[test]
fn a_session_opens_with_what_auto_found_and_does_not_search_again() {
    let source = noise(60_000, 4);
    let mut first = Host::active(BLOCKS);
    set(&first.plugin.params.auto, true);
    first.play(&source, &late(&source, 50, -1.0));
    let saved = first.plugin.params.serialize_fields();
    let found = first.plugin.params.found.get();
    assert_eq!(found, Some(Found { delay_ms: -50.0 * 1000.0 / SR, invert: true }));

    // Once before the plugin starts, and once into a plugin that's playing.
    for playing in [false, true] {
        let mut second = Host::new(BLOCKS);
        if playing {
            second.activate();
            second.play(&source[..512], &source[..512]);
        }
        second.plugin.params.deserialize_fields(&saved);
        set(&second.plugin.params.auto, true);
        if !playing {
            second.activate();
        }
        // The next sound lines up differently, but the session's result stands from the start.
        let [a, b] = second.play(&source, &late(&source, 50, -1.0));
        assert_eq!(second.plugin.params.found.get(), found);
        assert_eq!(largest_gap(&a[2_000..], &b[2_000..]), 0.0, "playing: {playing}");
    }
}

#[test]
fn turning_auto_off_and_on_searches_again() {
    let source = noise(60_000, 5);
    let mut host = Host::active(BLOCKS);
    set(&host.plugin.params.auto, true);
    host.play(&source, &late(&source, 50, 1.0));
    set(&host.plugin.params.auto, false);
    host.play(&source[..512], &source[..512]);
    set(&host.plugin.params.auto, true);
    host.play(&source, &late(&source, 20, -1.0));
    assert_eq!(host.plugin.params.found.get(), Some(Found { delay_ms: -20.0 * 1000.0 / SR, invert: true }));
}

#[test]
fn the_controls_hold_b_back_and_flip_it() {
    let source = noise(4_000, 6);
    let mut host = Host::active(BLOCKS);
    set(&host.plugin.params.delay, 2.0);
    set(&host.plugin.params.invert, true);
    let [a, b] = host.play(&source, &source);
    assert_eq!(host.context.latency.get(), Some(MAX as u32));
    assert_eq!(a, late(&source, MAX - 96, 1.0));
    assert_eq!(b, late(&source, MAX, -1.0));
}

#[test]
fn a_change_fades_instead_of_clicking() {
    let note: Vec<f32> = (0..20_000).map(|i| 0.5 * (std::f32::consts::TAU * 50.0 * i as f32 / SR).sin()).collect();
    let mut host = Host::active(BLOCKS);
    let mut heard = host.play(&note[..10_240], &note[..10_240])[1].clone();
    set(&host.plugin.params.invert, true);
    set(&host.plugin.params.delay, 4.0);
    heard.extend_from_slice(&host.play(&note[10_240..], &note[10_240..])[1]);
    let jump = heard.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    // The note itself moves 0.0033 a sample, and the fade between its two ends 0.0021.
    assert!(jump < 0.006, "a jump of {jump}");
}

#[test]
fn a_broken_saved_result_is_kept_within_range() {
    let source = noise(2_000, 7);
    for delay_ms in [f32::MAX, f32::MIN, f32::NAN] {
        let mut host = Host::new(BLOCKS);
        host.plugin.params.found.put(Some(Found { delay_ms, invert: false }));
        set(&host.plugin.params.auto, true);
        host.activate();
        let [a, b] = host.play(&source, &source);
        assert!(a.iter().chain(&b).all(|x| x.is_finite()));
    }
}
