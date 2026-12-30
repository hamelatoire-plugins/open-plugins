//! The whole plugin on a simulated host.

use super::*;
use nice_plug::context::process::{SendEventError, Transport};
use nice_plug::context::PluginApi;
use nice_plug::params::InternalParamMut;

const SR: f32 = 48_000.0;
/// At 120 BPM.
const BEAT: usize = 24_000;
const BAR: usize = 4 * BEAT;
const EIGHTH: usize = BEAT / 2;
/// The slicer's crossfade, in samples.
const FADE: usize = 144;
const ORDERS: [Order; 5] = [Order::Off, Order::Repeat, Order::Double, Order::Shuffle, Order::TurnBack];
const PATTERNS: [Pattern; 6] = [Pattern::Straight, Pattern::Dotted, Pattern::Triplet, Pattern::Swing, Pattern::Offbeat, Pattern::Gallop];

struct Context(Transport);

impl ActivateContext<TranceGate> for Context {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Clap
    }
    fn execute(&self, _: ()) {}
    fn set_latency_samples(&self, samples: u32) {
        assert_eq!(samples, 0);
    }
    fn set_current_voice_capacity(&self, _: u32) {}
}

impl ProcessContext<TranceGate> for Context {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Clap
    }
    fn execute_background(&self, _: ()) {}
    fn execute_gui(&self, _: ()) {}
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

pub(crate) struct Host {
    pub plugin: TranceGate,
    block: usize,
    pub playing: bool,
    pub tempo: Option<f64>,
    /// The song position in beats, and whether the plugin is told.
    pub beat: f64,
    tells_position: bool,
    looping: Option<(f64, f64)>,
    pub signature: Option<(i32, i32)>,
}

impl Host {
    /// With the gate's level left alone, so only what a test sets is heard.
    pub fn new(block: usize) -> Self {
        let mut plugin = TranceGate::default();
        let config = BufferConfig { sample_rate: SR, min_buffer_size: None, max_buffer_size: 8_192, process_mode: ProcessMode::Realtime };
        assert!(plugin.activate(&layout(2), &config, &mut Context(Transport::new(SR))));
        let host = Self {
            plugin,
            block,
            playing: true,
            tempo: Some(120.0),
            beat: 0.0,
            tells_position: true,
            looping: None,
            signature: Some((4, 4)),
        };
        host.depth(0.0);
        host
    }

    fn gating(block: usize, pattern: Pattern) -> Self {
        let host = Self::new(block);
        host.depth(1.0);
        set(&host.plugin.params.pattern, pattern);
        host
    }

    fn slicing(block: usize, order: Order) -> Self {
        let host = Self::new(block);
        set(&host.plugin.params.slicer, order);
        host
    }

    pub fn depth(&self, depth: f32) {
        set(&self.plugin.params.depth, depth);
        self.plugin.params.depth.smoothed.reset(depth);
    }

    /// Plays `input` in both channels and returns the left output.
    pub fn play(&mut self, input: &[f32]) -> Vec<f32> {
        let mut out = Vec::new();
        for input in input.chunks(self.block) {
            let mut transport = Transport::new(SR);
            transport.playing = self.playing;
            transport.tempo = self.tempo;
            transport.pos_beats = self.tells_position.then_some(self.beat);
            transport.time_sig_numerator = self.signature.map(|s| s.0);
            transport.time_sig_denominator = self.signature.map(|s| s.1);
            transport.loop_range_beats = self.looping;
            let (mut left, mut right) = (input.to_vec(), input.to_vec());
            let mut buffer = Buffer::default();
            // SAFETY: both channels have `input.len()` samples and outlive the buffer.
            unsafe { buffer.set_slices(input.len(), |slices| slices.extend([&mut left[..], &mut right[..]])) };
            let mut aux = AuxiliaryBuffers { inputs: &mut [], outputs: &mut [] };
            nice_assert_no_alloc::assert_no_alloc(|| self.plugin.process(&mut buffer, &mut aux, &mut Context(transport)));
            assert_eq!(left, right);
            out.extend(left);
            if self.playing {
                self.beat += input.len() as f64 * self.tempo.unwrap_or(120.0) / 60.0 / SR as f64;
                if let Some((start, end)) = self.looping.filter(|(_, end)| self.beat >= end - 1e-9) {
                    self.beat = start + (self.beat - end).max(0.0) % (end - start);
                }
            }
        }
        out
    }
}

