---
status: accepted (built)
---

# The built-in rooms are worked out by the plugin, not recorded

The plugin comes with eight responses, in a menu beside **Load IR…**: a wooden room, a live room and an echo chamber, a small hall, a concert hall and a cathedral, and a bright and a dark plate. `src/rooms.rs` works each one out when it's chosen, in 3 to 70 ms on an Apple silicon Mac. They add nothing to the download but their code, and there's no licence to follow but the plugin's own.

- **A room or a hall** is a box with a size, a reverb time at 125 Hz, 1 kHz and 8 kHz, and a brightness. The first echoes come from the mirror images of the source in its walls. Each is spread out a little by every wall it met, and is duller for it. They cross over into noise with the energy those echoes would go on to have, fading at the reverb time of each frequency.
- **A plate** is the same in two dimensions. In thin steel the highs travel faster than the lows, so each echo is a short falling chirp, as in a real one.
- **There's no direct sound in them.** That's the dry sound, from **Mix**. A second one just after it would cancel some frequencies. Time starts when the direct sound would arrive, so the gap before the first echo is the room's own.
- **They're loaded as a file is:** at 48 kHz, in stereo, through the same resampling and controls. Each has an energy of 1, so they're about as loud as each other with **Normalize** off as well.
- **The session saves the room in `ir-path`,** as `built-in:` and its id, such as `built-in:concert-hall`. One thing is loaded at a time, a room or a file, so one saved field says which. A room opens on any computer, which a file doesn't (ADR 0005).

An id, and what it sounds like, is a saved identity from the first release on. To improve a room after that, add another beside it.

## Considered Options

- **Recordings from other people:** real spaces, but each needs a licence that allows shipping in a GPL-3.0-or-later plugin, and a stereo hall of three seconds is about 800 KB even as 24-bit audio. They can be added beside these, once the owner agrees to each licence.
- **Our own recordings:** the best answer in time, but there are none.
- **Generated files in the download:** the same sound for several megabytes, and nothing gained.
- **A parameter for the room:** hosts could automate it, but it would need a rule for which wins, the parameter or a loaded file.
- **A room loaded by default:** a new plugin would then be a reverb at once. But **Mix** starts at 100%, so putting it on a track would leave only the reverb. Nothing is loaded, as before, and the window points to the menu.

## Consequences

- They're models, not real places. The names say what kind of space it is, and never a building or a device.
- `every_room_rings_as_long_as_it_says_at_each_frequency` measures the reverb times, `every_room_is_even_wide_and_as_loud_as_the_others` checks the balance, the width and that no single echo stands out, and `the_saved_paths_never_change` holds the ids. None of them hears whether a room sounds good, so they need the owner's ears before the first release, while they can still change.
- The rooms are resampled at any session rate but 48 kHz, and have nothing above 24 kHz.
