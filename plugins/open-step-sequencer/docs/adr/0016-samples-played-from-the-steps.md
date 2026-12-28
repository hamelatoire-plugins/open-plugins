---
status: proposed
---

# Samples played from the steps

Open Step Sequencer can hold up to 8 samples and play them from its steps, so a pattern makes sound without a synth after it. The MIDI it sends doesn't change, and a session with no samples stays silent, as today.

- **The samples belong to the plugin. Each step chooses one,** with a new Sample lane beside Pitch and Velocity.
- **The MIDI output always keeps playing,** note for note what it is now.
- **The Audio Unit stays a MIDI effect, without samples.** Logic can get them from a second, instrument Audio Unit, if a trial shows it works.
- **The original files are embedded in the session,** up to 32 MB of them. Loading and playback become crates shared with Open Pad Sampler.
- **Nothing saved changes.** Samples get a saved field of their own, the new lane goes after the seven there are, and there is no new host parameter.

Accepting this amends [ADR 0006](0006-a-midi-effect-with-a-silent-output.md): the plugin is still a MIDI effect in every format, but its stereo output is no longer always silent, and "a built-in sound" is no longer turned down. Until then ADR 0006 stands. Nothing here is built.

## Words used here

- **Step:** one position in a pattern. Each step has a value in each **lane**: on or off, pitch, velocity, gate (note length), chance, ratchet (repeats) and tie (hold into the next step). There are 8 patterns.
- **Root:** the note a step with a pitch of 0 plays, C4 unless changed.
- **Slot:** one of the 8 places a sample can be loaded.
- **Persist key:** the name a block of settings is saved under in the host's session. The patterns are saved under `patterns`.

## What a sample belongs to

**The plugin has 8 slots, and a Sample lane picks the slot each step plays.** The lane defaults to slot 1, so loading one sample makes every step of every pattern play it at once. The lane has its own length, like the others.

- **The sample follows the pitch.** Each slot has a key, the note at which it plays as recorded. Loading a sample sets the key to the current Root, so a step with a pitch of 0 plays the file as it is. A **Follow pitch** switch per slot turns this off, for drums.
- **Velocity sets the level.** Chance, ratchets, swing and direction work as they do for MIDI, because the sample is started by the same note event.
- **One shot or Gate, per slot.** One shot, the default, plays the sample to its end. Gate stops it at the note's end, so the gate and tie lanes shape it. A tie into the same note carries the sample on; the next step's choice of slot is ignored, since no new note starts.
- **A new hit fades out the last one from the same slot.** Different slots ring over each other.
- **Stopping silences the samples,** with a 4 ms fade, and so do bypass and a reset. A loop, a jump or a change of pattern releases Gate samples and lets One shot ones ring, so a cymbal isn't cut at every loop. [ADR 0005](0005-every-note-is-tracked-until-its-note-off.md) holds for the MIDI as before.
- **Only steps play samples.** A key passed through by MIDI thru doesn't. A button in the window previews a slot.

The sequencer still plays one line: a step starts one note, so a kick and a hi-hat can't start on the same step. A drum kit takes two instances, or Open Pad Sampler after this plugin.

### Considered Options

- **One sample for the whole plugin:** simplest, and the first version to build. But a pattern couldn't alternate a kick and a snare, and nothing is saved by stopping there: the slots cost one more lane.
- **One sample per pattern:** 8 patterns could sound different, but a step still couldn't choose, and using one sample throughout would mean loading it 8 times. The Sample lane gives each pattern its own sample already.
- **A sample loaded on each step:** 512 places to load a file, and no way to change a kick everywhere at once.
- **A sample for each note, as a drum map:** this is Open Pad Sampler. The Pitch lane would stop being a melody, and Scale and Root would pick drums.
- **A separate row of steps for each sample, as in a drum machine:** the only choice that starts two sounds on one step. It would replace the pattern format, the engine and the window, so it is closer to a new plugin.

## The MIDI output

