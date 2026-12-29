---
status: accepted (built)
---

# Each band can release in two stages

Each band has an **Auto release** switch (`auto_release_1` to `auto_release_3`), **off by default**. It replaces the band's Release knob with the two-stage release Open Compressor has (its ADR 0004): a 50 ms stage, and a slow one that builds up over 400 ms and lets go over 1.5 s. The deeper of the two is applied, so a short peak recovers fast and compression that lasted lets go slowly, without pumping.

ADR 0006 left it out to keep the controls few. Open Bass Pedalboard's multiband pedal then used a two-stage release in both its bands (its ADR 0056), and the code was already in `envelope.rs`, unused.

- **Per band,** since the bands hold different sounds: a bass note in the low band can last seconds while the hits in the high band are over in milliseconds.
- **The switch is beside the knob it replaces,** which is dimmed while it's on (the root's ADR 0022).
- **Switching never jumps:** both stages carry on from the gain reduction in use. Open Compressor's `envelope.rs` doesn't do this yet.
- The factory presets leave it off, so they sound as they did.

## Considered Options

- **One switch for all bands:** one control instead of three, but the lows and the highs rarely want the same.
- **The pedalboard's times (a 200 ms slow stage):** voiced for a bass alone. This plugin is for any sound, and Open Compressor's users already know its times.
- **On by default:** saved sessions would change.

## Consequences

- The stage times are constants in `envelope.rs`. Changing them changes how saved sessions with Auto release sound.
- `auto_release_adapts_to_how_long_a_band_compressed`, `switching_auto_release_never_jumps` and `auto_release_is_off_by_default_and_in_every_preset` hold this.
- Not heard yet: the tests check times and levels, not how it sounds.
