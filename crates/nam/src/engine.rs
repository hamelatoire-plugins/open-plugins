//! What the audio thread runs for a loaded model and a loaded cabinet IR (ADR 0006). The lock-free
//! handover from the loader to the audio thread and back is `convolution`'s [`Mailbox`].

use crate::resample::RateBridge;
use crate::Model;
use convolution::convolver::{Convolver, Kernel};
/// The partition size, the channel count and the handover, the same as for any impulse response.
pub use convolution::engine::{block_for, Mailbox, MAX_CHANNELS};

/// The loudness Normalize brings every model to, in dB, as NAM's own plugin does.
pub const TARGET_LOUDNESS_DB: f32 = -18.0;

/// A model ready to play: the network, the state it starts from, and the bridge to its own rate.
pub struct ModelEngine {
    model: Option<Model>,
    /// The network just after prewarming, to go back to on reset without running it again.
    rest: Option<Model>,
    bridge: Option<RateBridge>,
    /// The last [`Self::latency`] samples of a signal that skips the model, for [`Self::delay_block`].
    beside: Vec<f32>,
    beside_pos: usize,
    /// The gain that brings the model to [`TARGET_LOUDNESS_DB`], or 1 if it doesn't say how loud it is.
    pub normalize_gain: f32,
}

impl ModelEngine {
    /// No model: the input passes through.
    pub fn empty() -> Self {
        Self { model: None, rest: None, bridge: None, beside: Vec::new(), beside_pos: 0, normalize_gain: 1.0 }
    }

    /// Prewarms the model and builds the bridge from `host_rate` to `model_rate`, if they differ.
    /// Not for the audio thread.
    pub fn new(mut model: Model, model_rate: Option<f32>, host_rate: f32, loudness: Option<f32>) -> Self {
        let bridge = model_rate
            .map(|r| r.round() as u32)
            .filter(|&r| r > 0 && r != host_rate.round() as u32)
            .map(|r| RateBridge::new(host_rate.round() as u32, r));
        model.prewarm();
        let normalize_gain = loudness.map_or(1.0, |l| 10f32.powf((TARGET_LOUDNESS_DB - l) / 20.0));
        let beside = vec![0.0; bridge.as_ref().map_or(0, RateBridge::latency)];
        Self { rest: Some(model.clone()), model: Some(model), bridge, beside, beside_pos: 0, normalize_gain }
    }

    /// Whether no model is loaded, so the input passes through.
    pub fn is_empty(&self) -> bool {
        self.model.is_none()
    }

    /// The delay resampling adds, in samples at the session's rate.
    pub fn latency(&self) -> usize {
        self.bridge.as_ref().map_or(0, RateBridge::latency)
    }

    /// Goes back to the prewarmed state.
    pub fn reset(&mut self) {
        if let (Some(m), Some(r)) = (&mut self.model, &self.rest) {
            m.copy_state(r);
        }
        if let Some(b) = &mut self.bridge {
            b.reset();
        }
        self.beside.fill(0.0);
        self.beside_pos = 0;
    }

    /// Runs `input` through the model into `output`, at the model's rate.
    pub fn process_block(&mut self, input: &[f32], output: &mut [f32]) {
        let Some(model) = &mut self.model else {
            output.copy_from_slice(input);
            return;
        };
        match &mut self.bridge {
            Some(bridge) => bridge.process_block(input, output, |io| model.process_block(io)),
            None => {
                output.copy_from_slice(input);
                model.process_block(output);
            }
        }
    }

    /// Delays a signal that skips the model by the model's latency, in place, so it stays in step
    /// with what [`Self::process_block`] gives for the same samples.
    pub fn delay_block(&mut self, io: &mut [f32]) {
        for x in io {
            let Some(oldest) = self.beside.get_mut(self.beside_pos) else { return };
            std::mem::swap(oldest, x);
            self.beside_pos = (self.beside_pos + 1) % self.beside.len();
        }
    }

    /// One sample, for tests.
    pub fn process(&mut self, x: f32) -> f32 {
        let mut y = [0.0];
        self.process_block(&[x], &mut y);
        y[0]
    }
}