**It keeps playing alongside the samples, with no switch.** Existing sessions depend on it, and the sample can be layered with a synth. Whoever wants only the samples routes the MIDI nowhere.

One case needs trying in hosts: placed before a synth on the same track, as the `README.md` suggests for Bitwig and Reaper, the samples' audio reaches the synth's input. Whether it is heard depends on the host and the synth.

### Considered Options

- **MIDI stops when a sample is loaded:** loading a file would silence a synth on another track, with nothing to say why.
- **A MIDI out switch:** it would be a new host parameter, which is permanent. It can be added later if someone needs it.

## The Audio Unit

**The Audio Unit there is now stays exactly as it is, and samples aren't promised in it.** Its type is `aumi`, a MIDI processor ([ADR 0013](0013-audio-unit-through-clap-wrapper.md)), and hosts save that type to find the plugin again.

- Apple's SDK says of this type: "They do not produce audio" (`AUComponent.h`, at [`kAudioUnitType_MIDIProcessor`](https://developer.apple.com/documentation/audiotoolbox/kaudiounittype_midiprocessor)).
- Logic connects MIDI plug-ins ["in series before the audio path"](https://support.apple.com/guide/logicpro/use-midi-plug-ins-lgcef1c11e8f/mac) of the channel strip, and lists only MIDI as their output.
- The Audio Unit does present the CLAP's stereo output, because [clap-wrapper](https://github.com/free-audio/clap-wrapper/blob/v0.18.0/src/wrapasauv2.cpp) (`setupAudioBusses`) copies the CLAP's ports whatever the type. Even if some host played it, that wouldn't be something to rely on.

The plugin can't tell that it is running as an Audio Unit, since nice-plug reports it as a CLAP. So on macOS the sample panel always says that samples don't sound in Logic's MIDI FX slot.

**Logic users have an answer today:** this plugin in the MIDI FX slot, and Open Pad Sampler, an instrument Audio Unit, in the instrument slot below it.

**A second Audio Unit is a later step, after a trial.** It would be an instrument (`aumu`), which Apple describes as a [software instrument such as a sampler](https://developer.apple.com/documentation/audiotoolbox/kaudiounittype_musicdevice). Its MIDI could still reach other tracks: Logic can take the ["Instrument Output"](https://support.apple.com/guide/logicpro/route-midi-internally-software-instrument-lgcp1efa7c4d/mac) of an instrument that sends MIDI. There are two ways to build it, and neither has been tried:

- **One component with two entries.** clap-wrapper v0.18.0 can list [a second identity](https://github.com/free-audio/clap-wrapper/blob/v0.18.0/include/clapwrapper/auv2.h) for the same plugin. It is meant for an identity a plugin used to have, and the CLAP has to declare it, which nice-plug can't do yet. This is the one to try first.
- **A second component,** with a CLAP ID of its own. clap-wrapper names its window classes after the CLAP ID, and those names must differ between plugins loaded in one host. CLAP hosts would then list the plugin twice, unless it is built separately.

Either way the new code is a saved identity, permanent from its first release. `scripts/identities.py` and `packaging/identities.json` hold one Audio Unit v2 code per plugin and would need to hold two.

### Considered Options

- **Change the type to `aumu`:** existing Logic projects would lose the plugin.
- **Play samples through the `aumi` output anyway:** against Apple's description of the type, so it could work in one host and version and not in the next.
- **Build the second Audio Unit first:** it adds a permanent identity before the feature has proved itself elsewhere.

## Saving and size

**Each sample's original file is embedded in the session,** as Open Pad Sampler does ([its ADR 0004](../../../open-pad-sampler/docs/adr/0004-samples-are-embedded-in-the-project.md)). WAV, AIFF and FLAC load. The path is saved only to show it.

The file is stored as base64 text, which adds a third:

| Loaded | Files | In the session |
|---|---|---|
| One 1-second hit, 16-bit, 44.1 kHz, stereo | 0.18 MB | 0.24 MB |
| 8 of those | 1.4 MB | 1.9 MB |
| One 8-second loop, 24-bit, 48 kHz, stereo | 2.3 MB | 3.1 MB |
| The limit proposed here | 32 MB | 43 MB |
| One 10-minute file, 24-bit, 48 kHz, stereo | 173 MB | 230 MB |

**The limit is 32 MB of files per instance,** about 3 minutes of 16-bit, 44.1 kHz stereo. A file that would pass it is refused, with a message. The limit applies when a sample is loaded, never when a session is opened. It is needed for three reasons:

- nice-plug refuses to load a CLAP state over 256 MiB (`MAX_STATE_BYTES` in its CLAP wrapper), but saves one without a warning. The session would come back without its settings. The Audio Unit wraps the CLAP, so it has the same limit.
- The files are encoded again each time the host asks for the state, which can be often.
- Each instance has a copy of its own, and one line of notes per instance means people use several.

Decoded audio takes more memory than the files: twice the size of a 16-bit stereo file, and four times that of a mono one. A FLAC file grows further, so Open Pad Sampler's limit of 10 minutes per file applies too.

### Considered Options

- **Save only the path:** tiny sessions, but the sound is lost when a project moves to another computer or a folder is tidied.
- **Save decoded audio:** larger than the file, for nothing.
- **No limit of our own:** a session could be saved that never opens again.

## Code shared with Open Pad Sampler

**Loading and playback become shared crates (root [ADR 0005](../../../../docs/adr/0005-shared-crates-instead-of-copied-files.md)), in two steps.** Copying them is what that ADR exists to stop.

1. **`crates/samples`:** decoding a file (`sample.rs`), and handing samples to the audio thread without locking or freeing memory there: the table, its generation counter and the retired list, now in `kit.rs`.
2. **`crates/sample-voice`:** one playing sample (`voice.rs`): pitch, envelope, filter and the short fades. It takes `PadValues` today, whose field names are saved in kits, and would take a plain settings struct instead.

These stay in each plugin: what is saved and its field names, since a shared crate holds no saved identity; which voice plays a note; pads, choke groups and slicing; and the file dialogs. The sequencer needs only a small voice list, 16 voices with one per slot sounding and the rest fading.

As in Open Pad Sampler, samples load from a file dialog, since the window toolkit doesn't pass on dropped files ([its ADR 0014](../../../open-pad-sampler/docs/adr/0014-file-dialogs-instead-of-drag-and-drop.md)). The sequencer gains `symphonia`, `base64` and `rfd`, which other plugins here already use.

### Considered Options

- **Share loading only, and write a simpler voice here:** less risk to Open Pad Sampler, but a second pitch and fade code to keep right. This is the fallback if step 2 can't be made bit-exact.
- **Share the whole engine:** it is built around 64 pads, choke groups and nine outputs, none of which exist here.

## How everything saved keeps working

- **Plugin IDs:** `CLAP_ID`, `VST3_CLASS_ID` and the Audio Unit's codes don't change (root [ADR 0010](../../../../docs/adr/0010-saved-identities-and-the-registry.md)).
- **Parameters:** none is added, removed or changed. A slot's level is saved with the slot, and the host's own fader does the rest. This also leaves the Audio Unit's parameter order alone, which Logic [depends on](https://github.com/free-audio/clap-wrapper/blob/v0.18.0/include/clapwrapper/auv2.h).
- **The `patterns` format:** Sample becomes the eighth and last lane. `PatternBank::restore` matches lanes in order and gives a missing one its default, so an old session loads with slot 1 on every step, and no sample in it. An older version of the plugin ignores the eighth lane.
- **Samples:** a new persist key, `samples`, with a version number and a list of slots. Each slot has a name, path, file, key, level, play mode and Follow pitch. Every field has a default, and the list can grow. An older version ignores the key, and drops the samples if it saves the session again.
- **Old sessions opened over a loaded sample:** nice-plug restores only the keys a saved state has, so an old session or preset loaded into an instance with a sample would keep that sample. `Plugin::filter_state` runs before a state loads, and adds an empty `samples` when the key is missing.
- **Audio layouts:** both stay, in the same order: a stereo output, then no audio at all. In the second there is nowhere to play samples, and the window says so.
- **How hosts list it:** still a `note-effect` in CLAP, which [CLAP defines](https://github.com/free-audio/clap/blob/main/include/clap/plugin-features.h) as covering a sequencer, and an `Instrument` in VST3. The CLAP `instrument` feature is added only if a host turns out to discard a note effect's audio.
- **Silence:** with no sample loaded, the output is still filled with zeros. While a sample rings, `process` returns `KeepAlive`, so the host doesn't suspend the plugin in the middle of it.

## Order of work

Each step is one pull request, and each passes the plugin's tests, including the conformance test. Nothing from steps 3 and 4 is released before step 5, because a release makes the saved format permanent.

1. **`crates/samples`, used by Open Pad Sampler.** Tested by the pad sampler's own tests, a `*_never_allocates` test in the crate, and a kit saved before the change that loads the same after it.
2. **`crates/sample-voice`, used by Open Pad Sampler.** Tested by rendering the same notes before and after and comparing every sample, at several pitches, filters and sample rates. Then a listening check with real drum hits and loops.
3. **The saved format in the sequencer:** the `samples` key, the 32 MB limit and `filter_state`, with no sound yet. Tested with a session saved by v0.3.0, which must restore the same patterns and parameters, and be able to replace one that has samples.
4. **Steps play slot 1.** Tested for: each hit on the exact sample at several tempos, rates and block sizes; the right pitch, in cents; the same MIDI with and without a sample; silence after a stop; no click on a stop or a repeat; no allocation; and output independent of the block size. The last two need tests here, since the conformance test loads no files.
5. **The sample panel for one slot:** load, remove, preview, level, key, mode and Follow pitch, and the note about Logic. The `README.md` stops saying the plugin makes no sound. Tested with the window test at its smallest size, screenshots, and by hand in Reaper, Bitwig, Ableton Live and Logic: the samples are heard, the MIDI still reaches a synth, a saved project reopens, and the Audio Unit behaves as before. **The first version that can be released.**
6. **The Sample lane and all 8 slots.** Tested with a session saved after step 5, with a seven-lane v0.3.0 session, and by checking that Randomize picks only loaded slots.
7. **The second Audio Unit, if wanted.** First a trial that isn't merged: does Logic list both, does each pass `auval`, do old projects still open the MIDI effect, and does the instrument's MIDI reach another track? Then the build with its new identity.

The last pull request deletes the roadmap item and marks this ADR `accepted (built)`.

## Questions for the owner

1. **One line of notes that picks a sample per step, or a drum machine with a row per sample?** Recommended: one line. It fits the plugin and keeps the pattern format. Choose rows if starting several drums on one step is the point, which needs a design of its own.
2. **Should samples work in Logic through a second Audio Unit?** Recommended: yes, but after the first release and a trial. Until then, Open Pad Sampler does it in Logic.
3. **Is 32 MB of files per instance enough?** Recommended: yes. It can be raised later, but not lowered without refusing files that used to load.
4. **Should a sample play to its end by default, or stop with the step's gate?** Recommended: to its end. The default gate is half a step, about 60 ms at 120 bpm, which would chop most samples.
5. **Should a sound come with the plugin, so the first pattern is heard at once?** Recommended: no. It would make every new instance sound, over the synth it was added to drive.

## Consequences

- A pattern can be heard with one plugin, in VST3, CLAP and the standalone app.
- Sessions grow with their samples, where today they hold about 10 KB.
- A change to the shared crates is tested in both plugins, and one that alters the sound needs a listening check in both.
- Loading a sample may not mark the session as changed in every host, as with pattern edits today ([ADR 0004](0004-patterns-in-atomics-saved-with-the-session.md)), so a host might close without offering to save it.
- An Audio Unit user sees controls for something they can't hear, until step 7 or for good.
