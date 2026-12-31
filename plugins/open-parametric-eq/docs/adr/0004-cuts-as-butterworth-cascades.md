---
status: accepted (built)
---

# Low and high cuts are Butterworth cascades, with Q on the sharpest section

The cuts come at 6, 12, 18, 24, 36, 48, 72 and 96 dB per octave. 6 dB/oct is first order, built from a section with `k = 2` (so its denominator is `(s + 1)²`) and a numerator with an `(s + 1)` factor that cancels one pole. 12 dB/oct is one section with the band's Q. The steeper ones are cascades with the Qs of a Butterworth filter of their order, and 18 dB/oct has a first-order section as well, so they're maximally flat and 3 dB down at the cutoff, like the cuts in stock DAW EQs.

The band's Q still does something on the steep cuts: it scales the Q of the sharpest section by `Q / 0.707`. At the default 0.71 the cut is a plain Butterworth; above it there's a resonant bump at the corner, below it a softer knee.

## Considered Options

- **Cascading identical 12 dB sections at the band's Q:** simple, but it sags by 6 dB (24 dB/oct) or 12 dB (48 dB/oct) at the cutoff, so the frequency shown isn't where the cut starts.
- **Linkwitz-Riley slopes:** -6 dB at the cutoff, made for crossovers rather than cuts.
- **Ignoring Q on the steep cuts:** no way to dial in a resonant low cut, which is common on kicks and bass.

## Consequences

- The 6 dB/oct cut ignores Q, as a first-order filter has none.
- A 96 dB/oct cut is eight sections, the most any band uses, so `MAX_STAGES` is 8. A band whose sections are all idle is skipped whole, so the bands that need fewer don't pay for them.
- 18, 36, 72 and 96 dB/oct came later, so they're last in `BandSlope`: presets count the choices, and sessions save their IDs. The editor lists them by steepness instead, from `BandSlope::BY_STEEPNESS`.
- Automation of a band's type or slope that a VST3 host recorded before the new choices can land on another one, because VST3 stores a choice as a fraction of how many there are. Saved settings aren't affected.
