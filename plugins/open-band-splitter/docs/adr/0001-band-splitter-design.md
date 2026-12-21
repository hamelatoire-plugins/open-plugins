---
status: proposed
---

# Band splitter: three Linkwitz-Riley bands with per-band gain, solo and mute

Open Band Splitter is a crossover plugin: it splits the signal into three bands and sums them
back, with a gain, solo and mute per band. This ADR records what it does and why. It is
`proposed` until the skeleton's first PR is merged and the plugin is listened to on a real
source. Measured figures come from the research in Open Bass Pedalboard's ADR 0056 (the
multiband compressor) and the crossover copied from Open Multiband Compressor.

## Context

The backlog item "New plugin: Band splitter / crossover" had no written spec. The pedalboard
already has a two-band split (its Split pedal, ADR 0046) and a three-band compressor
(Open Multiband Compressor), both built on the same Linkwitz-Riley crossover. A standalone
splitter is the tool that sits in front of other plugins: it isolates a band, or sends each
band to its own chain, and the user decides what to do with each band.

## Decision

1. **Three bands** (lows, mids, highs) from two crossovers, both Linkwitz-Riley 4th order
   (24 dB/oct). `crossover.rs` is copied unchanged from Open Multiband Compressor, so a fix
   goes there too. Its sum is flat in magnitude at unity, and it adds no latency.
2. **Two crossover frequencies**, 20 Hz to 16 kHz, kept at least half an octave apart
   (`spaced`). Defaults 150 Hz and 1.5 kHz, which keep the bass fundamentals in the low band
   and put the pick and slap click in the high band (ADR 0056 in the pedalboard).
3. **Per band:** Gain (-60 dB, silent, to +6 dB), Solo and Mute. Any soloed band makes the
   others silent; otherwise the muted bands are left out. Gains are smoothed over 20 ms so a
   moved knob doesn't click.
4. **Output gain** for the summed sound.
5. **No dry mix and no bypass at unity in this skeleton.** A sum of LR4 bands is an allpass of
   the input, so the phase moves even at unity (the group delay is a few milliseconds at bass,
   a time shift, not smear). Open Multiband Compressor adds an allpass to its dry path for its
   Mix knob (its ADR 0004); a Mix control here is a later step.

## What is deliberately left out

- **Separate outputs per band (multi-out routing).** A host sees one stereo output; sending
  bands to separate outputs needs multi-bus support in nice-plug and each host. Not in the
  first version. Use Solo to audition a band, or run one instance per band.
- **Per-band effects.** This is a splitter, not a compressor. The multiband compressor is the
  plugin for that.
- **Three-band-plus splits.** Two crossovers are enough to cover bass, mids and treble; a
  fourth band can be added later as a new parameter set, not by renumbering the saved ones.

## Consequences

- Parameters are saved by the host under the IDs in `src/lib.rs`. They are permanent once a
  first version is released: add new ones beside the old ones, never rename.
- The CLAP and VST3 IDs (`com.hamelatoire.band-splitter`, `HamelatoireBandSp`) are permanent
  from the first release.
- The audio thread allocates nothing; the crossover is built in `activate`.
- Tests cover the band names and IDs, and that unity bands sum to a flat-magnitude sine.
  Listening on a real bass is the real check: the tests can't say whether the split sounds
  right.

## Open questions

- Should Mix (a dry path through the same allpass, as in the multiband compressor) be in the
  first release, or wait until someone asks for it?
- Is a 1.5 kHz default right for a splitter used on its own, not only in front of a
  compressor?