/// A cabinet IR's convolution. With no response it passes the input through.
pub struct CabEngine {
    kernels: Vec<Kernel>,
    convolvers: Vec<Convolver>,
}

impl CabEngine {
    /// No response: the input passes through.
    pub fn empty() -> Self {
        Self { kernels: Vec::new(), convolvers: Vec::new() }
    }

    /// One or two channels of response. A stereo response gives the two output channels each
    /// their own cabinet, or the average on a mono bus.
    pub fn new(response: &[Vec<f32>], bus_channels: usize, block: usize) -> Self {
        let kernels: Vec<Kernel> = match (response.len(), bus_channels.clamp(1, MAX_CHANNELS)) {
            (0, _) => return Self::empty(),
            (1, _) => vec![Kernel::new(&response[0], block)],
            (_, 1) => {
                let mid: Vec<f32> = response[0].iter().zip(&response[1]).map(|(l, r)| 0.5 * (l + r)).collect();
                vec![Kernel::new(&mid, block)]
            }
            _ => vec![Kernel::new(&response[0], block), Kernel::new(&response[1], block)],
        };
        let convolvers = kernels.iter().map(Convolver::new).collect();
        Self { kernels, convolvers }
    }

    /// Whether no response is loaded, so the input passes through.
    pub fn is_empty(&self) -> bool {
        self.kernels.is_empty()
    }

    /// Whether each output channel gets its own response.
    pub fn is_stereo(&self) -> bool {
        self.kernels.len() > 1
    }

    /// How long the output rings after the input stops, in samples.
    pub fn tail(&self) -> usize {
        self.kernels.iter().map(Kernel::len).max().unwrap_or(0)
    }

    /// Clears the state, as if the input had always been silent.
    pub fn reset(&mut self) {
        for c in &mut self.convolvers {
            c.reset();
        }
    }

