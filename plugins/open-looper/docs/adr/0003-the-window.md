---
status: accepted (built)
---

# 0003: The window reads the loop a little at a time, and its buttons let go

The window shows the loop as a waveform with the playing position, and says under each switch what it would do now. It's `src/editor.rs`, and `src/view.rs` is what the audio thread tells it.

## Decision

1. **The audio thread reads the waveform out of the loop, a little with each block,** at most 16 of the loop's samples for each one played. A usual loop is there within a second, and one of a minute within four. Reading a whole loop in one block would take too long, and the window can't read the loop's memory while the engine writes to it.
2. **It's kept in 512 steps, each with two peaks:** with the last overdub and without it. So Undo and Redo change only the colours, at once, and what Undo would take out shows before it's pressed.
3. **Only what changed is read again:** the steps a recording or an overdub has just left, and all of them when an overdub starts (`the_whole_waveform_is_right_whatever_was_done_to_the_loop`).
4. **The buttons for Undo, Redo and Clear let go.** They act when they're turned on (ADR 0002), so a button that stayed on would work every second time. It turns its switch on, and off again once the engine has seen it and at least 0.1 s has passed. A switch that a session or automation left on is turned off first (`undo_works_from_the_keyboard_when_a_session_left_its_switch_on`).
5. **A button that would do nothing now is dimmed, and still works,** as in every window (ADR 0022 at the root).

## Considered Options

- **A copy of the loop for the window:** a third copy, of up to 92 MB, to draw 512 steps.
- **Peaks kept as the loop is written:** Feedback lowers a peak, which can't be told from the old peak and the new sample alone.
- **On and off in one click, without waiting:** the engine reads the switches once a block, so it would never see the switch on.

## Consequences

- While the host's audio is stopped, a press waits, and acts when it starts again.
- Just after a long loop's overdub starts, parts of the waveform can be from before it for a few seconds.
