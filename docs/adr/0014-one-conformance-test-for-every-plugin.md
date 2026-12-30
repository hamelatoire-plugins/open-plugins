---
status: accepted
---

# One conformance test for every plugin

The rules every plugin keeps are checked by one shared crate, `crates/conformance`, not by a copy of each test in each plugin. A plugin adds one line to its `src/lib.rs`, `conformance::conforms!(GatePlugin);`, and the test it makes, `conforms_to_the_family_rules`, drives the plugin through nice-plug's `Plugin` trait as a CLAP host does.

**The rules** (`Rule` in the crate):

- **`ParameterText`:** every parameter reads back the text it shows.
- **`FiniteOutput`:** no output sample is NaN or infinite, at any settings.
- **`BrokenInput`:** that holds while the input is NaN and infinite, and after, and the sound comes back within two seconds.
- **`NoSubnormals`:** once the input is silent, the output never holds a subnormal.
- **`NoAllocation`:** `reset` and `process` never allocate or free, from the first block on.
- **`LatencyFromActivate`:** `process` never reports a latency to a CLAP host.
- **`BlockSize`:** the output is the same however the host splits the audio into blocks, at steady settings and after a change. Every sample is compared, in blocks of 512 and in mixed ones from 1 to 256, and may differ by -100 dB, which is room for rounding only.

**The settings** are the defaults, each parameter at its two ends, and random settings from a fixed seed, over every layout and three sample rates, in blocks of mixed sizes. A failure names the settings and repeats exactly.

- **A plugin that breaks a rule says so,** with a reason, in `except:` beside its test. An exception that is no longer needed fails the test, so the list only shrinks.
- **Every plugin takes part.** `scripts/test_conformance.py` fails for one that doesn't, except those in its `NOT_YET` list. Only a plugin's move adds to that list, because a move changes no code (ADR 0006).
- **The crate may depend on nice-plug.** ADR 0005 keeps nice-plug out of DSP crates, and this isn't one. It is only ever a dev-dependency, so nothing of it ships.
- **A plugin's own copy of a rule's test goes** once the plugin conforms. Tests of what is particular to a plugin stay.
- **`NoAllocation` runs in a child process,** the same test binary started again, because `assert_no_alloc` aborts on a violation. Its `warn_debug` feature would count instead, but Cargo would turn that on for every plugin in the build, and their own allocation tests would stop failing.

**Beside it, an ignored test prints what the plugin costs,** `takes_this_long` (`src/timing.rs` in the crate): the share of a core at the defaults, in small blocks, at 192 kHz and at the costliest settings, and the worst single block. It judges nothing, because a time depends on the machine. Compare two builds on one machine, with nothing else running. It has no file loaded, so an amp model or a room isn't in it.

## Considered Options

- **Make clap-validator a required check instead:** it tests the built plugin, wrapper included, and stays for that. But it runs only on packaged plugins, and on a pull request only if that changes packaging or the build (ADR 0009), on Linux, and it can't check a rule of our own.
- **Fix every plugin first, then add the crate:** no exceptions, but the check that finds the faults would come last, and test code would share pull requests with changes to sound.
- **A looser tolerance for `BlockSize`, for plugins that update once per block:** it was expected to be needed, but when measured, 72 of the 74 plugins gave the same samples at steady settings, and the differences after a change were faults.

## Consequences

- A change to the crate builds and tests every plugin that uses it (ADR 0009).
- **What it can't see:** code that runs only while the editor is open, such as the history Open Transient Shaper sends its editor, and anything that depends on files or a session's saved state, such as a sampler's samples.
- **Settings that are recalculated every few samples count those samples across blocks,** not from the start of each. Four plugins started again at each block, so their glides ran faster in small buffers.
- **`BlockSize` stops comparing when a plugin asks for a restart,** because the host restarts it at the end of a block, which isn't the same sample at two block sizes.
