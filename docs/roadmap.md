# Roadmap: moving the family in

The plan for bringing every `open-*` plugin into this repository. The ADRs say why; this says what's left and in what order. The pull request that does an item deletes it and adds it to its stage's "Done" line; anything worth knowing about it goes in an ADR or a test. The [project board](https://github.com/orgs/hamelatoire-plugins/projects/1) has a card for each open item: update it with every change here (`AGENTS.md`).

## What comes first

Reviewed on 30 December 2026. Every plugin is here. What's left is mostly releasing:

1. **What the owner released on 30 December 2026 without the listening and host checks.** All 36 released plugins went out again that day with the redraw fix for macOS (ADR 0001), and every one now has the new update check. A fault found now is fixed in a later version:
   - **Listen to what changed:** open-bass-pedalboard, for its pitch shifter an octave down and the long cabinet of stage 1.
   - **The checks of its own item below:** open-step-sequencer.
   - **Try the AUv3 in Logic:** open-key-detector and open-limiter. The owner tried both there, and they keep their settings in a saved project, but it isn't known whether that was the AUv2 or the AUv3 (pull request 208).
   - **Listen to what's new:** open-lofi, its new modules, noises and 20 factory presets (its item below).
   - **Listen to what's new, off by default:** open-multiband-compressor (auto release), open-nam-player (clean lows, and the long cabinet of stage 1), open-pad-sampler (pitch and filter envelopes), open-phaser (JFET stages), open-pitch-shifter (Follow note, and its MIDI and Audio Unit in Logic), open-pitch-to-midi (octave guard and fine tuning), open-reverb (Trails), open-saturator (clean lows), open-stereo-expander (mono lows), open-tremolo (optical response and steady lows) and open-vibrato (bucket brigade).
   - **Open the new window in a host:** open-de-esser, open-pad-sampler and open-wave-editor.
2. **The first new plugin** (stage 1): Open Rotary Speaker, released here only. It's ready but for its listening check.

## 0. Before the first plugin

Done: the repository, its labels and ruleset; the workspace; `build.yml` with each plugin's own Audio Unit, installer, package and validator steps; the release job; the Pages push; `scripts/move-plugin.sh`; the release App, on every release home with a release and on the hub (ADR 0013); the first release, Open De-Esser v0.7.1 (25 December 2026), checked, and its release home retired. Dropped: release homes for the nine plugins with no repository. New plugins are released here only, once the bundle reads the new address (ADR 0020), and the hub serves their sites (ADR 0016).

## 1. Empty and one-commit repositories

Prove the workspace, CI and the release mirror on plugins with little to lose (ADR 0006).

Done: open-amp-drive, open-octaver, open-correlation-meter, open-tape-stop, open-metronome, open-bass-di-preamp and open-low-end-tools (created here), open-ab-comparator, open-arpeggiator, open-auto-gain, open-band-splitter, open-bass-overdrive, open-bass-synth, open-cabinet-simulator, open-chord-generator, open-clipper, open-comb-filter, open-convolution-reverb, open-drum-synth, open-dynamic-eq, open-exciter, open-formant-shifter, open-freeze, open-frequency-shifter, open-fuzz, open-granular-delay, open-looper, open-midi-humanizer, open-phase-alignment, open-polysynth, open-rotary-speaker, open-shimmer-reverb, open-sidechain-ducker, open-spring-reverb, open-stutter, open-tap-tempo-midi-clock, open-test-tone, open-tilt-eq, open-trance-gate, open-vocoder, open-wah. Built here: open-formant-shifter's formant control and harmoniser, open-arpeggiator's notes (its ADR 0001), open-shimmer-reverb's reverb and shimmer (its ADR 0002), open-spring-reverb's springs (its ADR 0002), open-tap-tempo-midi-clock's clock, which VST3 can't carry (its ADR 0001), open-drum-synth's other drums (its ADR 0004), open-midi-humanizer's timing and note length (its ADR 0003), open-trance-gate's patterns and slicer (its ADRs 0001 and 0002), open-correlation-meter's readings and window (its ADR 0001), open-looper's loop and undo (its ADRs 0001 and 0002), open-vocoder's vocoder (its ADR 0001), open-amp-drive's 2x oversampling (its ADR 0001), open-phase-alignment's automatic search (its ADR 0001), open-convolution-reverb's pre-delay, decay and width (its ADR 0012), open-ab-comparator's A and B, the track and its sidechain (its ADR 0001), and open-granular-delay's grains (its ADR 0002); open-drum-synth's window and screenshots. Websites, online before the first release, for all of them (ADR 0016). Settled while unreleased: the bundle names of open-bass-synth and open-bass-overdrive, the VST3 IDs of open-cabinet-simulator, open-arpeggiator, open-vocoder and open-ab-comparator, and the copied AU codes of open-midi-humanizer and open-convolution-reverb.

- [ ] A window, then screenshots, for the 24 unreleased plugins without one: all but open-ab-comparator, open-bass-di-preamp, open-convolution-reverb, open-correlation-meter, open-drum-synth, open-formant-shifter, open-freeze, open-granular-delay, open-looper, open-low-end-tools, open-metronome, open-phase-alignment, open-rotary-speaker, open-shimmer-reverb, open-spring-reverb, open-trance-gate and open-vocoder.
- [ ] Before each one's first release, which makes its parameters permanent (ADR 0010): a listening check, the update notice, a `packaging.toml`, and a download section with a `download.js` on its site, which shows itself once there's a release. open-rotary-speaker, open-bass-di-preamp, open-correlation-meter, open-low-end-tools and open-metronome have all but the listening check. Of the others, open-chord-generator, open-formant-shifter and open-midi-humanizer have a `packaging.toml`, and none has the rest.
- [ ] Listening checks already due: open-looper with a real bass in a host and in the standalone, undo and redo included (its ADR 0002), open-granular-delay with a real bass (its ADR 0002), open-shimmer-reverb and open-spring-reverb with a real bass and a guitar (each one's ADR 0002), open-vocoder with a real bass and a voice (its ADR 0001), open-rotary-speaker with a real bass (the checklist is in pull request 150), open-formant-shifter with a real bass and a voice (its ADR 0015), open-low-end-tools (pull request 142), and open-amp-drive, open-phase-alignment, open-convolution-reverb and open-ab-comparator (pull requests 194, 197, 200 and 202), and open-phase-alignment's phase control with a real DI and amp (pull request 239), open-convolution-reverb's eight built-in rooms on drums, a voice and a guitar, its Size and Damping, and a recorded hall and church longer than two seconds (its ADRs 0003, 0013 and 0014).
- [ ] A listening check of a cabinet response longer than 0.11 s in open-ir-loader, open-nam-player and open-bass-pedalboard, before each one's next release: `crates/convolution` now plays the far end of it in larger partitions (open-convolution-reverb's ADR 0003). The tests find only rounding between the two.
- [ ] First release of one of them, open-rotary-speaker, published here only (ADR 0020, step 7: the release job does it, but hasn't yet), checked: `latest.json`, the site's download button, the bundle's next daily run.

## 2. Released plugins with no copied code

Done: open-auto-filter, open-de-esser, open-delay, open-gate, open-key-detector, open-limiter, open-lofi, open-loudness-meter, open-pad-sampler, open-parametric-eq, open-reverb, open-saturator, open-spectrum-analyzer, open-step-sequencer, open-stereo-expander, open-stereo-scope, open-transient-shaper, open-tremolo, open-utility, open-wave-editor. Fixed on the way: parameters that didn't read back their own text, latency reported outside `activate`, subnormals after silence, and AUv3 values lost in a state restore (`clap-wrapper-stepped-values.patch` in every plugin here with an AUv3).

## 3. Plugins that share code with each other, by group

Move each group, then make its shared crate (ADR 0005).

Done: `crates/dynamics` (open-compressor, open-multiband-compressor, open-channel-strip), `crates/crossover` (open-band-splitter, open-multiband-compressor, open-formant-shifter), `crates/hilbert` (open-ring-modulator, open-frequency-shifter), `crates/lfo` (open-chorus, open-vibrato, open-flanger, open-phaser), `crates/notes` (open-auto-pitch, open-pitch-to-midi, open-pitch-shifter, open-step-sequencer, open-formant-shifter), `crates/presets` (26 plugins, every one with user presets but open-pad-sampler), `crates/convolution` (open-ir-loader, open-convolution-reverb, open-nam-player, open-bass-pedalboard).

## 4. The pedalboard and what it copies from

Done: `crates/nam` (open-nam-player, open-bass-pedalboard), `crates/pitch-detect` (open-guitar-tuner, open-bass-pedalboard, open-nam-player, open-formant-shifter), `crates/crusher` (open-bitcrusher, open-bass-pedalboard, open-lofi), `crates/pedal-blocks` (open-bass-pedalboard, open-amp-drive, open-octaver, open-cabinet-simulator; the four copies were identical, so it needed no listening check), `crates/cabinet` (open-cabinet-simulator, open-bass-pedalboard), `crates/update-notice` (open-bass-pedalboard, the 12 plugins that copied its update notice, and the 23 other released plugins with a window, ADR 0017).

## 5. After the move

Done: `identities_are_unique`, with the identity registry, now `packaging/identities.json` (ADR 0010); the family rules from the bundle, in `docs/new-plugin.md` where they weren't here already (ADR 0011), and its own ADR 0006 pointing to them; the bundle released from here since 0.3.13, after every plugin release, and `open-plugins-bundle` archived (29 December 2026, ADR 0011); the subnormals in open-clipper and open-rotary-speaker; `lint.yml` on the workflows, `xtask` and the shared crates; all 77 plugins formatted, Clippy-clean and in `LINTED_PLUGINS`; `crates/conformance`, in all 77 plugins, with block size as a rule and no exceptions (ADR 0014); `release:all-affected` ignoring dev-dependencies (ADR 0008); `scripts/move-plugin.sh` deleting a moved plugin's `update-website` skill (ADR 0006); one set of Audio Unit, installer and Linux package scripts, in `packaging/`, for the 41 plugins with packages (ADR 0015); Linux packages for Open Guitar Tuner and Open Wave Editor, and the tuner's AUv3 in its macOS installer; installers without a release, on demand (ADR 0009); a patch notes page on every plugin's website, made from its releases (ADR 0021); the bundle's source and history in `bundle/`, not yet released from here (ADR 0011); the release homes retired with `scripts/retire_home.py`, 34 of the 36, with open-step-sequencer's and open-bass-pedalboard's archived without it, so no `update-nice-plug` workflow runs any more (ADR 0007, ADR 0013).

- [ ] Now that the packaging scripts are shared, as ADR 0015 settled: no file access for the four AUv3s that don't seem to use it, once their presets are tried in a host.
- [ ] Try Open Pitch Shifter's MIDI in Logic, and the main-thread patch on an AUv2 without an AUv3 (ADR 0015).
- [ ] Go back from our nice-plug fork to nice-plug, once it has a fix for both background worker faults and baseview has one for the lost redraws on macOS, and archive the fork (ADR 0001). Its issue 110 is only one of the three.

## 6. Archiving the release homes

The goal: this repository is the only one with code, and the release homes are archived, read-only, never deleted (ADR 0013). Each step starts with one plugin.

Done: every live website served from the hub at the same addresses (ADR 0016); the hub's own page, now `hub/` here, its repository emptied to its Pages workflow and a README, and issues for the cards a release changes, in place of its release bot (ADR 0016); the 32 repositories of plugins that were never released, archived (ADR 0013); the release homes of all 36 released plugins, archived, open-bass-pedalboard's last, with its three unmerged branches left readable in it (ADR 0013, ADR 0020).

- [ ] Releases published here, tagged `<repo>/vX.Y.Z`, with each plugin's `latest.json` at an address that needs no repository per plugin. The design and the order of work, for this item and the next, are in [ADR 0020](adr/0020-publishing-releases-here.md) (accepted). Its step 1, `scripts/update_files.py` and `updates.yml`, is done: this repository's Pages is on, and all 36 served files name their plugin's latest release (28 December 2026). Its step 2, the new update check, is out in Open De-Esser v0.7.2 (29 December 2026): v0.7.1's check and the new one both offer it, and v0.7.2 shows no notice. Its step 3, publishing here too, is out: Open De-Esser v0.8.0 is the first release in both places (30 December 2026). The checks in the ADR's "After the first release in both places" passed, but for the notice in an installed copy, which is left. Every released plugin is now published here only. Immutable releases are on, since 30 December 2026: a mistake in a published release's files now means a new version. Left in it: a check of the first release of a plugin listed as `archived`.
- [ ] The update check in every plugin reads that address and accepts downloads from this repository, and the bundle reads the same. The bundle, the hub's cards and the sites' download buttons do (ADR 0020, steps 4 and 5), and since 30 December 2026 so does the newest release of every released plugin. Left: the first notice seen in an installed copy.

## Plugin features

New features for plugins already here. They aren't part of the move and can be done at any time.

Done: whether a sample finder is worth building: not yet (ADR 0019); the window parts that plugins copied from each other, now in `crates/look`, `crates/presets` and `crates/file-picker` (ADR 0018, ADR 0005); a phase control in Open Phase Alignment (its ADR 0002); responses of up to ten seconds, Size and Damping, and eight built-in rooms, halls and plates in Open Convolution Reverb (its ADRs 0003, 0013 and 0014); the simple and advanced views, dropped from every plugin but open-pad-sampler, whose one window would be crowded ([ADR 0022](adr/0022-one-window-with-every-control.md)).

- [ ] Open Step Sequencer can load samples and play them from rows of steps, one sample per row, so a pattern makes sound without a synth after it. The design and the order of work are in [its ADR 0016](../plugins/open-step-sequencer/docs/adr/0016-rows-of-steps-that-play-samples.md) (accepted). It's built, with the window. It's out in v0.4.0, which the owner released before the checks by hand its step 6 lists, with real drum hits and in Reaper, Bitwig, Ableton Live and Logic. Those are next.
- [ ] Make Open Lo-fi good enough to reach for. It has the right modules, but it loads sounding timid, its noise is generic and little in it changes over time. Work from four targets, a dusty record, a worn cassette, an old sampler and a cheap radio, each judged by ear against recordings of the real thing. In this order, each step a pull request of its own:
  1. Done: volume wear and dropouts, as on worn tape, in a Wear module of their own (its ADR 0018).
  2. Done: random movement in every module, with a Drift knob each (its ADR 0019).
  3. A choice of noises with a character of their own, starting with vinyl: louder and more varied crackle, the rumble the Vinyl preset's description already promises, and scratches that come round once per turn. Noise can also duck under the input, not only follow it. The design is in [its ADR 0020](../plugins/open-lofi/docs/adr/0020-noises-with-a-character-of-their-own.md) (accepted): it stays synthesised, in kinds. Done: Duck, Record with Rumble and Scratches, and Radio. Left: whether to add Tape, which the owner decides by ear. The kinds are out since v0.5.0 (30 December 2026), so adding it now moves saved VST3 automation of the choice (its ADR 0020).
  4. Done: more kinds of distortion in Saturate, a broken speaker and a cassette four-track (its ADR 0021).
  5. Done: 20 more factory presets, five for each target (its ADR 0010). Left: the owner's listening check of them, and a default sound that shows what the plugin does.
  6. The sound of the record itself, not only its noise: what cutting and playing one does to the music. One control moves the needle from the outer edge to the centre, and the highs dull and distort more on the way in. A choice of cartridge, from clean to a worn DJ one, changes the tone. Decide first whether it's a fourth kind in Saturate or a control of its own: the three kinds are out since v0.5.0, so a fourth would move saved VST3 automation (its ADR 0020 explains why).
  7. Squash: a heavy, coloured compressor that pulls loud sounds down and quiet ones up, as cheap recorders with automatic level did. Nothing in the plugin does this yet. Decide first whether it's a module of its own, since the window has little room for an eighth (its ADR 0021).
  8. An old sampler in Degrade, beside today's bare rate and bits: 12 bits, an input that clips when it's pushed, and the steep filters such samplers had before and after the converter. A control lets some of the aliasing back in. open-bitcrusher has the filters already, and a Drive that clips, so share them through `crates/crusher` rather than copy them. Open Lo-fi's ADR 0007 left the filters out on purpose, so today's sound stays the default.

  Projects and presets saved before each step sound the same after it: new settings are new parameters whose defaults change nothing, and the ones there now keep their IDs, ranges and defaults (ADR 0010). So the new default sound has to come from a preset, not from changed defaults. No echo, codec effect or better reverb for now.
- [ ] Refine the window of every plugin, one group of similar plugins at a time, each judged on screen with before and after screenshots.
  - The shared look is agreed: ADR 0018 and `crates/look`. Every window has it now. This work goes further, to what is particular to each plugin.
  - In each window: the controls you reach for most come first and stand out, related ones sit together, names and units read clearly, nothing is cut off or crowded at any window size, and the display shows what the plugin is doing.
  - Only what's drawn changes: no parameter, saved identity or sound (ADR 0010). Each plugin's screenshots in its `README.md` and on its site are retaken.
  - Done: the meters (open-loudness-meter, open-spectrum-analyzer and open-stereo-scope); and, in one window without the two views, open-compressor, open-multiband-compressor, open-channel-strip, open-gate, open-auto-filter, open-bitcrusher, open-chorus, open-flanger, open-delay, open-reverb, open-de-esser and open-wave-editor; open-bass-pedalboard (its ADR 0074); and open-drum-synth (its ADR 0004).
- [ ] Use the new parts of `crates/look` in the windows that still draw their own copies (ADR 0018, `docs/new-plugin.md`). Do it when a plugin's window is changed anyway, and compare pictures before and after.
  - `Plot` with its grids, and `fill_to`: open-auto-filter, open-channel-strip, open-chorus, open-compressor, open-flanger, open-multiband-compressor, open-phaser, open-reverb, open-ring-modulator, open-stereo-expander, open-vibrato.
  - `waveform`: open-gate, open-transient-shaper. `trace`: open-auto-pitch, open-chorus.
  - `choices`: open-bitcrusher, open-stereo-scope. `stepper`: open-step-sequencer.
  - `knob_row`, which also takes knobs with their names beside them: open-auto-pitch, open-rotary-speaker, open-spectrum-analyzer, open-stereo-expander, open-stereo-scope.
  - `focus_outline`: open-auto-filter, open-channel-strip, open-compressor, open-lofi, open-parametric-eq.
  - Then share what waited for those windows, with its first two users: a graph's title line, the host tempo in a header, a round step for a time axis, and the analyzers' finer frequency grid and spectrum curve.
- [ ] An AUv3 for the 21 released plugins without one (ADR 0015). Done: open-key-detector and open-limiter, released with it on 30 December 2026 and still to be checked in a host. Settle open-pitch-to-midi first: it has no Audio Unit at all, for the reasons in its ADR 0009.
- [ ] A curve you draw in Open Saturator: a seventh choice beside its six, made by dragging points on the transfer curve its window already shows. The six keep their IDs and sound (ADR 0010). Decide first how the points are saved, how the curve keeps unity gain for quiet signals as the others do, and what Drive and Bias do to it.
- [ ] Characters for Open Compressor: optical, FET, VCA and valve beside the clean one, with Saturation and a Compression knob that holds the loudness. Built, off by default ([its ADR 0023](../plugins/open-compressor/docs/adr/0023-characters.md)). Left: the owner listens before its next release, while the numbers and the parameters can still change.
  - Each character against Clean at the same settings, on a voice, a bass, drums and a mix. Are they different enough, and is each like its kind?
  - Optical and valve after a long loud part: does the release linger well, or hold the next quiet part down too long?
  - FET with an attack under 1 ms and a short release on a low bass: gritty, or too distorted?
  - Saturation from 0 to 100% for each: the right amount at the top, and bright sounds such as cymbals clean of aliases.
  - Compression turned slowly from 0 to 100% and back while a song plays: does the loudness hold, and can its movement be heard, above all where a quiet part meets a loud one?
  - The four new presets: Optical Voice, FET Drums, VCA Punch and Valve Glue.
  - The window in a host at its smallest size.
  - Then the characters and saturation for Open Multiband Compressor, one choice for all its bands.
- [ ] Harmonics from the whole low end in Open Low-End Tools, beside the ones it makes from one tracked note: built, with all its controls ([its ADR 0003](../plugins/open-low-end-tools/docs/adr/0003-harmonics-from-the-whole-low-end.md)). Left: the owner compares both kinds by ear on a bass, a kick and a mix, before its first release, while its parameters can still change.
- [ ] A voice's size and a fixed note in Open Pitch Shifter, for its Follow note mode. Today the formants go up with the pitch and stay put when it goes down, with no control over either.
  - A Formant control makes a voice or an instrument sound larger or smaller at the same pitch, and another sets how far the formants follow the shift. `crates/psola` already moves the two apart. Its ADR 0015 says what keeping them in place costs in level on the way up, so solve that first.
  - A fixed-note choice flattens whatever comes in to one note, so MIDI or automation can play a spoken or sung line as a new melody. Today the shift is always relative to the note that came in.
  - A pad in the window moves pitch and formant together with one drag.
  - The grains can't do any of this, so the window has to show that these need Follow note. The defaults keep today's sound (ADR 0010).
- [ ] A smoother spread in Open Stereo Expander, and a picture of what it does. Today it widens with a delay, which can sound hollow, and shows only a width number before and after.
  - A second way to make the added side: scatter the phase of the mid instead of delaying it. It still cancels in mono, so the fold-down stays exactly the input's. Compare both by ear on a voice, a synth and a mix.
  - The window shows the stereo picture, a correlation meter and the left-right balance, before and after. open-stereo-scope and open-correlation-meter have all three, so share the parts rather than copy them.
  - The delay stays the default and sounds the same (ADR 0010).
- [ ] Dither in Open Limiter, the last plugin on a master: noise added when the song is exported to 16 or 24 bits, so quiet endings fade smoothly instead of breaking up. Off by default, with a choice of bits and of noise shaping. `crates/crusher` has a plain dither to start from, without shaping. It comes after the ceiling, so check that the noise can't push a peak over it.
- [ ] Open Polysynth, grown into a full subtractive synth before its first release, while its parameters can still change. Today it has one oscillator, one envelope and a filter that nothing moves.
  - Two oscillators, a sub and noise; an envelope and an LFO for the filter; glide; and several detuned voices per note.
  - Pitch bend, the mod wheel and the sustain pedal, which it ignores now.
- [ ] A carrier you play in Open Vocoder: notes and chords from MIDI, or another track through the sidechain, beside the fixed saw and noise it has. Do it before its first release, while its parameters can still change.
- [ ] Upward compression in Open Multiband Compressor: quiet parts of a band come up while loud ones come down, for a dense, bright sound. Its ADR 0011 says there's none today. Off by default, and the ratios there now keep their sound (ADR 0010).
- [ ] A linear-phase mode in Open Parametric EQ, for mastering and parallel tracks. Its ADR 0003 left this out for its latency, its pre-ringing and its CPU, so change that ADR first. The mode today stays the default, with no latency.
- [ ] More than eight bands in Open Parametric EQ, up to 24, added and removed on the curve. The first eight keep their IDs (ADR 0010). Decide first how the window shows them, since its strip has a column for each of eight, and how many parameters a host should list.
- [ ] Grabbing a peak in Open Parametric EQ: hold the pointer over the live spectrum and its peaks are marked, then drag one to turn it down with a band made there, its Q set from the peak's width.
- [ ] A sidechain in Open Parametric EQ, with two uses. A band's dynamics can follow another track instead of its own input, so a bass makes room for a kick (its ADR 0016). The graph can also draw that track's spectrum and mark where the two cover each other.
- [ ] Matching a reference with bands in Open Parametric EQ: it sets a few bands to come close to the tone of another sound, and you edit them from there. The matcher below measures the reference and makes a fixed curve, so build that first and share its measuring.
- [ ] Drawing a curve in Open Parametric EQ: draw the shape you want on the graph, and it becomes a few bands that come close to it. It can share the fitting with the match above.
- [ ] Highs shaped like an analogue EQ's in Open Parametric EQ. Near the top of the spectrum its bells are narrower than their analogue models (its ADR 0003). Compare a filter design that corrects this without latency with oversampling. It changes the sound, so it's a choice, and old sessions keep today's.
- [ ] Chords of your own in Open Chord Generator: play a chord to teach it one, and give each key a different one. Today every key gets the same shape, from a list of eight.
- [ ] A separate pan for the left and right channels in Open Utility, to narrow or shift a stereo sound without folding it to mono first. At its defaults it still passes the signal bit for bit.

## Speed

Less CPU for the same sound. On 30 December 2026 all 77 plugins here then were timed, at 48 kHz on one machine: 70 take under 1% of a core at their defaults, and half take under 0.2%, so only the slow loops are worth changing. They can be done at any time.

Done: a quicker FFT in `crates/pitch-detect`, whose lengths had large prime factors (open-pitch-to-midi, open-guitar-tuner, open-nam-player, open-bass-pedalboard, open-formant-shifter, open-pitch-shifter and open-oscilloscope), a faster start of every response in `crates/convolution` (open-ir-loader, open-convolution-reverb, open-nam-player and open-bass-pedalboard), springs that run in four segments side by side in open-spring-reverb (its ADR 0002), and a stretch fit in `crates/pitch-detect` that listens at about 12 kHz, for a quarter of the time at 48 kHz (open-guitar-tuner, whose own copy is gone, and open-bass-pedalboard). open-reverb takes a third less at its defaults, for the same samples (its ADR 0003). The timing is kept too, as an ignored test in every plugin (ADR 0014).

- [ ] Look into open-lofi, at 2% of a core at its defaults, 8% at 192 kHz and 4% at its costliest settings (`takes_this_long`, ADR 0014). Keep the sound exactly.
- [ ] Time open-nam-player, open-bass-pedalboard and the convolution plugins with a real file loaded, which `takes_this_long` can't do.
- [ ] Try newer vector instructions on x86-64, chosen at run time, in the heaviest loops: `crates/nam` and `crates/convolution`. The builds use only what every such processor has. A first try in `crates/nam` came out slower, because its layers weren't inlined (open-nam-player's ADR 0003), so this one needs explicit vector code. Measure on an x86-64 machine, and keep it only if the gain is worth a second path to test.

## New plugins

Plugins to create here, following `docs/new-plugin.md`. They aren't part of the move and can be done at any time.

Done: open-doubler, open-level-rider and open-oscilloscope (each one's ADR 0001).

- [ ] open-doubler, before its first release: a listening check in a host with a real lead voice, a picked and a strummed guitar, in stereo and in mono. Listen for attacks heard twice, at 10 cents and at 50, and for whether the drift sounds like a second take. Then its starting sound, its presets and how fast it drifts are settled (its ADRs 0002 and 0004). Bounce the same bars twice, and try a mono take on a stereo track in each host. The name can still change until then. It also needs a website with a download section, and its card on the hub (`docs/new-plugin.md`).
- [ ] open-level-rider, released before it: a listening check in a host with a real voice, bass and solo, at a set level and above a mix with a break and an ending. Then its starting values, and how fast it turns down, are settled (its ADR 0001).
- [ ] open-oscilloscope, released before it: a look in a host with a real bass, a voice and drums, a sidechain, and a song that loops, jumps and stops, at the smallest window size too. Then its default time, its hysteresis and its two waits are settled (its ADR 0001).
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
- [ ] An FM synth, played from MIDI: several sine oscillators that bend each other's pitch, for electric pianos, bells and hard basses that open-polysynth's one filtered oscillator can't make.
  - Six operators, each with its own tuning ratio, level, envelope and velocity response. A grid sets how much each one modulates every other, itself included.
  - A few large knobs for brightness, attack and decay come first, so a sound can be changed without knowing FM.
  - It answers pitch bend, the mod wheel and the sustain pedal, which open-polysynth ignores.
  - Start with an ADR: how many voices and operators, how aliasing is kept down, and whether it can load the sound files of older FM synths.
- [ ] A restoration plugin for old and damaged recordings, starting with crackle and clicks from records. It's the opposite of the noise open-lofi adds.
  - It finds each click, by a threshold, and rebuilds the few samples under it from the sound on both sides, so the rest of the recording is untouched.
  - You can listen to only what it takes out, to hear when it starts taking music, and the window shows where it's working.
  - Hiss and hum come later, each with its own switch. open-gate's hum notches clean only what the gate hears, not the sound.
  - Start with an ADR: how a click is told from a drum hit, and how much latency the repair needs. open-lofi's record noise, mixed into clean music, is a test with a known answer.
- [ ] A Doppler effect: a sound that passes the listener, for fly-bys in sound design and movement on a hi-hat or a synth.
  - You draw the path in the window. The distance along it sets the pitch, the level, the pan and how dull the sound gets, so they always agree. The pitch change can be turned off, to keep a rhythmic part in tune.
  - A pass starts by hand, on a hit or in time with the song, once or in a loop.
  - open-rotary-speaker already bends the pitch of a turning source. Look there first, and at `crates/reverb-blocks` for the reflections around the path.
- [ ] The rest of the player for sampled-instrument banks, open-soundfont-player. It plays an `.sf2` file from MIDI, with a list of its instruments, reverb and chorus ([ADR 0024](adr/0024-soundfont-player.md)). What's left:
  - A listening check with real banks, large ones included, in a host.
  - Knobs for the whole instrument: attack, decay, sustain, release and brightness. The synth crate keeps these to itself, so it takes a changed copy of it or an engine of our own.
  - The file's own reverb and chorus amounts on two extra outputs, for the effects of your choice.
- [ ] A loop stretcher: you load or record a loop, and it plays in time with the song at any tempo, without changing pitch.
  - You drag markers on the waveform to pin a moment in the sound to a beat. The sound between two markers stretches to fit, so a loose take can be tightened or given another feel.
  - It holds the loop itself. An effect on a track can't do this to the host's own clips, because it gets the sound at the song's speed and can't read ahead. The extension some hosts have for that is for later, if nice-plug can support it.
  - A drum mode cuts at the hits and moves the pieces. A mode for full mixes stretches the whole sound. A mode for single notes can come later. Pitch has a control of its own, apart from the tempo.
  - In the first version you type the loop's tempo or its number of bars. Guessing them comes later, with a way to correct the guess and to halve or double it.
  - It follows the host when it jumps, loops or changes tempo. The loop and its markers are saved in the project.
  - The stretching goes in a shared crate (ADR 0005), so open-looper, which keeps a loop's recorded length when the tempo changes, open-pad-sampler and open-wave-editor can use it too.
  - Look first at open-wave-editor's waveform, markers and hit detection, open-pad-sampler's chopping, open-looper's way of following the song, and `crates/samples`.
  - Start with an ADR: whether to write the full-mix mode ourselves or use a GPL-compatible library, how the markers are saved, and what stretching costs on the audio thread. Its name isn't chosen.
- [ ] A song-chopping sampler, after the loop stretcher, whose stretching it shares: you load a whole song, spread moments of it over 16 pads, and play them in your project's key and tempo.
  - It finds the song's tempo, first beat and key. Each can be corrected, and the tempo halved or doubled, in one click.
  - Pads are filled by hand while the song plays, on every beat or bar, at the hits, or by a button that suggests 16 good spots.
  - Tempo follows the host, and pitch moves apart from it, for the whole song or for one pad. Each pad has its start, end, level, pan, filter, attack, release and reverse, and plays as a one-shot, while held or in a loop.
  - One pad can be played across the keyboard, with one voice or several. Pads can go to separate outputs.
  - It's a plugin of its own: open-pad-sampler holds a kit with a sound on each pad, and this holds one song with 16 places in it.
  - Separating a song into vocals, drums, bass and the rest is a later step. No model has been found whose trained weights clearly have a licence that lets us ship them, and they're large. Letting users add a model file of their own is one way round.
  - `crates/samples` doesn't read MP3, which many songs come as, and open-key-detector listens live, so it has to learn to read a file. Finding the tempo and the beats is new.
  - Look first at open-pad-sampler's pads, chopping and extra outputs, open-wave-editor's waveform and markers, open-key-detector's `chroma.rs` and `key.rs`, and `crates/sample-voice`.
  - Start with an ADR: whether the project saves the whole song, only the parts the pads use or a path, what 16 stretched pads cost on the audio thread, and how the tempo is found. Its name isn't chosen.
- [ ] A guitar synth: you play a synth with an electric guitar, from its normal pickup, on the guitar's own track.
  - Two ways to follow the guitar. One finds the note and plays it on oscillators, one note at a time. The other shapes the guitar's own sound, with octaves, filters and slow swells, so it can take chords.
  - The synth follows your hands: picking strength opens the filter, bends and vibrato carry over, and a note ends when you mute it. A hold keeps a note or a chord sounding while you play over it.
  - A few large knobs for the sound, a blend with the dry guitar, and presets for leads, pads, organs and basses.
  - Finding a low note takes time: about 36 ms from a guitar's low D in open-pitch-to-midi. The guitar's own attack can cover the gap.
  - open-bass-synth follows one note up to 500 Hz, too low for a guitar's upper frets, and its voices are made for a bass. open-pitch-to-midi needs a second plugin for the sound, and a host that takes MIDI from an effect.
  - Look first at open-bass-synth's voices, open-polysynth's oscillators and filter, `crates/pitch-detect`, open-pitch-to-midi's plucks, open-octaver and open-freeze.
  - Start with an ADR: which of the two ways the first version has, how the delay on low notes is hidden, and whether finding the separate notes of a chord is worth trying later. Its name isn't chosen.
- [ ] Six plugins for bass guitar, in this order, each a pull request of its own. The family has the effects a bass goes through. These cover the playing, the instrument itself and the writing of a line. None has a name yet.
  1. A timing trainer: it shows how early or late each note is against the beat, on a bass played live or already recorded.
     - Each pluck is a dot on a grid of beats, a few milliseconds early or late. Beside it are the average, the spread and which beats drift, over the last bars or the whole take.
     - It also shows note lengths, since a line can start in time and still drag. A swing setting moves the grid, so a shuffle isn't marked late.
     - The sound passes untouched. An offset, measured by playing along to the click, takes out the delay of the audio interface.
     - Look first at open-pitch-to-midi's plucks (its `analyzer.rs`) and open-metronome's clock. Test it with notes placed at known times.
  2. A pickup changer: it makes a bass sound as if it had other pickups, in other places, before any amp or pedal.
     - You set where your pickup is and drag a new one along a drawing of the string. A second pickup can be blended in, and tone and volume knobs dull the sound as passive ones do.
     - A pickup's place is a comb filter whose notches depend on the string and not on the fret, so each string needs its own. Start with an ADR: how the string is guessed from the note, or one compromise for all of them.
     - What your own pickup didn't hear can't be brought back, so the boost in its notches has a limit.
     - It's judged against recordings of one bass with two pickups, each recorded alone.
  3. A fretboard display: it shows what you play on the neck of a bass, live, from audio or MIDI.
     - Four, five or six strings, in any tuning, right- or left-handed. A key and a scale, or the notes of a chord, can be lit behind what you play.
     - Audio can't tell which string a note was played on, so it picks the place nearest the last one and shows the others dimmed.
     - Writing the line down as tablature comes later.
     - Look first at `crates/pitch-detect`, open-guitar-tuner's tunings and open-pitch-to-midi's tracker.
  4. A bass line writer: you hold chords, and it plays a bass line under them as MIDI, in time with the song.
     - Styles to start from: roots, root and fifth, octaves, walking, and a line that lands on the kick, from a MIDI kick part. Knobs set how busy it is, how much it leads into the next chord, and how loud its quiet notes are.
     - It stays within a real bass's range. The same seed writes the same line every time.
     - A walking line has to know the next chord to lead into it, and a plugin can't see ahead. Start with an ADR: chords typed into the window, or played one bar early.
     - open-arpeggiator repeats the held notes and open-chord-generator makes chords from a bass note, the other way round. Look at both for reading held keys and following the host.
  5. A note evener: it brings the notes of a line to one level where the bass itself is uneven, such as a dead spot on the neck or a weak low string.
     - It learns how loud each pitch is over a take, and shows one bar per note. Each note then gets its own fixed gain, which you can change by hand and which the project saves.
     - Loud and soft playing stay as they were, since the gain follows the pitch and not the level. That is what a compressor and a level rider can't do.
     - A low B takes about 86 ms to recognise. Start with an ADR: report that as latency, or let the pluck through before the gain changes.
     - The same pitch on two strings gets one gain. Check by ear whether that matters.
  6. A bass guitar played from MIDI, made by modelling the string and not from samples.
     - Fingers, a pick, slap and muted notes, with where the string is plucked and how old it is. Slides, hammer-ons and dead notes can be played from the keyboard. A fretless neck is a switch.
     - It's one note per string, on four or five strings, so it can only play what a bass can.
     - open-bass-synth follows a real bass and open-polysynth is a plain synth, so neither can stand in for one. The pickups come from the pickup changer, through a shared crate (ADR 0005).
     - Start with a prototype, not a plugin: a few bars rendered next to a real bass. It goes ahead only if the owner finds it convincing. Then an ADR: the string model, and which keys play which techniques.
- [ ] Sixteen plugins for jobs that hosts often have an effect for and the family doesn't, found by comparing the two on 30 December 2026. The most useful come first. Each is a pull request of its own, and none has a name yet.
  1. A note tool for MIDI, before a synth: it changes the notes that pass through it, where open-midi-humanizer only loosens them.
     - Transpose, snap to a key and scale, and let through only a range of keys, velocities or channels.
     - A velocity curve you draw, with a lowest and highest velocity. A chance knob drops or varies notes, the same way for the same seed.
     - It clears up doubled notes and notes that never end. A note always ends on the key it started on, even if a setting changes while it's held.
     - Look first at open-chord-generator and open-midi-humanizer for held notes, and at the `scale.rs` of open-auto-pitch, open-formant-shifter and open-step-sequencer, which could become one shared crate.
  2. A drum trigger: it listens to a recorded drum and sends a MIDI note for each hit, to replace or double it with a sampler.
     - A threshold, a frequency range to listen to, a shortest time between hits, and a velocity that follows how hard the drum was played. The window shows each hit it found on the waveform.
     - The drum enhancer above makes its own sound and sends no notes. The two can share the hit detection.
     - Look first at open-pitch-to-midi, for sending notes from sound, and at open-transient-shaper and open-wave-editor for finding hits.
     - Start with an ADR: how much latency it takes to know a hit's level, and which hosts take MIDI from an effect.
  3. A spectral dynamics plugin: a gate, a compressor or an expander working on each narrow band by itself, under a threshold curve you draw over the spectrum.
     - It tames resonances and harshness that move around, where open-dynamic-eq has set bands and open-multiband-compressor has three.
     - It can learn a steady noise and take it out. Decide first whether that belongs here or in the restoration plugin above, so only one of them does it.
     - You can listen to only what it takes out.
     - Start with an ADR: the FFT's size and latency, and how the bands are smoothed so the result doesn't warble.
  4. A MIDI echo: it repeats notes in time with the song, each repeat with its own change of velocity and pitch. The synth plays every repeat afresh, which an audio delay can't do.
     - A number of repeats, a time, a feel (straight, dotted or triplet) and a choice to keep the repeats in a scale. A repeat mode retriggers a held note instead, and a hold keeps notes sounding.
     - Look first at open-midi-humanizer, which already sends notes late, and at open-arpeggiator's clock.
  5. A controller tool for MIDI: knobs that send controllers, pitch bend and program changes to the instrument after it.
     - It can turn one controller into another, through a curve, and move one with an LFO in time with the song or with the level of the sound that comes in.
     - It can send a bank and a program when the project opens.
     - Look first at `crates/lfo`. Start with an ADR: which of these each plugin format and host lets a plugin send. open-tap-tempo-midi-clock's ADR 0001 found a message VST3 can't carry.
  6. A multi-tap delay: up to 16 echoes, each placed by hand on a grid of beats, with its own level, pan, filter and pitch.
     - open-delay repeats one time, or one on each side, so it can't play a rhythm of echoes.
     - The taps are drawn as bars you drag. The whole pattern can feed back.
     - Look first at open-delay's loop and ducking.
  7. A signal inspector: numbers about the sound that no meter here gives in one place.
     - Which bits are in use, so a file that is really 16 bits shows itself; the DC offset; the peak, the average level and the distance between them; and how many samples clipped.
     - A dynamic range figure for the whole song. Start with an ADR: which published method it follows.
     - Loudness stays in open-loudness-meter and true peaks in open-correlation-meter.
  8. A MIDI monitor: a list of every message that passes, with its time, channel and value, and a filter by kind. It changes nothing. It's also how we'd check the MIDI plugins above in a host.
  9. A linked gain: one fader moves the level of several tracks that aren't routed together.
     - One instance leads a group and the others follow, each keeping its own offset. The leader's automation moves them all.
     - The multi-effect above needs linked instances too, and the same check first: whether they can reach each other in hosts that run each plugin in a process of its own. The followers have to give the same result in an offline bounce.
  10. A channel mixer: a grid of inputs and outputs with a gain at each crossing, for tracks with more than two channels.
      - It folds eight channels down to stereo, reorders them, copies one to several places and flips its polarity. It can also switch between inputs, with a short fade.
      - open-utility does this for two channels only. Start with an ADR: the channel layouts each format and host offers.
  11. A surround panner: it places a sound among more than two speakers, by dragging a point around a plan of the room.
      - Common layouts from four speakers to eight, a spread, and a level for the low-frequency channel.
      - It comes after the channel mixer, whose layouts it shares, and needs someone with the speakers to listen to it.
  12. A spectral painter: you draw on a picture with time across and pitch up the side, and it plays as sound. It can also be a filter that lets the sound through only where you drew.
      - The picture plays in time with the song, and can start from an image file.
      - Look first at open-spectrum-analyzer's sonogram. It can share the FFT with the spectral dynamics plugin.
  13. A timecode reader: it shows the time carried by an audio timecode track recorded beside a film or a concert, and by MIDI timecode where the host passes it on.
      - It names the frame rate, and warns where the code drops out or jumps. It can also write a timecode track that follows the song.
  14. An audio sender: it carries a track's sound, and its MIDI, to another instance in another host, on the same computer or the local network.
      - Nothing is sent or received until the user turns it on. The network runs on its own thread, and the audio thread only reads and writes a buffer.
      - Start with an ADR: how two computers' clocks are kept together, what a lost packet sounds like, how much latency that takes, and how strangers on the network are kept out.
  15. A plugin to play with others over the internet, on the audio sender's network code. Delay between cities is too long to play together in time, so each player hears the others a whole number of bars late, in tempo.
      - Start with an ADR: whether to follow an open protocol that has servers already, so there's no server to run ourselves.
  16. A live streamer: it sends the master track to an internet radio server, as a compressed stream.
      - Start with an ADR: the format, a GPL-compatible encoder, and where the server's password is kept, since a project file is often shared.
      - Last because few people need it and streaming programs do it well.
- [ ] Twenty-two more, found the same day by comparing the family with what five other hosts include. They come after the sixteen above, the most useful first. Each is a pull request of its own, and none has a name yet.
  1. A guitar pedalboard with an amp: open-bass-pedalboard for a six-string guitar, with an order you choose.
     - A few amps from clean to heavy, a cabinet, and the pedals a guitar needs: a boost, an overdrive, a distortion, a fuzz, a wah, modulation, delay and reverb.
     - Look first at open-bass-pedalboard, `crates/pedal-blocks`, `crates/nam` and `crates/cabinet`. Start with an ADR: whether it's a second plugin or a guitar voicing of the first, and whether the amps are modelled or captured.
  2. A wavetable synth: oscillators that move through a row of waveforms, for sounds that change shape while a note is held.
     - Two oscillators, a sub, noise, a filter, envelopes and LFOs that can move any setting, and several detuned voices per note.
     - You can load a table of your own from an audio file. Start with an ADR: how aliasing is kept down, and which tables ship with it.
  3. A bass synth played from MIDI, one note at a time, with slides, accents and a small pattern sequencer inside, for squelching lines. open-bass-synth follows a real bass and takes no notes. Look first at its filter and at open-step-sequencer.
  4. A timing tool for MIDI, for what the note tool above doesn't change: when notes start and stop.
     - It can pull late or early playing towards the grid, give every note one length, hold notes until the next one, and strum a chord up or down.
     - A note can only be moved later as it's played, so start with an ADR: report latency to allow earlier notes, or not.
  5. A chord resonator: several tuned resonators that ring with whatever comes in, set to a chord or played from MIDI. open-comb-filter rings at one note. A second mode has the ring of an object, such as a tube, a plate or a drum skin.
  6. A sound splitter: it separates a sound into two or three parts, each with its own level and, where the host allows it, its own output.
     - Parts can be attacks and what follows them, notes and noise, or loud and quiet. open-band-splitter splits only by frequency, and has no outputs of its own.
     - The parts always add up to the input. It can share the FFT with the spectral dynamics plugin and the hit detection with the drum trigger.
  7. A spectral delay: each part of the spectrum has its own delay time and feedback, drawn as a curve. It can also blur a sound into a held cloud. Look first at open-granular-delay and open-freeze.
  8. A granular synth: it plays a cloud of short grains from a sample, across the keyboard, with controls for position, size, density, pitch and spread. open-granular-delay does this to live sound only. Look first at it and at `crates/sample-voice`.
  9. An electric piano, made by modelling and not from samples: the tine, the reed and the struck string of a funk keyboard, with a pickup, a tremolo and a small amp. Velocity changes the tone, not only the level.
  10. A drawbar organ: nine drawbars, percussion, key click, a scanner vibrato and two manuals with pedals. Its speaker is open-rotary-speaker's, through a shared crate (ADR 0005).
  11. A modelled string and percussion instrument: plucked, bowed and struck strings, bars, plates and skins, each with a material, a size and the place where it's hit. It can share the string with the modelled bass guitar above, so decide after that one's prototype.
  12. An additive synth: it builds a sound from many sine waves, and can take a recording apart and play it back as such, so it can be stretched or morphed. Start with an ADR: how many partials a voice can afford on the audio thread.
  13. A mastering assistant: it listens to the whole song, then suggests an EQ curve, a width and a loudness, each of which you can see, change and switch off.
      - The matcher above does this against a reference. Build that first: this one is the same engine with a built-in target. Decide then whether it's a plugin of its own.
  14. A headphone panner: it places a sound around the listener's head, in front, behind, above or far away, for headphones. Start with an ADR: which measured head responses have a licence we can ship. Look first at `crates/convolution`.
  15. A rhythm generator: it sends notes in patterns it works out itself. It spreads a number of hits evenly over a number of steps, or lets each note bounce like a ball. Several rows of different lengths run at once, and the same seed gives the same pattern. open-step-sequencer plays only the steps you draw.
  16. A DJ-style EQ: three bands that can each be turned down to silence, with a button to cut and bring back each one. The bands add up flat when nothing is turned. Look first at `crates/crossover`.
  17. A graphic EQ with 10 or 31 fixed bands, for a quick correction. open-bass-pedalboard has a seven-band one to start from.
  18. A tuner for synths: it retunes MIDI notes to other scales than the usual twelve equal steps, from a list or a tuning file. Start with an ADR: per-note pitch bend, which few synths take, or a shared tuning standard.
  19. A script plugin: a short text script changes the notes that pass through, for jobs no other plugin does. Start with an ADR: a GPL-compatible language that never allocates or stalls on the audio thread, and how a script from a stranger is kept from doing harm.
  20. A control voltage sender: it turns notes, a clock, an LFO or an envelope into a voltage on an audio output, for modular synths. It needs an interface that passes direct current, and a warning before a steady voltage can reach a speaker.
  21. A speaking synth: it speaks or sings the words you type, on the notes you play, in a plain robotic voice. Start with an ADR: how text becomes sounds, and in which languages.
  22. A notepad: text saved in the project, such as lyrics or settings, with a large clock showing the bar and the time. The sound passes untouched.
