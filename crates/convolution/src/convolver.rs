//! Zero-latency partitioned convolution (Open IR Loader ADR 0003, and Open Convolution Reverb
//! ADR 0003 for long responses).
//!
//! The impulse response is split at `block` samples. The head, `h[..block]`, is convolved
//! directly, one sample at a time. The tail, `h[block..]`, is cut into partitions of `block`
//! samples and convolved by uniform partitioned overlap-save: every `block` input samples, one
//! FFT of the last two blocks of input goes into a frequency-domain delay line, each partition's
//! spectrum multiplies the input spectrum from that many blocks ago, and one inverse FFT gives the
//! tail's output for the *next* block. The tail starts `block` samples into the response, so
//! that one block of delay is exactly what it needs, and the sum has no latency.
//!
//! A long response has larger partitions further in, which cost far less for each second of it:
//! [`GROWTH`] times `block`, and then that again. Their work is spread evenly over the slices of a
//! block ([`crate::spread`]), so no block is slow, and the time that takes is why each size starts two
//! of its own partitions into the response. The smaller size covers what's before that.
//!
//! [`Kernel`] holds what depends only on the impulse response and is shared between channels.
//! [`Convolver`] holds one channel's running state. Both allocate everything in `new`, so
//! [`Convolver::process`] never allocates.

use crate::spread::{Level, Running};
use realfft::num_complex::Complex32;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use std::sync::Arc;

/// How many times larger each size of partition is than the one before.
pub const GROWTH: usize = 8;
/// How many sizes of larger partition there are, at most.
const LARGER_SIZES: usize = 2;
/// The fewest partitions worth a size of their own. With fewer, their FFTs would cost more than
/// what they save.
const WORTHWHILE: usize = 4;
/// How many running sums the head's convolution keeps. It divides every block.
const SUMS: usize = 16;
/// How many slices of a block the larger partitions' work is spread over.
const SLICES: usize = 4;

/// The prepared impulse response: the direct head and the tail's partition spectra.
pub struct Kernel {
    block: usize,
    bins: usize,
    partitions: usize,
    /// The head, reversed, so the direct convolution reads the history forwards.
    head_reversed: Box<[f32]>,
    /// Each tail partition's spectrum, `bins` values per partition, scaled by `1 / (2 * block)`
    /// so the unnormalised inverse FFT comes back at unit gain.
    spectra: Box<[Complex32]>,
    /// The larger partitions, smallest first. None in a short response.
    levels: Vec<Level>,
    len: usize,
    fft: Arc<dyn RealToComplex<f32>>,
    ifft: Arc<dyn ComplexToReal<f32>>,
}

impl Kernel {
    /// Prepares `ir` for convolution in blocks of `block` samples (a power of two, 16 or more). Allocates and
    /// runs FFTs, so call it off the audio thread.
    pub fn new(ir: &[f32], block: usize) -> Self {
        assert!(block.is_power_of_two() && block >= SUMS);
        let size = 2 * block;
        let bins = block + 1;
        let mut planner = RealFftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(size);
        let ifft = planner.plan_fft_inverse(size);

        let mut head_reversed = vec![0.0; block].into_boxed_slice();
        for (j, &h) in ir.iter().take(block).enumerate() {
            head_reversed[block - 1 - j] = h;
        }

        // Where each larger size starts, and so where the one before it ends.
        let starts = |size: usize| 2 * size;
        let sizes: Vec<usize> = (1..=LARGER_SIZES as u32)
            .map(|k| block * GROWTH.pow(k))
            .take_while(|&size| ir.len() > starts(size) + (WORTHWHILE - 1) * size)
            .collect();
        let end_before = |next: Option<&usize>| next.map_or(ir.len(), |&size| starts(size));
        let levels = (0..sizes.len()).map(|k| Level::new(&ir[starts(sizes[k])..end_before(sizes.get(k + 1))], sizes[k])).collect();

        let tail = ir.get(block..end_before(sizes.first())).unwrap_or(&[]);
        let partitions = tail.len().div_ceil(block);
        let mut spectra = vec![Complex32::default(); partitions * bins].into_boxed_slice();
        let mut time = vec![0.0; size];
        let mut scratch = fft.make_scratch_vec();
        let scale = 1.0 / size as f32;
        for (p, chunk) in tail.chunks(block).enumerate() {
            time.fill(0.0);
            for (t, &h) in time.iter_mut().zip(chunk) {
                *t = h * scale;
            }
            let out = &mut spectra[p * bins..(p + 1) * bins];
            let _ = fft.process_with_scratch(&mut time, out, &mut scratch);
        }

        Self { block, bins, partitions, head_reversed, spectra, levels, len: ir.len(), fft, ifft }
    }

