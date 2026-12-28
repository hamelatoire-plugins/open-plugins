# Coding standards

How code and docs are written here. A plugin's own `AGENTS.md` can add rules for that plugin; it can't relax these. Most of them are what every plugin in the family already does.

## Real-time code

- **Everything on the audio thread is real-time safe:** it never allocates, locks, waits or does I/O. Buffers are sized when the sample rate is set (`initialize`, or a `prepare`/`new` taking the maximum block size). Every plugin keeps nice-plug's `assert_process_allocs` feature on, which makes a debug build fail when `process` allocates, and a test named `processing_never_allocates` (or `*_never_allocates` in a shared crate) runs `process` inside `nice_assert_no_alloc::assert_no_alloc`.
- **Hand work to and from other threads without locking on the audio side:** atomics, a mailbox or a `try_lock` that skips the work when it fails. Things built off the audio thread are retired, not dropped, on it.
- **No NaNs, infinities or denormals out.** Non-finite input is silence. Feedback paths and filter states are flushed. Each plugin has a test at extreme settings that checks every output sample is finite.
- **No `unwrap`, `expect` or indexing that can panic in `process`.** A panic in a host takes the host down with it. Outside `process`, return errors to the caller; the editor shows them.
- **Parameters are smoothed** where a jump would click. Footswitches fade.
- **The host's block size never changes the sound.** What is recalculated every few samples counts them across blocks, in a field, and no processing depends on a whole block, such as its peak or its last value.
- **Latency is reported**, and only what the plugin's ADRs allow adds any. In CLAP a change in latency is reported from `activate`, never mid-stream (Open Bass Pedalboard ADR 0078): `process` calls `request_restart` instead, as `latency_changed` in Open Limiter does.

## Saved identities

- **Never rename, renumber or reuse** a parameter `#[id]`, an enum variant `#[id]`, an `id_prefix`, a persist key, a preset key, a `CLAP_ID`, a `VST3_CLASS_ID`, AU codes, an installer `AppId` or a package identifier. A replaced control keeps its id as a hidden, unused parameter, so old sessions load.
- **Saved numbers in enums are explicit** and new variants go at the end.
- Each plugin has a test that its parameter defaults match its engine's defaults, and one that the ids that were replaced still load.

## Shared crates

- **DSP crates depend on no plugin framework.** They take `&mut [f32]` and plain settings structs, and can be tested without a host (ADR 0005). Editor helpers go in their own crate, which may depend on egui.
- **A shared crate holds no saved identity.**
- **A change to a shared crate is tested in every plugin that uses it** (ADR 0009). If it changes how a plugin sounds, it gets that plugin's listening check.
- **Public items have a doc comment** that says what they do and the units: Hz, seconds, dB, samples, 0 to 1.

## Rust

- **Edition 2021**, the stable toolchain. No nightly features.
- **Format with rustfmt** using the root `rustfmt.toml` (`max_width = 140`, `use_small_heuristics = "Max"`, close to how the plugins are written now). A plugin is formatted in its own pull request after it moves, never in the move (ADR 0006).
- **Clippy is clean** with `cargo clippy --all-targets -- -D warnings` for shared crates and new code. A plugin's existing warnings are fixed or allowed, with a reason, in its own pull request after it moves. `#[allow(...)]` names the lint and sits on the item, not the module.
- **CI checks both** (`scripts/lint.py`, run by `lint.yml`) on `xtask`, every shared crate and the plugins in its `LINTED_PLUGINS`. The pull request that leaves a plugin clean adds it to the list.
- **`unsafe` only where nice-plug or an FFI needs it,** with a `// SAFETY:` comment saying why it holds.
- **`f32` for audio, `f64` for coefficient maths** where precision matters (filter design, long phase accumulators), as `dsp.rs` does.
- **Units in names** when a value isn't obvious: `cutoff_hz`, `attack_ms`, `gain_db`, `delay_samples`.
- **Module docs (`//!`) say what the file is for** and anything real-time about it ("nothing here allocates after construction").
- **New dependencies** need a GPL-compatible licence (ADR 0002), go in `[workspace.dependencies]`, and are justified in the pull request. Prefer none.

## Tests

- **`cargo test -p <crate> --lib` runs without audio devices, files outside the repository or the network.**
- **Test names are sentences** that state the behaviour: `every_pedal_off_is_a_bit_exact_bypass`, `changing_the_order_fades_instead_of_clicking`. A rule in an `AGENTS.md` names the test that holds it.
- **Check signals by measuring them:** level in dB, pitch in cents, peak frequency, latency in samples. Tolerances are stated in the assertion, with a reason if they aren't obvious.
- **Every plugin runs the conformance test,** `conformance::conforms!(<its plugin type>);` in its `src/lib.rs`, which checks the family rules a host can see (ADR 0014). Fix a rule it breaks rather than adding an exception.
- **Every plugin keeps,** unless the conformance test covers it: the allocation test, the extreme-settings finite test, the defaults test, the old-ids test, and a bypass or mix-zero transparency test where it has a bypass or a mix.
- **Tests don't replace a listening check or a look at the editor** in a host or the standalone, at the editor's minimum size.

## Editor

- **The editor reads what the engine uses.** A curve, meter or display is drawn from the same functions the audio path calls, so the picture can't drift from the sound.
- **The update notice is `crates/update-notice`** (ADR 0017), after the preset menu where it fits, else at the right of the header. A plugin adds nothing to it and draws none of its own.
- **The editor never blocks the audio thread** and never waits on it: it reads atomics and `try_lock`s.

## Docs and writing

- **An ADR for every decision someone might undo by accident:** a saved identity, a latency, a voicing choice, a dependency, a workflow rule. Read the ADR before changing what it covers, and change the ADR in the same pull request.
- **ADRs are short:** the decision first, then "Considered Options" and "Consequences". Status in the front matter: `proposed`, `accepted`, `accepted (built)` or `superseded by ADR NNNN`. Each has the next free number in its folder. CI checks the form (`scripts/adr_lint.py`).
- **Plain, British English** (licence, colour, normalise), short sentences, the active voice. Name the file, function or test rather than describing it.
- **Comments say why,** not what the next line does.
- **Commits** are in the imperative ("Add the octave down to the freeze"). Pull requests land as merge commits, so tidy a branch's commits before merging. A pull request's title is its merge commit on `main` and its line in the release notes (ADR 0013).
- **Merging, addresses and screenshots:** the pull request rules in the root `AGENTS.md`. Merging on the website, pick the address `git config user.email` prints in the merge box.
- **Each fact has one home.** What holds for every plugin goes in the root `AGENTS.md` or here, and a plugin's `AGENTS.md` holds only what is particular to it: its map, its own rules and the tests that hold them, and which of its identities are saved. Beside each `AGENTS.md`, a `CLAUDE.md` with the one line `@AGENTS.md` makes Claude Code load it.
