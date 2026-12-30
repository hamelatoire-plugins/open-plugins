# Design patterns

The shapes we prefer for new code, each with an exemplar to read before writing your own. The [coding standards](coding-standards.md) hold the rules these shapes satisfy. Where another shape fits better, use it and give the reason in the pull request.

## Structure

### An engine apart from the plugin

The sound is a plain struct, free of nice-plug and the editor, with `new(sample_rate)`, `set(&Settings)`, `process`, `reset` and, where it delays, `latency`. `lib.rs` is the adapter: it holds the engine as an `Option`, built in `activate`, once the sample rate is known.

`process` takes one frame, a sample per channel. An algorithm that needs chunks, such as the NAM network, uses a chunk size of its own rather than the host's.

Exemplar: `Gate` in `plugins/open-gate/src/dsp.rs`.

### Plain settings

The engine takes a `Settings` struct in plain units: `Copy`, `PartialEq`, `Default`. One method on the parameters, `settings()`, is the only translation from parameters to engine values. `set` returns early when the settings are equal, so the plugin calls it every block.

- The engine has its own enums, and `settings()` maps the parameter's enums to them, which keeps saved variant IDs in the plugin.
- The defaults test is then one line: `assert_eq!(Params::default().settings(), Settings::default())`.
- A value that glides on every sample, such as a gain, can come from the parameter's own smoother instead.

Exemplar: `GateParams::settings` in `plugins/open-gate/src/lib.rs`, with `Gate::set`.

### Enums for modes and chains

A mode, or an effect in a chain, is an enum and a `match`, with every variant's state allocated up front. An enum also carries data that only makes sense together: `Rate` is `Hz(f32)` or `Sync(Division)`.

Exemplars: `Rate` in `crates/lfo/src/lib.rs`, and the matches on `Pedal` in `plugins/open-bass-pedalboard/src/pedals.rs`.

### Share on the second use

Code starts in the plugin that needs it, and moves to a crate named after what it does when a second plugin needs it ([ADR 0005](adr/0005-shared-crates-instead-of-copied-files.md)). Look in `pedal-blocks`, `dynamics`, `crossover` and `lfo` before writing a filter, detector, delay line, LFO or fade.

## Audio thread

### Coefficients apart from state

A filter is two types: `Copy` coefficients, and one channel's memory. Channels share a calculation, and the editor draws the response from coefficients alone, so the magnitude function goes on them.

Exemplars: `Coefs` and `Section` in `crates/crossover/src/lib.rs`, and `Coeffs::magnitude_db` in `crates/pedal-blocks/src/lib.rs`.

### A control-rate counter

Costly coefficients follow a moving knob every 16 samples (`CONTROL_BLOCK`). The count is a field, `since_update`, that carries on across host blocks. It starts at `CONTROL_BLOCK`, in `new` and `reset`, so the first sample updates.

Test it by rendering one input in several block sizes and comparing the outputs exactly, as `block_size_does_not_change_the_output` in `plugins/open-gate/src/host_tests.rs` does.

Exemplar: `process` in `plugins/open-saturator/src/lib.rs`.

### Fade every switch

- **On and off:** `pedal_blocks::Fade`. Skip the processing once `off()` is true, and `reset` the effect before it runs again, or it plays an old note.
- **A bypass that lets echoes ring out:** `pedal_blocks::Bypass`.
- **A change that can't glide,** such as another circuit or filter layout: copy the live engine, change the copy, crossfade to it, then keep only the copy.

Exemplar: `Engine::process` in `plugins/open-bass-di-preamp/src/engine.rs`, for the first and the last.

### Fixed latency

Prefer a latency that depends on the sample rate alone. Open Gate always delays the audio by its longest lookahead and moves the key instead, so no control changes what the host is told. Where a control has to change the latency, make its parameter `non_automatable`.

Exemplars: `Gate::latency` for a fixed latency, and `latency_changed` in `plugins/open-limiter/src/lib.rs` for one that changes.

## Between threads

### A `Shared` of atomics

What the audio thread shows the editor is one `Shared` struct in an `Arc`, apart from the parameters and never saved.

| To pass | Use |
|---|---|
| The latest value | an atomic, stored and loaded |
| A peak the editor must not miss | `fetch_max` on the audio side, `swap(0.0)` in the editor |
| A history to draw | rings of atomics, and a count of points written, stored with `Release` |
| A frame that must be whole | a `Mutex` the audio thread `try_lock`s, keeping or skipping the frame when it's taken |
| A request from the editor, such as a reset | an `AtomicBool` the audio thread `swap`s to false |

Exemplars: `Shared` in `plugins/open-limiter/src/lib.rs`, and `publish` in `plugins/open-gate/src/lib.rs` for the `try_lock`.

### Build, hand over, retire

Anything that allocates or reads a file is built as a whole new engine on the background thread and passes through a `Mailbox`:

1. The loader builds it and calls `post`.
2. The audio thread calls `take`, and crossfades from the old engine.
3. The audio thread gives the old one back with `retire`. While that slot is full, it keeps the engine and tries again.
4. The loader or the editor calls `collect`, which frees it.

Requests merge: a counter records each change and a `busy` flag says a build is queued, so turning a knob queues one build. When a file can't be read, the old engine keeps playing and the editor shows the error.

Exemplars: `Mailbox` in `crates/convolution/src/engine.rs`, `Loader` in `plugins/open-ir-loader/src/loader.rs`, and `Slot` in `plugins/open-bass-pedalboard/src/amp.rs` for the audio side.

## Changing this page

Add a pattern once two plugins use it, with its exemplar. A pull request that changes an exemplar's shape changes its entry here.
