---
status: accepted (built)
---

# The lowest key held is the root

The plugin takes MIDI in and sends a chord out. Which note sets the chord matters most for a bass player, who holds a bass note and wants the chord above it. The root is the lowest key held, across all channels, and every other key held is ignored. The chord's notes are built from that root in the chosen shape, with the inversion and octave applied, and go out on the chosen MIDI channel.

## Considered Options

- **Every key held is a chord:** what most chord plugins do, but a held triad under a bass line becomes a cluster of chords, and the bass player can't say which one is the root.
- **The last key pressed:** the sequencer's transpose works this way. Playing a bass line would retrigger the chord on every note, so a sustained bass note under moving notes would change the chord.
- **The highest key:** a melody key would set the chord, which is the wrong note to build a bass chord on.

## Consequences

- Playing a bass note below a held chord changes the root to that note, and the chord follows.
- Releasing the root moves the root to the next lowest key still held, and the chord follows it. A chord with no keys held releases.
- A bass line in the chord's own range sets the chord, so the plugin should sit on a track whose input is the bass alone or the bass with a chord, in a DAW's routing where the notes aren't mixed with a melody.
- The inversion and octave are parameters, not key choices, so a player sets them once and doesn't have to reach for a key.
