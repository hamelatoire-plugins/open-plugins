---
status: accepted
---

# Mono lows take the low end out of the side, and leave the mid alone

The band's high pass keeps the side the plugin adds out of the lows, but a sound that is already stereo keeps its own low side. Open Bass Pedalboard makes those lows mono (its ADR 0064), and this plugin now can too.

**Mono Lows** is a switch, off by default, with a frequency, **Below**, from 40 to 400 Hz and at 120 Hz by default. When it's on, the whole side, the input's own and the added one, goes through a high-pass at that frequency. A sound with no side is the same in both channels, so what the high-pass removes is what becomes mono.

- **The mono fold-down still never changes** (ADR 0003): only the side is filtered, and it cancels in `(L+R)/2`.
- **The high-pass is a 2-pole one with a Q of 0.5.** The side is 6 dB down at the frequency, 14 dB an octave below and 25 dB two octaves below.
- **Off is bit for bit what it was**, so older sessions sound the same. The switch fades over 30 ms, and a project that opens with it on starts there.
- **A preset turns it off** unless it names it, as for every parameter outside `KEPT`.
- The graph shades what is mono, and draws the added side with those lows gone.

## Considered Options

- **`CleanLows` or `TwoWay` from `crates/crossover`,** as the pedalboard's 4th-order split: the crossover turns the phase of whatever goes through it. On the side alone, that phase no longer matches the mid's: a sound on the left would come out up to 9.5 dB louder on the *right* around the frequency. Putting the mid through the matching allpass fixes that, but then the fold-down is no longer the input's, which is this plugin's main promise.
- **A Q of 0.707:** flatter above the frequency, but just below it a sound on the left leans up to 3 dB to the right, against 2 dB with 0.5.
- **A linear-phase filter:** no lean at all, but it adds latency, and this plugin has none.
- **A fixed 120 Hz,** as in the pedalboard: right for a bass, not for every sound this plugin gets.

## Consequences

- The slope is gentler than the pedalboard's, so some side is left just below the frequency. Set it higher for a stricter result.
- A sound panned to one side leans to the other by up to 2 dB in the octave below the frequency, where most of its side is already gone.
- Lows that are opposite in the two channels are all side, so they disappear. The switch's hover text says so.
