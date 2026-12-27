# Roadmap: moving the family in

The plan for bringing every `open-*` plugin into this repository. The ADRs say why; this says what's left and in what order. The pull request that does an item deletes it and adds it to its stage's "Done" line; anything worth knowing about it goes in an ADR or a test. The [project board](https://github.com/orgs/hamelatoire-plugins/projects/1) has a card for each open item: update it with every change here (`AGENTS.md`).

## 0. Before the first plugin

Done: the repository, its labels and ruleset; the workspace; `build.yml` with each plugin's own Audio Unit, installer, package and validator steps; the release job; the Pages push; `scripts/move-plugin.sh`.

- [ ] The release App exists and has released Open De-Esser. Install it on the 16 release homes it doesn't cover yet (yours to do): open-compressor, open-multiband-compressor, open-channel-strip, open-chorus, open-flanger, open-phaser, open-vibrato, open-ring-modulator, open-pitch-shifter, open-pitch-to-midi, open-guitar-tuner, open-bitcrusher, open-ir-loader, open-nam-player, open-auto-pitch and open-bass-pedalboard (ADR 0013).
- [ ] Finish the first release, Open De-Esser v0.7.1 (25 December 2026): its `latest.json` and its site's downloads are right, and bundle 0.3.11 includes it (26 December 2026), but its release home still has its workflows and `dependabot.yml` (ADR 0013).
- [ ] Release homes for the plugins with no repository, before their first release: open-amp-drive, open-octaver, open-correlation-meter, open-convolution-reverb, open-tap-tempo-midi-clock and open-tape-stop have no repository yet (ADR 0013).

## 1. Empty and one-commit repositories

Prove the workspace, CI and the release mirror on plugins with little to lose (ADR 0006).

Done: open-amp-drive, open-octaver, open-correlation-meter and open-tape-stop (created here), open-ab-comparator, open-arpeggiator, open-auto-gain, open-band-splitter, open-bass-overdrive, open-bass-synth, open-cabinet-simulator, open-chord-generator, open-clipper, open-comb-filter, open-convolution-reverb, open-drum-synth, open-dynamic-eq, open-exciter, open-formant-shifter, open-freeze, open-frequency-shifter, open-fuzz, open-granular-delay, open-looper, open-midi-humanizer, open-phase-alignment, open-polysynth, open-rotary-speaker, open-shimmer-reverb, open-sidechain-ducker, open-spring-reverb, open-stutter, open-tap-tempo-midi-clock, open-test-tone, open-tilt-eq, open-trance-gate, open-vocoder, open-wah. Settled while unreleased: the bundle names of open-bass-synth and open-bass-overdrive, the VST3 IDs of open-cabinet-simulator, open-arpeggiator, open-vocoder and open-ab-comparator, and the copied AU codes of open-midi-humanizer and open-convolution-reverb.

- [ ] open-convolution-reverb needs a screenshot of its own editor, in its `README.md` and on its site, and a download section with a `download.js` on its site, for its first release. Neither exists yet.
- [ ] open-formant-shifter has its own docs, packaging and site, but still only shifts pitch, as open-pitch-shifter does. Build its formant control and harmoniser (its ADR 0015) before its first release, which would make the parameters it has now permanent. Its site needs a download section with a `download.js` then.
- [ ] First real release of one of them through the mirror, checked: the update check's `latest.json`, the site's download button, the bundle's next daily run.

## 2. Released plugins with no copied code

Done: open-auto-filter, open-de-esser, open-delay, open-gate, open-key-detector, open-limiter, open-lofi, open-loudness-meter, open-pad-sampler, open-parametric-eq, open-reverb, open-saturator, open-spectrum-analyzer, open-step-sequencer, open-stereo-expander, open-stereo-scope, open-transient-shaper, open-tremolo, open-utility, open-wave-editor. Fixed on the way: parameters that didn't read back their own text, latency reported outside `activate`, subnormals after silence, and AUv3 values lost in a state restore (`clap-wrapper-stepped-values.patch` in every plugin here with an AUv3).

## 3. Plugins that share code with each other, by group

Move each group, then make its shared crate (ADR 0005).

Done: `crates/dynamics` (open-compressor, open-multiband-compressor, open-channel-strip), `crates/crossover` (open-band-splitter, open-multiband-compressor), `crates/hilbert` (open-ring-modulator, open-frequency-shifter), `crates/lfo` (open-chorus, open-vibrato, open-flanger, open-phaser), `crates/notes` (open-auto-pitch, open-pitch-to-midi, open-pitch-shifter, open-step-sequencer, open-formant-shifter), `crates/presets` (26 plugins, every one with user presets but open-pad-sampler), `crates/convolution` (open-ir-loader, open-convolution-reverb, open-nam-player, open-bass-pedalboard).

## 4. The pedalboard and what it copies from

Done: `crates/nam` (open-nam-player, open-bass-pedalboard), `crates/pitch-detect` (open-guitar-tuner, open-bass-pedalboard, open-nam-player), `crates/crusher` (open-bitcrusher, open-bass-pedalboard, open-lofi), `crates/pedal-blocks` (open-bass-pedalboard, open-amp-drive, open-octaver, open-cabinet-simulator; the four copies were identical, so it needed no listening check), `crates/cabinet` (open-cabinet-simulator, open-bass-pedalboard), `crates/update-notice` (open-bass-pedalboard, the 12 plugins that copied its update notice, and the 23 other released plugins with a window, ADR 0017).

## 5. After the move

Done: `identities_are_unique`, for the plugins here (the registry's rows wait for the registry to move in); the subnormals in open-clipper and open-rotary-speaker; `lint.yml` on the workflows, `xtask` and the shared crates; 73 plugins formatted, Clippy-clean and in `LINTED_PLUGINS`; `crates/conformance`, in all 74 plugins, with block size as a rule and one exception, open-ab-comparator's (ADR 0014); `release:all-affected` ignoring dev-dependencies (ADR 0008); `scripts/move-plugin.sh` deleting a moved plugin's `update-website` skill (ADR 0006).

- [ ] Open Fuzz, the last plugin, formatted and Clippy-clean, and added to `LINTED_PLUGINS` in `scripts/lint.py`, once its latency change has merged.
- [ ] One set of shared Audio Unit, installer and Linux package scripts in place of each plugin's copies, keeping every AU code, `AppId` and package identifier (ADR 0012). The design and the order of work are in ADR 0015. Open Limiter uses them; Open Gate is next.
- [ ] After the shared scripts, as ADR 0015 settled: Linux packages for Open Guitar Tuner and Open Wave Editor, the tuner's AUv3 in its macOS installer, and no file access for the four AUv3s that don't seem to use it, once their presets are tried in a host.
- [ ] Generate installers again without a release. A merge to `main` builds the changed plugins but makes installers and Linux packages only for the ones it releases, and a pull request makes none for Windows and rarely one for macOS (ADR 0009, ADR 0012). So a change can't be installed and tried before its release, and a broken installer is found late. Make them for the plugins a merge changed, as downloads on the run, and publish nothing. To settle: every merge or on demand, since the Mac builds are the slow part and `main` builds wait in line.
- [ ] Try Open Pitch Shifter's MIDI in Logic, and the main-thread patch on an AUv2 without an AUv3 (ADR 0015).
- [ ] Go back from our nice-plug fork to nice-plug, once it has a fix for both background worker faults, and archive the fork (ADR 0001). Its issue 110 is only one of the two.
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

## Plugin features

New features for plugins already here. They aren't part of the move and can be done at any time.

- [ ] Open Step Sequencer can load samples and play them from its steps, so a pattern makes sound without a synth after it. Its ADR 0006 turned down a built-in sound, so that ADR changes first. To settle there:
  - What a sample belongs to: the whole plugin, a pattern, a step or a note. The lanes are settings of one line of notes (pitch, velocity, gate), not separate drums.
  - Whether the MIDI output keeps playing alongside the samples.
  - What the Audio Unit does. The VST3 and CLAP already have a stereo output, silent today, but the AU is a MIDI processor (`aumi`), and its type can't change. Samples in Logic may need a second AU beside it.
  - Whether samples are embedded in the session, as in Open Pad Sampler (its ADR 0004), and whether the two share its loading and playback code as a crate (ADR 0005).
  - Whatever is chosen, saved sessions open and play as before, and the plugin IDs, the `patterns` format and the audio layouts still work (ADR 0010).
- [ ] Make Open Lo-fi good enough to reach for. It has the right modules, but it loads sounding timid, its noise is generic and little in it changes over time. Work from four targets, a dusty record, a worn cassette, an old sampler and a cheap radio, each judged by ear against recordings of the real thing. In this order, each step a pull request of its own:
  1. Volume wear and dropouts, as on worn tape: slow random level changes, a faster flutter, and short drops, the same or different in each channel. Nothing in the plugin does this today.
  2. Random movement in every module, with one control each. Only the wobble has it, as drift.
  3. A choice of noises with a character of their own, starting with vinyl: louder and more varied crackle, the rumble the Vinyl preset's description already promises, and scratches that come round once per turn. Noise can also duck under the input, not only follow it. To settle first: keep synthesising it, as its ADR 0006 chose, or use recordings, which need a GPL-compatible licence and make the plugin bigger.
  4. More kinds of distortion, starting with a broken speaker and a cassette four-track.
  5. Many more factory presets, built around the four targets, and a default sound that shows what the plugin does.

  Projects and presets saved before each step sound the same after it: new settings are new parameters whose defaults change nothing, and the ones there now keep their IDs, ranges and defaults (ADR 0010). So the new default sound has to come from a preset, not from changed defaults. No echo, codec effect or better reverb for now.
- [ ] Turn the window parts that plugins still copy from each other into shared components in `crates/look`, one component at a time, each with before and after screenshots.
  - Knobs, toggles, choices and panels are there already, and the update notice is `crates/update-notice`.
  - Start with the top bar, which 30 plugins each define. Then the level meters, the LFO view of the six modulation effects, and the row that loads a file. Compare the copies first: some share only a name.
  - Look at the knobs that Open Bass Pedalboard and Open Ring Modulator draw themselves, and move them to the shared one if nothing is lost.
  - A display that only one plugin uses stays in that plugin.
  - A component comes before the windows that use it are refined (next item), so each window is reworked once.
- [ ] Refine the window of every plugin, one group of similar plugins at a time, each judged on screen with before and after screenshots.
  - The shared look is agreed: ADR 0018 and `crates/look`. Every window has it now. This work goes further, to what is particular to each plugin.
  - In each window: the controls you reach for most come first and stand out, related ones sit together, names and units read clearly, nothing is cut off or crowded at any window size, and the display shows what the plugin is doing.
  - Decide on the simple and advanced views (next item) in the same pass, so each window is reworked once.
  - Only what's drawn changes: no parameter, saved identity or sound (ADR 0010). Each plugin's screenshots in its `README.md` and on its site are retaken.
- [ ] Drop the simple and advanced views where they don't earn their place, and show every control in one window. Eighteen plugins have both views.
  - Start with the seven whose simple view leaves out only two to four settings: open-parametric-eq, open-phaser, open-vibrato, open-auto-pitch, open-ring-modulator, open-saturator and open-tremolo.
  - Then judge the other eleven on screen: open-chorus, open-flanger, open-reverb, open-multiband-compressor, open-compressor, open-de-esser, open-delay, open-bitcrusher, open-auto-filter, open-gate and open-channel-strip. Keep both views only where one window would be crowded.
  - Where they go, so do the "Also set in Advanced" line and its tests, and the plugin's ADR on the views is superseded. No parameter changes, sessions saved with `advanced_view` still open, and that name is never used for anything else (ADR 0010).
- [ ] Look up whether a sample finder is worth building: a plugin and app that scans sample folders, tags each sound, and finds and previews it. It waits for a good way to tag sounds by what they are, such as snare or pluck. This item is the research, not the plugin:
  - Find sound-tagging models and try them on real samples, single hits as well as loops. One that fits has a GPL-compatible licence, for its weights too, runs on the user's computer and is small enough to ship.
  - Find out whether a sample can be dragged from the plugin's window into a host, which the window toolkit can't do today.
  - Write down what was found and the decision, to build it or not, in an ADR.
