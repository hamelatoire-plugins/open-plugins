//! The convolution engine for one loaded response, and the lock-free handover from the loader to
//! the audio thread (Open IR Loader ADR 0004).

use crate::convolver::{Convolver, Kernel};
use std::ptr;
use std::sync::atomic::{AtomicPtr, Ordering};

/// The most channels an [`Engine`] convolves.
pub const MAX_CHANNELS: usize = 2;

/// The partition size for a sample rate: 128 samples at 44.1 and 48 kHz, doubled for each
/// doubling of the rate, so the tail's cost per second stays about the same (Open IR Loader ADR 0003).
pub fn block_for(sample_rate: f32) -> usize {
    128 * ((sample_rate / 48_000.0).ceil().max(1.0) as usize).next_power_of_two()
}

/// Everything the audio thread needs to convolve with one response, built off the audio thread.
/// An engine with no kernels passes the input through, for when no response is loaded.
pub struct Engine {
    kernels: Vec<Kernel>,
    convolvers: Vec<Convolver>,
    /// The kernel each channel uses.
    map: [usize; MAX_CHANNELS],
    tail: usize,
}

impl Engine {
    /// An engine that passes the input through.
    pub fn empty() -> Self {
        Self { kernels: Vec::new(), convolvers: Vec::new(), map: [0; MAX_CHANNELS], tail: 0 }
    }

    /// An engine for `bus_channels` channels of audio. A mono response serves both channels. A
    /// stereo response convolves the left channel with its left and the right with its right, or
    /// a mono bus with the two averaged.
    pub fn new(response: &[Vec<f32>], bus_channels: usize, block: usize) -> Self {
        let bus_channels = bus_channels.clamp(1, MAX_CHANNELS);
        let kernels: Vec<Kernel> = match (response.len(), bus_channels) {
            (0, _) => return Self::empty(),
            (1, _) => vec![Kernel::new(&response[0], block)],
            (_, 1) => {
                let mid: Vec<f32> = response[0].iter().zip(&response[1]).map(|(l, r)| 0.5 * (l + r)).collect();
                vec![Kernel::new(&mid, block)]
            }
            _ => vec![Kernel::new(&response[0], block), Kernel::new(&response[1], block)],
        };
        let map = [0, kernels.len() - 1];
        let convolvers = (0..MAX_CHANNELS).map(|c| Convolver::new(&kernels[map[c]])).collect();
        let tail = kernels.iter().map(Kernel::len).max().unwrap_or(0);
        Self { kernels, convolvers, map, tail }
    }

    /// How long the output rings after the input stops, in samples.
    pub fn tail(&self) -> usize {
        self.tail
    }

    /// Whether no response is loaded, so the input passes through.
    pub fn is_empty(&self) -> bool {
        self.kernels.is_empty()
    }

    /// Clears the state, as if the input had always been silent.
    pub fn reset(&mut self) {
        for c in &mut self.convolvers {
            c.reset();
        }
    }

    /// Convolves one sample of `channel`.
    #[inline]
    pub fn process(&mut self, channel: usize, x: f32) -> f32 {
        if self.kernels.is_empty() {
            return x;
        }
        let channel = channel.min(MAX_CHANNELS - 1);
        self.convolvers[channel].process(&self.kernels[self.map[channel]], x)
    }
}

/// Hands engines from the loader to the audio thread and back without locks or allocation on
/// the audio thread. The loader [`post`](Self::post)s a new engine. The audio thread
/// [`take`](Self::take)s it and later [`retire`](Self::retire)s the one it replaced, which the
/// loader or the editor frees with [`collect`](Self::collect), so the audio thread never frees
/// memory either.
pub struct Mailbox<T> {
    incoming: AtomicPtr<T>,
    retired: AtomicPtr<T>,
}

impl<T> Default for Mailbox<T> {
    fn default() -> Self {
        Self { incoming: AtomicPtr::new(ptr::null_mut()), retired: AtomicPtr::new(ptr::null_mut()) }
    }
}

impl<T> Mailbox<T> {
    /// Offers a new engine, replacing one the audio thread hasn't taken yet. Not for the audio
    /// thread, since it may free that one.
    pub fn post(&self, engine: Box<T>) {
        let old = self.incoming.swap(Box::into_raw(engine), Ordering::AcqRel);
        if !old.is_null() {
            // SAFETY: only `post` and `take` swap pointers out of `incoming`, and each pointer
            // came from `Box::into_raw`, so whoever swaps it out owns it.
            drop(unsafe { Box::from_raw(old) });
        }
        self.collect();
    }

    /// The newest posted engine, if there's one. Real-time safe.
    pub fn take(&self) -> Option<Box<T>> {
        let engine = self.incoming.swap(ptr::null_mut(), Ordering::AcqRel);
        // SAFETY: as in `post`.
        (!engine.is_null()).then(|| unsafe { Box::from_raw(engine) })
    }

    /// Hands back an engine the audio thread is done with. Real-time safe. Gives it back if the
    /// last one hasn't been collected yet, so the caller can try again later.
    pub fn retire(&self, engine: Box<T>) -> Result<(), Box<T>> {
        let raw = Box::into_raw(engine);
        match self.retired.compare_exchange(ptr::null_mut(), raw, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => Ok(()),
            // SAFETY: the exchange failed, so `raw` is still only ours.
            Err(_) => Err(unsafe { Box::from_raw(raw) }),
        }
    }

