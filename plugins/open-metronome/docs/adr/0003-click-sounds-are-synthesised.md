---
status: accepted (built)
---

# Click sounds are worked out, not recorded

The four sounds, Click, Beep, Wood and Noise, are short formulas of time in `src/click.rs`. There are no samples to license, load or resample, and a sound is the same at any sample rate.

- **Each peaks within 1 dB of full scale,** so Level is close to an accent's peak whichever is chosen. They don't sound equally loud: Beep is the loudest, since it doesn't die away.
- **An accent is higher as well as louder,** so it stands out on small speakers. A quiet beat and a subdivision are the normal sound, turned down.
- **The first sample of a sound isn't silent,** so a click starts on the beat's own sample.
- **Every sound ends within 70 ms, on a 2 ms fade.** Four can ring at once, so a fast subdivision doesn't cut the one before.
- **Changing the sound leaves a ringing click as it was.**

## Considered Options

- **Recorded clicks:** more realistic, but they need a GPL-compatible licence and make the plugin bigger.
- **Loading the user's own samples:** `crates/samples` could do it. It's a bigger feature than a first version needs.

## Consequences

- The pitches and lengths were chosen by calculation and haven't been judged by ear yet. They can change freely until the first release.
