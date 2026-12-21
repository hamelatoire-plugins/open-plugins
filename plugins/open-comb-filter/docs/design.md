# Comb filter / resonator: design note

Status: skeleton. The DSP core and the plugin wiring build with tests; the editor is not
started. Nothing here is on a release yet.

## What it is

A feedback comb filter used as a resonator for bass. A delay line holds one period of a
tuned note; its output is fed back into the input through a damping low-pass and a DC
block, so the note's harmonics ring and the notes around it are cancelled. The usual sounds:
a note that hangs on after the pick, a tuned "hum" under a riff, a hollow negative-feedback
comb.

## Signal flow (per channel)

```
input ─► (+) ─► delay line (one period, fractional) ─► damping LP ─► DC block ─► fb ─┐
          ▲                                                                       │
          └───────────────────────────────────────────────────────────────────────┘
output = dry·(1-mix) + wet·mix, wet = (line output)·(1-|fb|), then output gain
```

- **Tuning**: the delay is `sample_rate / f` where `f` is the MIDI note (default E1, 28,
  about 41.2 Hz) plus fine cents (±50). Fractional delays use linear interpolation for the
  skeleton; Hermite, as in [open-flanger](../../open-flanger/docs/adr/0003-hermite-interpolated-delay-line.md),
  is the planned upgrade before the first release.
- **Feedback**: -98% to +98%. Clamped, so the loop can't run away. The wet output is scaled by
  `1 - |fb|`, because a feedback comb's peak gain is `1/(1-|fb|)`; without it the resonance
  would make the level depend on the setting.
- **Damping**: a one-pole low-pass in the loop, 200 Hz to 20 kHz. Lower values make the ring
  die faster and darker, so the top of the ring is the first thing to go.
- **Mix**: dry against wet. At 0% the output is the input bit for bit (the dry term is
  multiplied by exactly 1.0 and the wet by exactly 0.0; the test
  `zero_feedback_passes_the_input_straight_through` covers the comb itself).

## Bass rules

- **Track down to 25 Hz.** The delay line is sized for one period of 25 Hz plus two samples,
  so the lowest note the control offers (E1) and everything below it up to 25 Hz tunes without
  clamping. `the_buffer_holds_a_full_period_of_25_hz` checks it. At 48 kHz a 25 Hz period is
  1920 samples; at 192 kHz it is 7680.
- **Keep the low end solid.** The loop's DC block at 20 Hz stops a bias drifting into the
  sub-bass, and the dry signal is always in the mix, so a resonance never replaces the
  fundamental. Planned: a low-cut on the wet path only (an option, not a default), so a
  high-feedback ring on a low note doesn't mud the body of the sound.
- **Ring, not drone.** High feedback on a low note makes a long, loud ring. The soft ceiling
  is the feedback clamp; a limiter or a level-dependent feedback is a later choice to make by
  ear on a real bass, which the tests can't judge.

## Real-time and latency

- No allocation in `process`. `Comb::new` allocates the line and is called from `activate()`
  only, as the other plugins do. Tuning and damping are set once per block.
- No latency: the dry path is never delayed, so `set_latency_samples(0)`. This follows
  the rule that a footswitch or parameter must never change the reported latency (there is
  none to change here).
- No NaN or denormal reaches the output: a non-finite input is treated as silence, the loop
  writes zero if the sum isn't finite, and the output gain is finite by construction.

## Open questions (to settle by ear on a bass)

1. Feedforward (a plain delay summed with the dry) as a second mode, for the flanger-like
   notches, or leave that to open-flanger? Leaning to leave it out: the resonator is the point.
2. Whether damping should follow the tuned note (a fixed fraction of the frequency) or stay
   an absolute Hz value. Absolute is in the skeleton.
3. Stereo: one note for both channels, or a small offset (detune) to widen. Skeleton has
   one note for both.

## Not done

- Egui editor (stompbox with the tuning, feedback, damping, mix and output knobs and a
  response plot drawn with `comb::period_samples` and the loop's magnitude).
- Factory presets, user presets, the installer, the AU through CLAP wrapper, the site and
  the release workflow. These follow the open-flanger layout when the editor lands.
- Hermite interpolation for the delay line.
