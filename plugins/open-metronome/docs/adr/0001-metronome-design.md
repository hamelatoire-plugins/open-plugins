---
status: accepted (built)
---

# A click that follows the host, kept small

An audio effect that adds a click to the track it's on. It follows the host's tempo, time signature and song position, and has a clock of its own for when the host is stopped or should be ignored.

- **Follow** picks the clock: **Host** (silent while the host is stopped), **Host, then own** (its own tempo while the host is stopped), or **Own** (always its own tempo). Host is the default, so a new instance makes no sound until the host plays.
- **A beat is the time signature's lower number:** 6/8 has six beats. Accents make it feel like two.
- **Clicks per beat,** 1 to 4. The clicks between the beats have a level of their own, under Level.
- **Each of the first 16 beats of the bar has its own setting:** accent, normal, quiet or off. They are parameters, so a host saves and automates them. In a longer bar, the rest are normal. The first beat is an accent by default and the others are normal.
- **Off silences the beat's own click only.** Its subdivisions still play, which leaves the offbeats to practise against.
- **Output** is the input with the click on top, or the click only. The input is never panned or turned down, and between clicks it passes bit for bit.
- **Pan is a balance:** the centre plays at full level on both sides, and panning turns the other side down.
- **The Click switch** stops the clicks and leaves the input as Output says.
- **It never delays the input,** so it reports no latency.
- **`process` returns `KeepAlive`:** it makes sound from a silent input, and a host may otherwise stop calling it.

## Considered Options

- **A count-in:** left out. While it follows the host it can't click before the host starts, and hosts have a count-in of their own. If the host plays a pre-roll, the clicks follow that, and the song still starts on beat one (`a_count_in_before_the_song_ends_on_beat_one`).
- **An instrument with no input:** it would need a track of its own. An effect with **Click only** does the same job.
- **Tapping the tempo:** left to Open Tap Tempo MIDI Clock, which has the code for it. If this plugin gets a tap button, that code moves to a shared crate (the root's ADR 0005).
- **`crates/lfo` for the transport:** it keeps a phase, and has no bar, loop or list of events. A click needs the sample each beat falls on, so `src/clock.rs` is its own code.
- **A saved pattern in place of 16 beat parameters:** a shorter parameter list, but a host couldn't automate it or show it without the window.

## Consequences

- With the host stopped and Follow on Host, the plugin is silent. The window still shows the host's tempo and time signature, if the host sends them.
- **Not built yet:** user and factory presets, and the update notice, which reads a release home this plugin doesn't have (the root's ADR 0017). The notice is due before the first release, along with a `packaging.toml`, a website and the release home (`docs/new-plugin.md` at the root).
