---
status: accepted (built)
---

# The Files view measures exported files on a thread of its own

The meter reads what passes through it, which isn't always what was exported: a master fader after the plugin, normalising or the export's own settings change the file and not the reading. So the window's right-hand panel has a Files view beside the history, which measures WAV, AIFF and FLAC files from start to end without playing them.

- **The same `Meter` as the audio**, in `src/files.rs`, so a file and a pass over the same audio read the same. Files are measured as they are, without the output gain.
- **One worker thread**, which ends when nothing waits. It shares a list with the editor behind a mutex that the audio thread never touches. Closing the window doesn't stop it. Removing the plugin does, and waits for it, since the host may then unload the code it runs.
- **Read in pieces**, with `stream_file` in `crates/samples`. `Sample` in the same crate stops at ten minutes, which would give a long programme a wrong reading without saying so.
- **Refused or flagged, never guessed:** a file with more than two channels is refused (ADR 0003), one with damaged parts says so, and one too short or quiet for the gate has a true peak but no loudness.
- **The list isn't saved** with the project. The files change with each export, so old readings would mislead.

## Considered Options

- **Dropping files on the window:** nice-plug's editors don't receive dropped files, so the files are chosen in a dialog, several at once.
- **Showing a file in the main meters:** it would need the live measurement put aside, and a glance at the window couldn't tell which one it shows.

## Consequences

- A mono file reads 3 LU lower than the same file played on a stereo master, as BS.1770 specifies. The list says when a file is mono.
- Changing the target recolours the list without measuring again.
