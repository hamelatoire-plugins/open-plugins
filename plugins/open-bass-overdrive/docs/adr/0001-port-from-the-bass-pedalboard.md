---
status: accepted
---

# Port the bass pedalboard's overdrive as a standalone plugin

The overdrive is designed and measured in Open Bass Pedalboard, ADR 0072 there ("A stompbox
overdrive for bass with dry lows"). This plugin is that pedal on its own.

The DSP is copied, not shared: `src/overdrive.rs` is the pedalboard's `bass_overdrive.rs`, and
`src/clip.rs`, `src/analogue.rs` and `src/dsp.rs` are copies of the pedalboard's helpers. A fix in
either place goes in the other, as the other open-* ports do.

The rules stay: allocation-free `process`, a bit-exact bypass when off, and zero latency. The
parameters are new, with their own ids, since this plugin has no saved sessions to keep.

Not yet ported: the editor, presets, and a per-sample smoothing of the knobs (the settings are read
once per block for now).
