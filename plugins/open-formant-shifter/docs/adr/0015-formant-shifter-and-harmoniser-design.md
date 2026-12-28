---
status: accepted (built)
---

# A formant shifter and harmoniser for bass, with the low end kept dry

Open Formant Shifter moves a note's pitch and its formants (the spectral envelope, the body and the
vowel of the note) independently, and adds up to two harmony voices. It's made for bass, and works on
any single note, a voice included. The engine is pitch-synchronous overlap-add (PSOLA), in
`src/psola.rs`; `src/engine.rs` puts the crossover, the voices and the mix around it.

It hasn't been listened to on a real bass or voice yet, only measured on synthetic notes. That's due
before the first release.

## What it does

- **Formants:** -30% to +30% on the envelope, for the lead and the voices together.
- **Lead:** an octave either way, by knob or by MIDI note ([ADR 0006](0006-midi-notes-shift-the-pitch.md)).
- **Two harmony voices,** each with an interval of up to an octave either way, cents, level and pan.
- **Low end:** below the crossover, the sound is the dry input. A switch turns that off.
- **Tracks down to 25 Hz** (`MIN_FREQ` of `crates/pitch-detect`), so the low string of a 5-string
  bass is followed.

## The formant stage

Marks sit one period apart on the input. A grain is the input around one mark, faded in from the mark
before it and out to the mark after. For a pitch ratio `r` and a formant ratio `f`:

1. Each grain is read `f` times as fast, so its envelope moves by `f`.
2. The grains are laid one period divided by `r` apart, which sets the pitch at `r` times the input.

The two don't touch each other. On synthetic notes from B0 to G2 the envelope lands within 3% of `f`
and the pitch within 1 cent (`formants_move_and_the_pitch_stays`,
`the_pitch_moves_and_the_formants_stay`).

What makes it work, and is easy to undo by accident:

- **The fades follow the marks, not the period.** Each mark's fade-out is the next one's fade-in, and
  they sum to one wherever the marks are. So at no shift the grains add back up to the input exactly,
  for any sound, chords and noise included (`neutral_settings_pass_any_input_through`). A voice that
  comes back to no shift drifts onto the marks, over a few periods, to be exact again.
- **Marks are placed by matching the waveform,** not by the loudest sample as in the pedalboard: the
  last period is lined up with the one before the previous mark, to a fraction of a sample. Then they
  are pulled, a little each period, towards the middle of the period's energy. A mark between two
  pulses would put half of each in the grain, and the formants would not move as one.
- **The windows aren't divided by their sum.** At an octave down that would undo the fades and give
  the input back.
- **Each grain's constant offset is taken out** once anything is shifted. A stretched or cut part of a
  low harmonic has one, and it added up to a DC offset in the output
  (`moving_the_formants_leaves_no_constant_offset`).
- **A grain read slower than the input isn't made longer,** which would need more latency.

## The low end

- A Linkwitz-Riley crossover (`TwoWay` in `crates/crossover`), 80 to 200 Hz, 120 Hz by default.
- The low band is delayed by the engine's latency and never shifted (`low_band_is_the_dry_input`).
- **At neutral settings the output is the input, one latency late, with the crossover's phase shift.**
  Its level is flat, and it isn't bit exact. The dry side of Mix goes through the same crossover, so
  mixing never combs.
- **What's shifted down is high-passed again** at the crossover, or a voice an octave down would land
  in the dry band (`harmony_stays_above_the_crossover`). The lead only gets this second high-pass when
  its pitch moves: at its own pitch it has to add back up to the input with the low band, and the
  extra phase shift would cut a notch at the crossover.
- **Keep dry can be turned off,** which the first design didn't have. With it on, shifting the lead
  leaves a low note's fundamental where it was, under harmonics that moved. That is right for a
  harmony over a bass, and wrong for drop tuning or for a voice, whose fundamental is near the
  crossover. Off, everything is shifted.

## Latency

- **Two periods of the lowest note tracked, 80 ms,** the same as the pedalboard's pitch shifter (its
  ADR 0057). A grain needs one period before its centre and one after. The 24 to 32 ms in that ADR's
  first table was an estimate of one period, not what was built.
- It's reported from `activate`, and no note, control or preset changes it, since a CLAP host can't be
  told outside `activate` (the pedalboard's ADR 0078).

## The harmony voices

- An interval counts from the lead, so shifting the lead moves the whole chord.
- The voices share the lead's marks: one pitch reading, 100 times a second, serves all three.
- A voice is the mono sum of the shifted sound, panned with equal power, at full level in the middle.
- **Scale snap** is off by default. On, the interval moves to the nearest note of the scale, counted
  from the note the lead plays. Halfway between two notes it takes the lower, so four semitones up is
  a third on every note of a major scale. The tracked note changes once the pitch is 0.6 semitones
  away, so vibrato doesn't flip the interval. The key comes from the user.
- The scales are Open Auto Pitch's, without Chromatic and Custom.

## Considered Options

- **Granular shifting, the Open Pitch Shifter engine** ([ADR 0003](0003-granular-pitch-shifting.md)):
  handles any sound, but the formants move with the pitch.
- **A phase vocoder with a cepstral envelope warp:** handles chords and gives a clean warp, but smears
  attacks, and needs 85 ms at the frame size bass asks for (the pedalboard's ADR 0057).
- **A shorter latency with a higher lowest note, as a setting:** the latency would change with it,
  which asks a CLAP host to restart. 80 ms rules out playing live through it, as in the pedalboard.
- **Formants on the lead only, or a control per voice:** more to set, and voices with the lead's body
  sound like one instrument. A per-voice control can be added beside this one.

## Consequences

- **It's for single notes.** A chord or drums at no shift pass through, but shifted they come out
  rough, and the editor says so by the lead's knobs. Nothing detects chords.
- **On a new note, the period follows the tracker,** which reads the last 100 ms. The first few periods
  of a note use a mix of the old period and the new.
- **A sound that is mostly its fundamental gets quieter when shifted far up,** because the envelope
  stays and there is little of it at the new pitch: up to 10 dB at an octave up on the tests' notes.
  With the low end kept dry, the fundamental isn't shifted, so this is mostly heard with it off.
- The parameters are `pitch`, `fine`, `formant`, `keep_low`, `crossover`, `mix`, `v1_` and `v2_` with
  `on`, `interval`, `cents`, `level` and `pan`, then `snap`, `key`, `scale`, `midi` and `root`. The
  first release makes them permanent. The granular engine's `grain`, `jitter` and `correlate` were
  never released, so they're gone rather than hidden.

## Not in scope

- Polyphonic formant shifting (chords, a mix), which needs the phase vocoder.
- Octave-down and sub-harmonic generation, which Open Octaver does.
- Key or chord detection: the user sets the key.
