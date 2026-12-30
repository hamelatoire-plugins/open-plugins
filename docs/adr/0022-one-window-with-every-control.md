---
status: accepted
---

# One window with every control

A plugin shows all its controls in one window, without a choice between a simple and an advanced view. Eighteen plugins had both. Their own ADRs on the views are superseded by this one as each plugin changes.

Most of the simple views left out only two to four settings, so they hid little and cost a lot. A preset that used a hidden setting needed a warning line to say so, two buttons took the header's best place, and every new control had to be given to one view or the other.

A plugin keeps both views only where one window would be crowded. Its own ADR then says why. Open Pad Sampler does ([its ADR 0019](../../plugins/open-pad-sampler/docs/adr/0019-simple-and-advanced-views.md)).

In the one window:

- What you reach for first comes first, and related controls sit together: the Hz and SYNC switch beside the rate it changes, a mode's switch beside the knob it turns on.
- A control that does nothing with the current settings is dimmed, not hidden.
- The window's size and smallest size don't change.

Only what's drawn changes. Parameters, their IDs and the sound stay the same (ADR 0010).

## Done

Open Auto Pitch, Open Chorus, Open Delay, Open Flanger, Open Parametric EQ, Open Phaser, Open Reverb, Open Ring Modulator, Open Saturator, Open Tremolo and Open Vibrato.

Open Compressor, Open Multiband Compressor, Open Channel Strip and Open Gate too. None of them is crowded at its smallest size, once the row for what you reach for is apart from a slimmer one for the detector and the sidechain, or a band's or a section's controls stay together. Open Channel Strip has the most, 44 controls in seven sections. Its simple view hid the whole gate, with its switch.

In Open Parametric EQ, a cut has a slope and no gain, and the bell and shelves have a gain and no slope, so the two share a row under each band.

Open Delay and Open Reverb have 15 and 16 controls, tight in one row. The main ones have the row, and the less used ones a slim one under it, with their names beside the knobs.

Open De-Esser, the last, has 13 controls. At its smallest size they fit in three sections, detection, reduction and timing, with each section's switches on its title line. That took the header's second row away, so the graphs under them lose little height.

## Considered Options

- **Keep both views everywhere:** nothing to do, but the simple view keeps hiding settings that shape the sound.
- **Open in the advanced view by default:** the buttons and the second layout would stay, for a view few would pick.
- **Keep the setting in the session and ignore it:** older versions would then reopen in the view that was saved, which isn't worth a field that does nothing.

## Consequences

- Sessions saved with the persist key `advanced_view` still open: a key a plugin doesn't know is skipped. `a_session_saved_with_the_old_view_setting_still_opens` holds this. The key is never used for anything else.
- A session saved by the new version opens in the simple view in an older version.
- The pictures in a plugin's `README.md` and on its site are retaken with the change, not with the next release as ADR 0018 has it. Until that release they show a newer window than the download has, and the `README.md` says so.
