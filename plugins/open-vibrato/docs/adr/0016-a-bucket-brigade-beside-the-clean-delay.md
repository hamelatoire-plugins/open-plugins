---
status: accepted (built)
---

# A bucket brigade beside the clean delay

A new parameter, `character`, chooses what the delay is: **Clean** (the default, `clean`) or **Bucket brigade** (`bbd`). A session or preset from before it loads as Clean, whose output is bit for bit what it was (`clean_is_bit_for_bit_the_sound_from_before_the_bucket_brigade`).

The brigade comes from Open Bass Pedalboard's chorus (its ADR 0041), and both use `BucketBrigade` in `crates/pedal-blocks`. It models the chip in an analogue vibrato: a 9 kHz low-pass, a chain of buckets whose clock sets the delay, and a 7 kHz low-pass. The lows and mids pass unchanged and the top is darker, by about 15 dB at 10 kHz (measured at a 48 kHz sample rate).

Two things differ from the pedalboard:

- **The delay moves smoothly.** The pedalboard's brigade moves in steps of about a sample. Its chorus keeps the dry sound on top, but a vibrato is all wet. `process_smooth` places each clock tick at its own moment between two samples. On a 500 Hz tone, with a delay moving around 0.7 to 25 ms, the error above 3 kHz is 20 to 43 dB lower.
- **1024 buckets, not 512.** This delay reaches 40.5 ms, where 512 buckets would clock below 13 kHz and lose the top of the mids. With 1024 the clock stays above 25 kHz.

The depth in cents holds, to within 4 cents of the clean delay at the deepest and slowest setting (`the_brigade_bends_the_pitch_as_far_as_the_clean_delay`). Switching crossfades over 30 ms, and the brigade starts filled from the clean line's recent past, so there is no gap.

## Considered Options

- **Bucket brigade as the default,** as in the pedalboard: it would change every saved session.
- **Open Chorus's brigade** (its ADR 0020): it places the ticks at the input only. Ours also does so at the output, which matters for long delays.
- **A compander and hiss:** the pedalboard's ADR 0041 left them out until somebody has listened, and so do we.

## Consequences

- With Bucket brigade, depth 0 is a delayed copy with a darker top, not an exact one. Clean keeps the exact copy ([ADR 0004](0004-pitch-from-a-swept-delay-with-depth-in-cents.md)).
- Slow, deep settings have a little of the chip's grit, since the clock is slowest there.
- The filters make the sound about two samples later.
- The sound has been checked by tests and measurements only. It still needs a listen on real material before release.
