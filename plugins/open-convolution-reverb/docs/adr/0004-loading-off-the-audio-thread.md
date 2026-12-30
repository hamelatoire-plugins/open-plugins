---
status: accepted (built)
---

# Responses are prepared off the audio thread and handed over lock-free

Reading a WAV file, resampling it and computing the partition spectra allocate and take milliseconds, which the audio thread can't afford. `src/loader.rs` does all of it on nice-plug's background thread, or on the host's thread in `activate()`, and builds a complete `Engine` (the kernels plus each channel's convolution state). `engine::Mailbox` hands it to the audio thread through two atomic pointers:

- The loader **posts** the new engine into `incoming`, freeing any the audio thread never took.
- The audio thread **takes** it with one atomic swap, then crossfades from the old engine to the new one over 30 ms so a change doesn't click.
- When the fade ends it **retires** the old engine into `retired` with a compare-and-swap. If that slot is still full it keeps the engine, tries again next block, and takes no new engine until then.
- The loader and the editor **collect** the retired engine and free it, so the audio thread never allocates or frees.

Loading:

- The WAV is read with hound (8 to 32-bit integer or 32-bit float, the first two channels), at most 20.5 seconds of it, and resampled to the host's rate with a windowed-sinc resampler (`ir::resample`). The file and the resampled response are both cached, so Size and Damping ([ADR 0013](0013-size-and-damping.md)), Decay ([ADR 0012](0012-pre-delay-decay-and-width.md)), Start, Length and Normalize rebuild the engine without reading the file again, and only Size resamples it.
- **Start** (0 to 200 ms) skips the beginning. **Length** (10 ms to 10 s, [ADR 0003](0003-zero-latency-partitioned-convolution.md)) keeps what follows, with a short fade-out when it cuts the response short. **Normalize** scales the response to unit energy, so noise comes out at the level it went in, with the same gain on both channels.
- **The level doesn't depend on the session's rate.** Resampling to a higher rate gives more samples to add up, so the resampled response is turned down by the ratio of the two rates, and plays at the level it has at the file's own. Normalize's unit energy is the one it has at 48 kHz (`NORMALIZE_RATE`). Without these, a 96 kHz session was 6 dB louder with Normalize off and 3 dB with it on (`the_level_is_the_same_at_every_sample_rate`). With Normalize on, a response as bright as white noise still differs by up to 0.7 dB, since the lower rates cut off some of the energy it counts.
- When the audio thread sees one of these change, it asks for a rebuild. Requests coalesce, so turning a knob doesn't queue a load per step.
- A mono response serves both channels. A stereo response convolves left with left and right with right, or the two averaged on a mono track.

Pre-delay, Low cut, High cut, Width, Mix and Output act on the audio directly and need no rebuild.

## Considered Options

- **A mutex around the engine:** simplest, but the audio thread could wait on the loader.
- **A crossbeam channel or a ring buffer:** also lock-free, but the old engine still needs a way back to be freed off the audio thread. Two atomic slots do both, with no dependency.
- **Resampling with a crate such as rubato:** fine, but the response is resampled once, when it's loaded, so a plain windowed sinc is enough: a tenth of a second for ten seconds from 44.1 to 48 kHz, for each channel.

## Consequences

- `processing_never_allocates` runs the convolution, the filters and an engine swap through the mailbox under the allocator check. Keep it passing.
- A retired engine stays in memory until the editor redraws or the next load runs. That's at most one engine.
- A file that fails to load leaves the current engine playing and shows the error in the editor.