    /// Convolves one sample with the response of `channel` (0 for a mono response).
    #[inline]
    pub fn process(&mut self, channel: usize, x: f32) -> f32 {
        if self.kernels.is_empty() {
            return x;
        }
        let c = channel.min(self.kernels.len() - 1);
        self.convolvers[c].process(&self.kernels[c], x)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NamFile;
    use serde_json::json;

    fn gain_model(gain: f32, rate: u32) -> NamFile {
        NamFile::from_json(&json!({
            "version": "0.5.0", "architecture": "Linear", "sample_rate": rate,
            "config": {"receptive_field": 1, "bias": false}, "weights": [gain],
            "metadata": {"loudness": -12.0}
        }))
        .unwrap()
    }

    #[test]
    fn empty_engines_pass_the_input_through() {
        assert_eq!(ModelEngine::empty().process(0.3), 0.3);
        assert_eq!(CabEngine::empty().process(1, -0.7), -0.7);
    }

    #[test]
    fn model_at_the_session_rate_has_no_latency() {
        let f = gain_model(0.5, 48_000);
        let mut e = ModelEngine::new(f.model, f.sample_rate, 48_000.0, f.metadata.loudness);
        assert_eq!(e.latency(), 0);
        assert_eq!(e.process(1.0), 0.5);
        // -12 dB loud, brought to -18 dB.
        assert!((e.normalize_gain - 0.5012).abs() < 1e-3);
    }

    #[test]
    fn model_at_another_rate_is_bridged() {
        let f = gain_model(0.5, 48_000);
        let mut e = ModelEngine::new(f.model, f.sample_rate, 44_100.0, None);
        let l = e.latency();
        assert!(l > 0);
        let x: Vec<f32> = (0..20_000).map(|i| (i as f32 * 0.05).sin()).collect();
        let y: Vec<f32> = x.iter().map(|&v| e.process(v)).collect();
        let worst = (l + 1000..x.len()).map(|i| (y[i] - 0.5 * x[i - l]).abs()).fold(0.0f32, f32::max);
        assert!(worst < 2e-3, "{worst}");
        e.reset();
        assert_eq!(e.process(1.0), 0.0, "reset empties the bridge");
    }

    #[test]
    fn what_skips_the_model_is_delayed_as_much_as_what_goes_through_it() {
        for (model_rate, host_rate) in [(48_000, 48_000.0), (48_000, 44_100.0), (44_100, 96_000.0), (48_000, 192_000.0)] {
            let f = gain_model(1.0, model_rate);
            let mut e = ModelEngine::new(f.model, f.sample_rate, host_rate, None);
            for pass in 0..2 {
                let x: Vec<f32> = (0..12_800).map(|i| (i as f32 * 0.02).sin()).collect();
                let (mut through, mut beside) = (vec![0.0; x.len()], x.clone());
                // Odd block sizes, which the delay must not depend on.
                for (x, (y, b)) in x.chunks(61).zip(through.chunks_mut(61).zip(beside.chunks_mut(61))) {
                    e.process_block(x, y);
                    e.delay_block(b);
                }
                assert!(beside[..e.latency()].iter().all(|&v| v == 0.0), "pass {pass}: reset empties the delay");
                let worst = through[2_000..].iter().zip(&beside[2_000..]).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
                assert!(worst < 2e-3, "{model_rate} in {host_rate}: {worst}");
                e.reset();
            }
        }
        let mut x = [0.5];
        ModelEngine::empty().delay_block(&mut x);
        assert_eq!(x, [0.5]);
    }

    #[test]
    fn stereo_response_keeps_the_channels_apart() {
        let mut e = CabEngine::new(&[vec![1.0], vec![0.5]], 2, 128);
        assert!(e.is_stereo());
        assert_eq!(e.process(0, 1.0), 1.0);
        assert_eq!(e.process(1, 1.0), 0.5);
        let mut mono = CabEngine::new(&[vec![1.0], vec![0.5]], 1, 128);
        assert_eq!(mono.process(0, 1.0), 0.75);
    }

    /// Everything the audio thread does with the engines: a model of each architecture that keeps
    /// state, through the rate bridge and not, in odd block sizes, and a reset.
    #[test]
    fn processing_never_allocates() {
        let wavenet = json!({
            "version": "0.5.0", "architecture": "WaveNet", "sample_rate": 48000,
            "config": {
                "layers": [{
                    "input_size": 1, "condition_size": 1, "channels": 2, "head_size": 1,
                    "kernel_size": 3, "dilations": [1, 2, 4], "activation": "Tanh", "gated": true, "head_bias": false
                }],
                "head_scale": 0.1
            },
            "weights": vec![0.1f32; 2 + 3 * (4 * 2 * 3 + 4 + 4 + 2 * 2 + 2) + 2 + 1]
        });
        let lstm = json!({
            "version": "0.5.0", "architecture": "LSTM", "sample_rate": 48000,
            "config": {"num_layers": 1, "input_size": 1, "hidden_size": 2}, "weights": vec![0.1f32; 4 * 2 * 3 + 4 * 2 + 2 * 2 + 2 + 1]
        });
        let linear = json!({
            "version": "0.5.0", "architecture": "Linear", "sample_rate": 48000,
            "config": {"receptive_field": 3, "bias": true}, "weights": [1.0, 0.5, 0.25, 0.1]
        });
        let mut cab = CabEngine::new(&[vec![0.01; 1000], vec![0.02; 1000]], 2, block_for(48_000.0));
        for json in [wavenet, lstm, linear] {
            let f = NamFile::from_json(&json).expect("a small model");
            for host in [44_100.0, 48_000.0] {
                let mut model = ModelEngine::new(f.model.clone(), f.sample_rate, host, None);
                let mut sum = 0.0;
                nice_assert_no_alloc::assert_no_alloc(|| {
                    for len in [1, 64, 100, 7].into_iter().cycle().take(200) {
                        let (xs, mut ys) = ([0.2; 100], [0.0; 100]);
                        model.process_block(&xs[..len], &mut ys[..len]);
                        for y in &ys[..len] {
                            sum += cab.process(0, *y) + cab.process(1, *y);
                        }
                    }
                    model.reset();
                    cab.reset();
                });
                assert!(sum.is_finite() && sum != 0.0, "{} at {host} Hz: {sum}", f.architecture);
            }
        }
    }
}
