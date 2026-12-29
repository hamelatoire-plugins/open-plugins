---
status: accepted (built)
---

# Rows of steps that play samples

Open Step Sequencer gets up to 16 rows of steps, each playing a sample of its own, as in a drum machine. A kick, a snare and a hi-hat can start on the same step. The line of notes it plays today stays, unchanged, beside them.

- **A sample belongs to a row.** The rows are the same in all 8 patterns; the steps in them differ from pattern to pattern.
- **The note line keeps sending the MIDI it sends today.** Rows send MIDI notes too, so they can also play another drum plugin.
- **The Audio Unit stays a MIDI effect, without samples.** In Logic, the rows play Open Pad Sampler.
- **The original files are embedded in the session,** up to 32 MB of them. Loading and playback become crates shared with Open Pad Sampler.
- **Nothing saved changes.** The rows have a saved field of their own. The `patterns` format isn't touched, and there is no new host parameter.

![A mock-up of the window: seven coloured rows named Kick to Shaker, each with mute, solo and length on the left and 16 steps on the right](0016-mockup.svg)

*A mock-up, not a screenshot. The `README.md` shows the window as it was built.*

Steps 1 to 6 of the [order of work](#order-of-work) are built. The checks by hand in step 6 come before the first release. This amended [ADR 0006](0006-a-midi-effect-with-a-silent-output.md): the plugin is still a MIDI effect in every format, but its stereo output is no longer always silent.

## Words used here

- **Note line:** what the plugin plays today, one note at a time. It has seven **lanes**: on or off, pitch, velocity, gate (note length), chance, ratchet (repeats) and tie.
- **Row:** a line of steps for one sample. New in this ADR.
- **Pattern:** one of 8 sets of steps. The Pattern parameter chooses which plays, for the note line and the rows alike.
- **Persist key:** the name a block of settings is saved under in the host's session. The patterns are saved under `patterns`.

## What a sample belongs to

**A row.** The owner chose this over one line in which each step picks its sample.

- **A row has** a name, a sample, a colour, a level, mute, solo, a choke group and a MIDI note. These are the same in every pattern, so changing the kick changes it everywhere.
- **In each pattern a row has** its own length, from 1 to 64 steps, and five values per step: on or off, velocity, pitch (±24 semitones from the recorded pitch), chance and ratchet. The window shows one of the five at a time.
- **Rate, swing, direction and seed are shared** with the note line, so everything stays on one grid. A row's chance is worked out from the seed, the step and the row, so rows don't all skip together, and it plays the same way every time ([ADR 0007](0007-chance-from-a-seeded-hash.md)).
- **A sample plays to its end,** whatever the step's length. A new hit in the same row fades out the last one, and so does a hit in a row of the same choke group, so a closed hi-hat cuts an open one.
- **Stopping silences the samples** with a 4 ms fade, and so do bypass and a reset. After a loop, a jump or a change of pattern, what is sounding rings on, so a cymbal isn't cut at every loop.
- **A row that is no longer heard fades out too,** in the same 4 ms: a mute, another row's solo, or its removal. A change of level glides over 20 ms.
- **When two rows of a choke group hit on one sample,** the lower one in the list is heard, as in Open Pad Sampler. A row with no sample still chokes its group.
- **Loudness is Open Pad Sampler's:** half the velocity is about -12 dB, and the lowest level, -60 dB, is silence.
- **The keyboard doesn't move the rows.** MIDI transpose, Root and Scale are for the note line.

**The note line stays, and plays along with the rows.** A pattern can use either or both, so one plugin can play a beat and a bass line. The window switches between them, and the switch changes only what is shown.

### Considered Options

- **One line, each step picking one of 8 samples:** less work, and it fits the seven lanes. But a kick and a hi-hat could never start together.
- **One sample for the whole plugin, or one per pattern:** simpler still, with the same limit.
- **Replace the note line with rows:** one thing to learn, but every session that uses the plugin today would lose its part.
- **A new plugin for the rows:** this one would stay a pure MIDI effect. But the timing, swing, chance, ratchets, pattern slots and most of the window would be written twice, and a beat and a bass line would no longer share a pattern.
- **Send notes to Open Pad Sampler only, with no sound here:** no samples to load or save, but it still takes two plugins to hear a beat, which is what the roadmap item is meant to end.

## The window

- **It follows the mock-up.** **Note line** and **Sample rows** switch what is shown. The Root and Scale line is hidden with the rows, since it doesn't change them.
- **The selected row opens up** while it shows velocity, pitch, chance or ratchet, because its values can't be drawn with any precision at a row's height. A click on another row's steps then only opens that one, so it can't change a value by accident. Steps are turned on and off in every row at once.
- **Play lets you hear a row's sample once,** while the song is stopped or the row is muted too, and without MIDI. It is the row's own voice, so a hit of the row cuts it, and it uses a new step's velocity. Bypass ends it. A host that stops calling the plugin while stopped plays nothing.
- **A problem stays with its row.** A file that is missing, unreadable or too big, or one the session holds damaged, is named in red on the row with the reason, until another loads. A row that had a sample keeps it. A sample whose original file has moved is no problem, since the session holds it.
- **Removing a row asks first,** because nothing brings its steps back.
- **Seven rows fit** in the smallest window, and more scroll.

## The MIDI output

**The note line's MIDI is exactly what it is now. A row also sends its MIDI note at each hit,** on channel 10, the usual drum channel. The rows start at note 36 and go up by one, which are the notes of Open Pad Sampler's first 16 pads.

- One switch turns the rows' MIDI off. It is on at first, and saved with the rows.
- No existing session changes, since none has rows.
- Each row's note is tracked until its note-off, as [ADR 0005](0005-every-note-is-tracked-until-its-note-off.md) asks. Mute and solo apply to the MIDI too, and a row that has both is muted.
- A row has no gate, so each note lasts half the time to the row's next repeat or step, as the note line's do at their default gate. The velocity is the step's; the row's level, the step's pitch and the choke groups are for the samples only.
- Two rows can have the same note. When both hit on one sample, it is sent once, at the louder velocity.
- If the note line is set to channel 10 too, and plays a row's note while it sounds, both are sent as they are, since the note line's MIDI never changes. Each still gets its note-off, but the first one may end both.

Two things need trying in hosts. A synth that listens to every channel would play the rows' notes as pitches when both are in use, which the switch is for. And placed before a synth on the same track, as the `README.md` suggests for Bitwig and Reaper, the samples' audio reaches the synth's input, and may or may not be heard.

### Considered Options

- **Rows send no MIDI:** nothing to explain, but the rows would do nothing in Logic.
- **A MIDI on or off parameter for the host:** a new parameter is permanent, and this isn't something to automate.

## The Audio Unit

**The Audio Unit there is now stays exactly as it is, and samples aren't promised in it.** Its type is `aumi`, a MIDI processor ([ADR 0013](0013-audio-unit-through-clap-wrapper.md)), and hosts save that type to find the plugin again.

- Apple's SDK says of this type: "They do not produce audio" (`AUComponent.h`, at [`kAudioUnitType_MIDIProcessor`](https://developer.apple.com/documentation/audiotoolbox/kaudiounittype_midiprocessor)).
- Logic connects MIDI plug-ins ["in series before the audio path"](https://support.apple.com/guide/logicpro/use-midi-plug-ins-lgcef1c11e8f/mac) of the channel strip, and lists only MIDI as their output.
- The Audio Unit does present the CLAP's stereo output, because [clap-wrapper](https://github.com/free-audio/clap-wrapper/blob/v0.18.0/src/wrapasauv2.cpp) (`setupAudioBusses`) copies the CLAP's ports whatever the type. Even if some host played it, that wouldn't be something to rely on.

**In Logic the rows still work, through Open Pad Sampler:** this plugin in the MIDI FX slot, and the sampler, an instrument Audio Unit, in the instrument slot below it. The notes already match. The samples are then loaded in the sampler.

The plugin can't tell that it is running as an Audio Unit, since nice-plug reports it as a CLAP. So on macOS the rows view always says that samples don't sound in Logic's MIDI FX slot, and names this way round it.

**A second Audio Unit is left for later.** It would be an instrument (`aumu`), and Logic could still route its MIDI to other tracks, as an ["Instrument Output"](https://support.apple.com/guide/logicpro/route-midi-internally-software-instrument-lgcp1efa7c4d/mac). There are two ways to build it, and neither has been tried:

- **One component with two entries.** clap-wrapper v0.18.0 can list [a second identity](https://github.com/free-audio/clap-wrapper/blob/v0.18.0/include/clapwrapper/auv2.h) for the same plugin. It is meant for an identity a plugin used to have, and the CLAP has to declare it, which nice-plug can't do yet.
- **A second component,** with a CLAP ID of its own, because clap-wrapper names its window classes after the CLAP ID and they must differ between plugins loaded in one host.

Either way the new code is a saved identity, permanent from its first release, and `scripts/identities.py` would need to hold two for one plugin.

### Considered Options

- **Change the type to `aumu`:** existing Logic projects would lose the plugin.
- **Play samples through the `aumi` output anyway:** against Apple's description of the type, so it could work in one host and version and not in the next.

## Saving and size

**Each sample's original file is embedded in the session,** as Open Pad Sampler does ([its ADR 0004](../../../open-pad-sampler/docs/adr/0004-samples-are-embedded-in-the-project.md)). WAV, AIFF and FLAC load. The path is saved only to show it. A file used by two rows is saved once.

The file is stored as base64 text, which adds a third:

| Loaded | Files | In the session |
|---|---|---|
| One 1-second hit, 16-bit, 44.1 kHz, stereo | 0.18 MB | 0.24 MB |
| 16 of those, a full kit | 2.8 MB | 3.8 MB |
| One 8-second loop, 24-bit, 48 kHz, stereo | 2.3 MB | 3.1 MB |
| The limit | 32 MB | 43 MB |
| One 10-minute file, 24-bit, 48 kHz, stereo | 173 MB | 230 MB |

**The limit is 32 MB of files per instance,** about 3 minutes of 16-bit, 44.1 kHz stereo. A file that would pass it is refused, with a message. A MB is a million bytes here, and a file counts once however many rows use it. Files are the same if their path and contents are. The limit applies when a sample is loaded, never when a session is opened. It is needed for two reasons:

- nice-plug refuses to load a CLAP state over 256 MiB (`MAX_STATE_BYTES` in its CLAP wrapper), but saves one without a warning. The session would come back without its settings. The Audio Unit wraps the CLAP, so it has the same limit.
- The files are encoded again each time the host asks for the state, which can be often.

Decoded audio takes more memory than the files: twice the size of a 16-bit stereo file, and four times that of a mono one. A FLAC file grows further, so Open Pad Sampler's limit of 10 minutes per file applies too.

### Considered Options

- **Save only the path:** tiny sessions, but the sound is lost when a project moves to another computer or a folder is tidied.
- **Save decoded audio:** larger than the file, for nothing.
- **No limit of our own:** a session could be saved that never opens again.

## Code shared with Open Pad Sampler

**Loading and playback become shared crates (root [ADR 0005](../../../../docs/adr/0005-shared-crates-instead-of-copied-files.md)), in two steps.** Copying them is what that ADR exists to stop.

1. **`crates/samples` (built):** decoding a file (`Sample`), and handing samples to the audio thread without locking or freeing memory there (`Table`): the slots, a generation counter and the retired list.
2. **`crates/sample-voice` (built):** one playing sample (`Voice`): pitch, envelope, filter and the short fades. It takes a plain struct (`Settings`), not `PadValues`, whose field names are saved in kits.

These stay in each plugin: what is saved and its field names, since a shared crate holds no saved identity; which voice plays a hit; and the file dialogs. The sequencer needs only a small voice list, 32 voices for 16 rows, so that a row can start a hit while its last one fades.

As in Open Pad Sampler, samples load from a file dialog, since the window toolkit doesn't pass on dropped files ([its ADR 0014](../../../open-pad-sampler/docs/adr/0014-file-dialogs-instead-of-drag-and-drop.md)). The sequencer gains `symphonia`, `base64` and `rfd`, which other plugins here already use.

### Considered Options

- **Share loading only, and write a simpler voice here:** less risk to Open Pad Sampler, but a second pitch and fade code to keep right. This is the fallback if step 2 can't be made bit-exact.
- **Share the whole engine:** it is built around 64 pads and nine outputs, neither of which exists here.

## How everything saved keeps working

- **Plugin IDs:** `CLAP_ID`, `VST3_CLASS_ID` and the Audio Unit's codes don't change (root [ADR 0010](../../../../docs/adr/0010-saved-identities-and-the-registry.md)).
- **Parameters:** none is added, removed or changed. Levels, mutes and solos are saved with the rows, so they can't be automated. This also leaves the Audio Unit's parameter order alone, which Logic [depends on](https://github.com/free-audio/clap-wrapper/blob/v0.18.0/include/clapwrapper/auv2.h).
- **The `patterns` format:** not touched. It goes on holding the note line's seven lanes.
- **Rows:** a new persist key, `rows`, with a version number, the row settings, the samples, and each pattern's steps. Only rows that exist are saved, and every field has a default. Each is saved with its place, from 0 to 15, which it keeps when another row is removed, so its chance and MIDI note don't change. A session made before rows opens with none, and sounds the same.
- **An older version of the plugin** ignores the key. It plays the note line, and drops the rows if it saves the session again.
- **Old sessions opened over loaded samples:** nice-plug restores only the keys a saved state has, so an old session or preset loaded into an instance with rows would keep those rows. `Plugin::filter_state` runs before a state loads, and adds an empty `rows` when the key is missing.
- **Audio layouts:** both stay, in the same order: a stereo output, then no audio at all. In the second the rows only send MIDI, and the window says so.
- **How hosts list it:** still a `note-effect` in CLAP, which [CLAP defines](https://github.com/free-audio/clap/blob/main/include/clap/plugin-features.h) as covering a sequencer, and an `Instrument` in VST3. The CLAP `instrument` feature is added only if a host turns out to discard a note effect's audio.
- **Silence:** with no sample loaded, the output is still filled with zeros. While a sample rings, `process` returns `KeepAlive`, so the host doesn't suspend the plugin in the middle of it.

Like the patterns, the rows' steps are atomics that the window writes and the audio thread reads ([ADR 0004](0004-patterns-in-atomics-saved-with-the-session.md)). There are over 5,000 per pattern, so the audio thread reads only the steps that start in a block, rather than copying the pattern each time.

## Order of work

Each step is one pull request, and each passes the plugin's tests, including the conformance test. Nothing from steps 3 to 5 is released before step 6, because a release makes the saved format permanent.

1. **Done: `crates/samples`, used by Open Pad Sampler.** Tested by the pad sampler's own tests, a `*_never_allocates` test in the crate, and a kit saved before the change that loads the same after it.
2. **Done: `crates/sample-voice`, used by Open Pad Sampler.** Tested by rendering the same notes before and after and comparing every sample, at several pitches, filters and sample rates: all identical. A listening check with real drum hits and loops comes before Open Pad Sampler's next release.
3. **Done: the rows and their saved format** (`src/rows.rs`): the `rows` key, the 32 MB limit and `filter_state`, with nothing playing them yet. Tested with a session saved by v0.3.0, which restores the same patterns and parameters, and replaces one that has rows.
4. **Done: the rows' timing and MIDI** (`src/row_player.rs`), on the same steps as the note line, whose timing code they share. Tested for: the exact sample of each hit at several tempos, rates and block sizes; rows of different lengths; no hanging notes; and the note line's MIDI staying the same with and without rows.
5. **Done: the samples' sound** (`src/row_sampler.rs`), heard on the stereo output. Tested for: 16 rows starting on one sample; the right pitch, in cents; choke; silence after a stop; no click on a stop or a repeat; no allocation; and output independent of the block size. The last two have tests here, since the conformance test loads no files. A listening check with real drum hits comes with step 6, once the window can load them.
6. **Built, to be checked by hand: the window** (`src/editor/rows_view.rs`): the rows, their settings and the tools. Tested by clicking, dragging and tabbing through it at its smallest size, with screenshots. Before a release it is checked with real drum hits, by ear, and by hand in Reaper, Bitwig, Ableton Live and Logic: the samples are heard, the MIDI still reaches a synth, a saved project reopens, and the Audio Unit behaves as before. **The first version that can be released.**
7. **The second Audio Unit, if wanted later.** First a trial that isn't merged: does Logic list both, does each pass `auval`, and do old projects still open the MIDI effect?

The roadmap item is deleted once step 6 is checked.

## Settled with the owner

On 27 December 2026:

- **Each sample has a row of its own,** and the note line stays and plays along.
- **The rows send MIDI from the start,** on channel 10, with a switch to turn it off.
- **Samples in Logic go through Open Pad Sampler for now.** A second Audio Unit can be added at any time, but never taken back.
- **32 MB of files per instance.** It can be raised later, but not lowered without refusing files that used to load.
- **No drum kit comes with the first version.** It would need sounds with a GPL-compatible licence, and make the plugin bigger.

## Consequences

- A beat can be made and heard with one plugin, in VST3, CLAP and the standalone app.
- The plugin overlaps with Open Pad Sampler. That one stays the place for slicing, filters, envelopes, separate outputs and playing pads by hand.
- Sessions grow with their samples, where today they hold about 10 KB.
- A change to the shared crates is tested in both plugins, and one that alters the sound needs a listening check in both.
- Loading a sample may not mark the session as changed in every host, as with pattern edits today, so a host might close without offering to save it.
