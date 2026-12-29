# Roadmap: moving the family in

The plan for bringing every `open-*` plugin into this repository. The ADRs say why; this says what's left and in what order. The pull request that does an item deletes it and adds it to its stage's "Done" line; anything worth knowing about it goes in an ADR or a test. The [project board](https://github.com/orgs/hamelatoire-plugins/projects/1) has a card for each open item: update it with every change here (`AGENTS.md`).

## What comes first

Reviewed on 28 December 2026. Every plugin is here, and all 77 are linted and tested by the same rules. What's left is mostly releasing:

1. **The other 35 released plugins,** in batches, each heard first where its sound changed. All have changes waiting that no user has. They waited for Open De-Esser v0.7.2, which brought the new update check on 29 December 2026 (ADR 0020).
2. **Open De-Esser's next release,** the first to be published here as well as in its release home (stage 6), then checked.
3. **The first new plugin** (stage 1): Open Rotary Speaker, released here only. It's ready but for its listening check.

## 0. Before the first plugin

Done: the repository, its labels and ruleset; the workspace; `build.yml` with each plugin's own Audio Unit, installer, package and validator steps; the release job; the Pages push; `scripts/move-plugin.sh`; the release App, on every release home with a release and on the hub (ADR 0013). Dropped: release homes for the nine plugins with no repository. New plugins are released here only, once the bundle reads the new address (ADR 0020), and the hub serves their sites (ADR 0016).

- [ ] Finish the first release, Open De-Esser v0.7.1 (25 December 2026): its `latest.json` and its site's downloads are right, and bundle 0.3.11 includes it (26 December 2026). What's left is retiring its release home (stage 5).

## 1. Empty and one-commit repositories

Prove the workspace, CI and the release mirror on plugins with little to lose (ADR 0006).

Done: open-amp-drive, open-octaver, open-correlation-meter, open-tape-stop, open-metronome, open-bass-di-preamp and open-low-end-tools (created here), open-ab-comparator, open-arpeggiator, open-auto-gain, open-band-splitter, open-bass-overdrive, open-bass-synth, open-cabinet-simulator, open-chord-generator, open-clipper, open-comb-filter, open-convolution-reverb, open-drum-synth, open-dynamic-eq, open-exciter, open-formant-shifter, open-freeze, open-frequency-shifter, open-fuzz, open-granular-delay, open-looper, open-midi-humanizer, open-phase-alignment, open-polysynth, open-rotary-speaker, open-shimmer-reverb, open-sidechain-ducker, open-spring-reverb, open-stutter, open-tap-tempo-midi-clock, open-test-tone, open-tilt-eq, open-trance-gate, open-vocoder, open-wah. Built here: open-formant-shifter's formant control and harmoniser, open-arpeggiator's notes (its ADR 0001), open-shimmer-reverb's reverb and shimmer (its ADR 0002), open-spring-reverb's springs (its ADR 0002), open-tap-tempo-midi-clock's clock, which VST3 can't carry (its ADR 0001), open-drum-synth's other drums (its ADR 0004), open-midi-humanizer's timing and note length (its ADR 0003), open-trance-gate's patterns and slicer (its ADRs 0001 and 0002), open-correlation-meter's readings and window (its ADR 0001), open-looper's loop, without undo (its ADR 0001), open-vocoder's vocoder (its ADR 0001), open-amp-drive's 2x oversampling (its ADR 0001), open-phase-alignment's automatic search (its ADR 0001), open-convolution-reverb's pre-delay, decay and width (its ADR 0012), open-ab-comparator's A and B, the track and its sidechain (its ADR 0001), and open-granular-delay's grains (its ADR 0002). Settled while unreleased: the bundle names of open-bass-synth and open-bass-overdrive, the VST3 IDs of open-cabinet-simulator, open-arpeggiator, open-vocoder and open-ab-comparator, and the copied AU codes of open-midi-humanizer and open-convolution-reverb.

- [ ] Smaller gaps: open-looper's undo.
- [ ] A window, then screenshots, for the 34 unreleased plugins without one: all but open-bass-di-preamp, open-convolution-reverb, open-correlation-meter, open-formant-shifter, open-low-end-tools, open-metronome and open-rotary-speaker.
- [ ] A website for the 8 unreleased plugins without one: open-ab-comparator, open-amp-drive, open-correlation-meter, open-granular-delay, open-looper, open-midi-humanizer, open-phase-alignment and open-vocoder. open-convolution-reverb's is written but not in `HUB_SITES`.
- [ ] Before each one's first release, which makes its parameters permanent (ADR 0010): a listening check, the update notice (only open-rotary-speaker has it), a `packaging.toml` (all but open-chord-generator, open-convolution-reverb, open-formant-shifter, open-midi-humanizer and open-rotary-speaker lack one), and a download section with a `download.js` on its site (only open-rotary-speaker has one, which shows itself once there's a release).
- [ ] Listening checks already due: open-looper with a real bass in a host and in the standalone, open-granular-delay with a real bass (its ADR 0002), open-shimmer-reverb and open-spring-reverb with a real bass and a guitar (each one's ADR 0002), open-vocoder with a real bass and a voice (its ADR 0001), open-rotary-speaker with a real bass (the checklist is in pull request 150), open-formant-shifter with a real bass and a voice (its ADR 0015), open-low-end-tools (pull request 142), and open-amp-drive, open-phase-alignment, open-convolution-reverb and open-ab-comparator (pull requests 194, 197, 200 and 202).
- [ ] First release of one of them, open-rotary-speaker, published here only (ADR 0020, step 7: the release job does it, but hasn't yet), checked: `latest.json`, the site's download button, the bundle's next daily run.

## 2. Released plugins with no copied code

Done: open-auto-filter, open-de-esser, open-delay, open-gate, open-key-detector, open-limiter, open-lofi, open-loudness-meter, open-pad-sampler, open-parametric-eq, open-reverb, open-saturator, open-spectrum-analyzer, open-step-sequencer, open-stereo-expander, open-stereo-scope, open-transient-shaper, open-tremolo, open-utility, open-wave-editor. Fixed on the way: parameters that didn't read back their own text, latency reported outside `activate`, subnormals after silence, and AUv3 values lost in a state restore (`clap-wrapper-stepped-values.patch` in every plugin here with an AUv3).

## 3. Plugins that share code with each other, by group

Move each group, then make its shared crate (ADR 0005).

Done: `crates/dynamics` (open-compressor, open-multiband-compressor, open-channel-strip), `crates/crossover` (open-band-splitter, open-multiband-compressor, open-formant-shifter), `crates/hilbert` (open-ring-modulator, open-frequency-shifter), `crates/lfo` (open-chorus, open-vibrato, open-flanger, open-phaser), `crates/notes` (open-auto-pitch, open-pitch-to-midi, open-pitch-shifter, open-step-sequencer, open-formant-shifter), `crates/presets` (26 plugins, every one with user presets but open-pad-sampler), `crates/convolution` (open-ir-loader, open-convolution-reverb, open-nam-player, open-bass-pedalboard).

## 4. The pedalboard and what it copies from

Done: `crates/nam` (open-nam-player, open-bass-pedalboard), `crates/pitch-detect` (open-guitar-tuner, open-bass-pedalboard, open-nam-player, open-formant-shifter), `crates/crusher` (open-bitcrusher, open-bass-pedalboard, open-lofi), `crates/pedal-blocks` (open-bass-pedalboard, open-amp-drive, open-octaver, open-cabinet-simulator; the four copies were identical, so it needed no listening check), `crates/cabinet` (open-cabinet-simulator, open-bass-pedalboard), `crates/update-notice` (open-bass-pedalboard, the 12 plugins that copied its update notice, and the 23 other released plugins with a window, ADR 0017).

## 5. After the move

Done: `identities_are_unique`, with the identity registry, now `packaging/identities.json` (ADR 0010); the family rules from the bundle, in `docs/new-plugin.md` where they weren't here already (ADR 0011); the subnormals in open-clipper and open-rotary-speaker; `lint.yml` on the workflows, `xtask` and the shared crates; all 77 plugins formatted, Clippy-clean and in `LINTED_PLUGINS`; `crates/conformance`, in all 77 plugins, with block size as a rule and no exceptions (ADR 0014); `release:all-affected` ignoring dev-dependencies (ADR 0008); `scripts/move-plugin.sh` deleting a moved plugin's `update-website` skill (ADR 0006); one set of Audio Unit, installer and Linux package scripts, in `packaging/`, for the 41 plugins with packages (ADR 0015); Linux packages for Open Guitar Tuner and Open Wave Editor, and the tuner's AUv3 in its macOS installer; installers without a release, on demand (ADR 0009); a patch notes page on every plugin's website, made from its releases (ADR 0021); the bundle's source and history in `bundle/`, not yet released from here (ADR 0011).

- [ ] Now that the packaging scripts are shared, as ADR 0015 settled: no file access for the four AUv3s that don't seem to use it, once their presets are tried in a host.
- [ ] Try Open Pitch Shifter's MIDI in Logic, and the main-thread patch on an AUv2 without an AUv3 (ADR 0015).
- [ ] Go back from our nice-plug fork to nice-plug, once it has a fix for both background worker faults, and archive the fork (ADR 0001). Its issue 110 is only one of the two.
- [ ] Update Open Plugins Bundle ADR 0006 (the family rules) for plugins that live here.
- [ ] Release the bundle from here, then archive `open-plugins-bundle` (ADR 0011). `bundle.yml` builds it here and releases nothing yet. Next, in this order:
  1. A manual run of `bundle.yml` on `main` passes, and its installers hold the same plugins as the last bundle's.
  2. The owner turns off the workflows in `open-plugins-bundle` and sets the repository variable `BUNDLE_RELEASES_HERE` to `true`. The next daily run, or a manual one, releases the bundle here once a plugin has a new release.
  3. The download buttons and Source link in `hub/index.html`, and the links in `bundle/README.md`, point here, each one checked.
  4. `open-plugins-bundle` has no open issue or pull request and its README points here. Then it's archived.
- [ ] Retire each release home with its plugin's first release from here: `main` becomes the pointer README and `COPYING`, the old `main` is kept as `history`, its workflows and `dependabot.yml` go, and its ruleset blocks pushes (ADR 0007, ADR 0013). `scripts/retire_home.py` does it and says which are ready. None is retired yet. It refuses open-de-esser and open-gate, the two released from here, because the commit that removed `dependabot.yml` from their `main` on 28 December 2026 isn't in what moved here. First, make it accept a difference that only removes that file. The owner then runs it with `--apply`. Then the `update-nice-plug` workflow goes too.

## 6. Archiving the release homes

The goal: this repository is the only one with code, and the release homes are archived, read-only, never deleted (ADR 0013). Each step starts with one plugin.

Done: every live website served from the hub at the same addresses (ADR 0016); the hub's own page, now `hub/` here, its repository emptied to its Pages workflow and a README, and issues for the cards a release changes, in place of its release bot (ADR 0016); the 32 repositories of plugins that were never released, archived (ADR 0013).

- [ ] Releases published here, tagged `<repo>/vX.Y.Z`, with each plugin's `latest.json` at an address that needs no repository per plugin. The design and the order of work, for this item and the next, are in [ADR 0020](adr/0020-publishing-releases-here.md) (accepted). Its step 1, `scripts/update_files.py` and `updates.yml`, is done: this repository's Pages is on, and all 36 served files name their plugin's latest release (28 December 2026). Its step 2, the new update check, is out in Open De-Esser v0.7.2 (29 December 2026): v0.7.1's check and the new one both offer it, and v0.7.2 shows no notice. Its step 3, publishing here too, is built. Next: Open De-Esser's next release is the first in both places, then the checks step 3 lists.
- [ ] The update check in every plugin reads that address and accepts downloads from this repository, and the bundle reads the same. The bundle and the hub's cards do (ADR 0020, step 5); the check is out in Open De-Esser only. ADR 0020 puts the check early: 24 released plugins haven't shipped one yet, so if it's changed before their next release, they never need the old address.
- [ ] Archive the release home of each released plugin, its README saying where the plugin is now: a year after the plugin's first release with the new check for the 12 that shipped the old one, and for the others once nothing else reads the release home (ADR 0020).

## Plugin features

New features for plugins already here. They aren't part of the move and can be done at any time.

Done: whether a sample finder is worth building: not yet (ADR 0019); the window parts that plugins copied from each other, now in `crates/look`, `crates/presets` and `crates/file-picker` (ADR 0018, ADR 0005).

- [ ] Open Step Sequencer can load samples and play them from rows of steps, one sample per row, so a pattern makes sound without a synth after it. The design and the order of work are in [its ADR 0016](../plugins/open-step-sequencer/docs/adr/0016-rows-of-steps-that-play-samples.md) (accepted). It's built, with the window. Next: the checks by hand its step 6 lists, with real drum hits and in Reaper, Bitwig, Ableton Live and Logic. No release before them.
- [ ] Make Open Lo-fi good enough to reach for. It has the right modules, but it loads sounding timid, its noise is generic and little in it changes over time. Work from four targets, a dusty record, a worn cassette, an old sampler and a cheap radio, each judged by ear against recordings of the real thing. In this order, each step a pull request of its own:
  1. Done: volume wear and dropouts, as on worn tape, in a Wear module of their own (its ADR 0018).
  2. Done: random movement in every module, with a Drift knob each (its ADR 0019).
  3. A choice of noises with a character of their own, starting with vinyl: louder and more varied crackle, the rumble the Vinyl preset's description already promises, and scratches that come round once per turn. Noise can also duck under the input, not only follow it. The design is in [its ADR 0020](../plugins/open-lofi/docs/adr/0020-noises-with-a-character-of-their-own.md) (accepted): it stays synthesised, in kinds. Done: Duck, Record with Rumble and Scratches, and Radio. Left: whether to add Tape, which the owner decides by ear, best before the next release.
  4. Done: more kinds of distortion in Saturate, a broken speaker and a cassette four-track (its ADR 0021).
  5. Done: 20 more factory presets, five for each target (its ADR 0010). Left: the owner's listening check of them, and a default sound that shows what the plugin does.
  6. The sound of the record itself, not only its noise: what cutting and playing one does to the music. One control moves the needle from the outer edge to the centre, and the highs dull and distort more on the way in. A choice of cartridge, from clean to a worn DJ one, changes the tone. Decide first whether it's a fourth kind in Saturate or a control of its own: a kind added after the next release would move saved VST3 automation (its ADR 0020 explains why).
  7. Squash: a heavy, coloured compressor that pulls loud sounds down and quiet ones up, as cheap recorders with automatic level did. Nothing in the plugin does this yet. Decide first whether it's a module of its own, since the window has little room for an eighth (its ADR 0021).
  8. An old sampler in Degrade, beside today's bare rate and bits: 12 bits, an input that clips when it's pushed, and the steep filters such samplers had before and after the converter. A control lets some of the aliasing back in. open-bitcrusher has the filters already, and a Drive that clips, so share them through `crates/crusher` rather than copy them. Open Lo-fi's ADR 0007 left the filters out on purpose, so today's sound stays the default.

  Projects and presets saved before each step sound the same after it: new settings are new parameters whose defaults change nothing, and the ones there now keep their IDs, ranges and defaults (ADR 0010). So the new default sound has to come from a preset, not from changed defaults. No echo, codec effect or better reverb for now.
- [ ] Refine the window of every plugin, one group of similar plugins at a time, each judged on screen with before and after screenshots.
  - The shared look is agreed: ADR 0018 and `crates/look`. Every window has it now. This work goes further, to what is particular to each plugin.
  - In each window: the controls you reach for most come first and stand out, related ones sit together, names and units read clearly, nothing is cut off or crowded at any window size, and the display shows what the plugin is doing.
  - Decide on the simple and advanced views (next item) in the same pass, so each window is reworked once.
  - Only what's drawn changes: no parameter, saved identity or sound (ADR 0010). Each plugin's screenshots in its `README.md` and on its site are retaken.
  - Done: the meters (open-loudness-meter, open-spectrum-analyzer and open-stereo-scope); and, in one window without the two views, open-compressor, open-multiband-compressor, open-channel-strip, open-gate, open-auto-filter, open-bitcrusher, open-chorus, open-flanger, open-delay and open-reverb; and open-bass-pedalboard (its ADR 0074).
- [ ] Use the new parts of `crates/look` in the windows that still draw their own copies (ADR 0018, `docs/new-plugin.md`). Do it when a plugin's window is changed anyway, and compare pictures before and after.
  - `Plot` with its grids, and `fill_to`: open-auto-filter, open-channel-strip, open-chorus, open-compressor, open-flanger, open-multiband-compressor, open-phaser, open-reverb, open-ring-modulator, open-stereo-expander, open-vibrato.
  - `waveform`: open-gate, open-transient-shaper. `trace`: open-auto-pitch, open-chorus.
  - `choices`: open-bitcrusher, open-stereo-scope. `stepper`: open-step-sequencer.
  - `knob_row`, which also takes knobs with their names beside them: open-auto-pitch, open-rotary-speaker, open-spectrum-analyzer, open-stereo-expander, open-stereo-scope.
  - `focus_outline`: open-auto-filter, open-channel-strip, open-compressor, open-lofi, open-parametric-eq.
  - Then share what waited for those windows, with its first two users: a graph's title line, the host tempo in a header, a round step for a time axis, and the analyzers' finer frequency grid and spectrum curve.
- [ ] Drop the simple and advanced views where they don't earn their place, and show every control in one window. Only open-de-esser still has both ([ADR 0022](adr/0022-one-window-with-every-control.md)).
  - Done: the seven whose simple view left out only two to four settings, and open-compressor, open-multiband-compressor, open-channel-strip, open-gate, open-auto-filter, open-bitcrusher, open-chorus, open-flanger, open-delay and open-reverb. In Delay and Reverb, whose 15 and 16 controls were tight in one row, the less used ones sit in a slim second row.
  - Next, judge open-de-esser on screen. Keep both views only if one window would be crowded.
  - Where they go, so do the "Also set in Advanced" line and its tests, and the plugin's ADR on the views is superseded by ADR 0022. No parameter changes, sessions saved with `advanced_view` still open, and that name is never used for anything else (ADR 0010).

- [ ] An AUv3 for the 21 released plugins without one (ADR 0015). Done: open-key-detector and open-limiter, whose first release with it needs a check in a host. Settle open-pitch-to-midi first: it has no Audio Unit at all, for the reasons in its ADR 0009.
- [ ] A curve you draw in Open Saturator: a seventh choice beside its six, made by dragging points on the transfer curve its window already shows. The six keep their IDs and sound (ADR 0010). Decide first how the points are saved, how the curve keeps unity gain for quiet signals as the others do, and what Drive and Bias do to it.
- [ ] Characters for Open Compressor: a choice of ways to compress, in the manner of the classic kinds (optical, FET, VCA and valve), beside today's clean one.
  - Each has its own attack and release behaviour, knee and saturation. An amount of saturation is a control of its own.
  - One Compression knob turns up how much it compresses while the loudness stays about the same.
  - Clean stays the default and sounds the same (ADR 0010). The names describe a kind and never a brand or a model, as in Open Channel Strip's ADR 0009.
  - Start with an ADR: its ADR 0003 chose to measure the input and not the output, which some of these kinds do the other way round. Then see whether Open Multiband Compressor should have them for each band.
- [ ] A phase control in Open Phase Alignment, beside its delay and polarity: all-pass filters that turn the phase of B around a frequency you choose. A delay moves every frequency by the same time, so it can't line up a DI and an amp whose phase differs only in the lows. Best before its first release, while its parameters can still change.
- [ ] Harmonics from the whole low end in Open Low-End Tools, beside the ones it makes from one tracked note. Those lag in fast 16ths and follow only the lowest note of a chord. These come from everything below a frequency you set, so they also suit kicks, long drum-machine basses and a full mix.
  - The harmonics have a tone of their own: rich, for speakers with no bass, or tight, for ones that have some. A low cut and an expander on them keep the attack of each note clear.
  - A level for the original low end goes with it, down to nothing, so a small speaker or a crowded mix gets the bass line without the weight.
  - It should work on a full mix without eating the headroom: a limiter on the low band before the harmonics are made, and a low cut at the very end that takes back the weight while the bass still sounds as loud. Decide whether the limiter looks ahead, which is cleaner but adds latency.
  - Try a control that scatters the phases of the harmonics, so they don't boost or cancel the low end they're added to, and a polarity switch for them.
  - Decide first how the harmonics are made without a chord turning to mud, and compare both kinds by ear on a bass, a kick and a mix. Its ADR 0001 has the measurements of today's.
  - Best before its first release, while its parameters can still change.
- [ ] Rooms to choose from in Open Convolution Reverb, and room for the big ones. Today you have to find an impulse response yourself, and anything over two seconds is cut.
  - Responses longer than two seconds, so a hall or a church rings out. Its ADR 0003 says what that needs first: partitions of several sizes, with the work spread out so no block is slow. Still no latency.
  - A few built-in rooms, halls and plates. Each needs a licence that allows shipping it in a GPL plugin, or is made by us. Watch the size of the download.
  - A Damping control that shortens the highs sooner than the lows, and a Size that stretches the room. Its ADR 0012 left Size for later.
  - Best before its first release, since **Length** stops at two seconds and a parameter's range can't change after it (ADR 0010).
- [ ] A voice's size and a fixed note in Open Pitch Shifter, for its Follow note mode. Today the formants go up with the pitch and stay put when it goes down, with no control over either.
  - A Formant control makes a voice or an instrument sound larger or smaller at the same pitch, and another sets how far the formants follow the shift. `crates/psola` already moves the two apart. Its ADR 0015 says what keeping them in place costs in level on the way up, so solve that first.
  - A fixed-note choice flattens whatever comes in to one note, so MIDI or automation can play a spoken or sung line as a new melody. Today the shift is always relative to the note that came in.
  - A pad in the window moves pitch and formant together with one drag.
  - The grains can't do any of this, so the window has to show that these need Follow note. The defaults keep today's sound (ADR 0010).
- [ ] A smoother spread in Open Stereo Expander, and a picture of what it does. Today it widens with a delay, which can sound hollow, and shows only a width number before and after.
  - A second way to make the added side: scatter the phase of the mid instead of delaying it. It still cancels in mono, so the fold-down stays exactly the input's. Compare both by ear on a voice, a synth and a mix.
  - The window shows the stereo picture, a correlation meter and the left-right balance, before and after. open-stereo-scope and open-correlation-meter have all three, so share the parts rather than copy them.
  - The delay stays the default and sounds the same (ADR 0010).

## New plugins

Plugins to create here, following `docs/new-plugin.md`. They aren't part of the move and can be done at any time.

- [ ] A multi-effect: one plugin where you build a chain from the family's own effects, in any order, and move them with curves you draw, in time with the song. Its name isn't chosen.
  - The effects to start from: volume, pan, stereo width, filter, drive, bitcrush, time (stutters, reverse and tape-style slowdowns), pitch, reverb, flanger and noise.
  - Any setting can follow a curve of its own, drawn in the window over the sound it's shaping. The curve follows the song's beats and bars, or restarts on a hit in the input or the sidechain. An LFO or an envelope follower can move a setting too, and a few macro knobs each move several at once.
  - The time effect is a curve too: it draws where in the last two bars the sound is played from. Jumping back to the same place repeats, a falling line plays backwards and a gentler slope slows down, so stutters, scratches and tape stops are all shapes of one curve. A short fade at each jump keeps it from clicking.
  - Curves are kept in numbered slots, for time and for volume. A MIDI note or automation switches slots while it plays, at once or on the next beat or bar, for as long as the note is held or until the next one. So a whole performance can be played from a keyboard.
  - The chain can split into parallel paths (stereo, left and right, or mid and side) or into up to four bands, each with effects and curves of its own. A pad blends between up to four chains.
  - Whole chains are saved as presets.
  - It doesn't host other makers' plugins.
  - The first version is one chain of a few effects with their curves: one window in place of a gate, a filter, a panner and a stutter. Splits, the pad and more effects come after it.
  - Last, instances on several tracks can be linked: one leads, and the others take its chain and settings, so a stack of voices is changed in one place while each track keeps its own processing. Check first that linked instances can reach each other in hosts that run each plugin in a process of its own, and that a project opens the same whichever track loads first.
  - Start with an ADR: the name, which effects the first version has, how the curves are saved, how a chain that changes is saved and automated when a plugin's parameters are fixed, and how latency adds up. Each effect's sound has to be in a shared crate before this can use it (ADR 0005): `crates/crossover`, `crates/crusher` and `crates/lfo` are there, and open-trance-gate, open-stutter and open-auto-filter have parts to share. open-bass-pedalboard is the closest thing here to a chain you can reorder.
- [ ] A level rider: it turns a voice, a bass or a solo up and down as a hand on the fader would, so it stays on top of the mix without the sound of heavy compression.
  - It holds the track at a level you set or, with the rest of the mix sent to its sidechain, at a set distance above the mix.
  - It has a range, a speed, and a hold in silence so breaths and noise aren't turned up. The window shows the gain it's applying over time.
  - open-auto-gain is the closest here, but does another job: it undoes the level change of the effects before it. Its rules for silence and falling notes are a start.
- [ ] A drum enhancer: it follows a recorded drum track and adds a layer of its own under each hit, such as a low boom under a kick or noise over a snare.
  - The layer follows the level of the drum as it's played rather than triggering at a fixed volume, so soft hits stay soft and there's no latency.
  - The layer has a tuning, a length, a tone and a level. It can be heard alone.
  - open-drum-synth plays only from MIDI and open-transient-shaper only reshapes what's there. Look at both, and at `crates/sample-voice`, for parts.
  - Decide first whether the layers are synthesised, loaded from your own samples, or both.
- [ ] A matcher: it measures a reference and the track, then gives the track the reference's tone, loudness and stereo width.
  - The reference is an audio file or the sidechain. No library of commercial songs.
  - Tone is an EQ curve you see before you use it, with an amount, a smoothing and a frequency range. Loudness and width each have a switch.
  - The first version measures once and keeps a fixed curve, saved in the project. Whether it can also follow the sound over time is for later.
  - Look first at open-spectrum-analyzer's spectrum, open-loudness-meter, open-ab-comparator's level match and `crates/convolution`.
- [ ] A spectral panner: you draw where each frequency sits between left and right, as an EQ curve for pan, to keep two instruments apart or widen a mono sound. It can also spread a mono sound by itself, sending neighbouring bands to opposite sides and leaving the lows in the middle, which avoids the hollow sound of open-stereo-expander's delay. Decide first between a few bands without latency and an FFT with it, and check what the result does in mono.
- [ ] An oscilloscope: the waveform over a few milliseconds or a few beats, held still by the pitch, by a level or by the song's tempo, with the sidechain drawn over the track to compare two signals. It passes the sound through untouched. The scrolling waveforms in open-gate and open-transient-shaper show seconds of level, not the shape of the wave. `trace` in `crates/look` and `crates/pitch-detect` look closest.
- [ ] An FM synth, played from MIDI: several sine oscillators that bend each other's pitch, for electric pianos, bells and hard basses that open-polysynth's one filtered oscillator can't make.
  - Six operators, each with its own tuning ratio, level, envelope and velocity response. A grid sets how much each one modulates every other, itself included.
  - A few large knobs for brightness, attack and decay come first, so a sound can be changed without knowing FM.
  - It answers pitch bend, the mod wheel and the sustain pedal, which open-polysynth ignores.
  - Start with an ADR: how many voices and operators, how aliasing is kept down, and whether it can load the sound files of older FM synths.
- [ ] A doubler: up to four copies of a voice or a guitar, each a little late, a little out of tune and in its own place, so one take sounds like several.
  - Each voice has a delay up to 100 ms, a detune up to a semitone either way, a level and a pan, dragged in one picture of the stereo field. Its timing and pitch can drift at random, as a second take would.
  - The voices share a low and a high cut. The dry sound stays in the middle with no added latency.
  - open-chorus sweeps its voices with an LFO and can't detune one steadily, open-pitch-shifter makes one copy, and open-formant-shifter's two voices have no delay.
  - Look first at open-pitch-shifter's grains for the detune, and check what the result does in mono.
- [ ] A restoration plugin for old and damaged recordings, starting with crackle and clicks from records. It's the opposite of the noise open-lofi adds.
  - It finds each click, by a threshold, and rebuilds the few samples under it from the sound on both sides, so the rest of the recording is untouched.
  - You can listen to only what it takes out, to hear when it starts taking music, and the window shows where it's working.
  - Hiss and hum come later, each with its own switch. open-gate's hum notches clean only what the gate hears, not the sound.
  - Start with an ADR: how a click is told from a drum hit, and how much latency the repair needs. open-lofi's record noise, mixed into clean music, is a test with a known answer.
- [ ] A Doppler effect: a sound that passes the listener, for fly-bys in sound design and movement on a hi-hat or a synth.
  - You draw the path in the window. The distance along it sets the pitch, the level, the pan and how dull the sound gets, so they always agree. The pitch change can be turned off, to keep a rhythmic part in tune.
  - A pass starts by hand, on a hit or in time with the song, once or in a loop.
  - open-rotary-speaker already bends the pitch of a turning source. Look there first, and at `crates/reverb-blocks` for the reflections around the path.
- [ ] A player for sampled-instrument banks: it opens an `.sf2` file, the format many free pianos, strings and drum kits come in, and plays it from MIDI. open-pad-sampler puts one sample on each pad and can't spread an instrument across the keyboard.
  - You pick a bank and an instrument from a list in the window. Its key and velocity layers, loops, tuning, filters and envelopes play as the file sets them.
  - A few knobs change the whole instrument: attack, decay, sustain, release, brightness and level. It answers velocity, pitch bend, the mod wheel and the sustain pedal.
  - The file's own reverb and chorus amounts go to two extra outputs, for the effects of your choice. The plugin has no reverb or chorus of its own.
  - No bank ships with it unless its licence allows that in a GPL plugin.
  - Look first at `crates/sample-voice`, `crates/samples` and `crates/file-picker`, and at open-pad-sampler's extra outputs.
  - Start with an ADR: whether the bank is saved in the project or only its path, since some are hundreds of megabytes, whether to read the format ourselves or with a GPL-compatible crate, and how much of its modulation the first version follows.
