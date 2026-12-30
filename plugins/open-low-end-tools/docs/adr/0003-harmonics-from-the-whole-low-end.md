---
status: accepted (built)
---

# Harmonics from the whole low end

**A second kind of harmonics, made from everything below a frequency you set, beside the ones of the tracked note. Narrow bands keep the notes of a chord apart, and one wide band plays the start of each note, before the narrow ones have heard it. The low end's limiter doesn't look ahead, so there's still no latency. The tracked harmonics keep their sound and stay the default.**

The tracked harmonics (ADR 0001) lag in fast 16ths, follow only the lowest note of a chord, and miss the start of a kick. The code is `src/whole.rs`, and `src/whole_tests.rs` measures it.

## The path

1. A Linkwitz-Riley split at 40 to 300 Hz, from `crates/crossover`.
2. A limiter on the low band, both channels together.
3. Harmonics 2 to 8 of the middle of the low band, added to both channels.
4. Their low cut, expander, polarity and level.
5. The original low band, at its own level down to nothing, and the untouched high band.
6. The sub and the mono low end, as before, then the final low cut over everything.

## How the harmonics are made

**Each band's phase is multiplied.** A band is kept as an analytic signal, a level and a phase. Harmonic n is a sine of that level at n times the phase. A single tone gets exactly the harmonics asked for, at any level: what isn't a harmonic is 90 dB down at every sample rate, so nothing aliases and nothing is oversampled. A curve that distorts the wave gives other harmonics at every level.

**There are 16 bands, a quarter of an octave apart from 27 Hz.** Two notes in one band make tones that belong to neither, which is the mud. Neighbouring bands are turned to be in phase between their centres, and a band beside a stronger one counts for little.

**One wide band plays the start.** The narrow bands take 40 to 90 ms to hear a note. The sound comes from the wide band for 50 ms after a new note, and whenever the narrow bands hold less than the low end does. A new note is a level over every peak of the last 70 ms. A chord whose notes are 15 Hz apart or more beats faster than that, so its beats aren't taken for notes.

Measured on made-up signals. Mud is the power that belongs to neither note, beside all of the harmonics. The table is from a prototype, with the notes of each chord as equal sines.

| | Mud, E1 and B1 | Mud, A1 and E2 | Half level after E1 starts | Its harmonic over the last note's, 16ths at 120 BPM |
|---|---:|---:|---:|---:|
| The tracked note | -4.7 dB | -5.5 dB | 53 ms | 9.5 dB |
| A levelled curve on the whole band | -2.9 dB | -2.7 dB | at once | 13.3 dB |
| Phase multiplied, one wide band | -2.0 dB | -1.9 dB | 10 ms | 12.4 dB |
| Phase multiplied, third-octave bands | -14.1 dB | -11.5 dB | 64 ms | 6.1 dB |
| **Quarter-octave bands and the wide band** | **-16.8 dB** | **-17.4 dB** | **10 ms** | **10.2 dB** |

In the plugin the last row is -17.0 dB, -17.3 dB, 10 ms and 10.7 dB. On a kick that falls from 150 to 45 Hz, the harmonics are within 3 dB of its level from 30 ms on, where the tracked ones are 19 dB short at 30 ms and 8 dB at 60 ms.

**A major third stays muddy at the bottom.** An E1 with the G sharp over it, 11 Hz apart, sounds as if from one wide band: -0.8 dB. From about C2 up, a third is at -8 dB.

## The controls

- **Tone** sets how fast the harmonics fall, from tight (each 0.35 of the one before) to rich (0.85). Their power together stays the same, and matches the tracked harmonics at the same level.
- **The low cut** on the harmonics is 24 dB an octave. At its lowest, "Off", it stays at 20 Hz.
- **The expander** compares the low end's level with its peak of the last second or so, and lowers the harmonics by up to 2 dB for each dB between them. It has no threshold, so it doesn't depend on how loud the track is. A steady note isn't touched. It hears the low end before the limiter, which would hide the fall.
- **Polarity:** the harmonics land on ones the bass already has, and what they add or cancel depends on the note and the sound. Flipping them took the average distance from the level they should add up to from 5.2 to 4.3 dB on one test sound, and from 4.0 to 6.0 dB on another. No fixed choice suits both, so there's a switch.

## The limiter

It holds a peak for 20 ms, longer than half a cycle of 27 Hz, so a steady note isn't bent: its third harmonic is over 130 dB down. Without look-ahead, the first peak of a loud note is flattened. That splash, above 400 Hz, for a low end 12 dB over the limit:

| | No look-ahead | 1 ms | 5 ms | 10 ms |
|---|---:|---:|---:|---:|
| E1 | -41 dB | -46 dB | -60 dB | -64 dB |
| Kick | -34 dB | -39 dB | -46 dB | -45 dB |
| E1 and B1 | -39 dB | -43 dB | -56 dB | -60 dB |

It lasts one peak. Whether it can be heard is part of the listening check. 5 ms would be cleaner, but the plugin would then delay the track for every tool, or change its latency with a switch.

## The final low cut

It's 12 dB an octave. At 30 and 40 Hz, a 24 dB one turned the phase so far that the peaks of a test mix rose by 1 to 2.5 dB, though it held less. The gentle one costs at most 0.5 dB. It's last, so it takes the sub's weight too.

With the Full Mix preset, the test mix peaks 2.4 dB lower and is 1.3 dB louder above 150 Hz, which stands for a small speaker. Most of the headroom comes from the limiter and the low end's level.

## Considered Options

- **A control that scatters the harmonics' phases: tried, and left out.** The bands already turn each note's phase by a different amount. With a scatter on top, the harmonics strayed from the level they should add up to by 5.4 to 6.8 dB on average, against 4.0 to 6.0 without. Another set of angles did slightly better on average, by 0.2 to 1.4 dB, but not for every note, and it raised the harmonics' peaks by 1.2 dB.
- **A curve that distorts the low end:** the cheapest, and the muddiest on chords.
- **Linkwitz-Riley bands:** they add up exactly, but they overlap too much. Third-octave ones only reached -4.4 dB on the E1 and B1.
- **Wider or narrower bands:** third-octave ones left 3 to 5 dB more mud, and narrower ones are later still.
- **Analysing blocks of sound:** telling an E1 from a G sharp needs about 90 ms of it, which would all be latency.
- **Replacing the tracked harmonics:** on a single held note they're steadier and have nothing in between, and they cost less.

## Consequences

- The split turns the phase around its frequency even with every knob at its default, as the mono low end does.
- Harmonics are made from the middle, so a low end that cancels in mono gets none.
- It costs 1.4% of one core of the owner's Mac at 48 kHz and 5.9% at 192 kHz.
- All of this is measured on made-up signals. The comparison by ear is still due: `docs/roadmap.md`.
