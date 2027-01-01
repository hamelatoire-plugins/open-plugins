//! Samples for the plugins that play them: decoding a file, off the audio thread ([`Sample`]), and
//! handing the result to the audio thread without it ever waiting, allocating or freeing memory
//! ([`Table`]). [`stream_file`] reads a file of any length without keeping it. What a plugin saves, and under which names, stays in the plugin.

mod sample;
mod stream;
mod table;

pub use sample::{Sample, EXTENSIONS, MAX_SECONDS, PEAK_POINTS};
pub use stream::{stream_file, Chunk};
pub use table::{Slots, Table};

// The allocator nice-plug's `assert_process_allocs` installs in a plugin's debug build.
#[cfg(test)]
#[global_allocator]
static ALLOCATOR: nice_assert_no_alloc::AllocDisabler = nice_assert_no_alloc::AllocDisabler;