    /// The impulse response's length in samples.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether there's no response: the output is silence.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The partition size, in samples.
    pub fn block(&self) -> usize {
        self.block
    }
}

/// The sum of the products of `a` and `b`, whose length is a multiple of [`SUMS`]. One running sum
/// would have to add the products in order, so the compiler couldn't use vectors.
#[inline]
fn dot(a: &[f32], b: &[f32]) -> f32 {
    debug_assert!(a.len() == b.len() && a.len().is_multiple_of(SUMS));
    let mut sums = [0.0; SUMS];
    for (a, b) in a.as_chunks::<SUMS>().0.iter().zip(b.as_chunks::<SUMS>().0) {
        for ((sum, a), b) in sums.iter_mut().zip(a).zip(b) {
            *sum += a * b;
        }
    }
    sums.iter().sum()
}

/// One channel's convolution state for a [`Kernel`].
pub struct Convolver {
    block: usize,
    /// The last `block` inputs, written twice (at `pos` and `pos + block`) so the direct
    /// convolution reads one contiguous slice.
    history: Box<[f32]>,
    pos: usize,
    /// The previous block of input and the one being filled, the overlap-save window.
    window: Box<[f32]>,
    fill: usize,
    /// The input spectra of the last `partitions` blocks, a ring that `slot` points into.
    delay_line: Box<[Complex32]>,
    slot: usize,
    /// The tail's output for the block being filled.
    tail_out: Box<[f32]>,
    time: Box<[f32]>,
    sum: Box<[Complex32]>,
    fft_scratch: Box<[Complex32]>,
    ifft_scratch: Box<[Complex32]>,
    /// The state of the larger partitions.
    levels: Vec<Running>,
}

impl Convolver {
    /// Empty state for one channel of `kernel`. Allocates, so call it off the audio thread.
    pub fn new(kernel: &Kernel) -> Self {
        let block = kernel.block;
        let zeros = |n: usize| vec![0.0f32; n].into_boxed_slice();
        let complex = |n: usize| vec![Complex32::default(); n].into_boxed_slice();
        Self {
            block,
            history: zeros(2 * block),
            pos: 0,
            window: zeros(2 * block),
            fill: 0,
            delay_line: complex(kernel.partitions.max(1) * kernel.bins),
            slot: 0,
            tail_out: zeros(block),
            time: zeros(2 * block),
            sum: complex(kernel.bins),
            fft_scratch: complex(kernel.fft.get_scratch_len()),
            ifft_scratch: complex(kernel.ifft.get_scratch_len()),
            levels: kernel.levels.iter().map(Running::new).collect(),
        }
    }

    /// Clears the state, as if the input had always been silent.
    pub fn reset(&mut self) {
        self.history.fill(0.0);
        self.window.fill(0.0);
        self.delay_line.fill(Complex32::default());
        self.tail_out.fill(0.0);
        self.pos = 0;
        self.fill = 0;
        self.slot = 0;
        for level in &mut self.levels {
            level.reset();
        }
    }

    /// Convolves one sample. `kernel` must be the one this convolver was made for.
    #[inline]
    pub fn process(&mut self, kernel: &Kernel, x: f32) -> f32 {
        let block = self.block;
        debug_assert_eq!(block, kernel.block);

        // The head, directly: x[n - j] for j in 0..block sits at history[pos + block - j].
        self.pos = (self.pos + 1) % block;
        self.history[self.pos] = x;
        self.history[self.pos + block] = x;
        let recent = &self.history[self.pos + 1..self.pos + 1 + block];
        let mut y = dot(recent, &kernel.head_reversed);

        if kernel.partitions == 0 {
            return y;
        }
        y += self.tail_out[self.fill];
        self.window[block + self.fill] = x;
        self.fill += 1;
        if self.levels.is_empty() {
            if self.fill == block {
                self.fill = 0;
                self.tail_block(kernel);
            }
        } else if self.fill.is_multiple_of(block / SLICES) {
            self.slice(kernel);
        }
        y
    }