pub(crate) fn set<P: InternalParamMut>(param: &P, value: P::Plain) {
    // SAFETY: nothing else uses the parameters while a test sets one.
    unsafe { param._internal_set_plain_value(value) };
}

/// Every sample is its own number, so the output says which one it is. Small enough for an `f32` to
/// hold exactly.
fn numbered(len: usize) -> Vec<f32> {
    (0..len).map(|i| i as f32).collect()
}

/// A low E, and the most it moves in a sample.
fn bass(len: usize) -> (Vec<f32>, f32) {
    let step = std::f32::consts::TAU * 41.2 / SR;
    ((0..len).map(|i| (i as f64 * step as f64).sin() as f32).collect(), step)
}

fn most_apart(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
}

fn largest_step(x: &[f32]) -> f32 {
    x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max)
}

/// Checks each of `out`'s slices after its crossfade: `sources` is the input sample each one starts on.
fn assert_slices(out: &[f32], sources: &[usize], name: &str) {
    for (n, source) in sources.iter().enumerate() {
        for i in FADE..EIGHTH {
            assert_eq!(out[n * EIGHTH + i], (source + i) as f32, "{name}, slice {n}, sample {i}");
        }
    }
}

#[test]
fn the_gate_opens_and_closes_on_the_songs_steps() {
    for pattern in PATTERNS {
        // From a position inside the third bar, on no step.
        let start = 2 * BAR + 1_234;
        let mut host = Host::gating(512, pattern);
        host.beat = start as f64 / BEAT as f64;
        let out = host.play(&vec![1.0; 2 * BAR]);
        let (per_beat, steps) = pattern.steps();
        let step_len = BEAT / per_beat;
        for (i, gain) in out.iter().enumerate().skip(step_len) {
            let at = (start + i) % BAR;
            // A step's last sample, when the 3 ms edge has had at least 60 ms to settle.
            if at % step_len == step_len - 1 {
                let open = steps[at / step_len % steps.len()];
                assert!(if open { *gain > 0.99 } else { *gain < 0.01 }, "{pattern:?}: {gain} at {at} in the bar");
            }
        }
    }
}

#[test]
fn the_block_size_changes_nothing() {
    let (input, _) = bass(3 * BAR);
    for (pattern, order) in PATTERNS.into_iter().zip(ORDERS.into_iter().cycle().skip(1)) {
        let outputs = [1, 37, 512, 4_096].map(|block| {
            let mut host = Host::gating(block, pattern);
            set(&host.plugin.params.slicer, order);
            // A tempo whose steps fall between samples, in 7/8, through a loop inside a block.
            (host.tempo, host.signature, host.looping) = (Some(137.3), Some((7, 8)), Some((1.0, 6.3)));
            host.play(&input)
        });
        for other in &outputs[1..] {
            let apart = most_apart(&outputs[0], other);
            assert!(apart < 1e-5, "{pattern:?} with {order:?} differs by {apart}");
        }
    }
}

#[test]
fn no_edge_slice_loop_jump_or_stop_clicks() {
    let (input, step) = bass(BAR);
    for order in ORDERS {
        let mut host = Host::gating(480, Pattern::Straight);
        set(&host.plugin.params.slicer, order);
        host.looping = Some((0.0, 2.7));
        let mut out = host.play(&input);
        // Jumps, one of them soon after the other, so inside its crossfade.
        host.looping = None;
        for (beat, len) in [(7.6, 48), (3.5, 48), (6.0, 30_000)] {
            host.beat = beat;
            // The input goes on where it was: only the song jumps.
            let from = out.len() % BAR;
            let (more, _) = bass(out.len() + len);
            assert!(from < more.len());
            out.extend(host.play(&more[more.len() - len..]));
        }
        host.playing = false;
        let (more, _) = bass(out.len() + 4_800);
        out.extend(host.play(&more[more.len() - 4_800..]));
        // The input's own slope, a 3 ms edge's and a 3 ms crossfade's between two samples of up to 1.
        let limit = step + 1.0 / 144.0 + 2.0 / 144.0;
        let worst = largest_step(&out);
        assert!(worst <= limit, "{order:?} jumps by {worst}, over {limit}");
    }
}

