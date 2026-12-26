---
status: accepted
---

# A standalone port of the pedalboard's built-in cabinet

The built-in cabinet (Open Bass Pedalboard, ADR 0040) is ported as its own plugin. The cabinet is
`crates/cabinet`, on the filters of `crates/pedal-blocks`, and the pedalboard uses both, so a fix
reaches it too. The design values
are the ADR's and are unverified against a measured cabinet. The plugin uses the pedalboard's
conventions: no allocation or locks in `process`, zero latency, and a bit-exact bypass when off.
The GitHub repository and the editor, presets and installers are not built yet.
