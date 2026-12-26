# Roadmap: moving the family in

The plan for bringing every `open-*` plugin into this repository. The ADRs say why; this says what's left and in what order. The pull request that does an item deletes it and adds it to its stage's "Done" line; anything worth knowing about it goes in an ADR or a test.

## 0. Before the first plugin

Done: the repository, its labels and ruleset; the workspace; `build.yml` with each plugin's own Audio Unit, installer, package and validator steps; the release job; the Pages push; `scripts/move-plugin.sh`.

- [ ] The release App (yours to create): a GitHub App on the organisation with contents write access to the release homes, its client ID as the `RELEASE_APP_CLIENT_ID` variable and its key as the `RELEASE_APP_PRIVATE_KEY` secret of a `release` environment that only `main` and `<repo>/v*` tags may use (ADR 0007, ADR 0013).
- [ ] A first release through it: a patch of one released plugin, checked end to end (its update check sees `latest.json`, its site's download button gets the new assets, the bundle picks it up the next day), with its release home's workflows retired in the same step (ADR 0013).
- [ ] Release homes for the plugins with no repository, before their first release: open-amp-drive, open-octaver, open-correlation-meter, open-convolution-reverb, open-tap-tempo-midi-clock and open-tape-stop have no repository yet (ADR 0013).

## 1. Empty and one-commit repositories

Prove the workspace, CI and the release mirror on plugins with little to lose (ADR 0006).

Done: open-amp-drive, open-octaver, open-correlation-meter and open-tape-stop (created here), open-ab-comparator, open-arpeggiator, open-auto-gain, open-band-splitter, open-bass-overdrive, open-bass-synth, open-cabinet-simulator, open-chord-generator, open-clipper, open-comb-filter, open-convolution-reverb, open-drum-synth, open-dynamic-eq, open-exciter, open-formant-shifter, open-freeze, open-frequency-shifter, open-fuzz, open-granular-delay, open-looper, open-midi-humanizer, open-phase-alignment, open-polysynth, open-rotary-speaker, open-shimmer-reverb, open-sidechain-ducker, open-spring-reverb, open-stutter, open-tap-tempo-midi-clock, open-test-tone, open-tilt-eq, open-trance-gate, open-vocoder, open-wah.

- [ ] open-convolution-reverb needs a screenshot of its own editor, in its `README.md` and on its site, and a download section with a `download.js` on its site, for its first release. Neither exists yet.
- [ ] open-formant-shifter is still a skeleton made from open-pitch-shifter: its `AGENTS.md`, editor title and most of its ADRs describe Open Pitch Shifter, and it has no `au/`, `installer/` or `site/` yet. Give it its own before its first release.
- [ ] Bundle names and VST3 IDs to settle while they're unreleased: open-bass-synth's bundler.toml key is `bass_synth`, not its crate `open_bass_synth`, and open-bass-overdrive has no bundler.toml, so both bundle under their crate names. The VST3 IDs of open-cabinet-simulator (`OpenCabinetSimlt`), open-arpeggiator (`OpenArpeggiator1`), open-vocoder (`OpenVocoderHmlt!`) and open-ab-comparator (`OpenABCompareHml`) don't start with `Hamelatoire`. (Two copied AU codes are settled: open-midi-humanizer's is now `aumi Hmlt Hmnz`, and open-convolution-reverb's `aufx Hmlt Cvrb`.)
- [ ] First real release of one of them through the mirror, checked: the update check's `latest.json`, the site's download button, the bundle's next daily run.

## 2. Released plugins with no copied code

Done: open-auto-filter, open-de-esser, open-delay, open-gate, open-key-detector, open-limiter, open-lofi, open-loudness-meter, open-pad-sampler, open-parametric-eq, open-reverb, open-saturator, open-spectrum-analyzer, open-step-sequencer, open-stereo-expander, open-stereo-scope, open-transient-shaper, open-tremolo, open-utility, open-wave-editor. Fixed on the way: parameters that didn't read back their own text, latency reported outside `activate`, subnormals after silence, and AUv3 values lost in a state restore (`clap-wrapper-stepped-values.patch` in every plugin here with an AUv3).

## 3. Plugins that share code with each other, by group

Move each group, then make its shared crate (ADR 0005).

Done: `crates/dynamics` (open-compressor, open-multiband-compressor, open-channel-strip), `crates/crossover` (open-band-splitter, open-multiband-compressor), `crates/hilbert` (open-ring-modulator, open-frequency-shifter), `crates/lfo` (open-chorus, open-vibrato, open-flanger, open-phaser), `crates/notes` (open-auto-pitch, open-pitch-to-midi, open-pitch-shifter, open-step-sequencer), `crates/presets` (26 plugins, every one with user presets but open-pad-sampler), `crates/convolution` (open-ir-loader, open-convolution-reverb, open-nam-player, open-bass-pedalboard).

- [ ] Pitch and MIDI: point open-formant-shifter (moved) at `crates/notes`; its `notes.rs` is a copy of it

## 4. The pedalboard and what it copies from

Done: `crates/nam` (open-nam-player, open-bass-pedalboard), `crates/pitch-detect` (open-guitar-tuner, open-bass-pedalboard, open-nam-player), `crates/crusher` (open-bitcrusher, open-bass-pedalboard, open-lofi), `crates/pedal-blocks` (open-bass-pedalboard, open-amp-drive, open-octaver, open-cabinet-simulator; the four copies were identical, so it needed no listening check), `crates/cabinet` (open-cabinet-simulator, open-bass-pedalboard).

## 5. After the move

Done: `identities_are_unique`, for the plugins here (the registry's rows wait for the registry to move in); the subnormals in open-clipper and open-rotary-speaker; `lint.yml` on the workflows, `xtask` and the shared crates; `crates/conformance`, in the first eight plugins; `release:all-affected` ignoring dev-dependencies (ADR 0008).

- [ ] The conformance test (ADR 0014) in the plugins still in `NOT_YET` in `scripts/test_conformance.py`, then the exceptions fixed, one group of plugins at a time.
- [ ] Block size as a conformance rule, with a tolerance for plugins that update once per block.
- [ ] Every plugin formatted and Clippy-clean, and added to `LINTED_PLUGINS` in `scripts/lint.py`. The first one also adds the Linux libraries it needs to `lint.yml`.
- [ ] Make `scripts/move-plugin.sh` delete a moved plugin's `.claude/skills/update-website/`, which is one skill at the root now (ADR 0006, step 6).
- [ ] One set of shared Audio Unit, installer and Linux package scripts in place of each plugin's copies, keeping every AU code, `AppId` and package identifier (ADR 0012). The design and the order of work are in ADR 0015.
- [ ] After the shared scripts, as ADR 0015 settled: Linux packages for Open Guitar Tuner and Open Wave Editor, the tuner's AUv3 in its macOS installer, and no file access for the four AUv3s that don't seem to use it, once their presets are tried in a host.
- [ ] Try Open Pitch Shifter's MIDI in Logic, and the main-thread patch on an AUv2 without an AUv3 (ADR 0015).
- [ ] Update Open Plugins Bundle ADR 0006 (the family rules) for plugins that live here.
- [ ] Move `open-plugins-bundle` into `bundle/` with its history, publish its releases to its own repository, and run its daily release and release bot here (ADR 0011).
- [ ] Move the family rules and the identity registry here from the bundle (ADR 0011).
- [ ] Retire each release home with its plugin's first release from here: `main` becomes the pointer README and `COPYING`, the old `main` is kept as `history`, its workflows and `dependabot.yml` go, and its ruleset blocks pushes (ADR 0007, ADR 0013). Then the `update-nice-plug` workflow goes too.

## 6. Archiving the release homes

The goal: this repository is the only one with code, and the release homes are archived, read-only, never deleted (ADR 0013). Each step starts with one plugin.

- [ ] Settle [ADR 0016](adr/0016-serving-the-websites-from-the-hub.md) (proposed), which serves each plugin's website from the hub at the same address, `hamelatoire-plugins.github.io/<repo>/`, reopening ADR 0011's choice: its questions, then its trial.
- [ ] The websites move there, one at a time, each address checked before and after.
- [ ] Releases published here, tagged `<repo>/vX.Y.Z`, with each plugin's `latest.json` at an address that needs no repository per plugin.
- [ ] The update check in every plugin reads that address and accepts downloads from this repository, and the bundle reads the same. Each plugin's last release in its release home carries it.
- [ ] A year or more after the last of those releases, archive each release home, its README saying where the plugin is now.
