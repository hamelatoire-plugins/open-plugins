---
status: accepted (built)
---

# The tuner is built in, first in the chain

The tuner is always the first thing the bass reaches, as on a real pedalboard: it's built into the Input column instead of being an effect in a slot. It hears the bass after the Input level and before any pedal, so a drive, an octaver or a synth never confuses it, and it never takes one of the seven slots.

- **In the Input column:** the note and octave, a needle from -50 to +50 cents (green in tune, amber within 15 cents, red past that), a **TUNE** footswitch and **MUTE/THRU**. MUTE silences everything after it while you tune, so delay and reverb tails still ring out; THRU lets the bass through.
- **Same parameters:** it uses the Tuner pedal's `tuner_on` and `tuner_mute`, so a session that had the tuner on or set to THRU keeps that. The pitch detection is unchanged (ADR 0018).
- **No longer a slot effect:** the effect list doesn't offer the Tuner. A board saved with the Tuner pedal in a slot loads with that slot as an **empty slot**: it passes the bass through untouched, shows "Click the name to choose an effect", and its name opens the effect list like any pedal's (`a_board_saved_with_the_tuner_in_a_slot_leaves_that_slot_empty`). Nothing else on that board changes.
- **Off, nothing changes:** with TUNE off the board is still bit-exact; with it on and THRU, the bass passes untouched (`the_tuner_is_built_in_and_needs_no_slot`). Auto gain (ADR 0022) listens before the tuner, so a mute holds its gain instead of boosting.

## The large view

A click on the tuner's screen opens a large one in the pedals' place, to read from a few steps away with a bass on. A click on either, or Escape, closes it. An icon in the screen's corner shows that it opens.

- **Opening it turns the tuner on, and closing it puts it back.** A large tuner that hears nothing is no use. MUTE is on by default, so a tuner left on after closing would leave the board silent with no large view to say why. If the tuner was already on, or TUNE is pressed while the view is open, closing leaves it alone (`opening_turns_the_tuner_on_and_closing_puts_it_back`, `the_tune_switch_has_the_last_word_over_closing`).
- **Whether it's open isn't saved,** and isn't a parameter. It stays open if the plugin's window is closed and opened again, so the tuner it turned on is still turned off when it closes. A session loads with it closed, and with the tuner on if it was saved while tuning, as when TUNE is on.
- **The two views can't disagree:** `src/editor/tuner.rs` takes one `Reading` a frame and draws both from it with `draw_reading` (`both_views_show_the_same_reading`).
- **Keyboard and screen readers (ADR 0068):** both views are buttons that Tab reaches, named with the reading and what they do. The pedals it covers aren't drawn, so Tab doesn't reach them. The large view also says IN TUNE, FLAT or SHARP, so the state isn't colour alone.

## Considered Options

- **Slot 1 locked to the tuner:** keeps the tuner a pedal, but costs a slot on every board and needs special cases in reordering, the effect list and the pages.
- **New boards start with the tuner:** the least change, but it can still be moved or dropped, which isn't "always first".
- **A large view that opens with the tuner off:** a second click before every tuning, for nothing.
- **A large view that leaves the tuner on when it closes:** simpler, but the board stays muted.
- **Saving that the large view is open:** a session would open on the tuner instead of the board.

## Consequences

- `Pedal::Tuner` (7) stays in the list of kinds, so its number stays taken and old boards load; in a slot it's an empty slot. The board's effects for slots are eighteen, plus Split and Merge; the tuner is the nineteenth effect.
- The header's lights and its count of pedals on leave an empty slot out.
