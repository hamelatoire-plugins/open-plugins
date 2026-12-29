# Glossary

The words this repository, its ADRs and the plugins' own docs use, and what they mean here. When a word means something narrower here than elsewhere, this is the meaning.

## The repository

- **Family:** every `open-*` plugin from hamelatoire-plugins, plus the bundle and the hub.
- **Plugin repository:** a plugin's own GitHub repository, `hamelatoire-plugins/open-<name>`. After the plugin moves here, it becomes the plugin's **release home** (ADR 0007).
- **Release home:** a plugin repository with no code, kept for the plugin's releases and update check. Never deleted, and archived only at roadmap stage 6, or earlier if the plugin was never released (ADR 0013).
- **Move:** bringing one plugin into `plugins/<repo>/` with its history, in one pull request that changes no code beyond the workspace wiring (ADR 0006).
- **Shared crate:** code under `crates/` that two or more plugins depend on, in place of a copied file (ADR 0005).
- **Copied file:** a file a plugin took unchanged from another, with the rule "a fix goes there too". What shared crates replace.
- **Family rule:** something every plugin does, such as never allocating in `process`. The ones a test can check are the `Rule`s of `crates/conformance` (ADR 0014).
- **Conformance:** keeping the family rules, checked by one test each plugin runs, `conforms_to_the_family_rules`. An **exception** is a rule a plugin may break for now, with its reason (ADR 0014).
- **Affected plugins:** the plugins a change can alter: those whose directory it changed, and those that use a shared crate it changed. CI builds these (ADR 0009).
- **Plugin label:** `plugin:<repo>` on a pull request: it changes that plugin's directory or affects its shipped code. `plugin:many` stands for more than ten. Set by `labels.yml`; it releases nothing, unlike a **release label** (ADR 0009).
- **Bundle:** `open-plugins-bundle`, the one installer per platform with every released plugin, built from the release homes.
- **Hub:** `hamelatoire-plugins.github.io`, the family's website with a card per plugin, which also serves each plugin's own website. Its page is `hub/` here; its repository only deploys (ADR 0016).
- **Registry:** `packaging/identities.json`, every plugin's CLAP and VST3 IDs and packaging identities, and the bundle's, checked by `test_identities_are_unique` (ADR 0010).

## Releases

- **Release label:** `release:patch`, `release:minor` or `release:major` on a pull request. Merged, it releases the plugins whose directories it changed. `release:all-affected` releases the users of a changed shared crate too, except those never released (ADR 0008).
- **Tag:** here `<repo>/vX.Y.Z`; in the release home `vX.Y.Z`.
- **Release assets:** the zips the bundle and the websites read, `<repo>-plugins-windows.zip`, `-macos-universal.zip` and `-linux.zip`, plus the installers and `latest.json`. Their names and layout are a contract (Open Plugins Bundle ADR 0007).
- **`latest.json`:** the small file that says which release of a plugin is the newest, served by this repository's Pages, which the opt-in update check reads (ADR 0020). Copies with the old check read the one on each release in the release home (Open Bass Pedalboard ADR 0051).
- **Update notice:** the opt-in check for a newer release and the **Updates** menu that shows it, `crates/update-notice` (ADR 0017).

## Formats and tools

- **nice-plug:** the RustAudio fork of nih-plug every plugin is built on, pinned once in the root `Cargo.toml`, for now on our own fork with two fixes (ADR 0001).
- **VST3, CLAP:** the two plugin formats nice-plug builds. **AU** is the Audio Unit, the CLAP wrapped by **clap-wrapper**; **AUv3** is its app-extension form.
- **Standalone:** the plugin as its own app, with an audio device in place of a host.
- **xtask:** `cargo xtask bundle -p <crate> --release`, which builds the `.vst3` and `.clap` bundles into `target/bundled/`.
- **Host:** the DAW or app that loads a plugin.

## Audio and the code

- **Audio thread:** the host's thread that calls `process`. Everything on it is real-time safe.
- **Real-time safe:** code that can run on the audio thread: no allocation, no lock, no wait, no I/O, no unbounded loop.
- **Bit-exact bypass:** with everything off, the output equals the input, sample for sample.
- **Footswitch:** a pedal's on/off switch, which fades rather than clicks.
- **Latency:** the delay a plugin reports to the host so it can line the track up. Only what a plugin documents may add any.
- **Denormal:** a float so small the CPU slows down on it. **Flushing** sets such values, and non-finite ones, to zero.
- **Dry, wet:** the unprocessed and the processed signal; **mix** blends them.
- **Oversampling:** running a clipper at a multiple of the sample rate so its harmonics don't alias.
- **NAM:** Neural Amp Modeler, a captured amp played by a neural network. **IR:** impulse response, a captured cabinet or room, played by convolution.
- **Saved identity:** anything a host, an OS or an installer saves and looks up later: parameter `#[id]`s, enum variant `#[id]`s, persist keys, preset keys, `CLAP_ID`, `VST3_CLASS_ID`, AU codes, installer `AppId`, package identifiers. The rules are in the [coding standards](coding-standards.md#saved-identities).
- **Persist key:** the name a `#[persist]` field is saved under in a host's session.
- **User preset:** a preset the user saves to a file, through the shared preset code. **Factory preset:** one that ships with the plugin.
- **Listening check:** playing a change on a real instrument, since the tests check levels, pitch and stability but not how it sounds.

## ADRs

- **ADR:** architecture decision record, in `docs/adr/` here or in a plugin's own `docs/adr/`.
- **`proposed`:** decided on paper. It may be unbuilt or only partly built on `main`: check the code.
- **`accepted`:** agreed, with nothing to build or not built yet. **`accepted (built)`:** on `main`.
- **Superseded:** replaced by a later ADR, which it names. The old one stays, so its reasoning can still be read.