    /// Frees a retired engine. Not for the audio thread.
    pub fn collect(&self) {
        let old = self.retired.swap(ptr::null_mut(), Ordering::AcqRel);
        if !old.is_null() {
            // SAFETY: only `collect` swaps pointers out of `retired`.
            drop(unsafe { Box::from_raw(old) });
        }
    }
}

impl<T> Drop for Mailbox<T> {
    fn drop(&mut self) {
        drop(self.take());
        self.collect();
    }
}

// SAFETY: the mailbox only moves owned boxes between threads.
unsafe impl<T: Send> Send for Mailbox<T> {}
// SAFETY: as above.
unsafe impl<T: Send> Sync for Mailbox<T> {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partition_size_follows_the_sample_rate() {
        assert_eq!(block_for(44_100.0), 128);
        assert_eq!(block_for(48_000.0), 128);
        assert_eq!(block_for(96_000.0), 256);
        assert_eq!(block_for(192_000.0), 512);
    }

    #[test]
    fn empty_engine_passes_the_input_through() {
        let mut e = Engine::empty();
        assert_eq!(e.process(0, 0.3), 0.3);
        assert_eq!(e.process(1, -0.7), -0.7);
    }

    #[test]
    fn stereo_response_keeps_the_channels_apart() {
        let mut e = Engine::new(&[vec![1.0], vec![0.5]], 2, 128);
        assert_eq!(e.process(0, 1.0), 1.0);
        assert_eq!(e.process(1, 1.0), 0.5);
        let mut mono = Engine::new(&[vec![1.0], vec![0.5]], 1, 128);
        assert_eq!(mono.process(0, 1.0), 0.75);
        let mut shared = Engine::new(&[vec![0.25]], 2, 128);
        assert_eq!(shared.process(1, 1.0), 0.25);
    }

    #[test]
    fn mailbox_hands_over_the_newest_engine_and_takes_back_the_old() {
        let mailbox = Mailbox::<Engine>::default();
        assert!(mailbox.take().is_none());
        mailbox.post(Box::new(Engine::new(&[vec![1.0]], 1, 128)));
        mailbox.post(Box::new(Engine::new(&[vec![0.5]], 1, 128)));
        let mut newest = mailbox.take().unwrap();
        assert_eq!(newest.process(0, 1.0), 0.5);
        assert!(mailbox.take().is_none());

        assert!(mailbox.retire(newest).is_ok());
        let second = mailbox.retire(Box::new(Engine::empty()));
        assert!(second.is_err(), "the slot is full until it's collected");
        mailbox.collect();
        assert!(mailbox.retire(second.unwrap_err()).is_ok());
    }

    #[test]
    fn taking_running_and_retiring_an_engine_never_allocates() {
        let mailbox = Mailbox::<Engine>::default();
        mailbox.post(Box::new(Engine::new(&[vec![0.1; 1000], vec![0.2; 1000]], 2, 128)));
        nice_assert_no_alloc::assert_no_alloc(|| {
            if let Some(mut engine) = mailbox.take() {
                for i in 0..2_000 {
                    let x = (i as f32 * 0.05).sin();
                    std::hint::black_box((engine.process(0, x), engine.process(1, x)));
                }
                engine.reset();
                assert!(mailbox.retire(engine).is_ok());
            }
        });
        mailbox.collect();
    }

    /// The share of one core stereo responses of several lengths take, on average and in the worst
    /// host buffer, for small buffers. Each run is repeated and every buffer keeps its quickest
    /// time, so that other programs don't count. Run with
    /// `cargo test -p convolution --release --lib -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn cpu_use_on_average_and_in_the_worst_buffer() {
        for sample_rate in [48_000.0, 96_000.0] {
            for seconds in [0.05, 0.2, 0.5, 2.0, 10.0] {
                let ir: Vec<f32> = (0..(seconds * sample_rate) as usize).map(|i| ((i * 7919) % 1000) as f32 / 1000.0 - 0.5).collect();
                let mut e = Engine::new(&[ir.clone(), ir.clone()], 2, block_for(sample_rate));
                let x = |i: usize| ((i * 31) % 100) as f32 / 100.0 - 0.5;
                let mut sum = 0.0;
                // Every partition in use, and a whole number of the largest ones, so each repeat below
                // does the same work.
                for i in 0..ir.len().next_multiple_of(65_536) {
                    sum += e.process(0, x(i)) + e.process(1, x(i));
                }
                for buffer in [16, 32, 64, 256] {
                    let buffers = 65_536 / buffer;
                    let mut quickest = vec![f32::MAX; buffers];
                    for _ in 0..12 {
                        for (b, quickest) in quickest.iter_mut().enumerate() {
                            let start = std::time::Instant::now();
                            for i in b * buffer..(b + 1) * buffer {
                                sum += e.process(0, x(i)) + e.process(1, x(i));
                            }
                            *quickest = quickest.min(start.elapsed().as_secs_f32());
                        }
                    }
                    let share = 100.0 * sample_rate / buffer as f32;
                    let average = quickest.iter().sum::<f32>() / buffers as f32 * share;
                    let worst = quickest.iter().fold(0.0f32, |m, &v| m.max(v)) * share;
                    println!("{sample_rate} Hz, {seconds} s, buffers of {buffer}: {average:.2}% on average, {worst:.1}% at worst");
                }
                assert!(sum.is_finite());
            }
        }
    }
}
