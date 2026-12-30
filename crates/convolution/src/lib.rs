//! Playing impulse responses with no latency, for Open IR Loader, Open Convolution Reverb, Open
//! NAM Player and Open Bass Pedalboard.
//!
//! [`ir`] reads, resamples and shapes a response, off the audio thread. [`convolver`] convolves
//! one channel with it, and never allocates once it's built. `spread` does the far end of a long one,
//! a little at a time. [`engine`] puts the two together for
//! a stereo bus, and has the [`engine::Mailbox`] that hands engines to the audio thread and back
//! without locks. The reasons are in Open IR Loader's ADR 0003 (the convolution) and ADR 0004
//! (the loading and the handover).

pub mod convolver;
pub mod engine;
pub mod ir;
mod spread;

/// Makes `assert_no_alloc` see allocations. In a plugin, nice-plug installs it. Release builds, which
/// only time things, don't have it.
#[cfg(all(test, debug_assertions))]
#[global_allocator]
static ALLOCATOR: nice_assert_no_alloc::AllocDisabler = nice_assert_no_alloc::AllocDisabler;