#[test]
fn each_slice_plays_the_eighth_the_order_says() {
    for order in ORDERS {
        let mut host = Host::slicing(512, order);
        let out = host.play(&numbered(2 * BAR));
        let sources: Vec<_> = (0..2).flat_map(|bar| order.slices().map(|slice| bar * BAR + slice * EIGHTH)).collect();
        assert_slices(&out, &sources, &format!("{order:?}"));
    }
}

#[test]
fn a_slice_that_was_not_heard_passes_the_sound() {
    // Playback starts on the bar's third beat, so its first four eighths were never heard.
    let mut host = Host::slicing(512, Order::TurnBack);
    host.beat = 2.0;
    let input = numbered(BAR);
    let out = host.play(&input);
    assert_eq!(out[..BAR / 2], input[..BAR / 2]);
    // From the next bar on, everything has been.
    assert_slices(&out[BAR / 2..], &[0, 1, 2, 3].map(|slice| BAR / 2 + slice * EIGHTH), "the next bar");
}

#[test]
fn a_loop_slices_the_same_each_time_round() {
    // Two beats from the bar's second, going round inside a block.
    let mut host = Host::slicing(4_096, Order::Repeat);
    (host.beat, host.looping) = (1.0, Some((1.0, 3.0)));
    let out = host.play(&numbered(3 * BAR / 2));
    let sources: Vec<_> = (0..3).flat_map(|round| [0, 0, 2, 2].map(|slice| round * BAR / 2 + slice * EIGHTH)).collect();
    assert_slices(&out, &sources, "looped");
}

#[test]
fn a_bar_of_three_beats_starts_the_pattern_and_the_order_again() {
    let mut host = Host::slicing(512, Order::TurnBack);
    host.signature = Some((3, 4));
    let out = host.play(&numbered(6 * BEAT));
    let sources: Vec<_> = (0..2).flat_map(|bar| [0, 1, 2, 3, 3, 2].map(|slice| bar * 3 * BEAT + slice * EIGHTH)).collect();
    assert_slices(&out, &sources, "3/4");

    let mut host = Host::gating(512, Pattern::Dotted);
    host.signature = Some((3, 4));
    let out = host.play(&vec![1.0; 6 * BEAT]);
    assert!(most_apart(&out[3 * BEAT + 6_000..], &out[6_000..3 * BEAT]) < 1e-3, "the second bar differs");
}

#[test]
fn without_a_position_or_a_tempo_it_counts_from_where_playback_starts() {
    for block in [100, 512] {
        let mut host = Host::gating(block, Pattern::Straight);
        let given = host.play(&vec![1.0; BAR]);
        let mut host = Host::gating(block, Pattern::Straight);
        (host.tempo, host.tells_position, host.signature) = (None, false, None);
        let counted = host.play(&vec![1.0; BAR]);
        assert!(most_apart(&given, &counted) < 1e-5);
    }
}

#[test]
fn a_tempo_ramp_is_not_a_jump() {
    let mut host = Host::slicing(512, Order::Repeat);
    let mut out = Vec::new();
    let input = numbered(4 * BAR);
    for (n, chunk) in input.chunks(512).enumerate() {
        host.tempo = Some(100.0 + n as f64 * 0.1);
        out.extend(host.play(chunk));
    }
    let sliced = out.iter().zip(&input).filter(|(a, b)| a != b).count();
    assert!(sliced > input.len() * 2 / 5, "only {sliced} of {} samples were from an earlier slice", input.len());
}

#[test]
fn stopped_the_sound_passes_untouched() {
    let input = numbered(BAR);
    for pattern in PATTERNS {
        let mut host = Host::gating(512, pattern);
        set(&host.plugin.params.slicer, Order::Shuffle);
        host.playing = false;
        assert_eq!(host.play(&input), input, "{pattern:?}");
    }
}

#[test]
fn at_0_depth_with_the_slicer_off_nothing_changes() {
    let input = numbered(BAR);
    assert_eq!(Host::new(512).play(&input), input);
}

#[test]
fn the_defaults_and_ids() {
    let params = TranceGateParams::default();
    assert_eq!(params.pattern.default_plain_value(), Pattern::Straight);
    assert_eq!(params.slicer.default_plain_value(), Order::Off);
    assert_eq!(params.depth.default_plain_value(), 1.0);
    assert_eq!(params.edge.default_plain_value(), 3.0);
    let ids: Vec<_> = params.param_map().into_iter().map(|(id, _, _)| id).collect();
    assert_eq!(ids, ["pattern", "slicer", "depth", "edge"]);
}
