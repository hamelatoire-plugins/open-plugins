# Roadmap: moving the family in

The plan for bringing every `open-*` plugin into this repository. The ADRs say why; this says what's left and in what order. Tick an item off in the pull request that does it.

## 0. Before the first plugin

- [x] Create `hamelatoire-plugins/open-plugins` on GitHub (public), with the `release:patch`, `release:minor`, `release:major`, `release:all-affected` and `build:all` labels, and the "Protect main" ruleset (ADR 0008, ADR 0009).
- [x] The workspace: root `Cargo.toml` with `[workspace.dependencies]` pinning nice-plug, nice-plug-egui and egui (ADR 0001), the release profile, `xtask/` (ADR 0004).
- [x] `build.yml`: the affected-set script, one job per platform, the weekly full run (ADR 0009).
- [x] Add `Build windows`, `Build linux` and `Build macos-universal` to the "Protect main" ruleset once `build.yml` has run on `main`.
- [x] Each plugin's Audio Unit, installers, Linux packages and host validators in `build.yml`, built with the plugin's own scripts for the plugins being released, and the affected ones on a pull request (ADR 0012).
- [x] The release job: per-plugin tags `<repo>/vX.Y.Z`, version stamping, and publishing to the plugin's own repository with `latest.json` (ADR 0007, ADR 0008). It refuses a release with fewer kinds of asset than the plugin's last one.
- [ ] The release App (yours to create): a GitHub App on the organisation with contents write access to the release homes, its client ID as the `RELEASE_APP_CLIENT_ID` variable and its key as the `RELEASE_APP_PRIVATE_KEY` secret of a `release` environment that only `main` and `<repo>/v*` tags may use (ADR 0007, ADR 0013).
- [x] The Pages push of `plugins/<repo>/site/` to each release home, keeping every address as it is (ADR 0007, ADR 0011).
- [ ] A first release through it: a patch of one released plugin, checked end to end (its update check sees `latest.json`, its site's download button gets the new assets, the bundle picks it up the next day), with its release home's workflows retired in the same step (ADR 0013).
- [ ] Release homes for the plugins created here, before their first release: open-amp-drive, open-octaver and open-correlation-meter have no repository yet (ADR 0013).
- [x] A `scripts/move-plugin.sh` that runs ADR 0006's steps 2 to 4 for one repository.

## 1. Empty and one-commit repositories

Prove the workspace, CI and the release mirror on plugins with little to lose (ADR 0006).

- [x] open-amp-drive, open-octaver, open-correlation-meter (created here from their uncommitted files; open-octaver's and open-correlation-meter's bundler.toml entries, copied from Open Tremolo and Open Loudness Meter, became `[octaver] OpenOctaver` and `[correlation] OpenCorrelationMeter`. They have no repository to release to yet: ADR 0007 needs one for each.)
- [x] open-tilt-eq (moved; its repository becomes a release home once the release job exists)
- [x] open-auto-gain, open-bass-synth, open-cabinet-simulator, open-drum-synth, open-dynamic-eq, open-freeze, open-fuzz, open-midi-humanizer, open-polysynth, open-trance-gate (moved; their repositories become release homes once the release job has the App)
- [x] open-clipper and open-comb-filter (moved; their bundler.toml entries, copied from Open Saturator and Open Flanger, became `[clipper] OpenClipper` and `[comb-filter] OpenCombFilter`)
- [x] open-chord-generator and open-rotary-speaker (moved; their Dependabot pull requests were closed, since egui comes from the workspace's pin)
- [x] open-wah (moved, after its standalone was fixed in its own repository)
- [ ] open-convolution-reverb: only on this machine, not on GitHub. Create its repository, or create it here.
- [ ] Bundle names and VST3 IDs to settle while they're unreleased: open-bass-synth's bundler.toml key is `bass_synth`, not its crate `open_bass_synth`, and open-bass-overdrive has no bundler.toml, so both bundle under their crate names. The VST3 IDs of open-cabinet-simulator (`OpenCabinetSimlt`), open-arpeggiator (`OpenArpeggiator1`) and open-vocoder (`OpenVocoderHmlt!`) don't start with `Hamelatoire`. open-convolution-reverb's AU code, `aufx Hmlt Irld`, is open-ir-loader's: the unreleased one changes. (open-midi-humanizer's, a copy of open-step-sequencer's `aumi Hmlt Sseq`, is now `aumi Hmlt Hmnz`.)
- [x] open-arpeggiator, open-band-splitter, open-bass-overdrive, open-exciter, open-frequency-shifter, open-granular-delay, open-phase-alignment, open-shimmer-reverb, open-sidechain-ducker, open-stutter, open-vocoder (moved after merging each one's skeleton pull request in its own repository)
- [ ] open-tap-tempo-midi-clock: only on this machine, not on GitHub, like open-convolution-reverb.
- [ ] open-tape-stop (not a git repository yet: check what's there first)
- [ ] First real release of one of them through the mirror, checked: the update check's `latest.json`, the site's download button, the bundle's next daily run.

## 2. Released plugins with no copied code

- [x] The AUv3s sometimes failed `auval`'s "Parameter did not retain set value when Initialized" (open-de-esser, open-delay and open-auto-filter were seen failing). It was clap-wrapper's bug, not the plugins': around a reset the host saves and restores the AU's state, and the wrapper then refreshed its value cache from the plugin, which had snapped or rounded the host's value. `clap-wrapper-stepped-values.patch`, in each plugin's `au/`, keeps the host's value when the plugin shows it as it shows its own.
- [x] Parameters that didn't read back their own text (clap-validator's `param-conversions`): fixed in open-spectrum-analyzer, open-auto-filter, open-key-detector, open-lofi and open-reverb, and in the unreleased plugins that failed it. `every_parameter_text_round_trips` in each checks every parameter.
- [x] Released plugins that reported a latency change outside `activate`, which clap-validator fails (`param-set-*`, `param-fuzz-*`): open-limiter, open-lofi, open-saturator and open-transient-shaper. In CLAP, `process` now asks the host for a restart and `activate` reports the latency.
- [x] open-stereo-expander, released, wrote subnormal samples after it went quiet (`process-sleep-*`): its filters' states are flushed (`a_silent_tail_decays_to_zero_not_to_subnormals`).
- [x] open-lofi (moved first, as the test of the release path: its assets matched its v0.4.0 release in CI; its tags `open-lofi/v0.1.0` to `v0.4.0` are pushed after the merge)
- [x] open-de-esser and open-parametric-eq (the two with no open pull requests; their tags are pushed after the merge)
- [x] open-loudness-meter, open-spectrum-analyzer, open-stereo-scope, open-stereo-expander, open-utility, open-limiter, open-gate, open-transient-shaper (their open pull requests were closed first; their tags are pushed after the merge)
- [x] open-saturator, open-auto-filter, open-delay, open-reverb, open-tremolo, open-pad-sampler, open-wave-editor, open-key-detector, and open-step-sequencer once open-midi-humanizer had its own AU code (their tags are pushed after the merge)

## 3. Plugins that share code with each other, by group

Move each group, then make its shared crate (ADR 0005).

- [ ] Dynamics: open-compressor, open-multiband-compressor, open-channel-strip (all moved) → `crates/dynamics`
- [ ] Modulation: open-chorus, open-vibrato, open-flanger, open-phaser (all moved) → `crates/lfo` (two versions to merge)
- [ ] Pitch and MIDI: open-pitch-shifter, open-pitch-to-midi, open-auto-pitch → `crates/notes` (two versions to merge)
- [ ] open-ring-modulator with open-frequency-shifter (both moved) → `crates/hilbert`
- [ ] open-band-splitter with open-multiband-compressor (both moved) → `crates/crossover`
- [ ] IR: open-ir-loader, open-convolution-reverb → `crates/convolution`
- [ ] `crates/presets` from `user_presets.rs`, once most of its 25 users are here

## 4. The pedalboard and what it copies from

- [ ] open-guitar-tuner → `crates/pitch-detect`
- [ ] open-bitcrusher → `crates/crusher`
- [ ] open-nam-player → `crates/nam`, and its convolver into `crates/convolution`
- [ ] open-cabinet-simulator's `cabinet.rs` → `crates/cabinet`
- [ ] open-bass-pedalboard, last, then point its copied files at the crates
- [ ] `dsp.rs` (open-amp-drive, open-octaver, open-cabinet-simulator, open-bass-pedalboard) → one crate, with a listening check

## 5. After the move

- [x] `identities_are_unique` (ADR 0010): `scripts/identities.py`, run with the scripts' tests in every CI run. It checks the plugins here against each other; checking the registry's rows waits for the registry to move in with the bundle.
- [x] open-clipper and open-rotary-speaker, unreleased, wrote subnormal samples after they went quiet (clap-validator's `process-sleep-*`): the clipper's oversampler and the rotary speaker's crossover flush their states (`a_silent_tail_decays_to_zero_not_to_subnormals` in each).
- [x] Linters in CI (`lint.yml`, ADR 0009): actionlint on the workflows, rustfmt and Clippy on `xtask` and every shared crate.
- [ ] Every plugin formatted and Clippy-clean, and added to `LINTED_PLUGINS` in `scripts/lint.py`. The first one also adds the Linux libraries it needs to `lint.yml`.
- [ ] One set of shared Audio Unit, installer and Linux package scripts in place of each plugin's copies, keeping every AU code, `AppId` and package identifier (ADR 0012).
- [ ] Update Open Plugins Bundle ADR 0006 (the family rules) for plugins that live here.
- [ ] Move `open-plugins-bundle` into `bundle/` with its history, publish its releases to its own repository, and run its daily release and release bot here (ADR 0011).
- [ ] Move the family rules and the identity registry here from the bundle (ADR 0011).
- [ ] Retire each release home with its plugin's first release from here: `main` becomes the pointer README and `COPYING`, the old `main` is kept as `history`, its workflows and `dependabot.yml` go, and its ruleset blocks pushes (ADR 0007, ADR 0013). Then the `update-nice-plug` workflow goes too.

## 6. Archiving the release homes

The goal: this repository is the only one with code, and the release homes are archived, read-only, never deleted (ADR 0013). Each step starts with one plugin.

- [ ] An ADR for serving each plugin's website from outside its release home at the same address, `hamelatoire-plugins.github.io/<repo>/`, reopening ADR 0011's choice.
- [ ] The websites move there, one at a time, each address checked before and after.
- [ ] Releases published here, tagged `<repo>/vX.Y.Z`, with each plugin's `latest.json` at an address that needs no repository per plugin.
- [ ] The update check in every plugin reads that address and accepts downloads from this repository, and the bundle reads the same. Each plugin's last release in its release home carries it.
- [ ] A year or more after the last of those releases, archive each release home, its README saying where the plugin is now.