    /// Runs what's due at the end of a slice of a block: the larger partitions' share of work, and
    /// the tail's at the end of the block. The output for the next slice goes in `tail_out`.
    fn slice(&mut self, kernel: &Kernel) {
        let (block, slice) = (self.block, self.block / SLICES);
        // Just filled, and where it stays when `tail_block` moves the window on a block.
        let mut input = block + self.fill - slice;
        if self.fill == block {
            self.fill = 0;
            self.tail_block(kernel);
            input -= block;
        }
        let input = &self.window[input..input + slice];
        let out = &mut self.tail_out[self.fill..self.fill + slice];
        for (running, level) in self.levels.iter_mut().zip(&kernel.levels) {
            running.advance(level, input, out);
        }
    }

    /// Runs the tail for the block that just filled, writing the output for the next one.
    fn tail_block(&mut self, kernel: &Kernel) {
        let (block, bins, partitions) = (self.block, kernel.bins, kernel.partitions);
        self.time.copy_from_slice(&self.window);
        let spectrum = &mut self.delay_line[self.slot * bins..(self.slot + 1) * bins];
        let _ = kernel.fft.process_with_scratch(&mut self.time, spectrum, &mut self.fft_scratch);

        self.sum.fill(Complex32::default());
        for p in 0..partitions {
            let slot = (self.slot + partitions - p) % partitions;
            let x = &self.delay_line[slot * bins..(slot + 1) * bins];
            let h = &kernel.spectra[p * bins..(p + 1) * bins];
            for ((s, x), h) in self.sum.iter_mut().zip(x).zip(h) {
                *s += x * h;
            }
        }
        // A real signal's spectrum has real values at DC and Nyquist, which realfft checks.
        self.sum[0].im = 0.0;
        self.sum[bins - 1].im = 0.0;
        let _ = kernel.ifft.process_with_scratch(&mut self.sum, &mut self.time, &mut self.ifft_scratch);
        self.tail_out.copy_from_slice(&self.time[block..]);

        self.window.copy_within(block.., 0);
        self.slot = (self.slot + 1) % partitions;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A repeatable noise source, so failures can be reproduced.
    fn noise(len: usize, seed: u32) -> Vec<f32> {
        let mut state = seed.wrapping_mul(747_796_405).wrapping_add(2_891_336_453) | 1;
        (0..len)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                state as f32 / u32::MAX as f32 * 2.0 - 1.0
            })
            .collect()
    }

    fn direct(x: &[f32], h: &[f32]) -> Vec<f32> {
        (0..x.len()).map(|n| (0..h.len().min(n + 1)).map(|j| h[j] as f64 * x[n - j] as f64).sum::<f64>() as f32).collect()
    }

    fn convolve(x: &[f32], h: &[f32], block: usize) -> Vec<f32> {
        let kernel = Kernel::new(h, block);
        let mut conv = Convolver::new(&kernel);
        x.iter().map(|&s| conv.process(&kernel, s)).collect()
    }

    #[test]
    fn matches_direct_convolution() {
        // Shorter than a block, exactly one block, a few partitions and a ragged last one.
        for (ir_len, block) in [(5, 64), (64, 64), (65, 64), (1000, 64), (3001, 128), (777, 32)] {
            let h: Vec<f32> =
                noise(ir_len, ir_len as u32).iter().enumerate().map(|(i, v)| v * (-(i as f32) / ir_len as f32 * 4.0).exp()).collect();
            let x = noise(5000, 7);
            let expected = direct(&x, &h);
            let got = convolve(&x, &h, block);
            let worst = expected.iter().zip(&got).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
            let peak = expected.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(worst < 1e-4 * peak.max(1.0), "IR {ir_len}, block {block}: error {worst}");
        }
    }

    /// A click at every place in the head, for every block the plugins use and the smallest one.
    #[test]
    fn the_head_keeps_every_sample_of_the_response() {
        for block in [16, 128, 256, 512] {
            for at in 0..block {
                let mut h = vec![0.0; block];
                h[at] = 0.5;
                let mut x = vec![0.0; 2 * block];
                x[3] = 1.0;
                let got = convolve(&x, &h, block);
                let expected: Vec<f32> = (0..x.len()).map(|n| if n == at + 3 { 0.5 } else { 0.0 }).collect();
                assert_eq!(got, expected, "a click at {at}, block {block}");
            }
        }
    }

    /// Long enough for both larger sizes, checked where they meet and in the last partitions.
    #[test]
    fn long_responses_match_direct_convolution() {
        // Just under and over where each size starts to be used, and a ragged end well past them.
        for (ir_len, block) in [(1279, 32), (1281, 32), (10_240, 32), (10_241, 32), (25_003, 32), (30_001, 64)] {
            let h = noise(ir_len, ir_len as u32);
            let x = noise(ir_len + 9_000, 7);
            let got = convolve(&x, &h, block);
            let (mut worst, mut peak) = (0.0f64, 0.0f64);
            for n in (0..x.len()).step_by(37) {
                let expected: f64 = (0..ir_len.min(n + 1)).map(|j| h[j] as f64 * x[n - j] as f64).sum();
                worst = worst.max((expected - got[n] as f64).abs());
                peak = peak.max(expected.abs());
            }
            assert!(worst < 2e-6 * peak, "IR {ir_len}, block {block}: error {worst} of {peak}");
        }
    }

    /// A click at any place in the response comes out exactly there, whichever partition it's in.
    #[test]
    fn every_partition_size_keeps_its_place() {
        let len = 30_000;
        // Around the starts of the partitions of 32, 256 and 2048 samples.
        for at in [0, 31, 32, 511, 512, 513, 767, 768, 4_095, 4_096, 4_097, 6_143, 6_144, 29_999] {
            let mut h = vec![0.0; len];
            h[at] = 1.0;
            let mut x = vec![0.0; 40_000];
            x[5] = 1.0;
            let got = convolve(&x, &h, 32);
            for (n, y) in got.iter().enumerate() {
                let expected = if n == at + 5 { 1.0 } else { 0.0 };
                assert!((y - expected).abs() < 1e-6, "a click at {at}: {y} at {n}");
            }
        }
    }

    #[test]
    fn a_long_response_after_a_reset_starts_from_silence() {
        let h = noise(30_000, 5);
        let x = noise(35_000, 9);
        let kernel = Kernel::new(&h, 32);
        let mut conv = Convolver::new(&kernel);
        let first: Vec<f32> = x.iter().map(|&s| conv.process(&kernel, s)).collect();
        // In the middle of every size's block.
        for s in noise(1_111, 3) {
            conv.process(&kernel, s);
        }
        conv.reset();
        let again: Vec<f32> = x.iter().map(|&s| conv.process(&kernel, s)).collect();
        assert_eq!(first, again);
    }

    #[test]
    fn unit_impulse_passes_the_input_through() {
        let x = noise(2000, 3);
        for block in [32, 128, 512] {
            let got = convolve(&x, &[1.0], block);
            assert_eq!(got, x, "block {block}");
        }
        // An impulse with a long, silent tail still passes the input through, without latency.
        let mut h = vec![0.0; 4000];
        h[0] = 1.0;
        let got = convolve(&x, &h, 128);
        let worst = x.iter().zip(&got).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
        assert!(worst < 1e-5, "error {worst}");
    }

    #[test]
    fn a_delayed_impulse_delays_the_input() {
        let x = noise(3000, 11);
        let mut h = vec![0.0; 1500];
        h[700] = 0.5;
        let got = convolve(&x, &h, 64);
        for n in 0..x.len() {
            let expected = if n >= 700 { 0.5 * x[n - 700] } else { 0.0 };
            assert!((got[n] - expected).abs() < 1e-5, "sample {n}: {} against {expected}", got[n]);
        }
    }

    #[test]
    fn processing_never_allocates() {
        for len in [900, 30_000] {
            let kernel = Kernel::new(&noise(len, 5), 64);
            let mut conv = Convolver::new(&kernel);
            nice_assert_no_alloc::assert_no_alloc(|| {
                // Enough blocks to run every size's FFTs many times.
                for i in 0..20_000 {
                    std::hint::black_box(conv.process(&kernel, (i as f32 * 0.05).sin()));
                }
                conv.reset();
            });
        }
    }

    #[test]
    fn reset_clears_the_tail() {
        let h = noise(900, 5);
        let kernel = Kernel::new(&h, 64);
        let mut conv = Convolver::new(&kernel);
        for s in noise(1000, 9) {
            conv.process(&kernel, s);
        }
        conv.reset();
        let out: Vec<f32> = (0..2000).map(|_| conv.process(&kernel, 0.0)).collect();
        assert!(out.iter().all(|&v| v == 0.0));
    }
}
