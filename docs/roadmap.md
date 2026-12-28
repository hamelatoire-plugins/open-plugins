# Roadmap: moving the family in

The plan for bringing every `open-*` plugin into this repository. The ADRs say why; this says what's left and in what order. The pull request that does an item deletes it and adds it to its stage's "Done" line; anything worth knowing about it goes in an ADR or a test. The [project board](https://github.com/orgs/hamelatoire-plugins/projects/1) has a card for each open item: update it with every change here (`AGENTS.md`).

## 0. Before the first plugin

Done: the repository, its labels and ruleset; the workspace; `build.yml` with each plugin's own Audio Unit, installer, package and validator steps; the release job; the Pages push; `scripts/move-plugin.sh`; the release App, on every release home with a release and on the hub (ADR 0013).

- [ ] Finish the first release, Open De-Esser v0.7.1 (25 December 2026): its `latest.json` and its site's downloads are right, and bundle 0.3.11 includes it (26 December 2026), but its release home still has its workflows and `dependabot.yml` (ADR 0013). It's ready for `scripts/retire_home.py open-de-esser --apply`.
- [ ] Release homes for the plugins with no repository, before their first release: open-amp-drive, open-octaver, open-correlation-meter, open-convolution-reverb, open-tap-tempo-midi-clock, open-tape-stop, open-metronome and open-bass-di-preamp have no repository yet (ADR 0013).

## 1. Empty and one-commit repositories

Prove the workspace, CI and the release mirror on plugins with little to lose (ADR 0006).

Done: open-amp-drive, open-octaver, open-correlation-meter, open-tape-stop, open-metronome and open-bass-di-preamp (created here), open-ab-comparator, open-arpeggiator, open-auto-gain, open-band-splitter, open-bass-overdrive, open-bass-synth, open-cabinet-simulator, open-chord-generator, open-clipper, open-comb-filter, open-convolution-reverb, open-drum-synth, open-dynamic-eq, open-exciter, open-formant-shifter, open-freeze, open-frequency-shifter, open-fuzz, open-granular-delay, open-looper, open-midi-humanizer, open-phase-alignment, open-polysynth, open-rotary-speaker, open-shimmer-reverb, open-sidechain-ducker, open-spring-reverb, open-stutter, open-tap-tempo-midi-clock, open-test-tone, open-tilt-eq, open-trance-gate, open-vocoder, open-wah. Built here: open-formant-shifter's formant control and harmoniser. Settled while unreleased: the bundle names of open-bass-synth and open-bass-overdrive, the VST3 IDs of open-cabinet-simulator, open-arpeggiator, open-vocoder and open-ab-comparator, and the copied AU codes of open-midi-humanizer and open-convolution-reverb.

- [ ] open-convolution-reverb needs a download section with a `download.js` on its site, in time for its first release. It can't come before its release home exists (stage 0), since the links go there.
- [ ] open-formant-shifter needs a listening check on a real bass and a voice before its first release, which makes its parameters permanent (its ADR 0015). Its site needs a download section with a `download.js` then.
- [ ] First real release of one of them through the mirror, checked: the update check's `latest.json`, the site's download button, the bundle's next daily run.

## 2. Released plugins with no copied code

Done: open-auto-filter, open-de-esser, open-delay, open-gate, open-key-detector, open-limiter, open-lofi, open-loudness-meter, open-pad-sampler, open-parametric-eq, open-reverb, open-saturator, open-spectrum-analyzer, open-step-sequencer, open-stereo-expander, open-stereo-scope, open-transient-shaper, open-tremolo, open-utility, open-wave-editor. Fixed on the way: parameters that didn't read back their own text, latency reported outside `activate`, subnormals after silence, and AUv3 values lost in a state restore (`clap-wrapper-stepped-values.patch` in every plugin here with an AUv3).

## 3. Plugins that share code with each other, by group

Move each group, then make its shared crate (ADR 0005).

Done: `crates/dynamics` (open-compressor, open-multiband-compressor, open-channel-strip), `crates/crossover` (open-band-splitter, open-multiband-compressor, open-formant-shifter), `crates/hilbert` (open-ring-modulator, open-frequency-shifter), `crates/lfo` (open-chorus, open-vibrato, open-flanger, open-phaser), `crates/notes` (open-auto-pitch, open-pitch-to-midi, open-pitch-shifter, open-step-sequencer, open-formant-shifter), `crates/presets` (26 plugins, every one with user presets but open-pad-sampler), `crates/convolution` (open-ir-loader, open-convolution-reverb, open-nam-player, open-bass-pedalboard).

## 4. The pedalboard and what it copies from

Done: `crates/nam` (open-nam-player, open-bass-pedalboard), `crates/pitch-detect` (open-guitar-tuner, open-bass-pedalboard, open-nam-player, open-formant-shifter), `crates/crusher` (open-bitcrusher, open-bass-pedalboard, open-lofi), `crates/pedal-blocks` (open-bass-pedalboard, open-amp-drive, open-octaver, open-cabinet-simulator; the four copies were identical, so it needed no listening check), `crates/cabinet` (open-cabinet-simulator, open-bass-pedalboard), `crates/update-notice` (open-bass-pedalboard, the 12 plugins that copied its update notice, and the 23 other released plugins with a window, ADR 0017).

## 5. After the move

Done: `identities_are_unique`, with the identity registry, now `packaging/identities.json` (ADR 0010); the family rules from the bundle, in `docs/new-plugin.md` where they weren't here already (ADR 0011); the subnormals in open-clipper and open-rotary-speaker; `lint.yml` on the workflows, `xtask` and the shared crates; all 74 plugins formatted, Clippy-clean and in `LINTED_PLUGINS`; `crates/conformance`, in all 74 plugins, with block size as a rule and one exception, open-ab-comparator's (ADR 0014); `release:all-affected` ignoring dev-dependencies (ADR 0008); `scripts/move-plugin.sh` deleting a moved plugin's `update-website` skill (ADR 0006); one set of Audio Unit, installer and Linux package scripts, in `packaging/`, for the 40 plugins with packages (ADR 0015); Linux packages for Open Guitar Tuner and Open Wave Editor, and the tuner's AUv3 in its macOS installer; installers without a release, on demand (ADR 0009); a patch notes page on every released plugin's website, made from its releases (ADR 0021); the bundle's source and history in `bundle/`, not yet released from here (ADR 0011).

- [ ] Now that the packaging scripts are shared, as ADR 0015 settled: no file access for the four AUv3s that don't seem to use it, once their presets are tried in a host.
- [ ] Try Open Pitch Shifter's MIDI in Logic, and the main-thread patch on an AUv2 without an AUv3 (ADR 0015).
- [ ] Go back from our nice-plug fork to nice-plug, once it has a fix for both background worker faults, and archive the fork (ADR 0001). Its issue 110 is only one of the two.
- [ ] Update Open Plugins Bundle ADR 0006 (the family rules) for plugins that live here.
- [ ] Switch the bundle over: bring `bundle/` up to date with `open-plugins-bundle`, turn that repository's workflows off, then run its daily release and release bot here and publish to it (ADR 0011).
- [ ] Retire each release home with its plugin's first release from here: `main` becomes the pointer README and `COPYING`, the old `main` is kept as `history`, its workflows and `dependabot.yml` go, and its ruleset blocks pushes (ADR 0007, ADR 0013). `scripts/retire_home.py` does it and says which are ready: on 28 December 2026, open-de-esser and open-gate. None is retired yet. Before open-pad-sampler's turn, the hub's page needs its own copy of the screenshot it shows from that `main`. Then the `update-nice-plug` workflow goes too.

## 6. Archiving the release homes

The goal: this repository is the only one with code, and the release homes are archived, read-only, never deleted (ADR 0013). Each step starts with one plugin.

Done: every live website served from the hub at the same addresses (ADR 0016).

- [ ] Releases published here, tagged `<repo>/vX.Y.Z`, with each plugin's `latest.json` at an address that needs no repository per plugin. The design and the order of work, for this item and the next, are in [ADR 0020](adr/0020-publishing-releases-here.md) (accepted). Its step 1, `scripts/update_files.py` and `updates.yml`, is built. Next: the owner turns on this repository's Pages, source "GitHub Actions", and the served files are checked. Then its step 2, the new update check.
- [ ] The update check in every plugin reads that address and accepts downloads from this repository, and the bundle reads the same. ADR 0020 puts the check early: 24 released plugins haven't shipped one yet, so if it's changed before their next release, they never need the old address.
- [ ] Archive each release home, its README saying where the plugin is now: a year after the plugin's first release with the new check for the 12 that shipped the old one, and for the others once nothing else reads the release home (ADR 0020).

## Plugin features

New features for plugins already here. They aren't part of the move and can be done at any time.

Done: whether a sample finder is worth building: not yet (ADR 0019); the window parts that plugins copied from each other, now in `crates/look`, `crates/presets` and `crates/file-picker` (ADR 0018, ADR 0005).

- [ ] Open Step Sequencer can load samples and play them from rows of steps, one sample per row, so a pattern makes sound without a synth after it. The design and the order of work are in [its ADR 0016](../plugins/open-step-sequencer/docs/adr/0016-rows-of-steps-that-play-samples.md) (proposed, agreed with the owner). Its steps 1 to 5 are done: `crates/samples`, `crates/sample-voice`, the rows with their saved format, their timing and MIDI, and their sound. Next: its step 6, the window. No release before it.
- [ ] Make Open Lo-fi good enough to reach for. It has the right modules, but it loads sounding timid, its noise is generic and little in it changes over time. Work from four targets, a dusty record, a worn cassette, an old sampler and a cheap radio, each judged by ear against recordings of the real thing. In this order, each step a pull request of its own:
  1. Done: volume wear and dropouts, as on worn tape, in a Wear module of their own (its ADR 0018).
  2. Done: random movement in every module, with a Drift knob each (its ADR 0019).
  3. A choice of noises with a character of their own, starting with vinyl: louder and more varied crackle, the rumble the Vinyl preset's description already promises, and scratches that come round once per turn. Noise can also duck under the input, not only follow it. The design is in [its ADR 0020](../plugins/open-lofi/docs/adr/0020-noises-with-a-character-of-their-own.md) (accepted): it stays synthesised, in kinds. Duck and Record, with Rumble and Scratches, are done. Next: Radio.
  4. Done: more kinds of distortion in Saturate, a broken speaker and a cassette four-track (its ADR 0021).
  5. Many more factory presets, built around the four targets, and a default sound that shows what the plugin does.

  Projects and presets saved before each step sound the same after it: new settings are new parameters whose defaults change nothing, and the ones there now keep their IDs, ranges and defaults (ADR 0010). So the new default sound has to come from a preset, not from changed defaults. No echo, codec effect or better reverb for now.
- [ ] Refine the window of every plugin, one group of similar plugins at a time, each judged on screen with before and after screenshots.
  - The shared look is agreed: ADR 0018 and `crates/look`. Every window has it now. This work goes further, to what is particular to each plugin.
  - In each window: the controls you reach for most come first and stand out, related ones sit together, names and units read clearly, nothing is cut off or crowded at any window size, and the display shows what the plugin is doing.
  - Decide on the simple and advanced views (next item) in the same pass, so each window is reworked once.
  - Only what's drawn changes: no parameter, saved identity or sound (ADR 0010). Each plugin's screenshots in its `README.md` and on its site are retaken.
  - Done: the meters (open-loudness-meter, open-spectrum-analyzer and open-stereo-scope). open-correlation-meter has no window yet.
- [ ] Use the new parts of `crates/look` in the windows that still draw their own copies (ADR 0018, `docs/new-plugin.md`). Do it when a plugin's window is changed anyway, and compare pictures before and after.
  - `Plot` with its grids, and `fill_to`: open-auto-filter, open-channel-strip, open-chorus, open-compressor, open-flanger, open-multiband-compressor, open-phaser, open-reverb, open-ring-modulator, open-stereo-expander, open-vibrato.
  - `waveform`: open-gate, open-transient-shaper. `trace`: open-auto-pitch, open-chorus.
  - `choices`: open-bitcrusher, open-stereo-scope. `on_off`: open-compressor. `stepper`: open-step-sequencer.
  - `knob_row`, which also takes knobs with their names beside them: open-auto-pitch, open-rotary-speaker, open-spectrum-analyzer, open-stereo-expander, open-stereo-scope.
  - `focus_outline`: open-auto-filter, open-channel-strip, open-compressor, open-lofi, open-parametric-eq.
  - Then share what waited for those windows, with its first two users: a graph's title line, the host tempo in a header, a round step for a time axis, and the analyzers' finer frequency grid and spectrum curve.
- [ ] Drop the simple and advanced views where they don't earn their place, and show every control in one window. Eleven plugins still have both ([ADR 0022](adr/0022-one-window-with-every-control.md)).
  - Done: the seven whose simple view left out only two to four settings.
  - Next, judge the other eleven on screen: open-chorus, open-flanger, open-reverb, open-multiband-compressor, open-compressor, open-de-esser, open-delay, open-bitcrusher, open-auto-filter, open-gate and open-channel-strip. Keep both views only where one window would be crowded.
  - Where they go, so do the "Also set in Advanced" line and its tests, and the plugin's ADR on the views is superseded by ADR 0022. No parameter changes, sessions saved with `advanced_view` still open, and that name is never used for anything else (ADR 0010).

## New plugins

Plugins to create here, following `docs/new-plugin.md`. They aren't part of the move and can be done at any time.

- [ ] A multi-effect whose effects all move to curves you draw, in time with the song: one window in place of a chain of a gate, a filter, a panner and a stutter. Its name isn't chosen.
  - The effects: volume, pan, stereo width, filter, drive, bitcrush, time (stutters, reverse and tape-style slowdowns), pitch, reverb, flanger and noise.
  - Each effect has a curve of its own, drawn in the window over the sound it's shaping. It follows the song's beats and bars, or restarts on a hit in the input or the sidechain. An envelope follower can move the effect too.
  - Each effect can work on three bands, with a curve for each.
  - Start with an ADR: the name, which effects the first version has, how the curves are saved, and what comes from the shared crates (`crates/crossover`, `crates/crusher` and `crates/lfo` look closest) or from plugins already here, such as open-trance-gate, open-stutter and open-auto-filter.
