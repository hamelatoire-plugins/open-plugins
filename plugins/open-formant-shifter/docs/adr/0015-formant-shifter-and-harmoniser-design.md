---
status: proposed
---

# A formant shifter and harmoniser for bass, with the low end kept dry

Open Formant Shifter moves a bass's pitch and its formants (the spectral envelope, the body and the
vowel of the note) independently, and can add up to two harmony voices beside the dry sound. It's a
standalone effect plugin (VST3, CLAP, AU), built on the template of Open Pitch Shifter.

This note is the design. None of it is built yet: no formant control, no harmoniser, no crossover.
What runs today is the granular shifter of Open Pitch Shifter ([ADR 0003](0003-granular-pitch-shifting.md)),
in a plugin with its own name, identities, installers and website.

## What it has to do

- **Formant shift:** change the body of a bass without changing its pitch, from about -30% to +30%
  on the envelope, so a bass can sound lighter or heavier with the same note.
- **Harmoniser:** up to two voices at a set interval (semitones, with cents), each with level and
  pan, mixed under the dry bass. Optional scale snap, so an interval stays in key.
- **Low end stays solid:** the fundamental of a bass note, below the crossover, is never shifted.
  The shifted voices only carry the content above it, so a harmony can't smear the bottom octave.
- **Track down to 25 Hz** (the tracker's lowest note in the pedalboard, `MIN_FREQ`), so the low
  string of a 5-string bass is followed.

## Options considered

- **Granular shifting (the Open Pitch Shifter engine):** the simplest, but formants move with the
  pitch ([ADR 0003](0003-granular-pitch-shifting.md)), so it can't change the body on its own. Kept only until this design is built.
- **Phase vocoder with a cepstral envelope warp:** handles chords and gives a clean formant warp, but
  its FFT adds a fixed latency of about 40 to 85 ms and smears attacks. The pedalboard measured this
  (its ADR 0057: 85 ms for the phase vocoder against about a third of that for PSOLA).
- **Pitch-synchronous overlap-add (TD-PSOLA), chosen:** the pedalboard's pitch shifter already uses it
  (its ADR 0057), tracked on the pitch of the note, with latency of about one period of the lowest note
  (24 ms at E1, 32 ms at B0 by its measurement). Bass is nearly always one note at a time, where PSOLA
  is at its best. It gives the formant control almost free: each grain can be resampled before it's
  placed, which moves the envelope without moving the pitch. The cost is that chords and drums come
  out rough, so the harmoniser is for single notes.

## The formant stage (to validate in a spike)

Each PSOLA grain is one period-length slice of the input, two periods long. For a pitch ratio `r`
and a formant ratio `f`:

1. Resample each grain by `f` (read it `f` times as fast). Its harmonics and its envelope both move
   by `f`.
2. Place the grains so the pitch lands at `r` times the input, which changes the spacing by `f / r`.

Net: the pitch moves by `r` and the envelope by `f`, independently. This is the derivation to check
numerically before anything else is built. The acceptance test is on synthetic bass: a tone through
a known formant filter, with the envelope's centroid measured before and after, so `f` lands within
a few percent and the pitch within a few cents.

## The low end

- A Linkwitz-Riley crossover (the same as Open Multiband Compressor's, phase-coherent) at a set
  frequency, 80 to 200 Hz, default 120 Hz.
- The low band is the dry input, delayed by the PSOLA latency so the two bands stay aligned.
- Only the high band goes through the shifter and the harmoniser. The crossover's slope keeps the
  shifted voices from reaching under the frequency the bass is tuned by.
- Tests: the low band's level and phase against the dry input (`low_band_is_the_dry_input`), and the
  shifted voices' level under the crossover (`harmony_stays_above_the_crossover`).

## Latency

- The reported latency is the PSOLA latency, a constant set by the lowest note tracked, as the
  pedalboard's pitch shifter does (its ADR 0057). It's reported from `activate` and doesn't move with
  the notes or the controls, so the host's delay compensation stays right.
- The dry low band is delayed by the same amount, so the crossover doesn't add a second latency.
- No control changes the latency. This is the rule the pedalboard learned from CLAP (its ADR 0078):
  a host can't be told about a change outside `activate`.

## Harmoniser voices

- Two voices, each with semitones (-12 to +12, cents fine), level and pan.
- Scale snap is off by default. When on, the interval moves to the nearest note of a chosen scale
  and root, read from the tracked note. Key comes from the user; it's not detected in this plugin.
- Voices use the same PSOLA engine, so they share the tracker: one pitch detection per block, not
  one per voice.

## Consequences

- The formant stage costs one resample per grain, which is cheap. The PSOLA engine's cost dominates
  and is measured in the spike.
- Formant shifting is for single notes. Chords and drums through the formant stage will sound rough,
  and the editor should say so next to the control.
- The name "Formant shifter" is the plugin's, and its harmoniser is a second use of the same engine.
- The plugin has identities of its own, so it doesn't install over Open Pitch Shifter: its CLAP ID,
  VST3 class ID, AU code ([ADR 0010](0010-audio-unit-through-clap-wrapper.md)), installer `AppId`
  ([ADR 0009](0009-windows-installer-with-inno-setup.md)) and package names.
- A release before step 2 would be Open Pitch Shifter under another name, and would make the granular
  engine's parameters permanent, Grain size, Jitter and Correlate included.

## Plan

1. **Skeleton (done):** the granular shifter as it was, with this plugin's own name, identities,
   installers and website. Nothing about formants yet.
2. **Formant spike:** the grain resample in `shifter`'s PSOLA port, with the envelope-centroid and
   pitch tests above. Done when `f` and `r` are both within their tolerance on synthetic bass.
3. **Low end:** the crossover, the dry low band and its delay, and the latency reporting. Done when
   the low-band and crossover tests pass and the reported latency is constant.
4. **Harmoniser:** two voices, pan, scale snap. Done when the voices' intervals are within a few
   cents on synthetic bass.
5. **Editor and release:** the controls, a window at 900 x 600, and a website and presets that
   describe them. Listen on a real bass before the first release.

## Not in scope

- Polyphonic formant shifting (chords, a mix), which needs the phase vocoder.
- Octave-down and sub-harmonic generation: the Octaver pedal does that in the pedalboard.
- Key or chord detection: the user sets the key.
