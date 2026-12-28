---
status: accepted
---

# 0001: Port the bass synth from Open Bass Pedalboard

## Context

The Open Bass Pedalboard's synth pedal (its ADR 0018) follows a bass note's pitch and plays one of
eleven voices. Its tracker and sound were researched and the tracker was built in ADR 0034. A
standalone plugin is wanted, following the pattern of the other `open-*` plugins.

## Decision

- Port the synth engine and its tests into this crate unchanged in behaviour: the hybrid tracker
  (zero crossings, then MPM with the sub-octave guard), the eleven voices and the filter.
- Copy the few building blocks it uses (`flush`, `Biquad`, `Svf`, `Fade`, `one_pole`) rather than
  depend on the pedalboard, as the other ports do.
- Keep the pedalboard's `SynthVoice` order and ids, so a session that used the pedalboard's synth can
  be matched later.
- Register it as an effect in CLAP and VST3, not as an instrument: it plays from the audio it gets
  and takes no notes, and hosts may give an instrument no audio.
- Leave the editor, the installers, the Audio Unit and CI for follow-up pull requests. The
  pedalboard's `build.yml`, `au/` and `installer/` are tremolo-named in the template and must be
  renamed, with new identifiers, before they are copied.

## Not decided

- ADR 0034's option 4 (a ladder filter mode) and option 5 (drift, hard sync, retrigger) stay open
  until they have been listened to on a real bass.
- CPU: ADR 0034 measured about 22 ms/s for the MPM check at a 10 ms interval; not re-measured here.
