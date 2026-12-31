---
status: accepted (built)
---

# Split pan places the left and right channels apart

With Split on, two knobs take over from the pan: one places the left channel in the field, the other the right. Bringing them towards each other narrows a stereo sound, and moving both the same way shifts it, without folding it to mono first. The pan can't do either, because it's a balance: it only turns a side down ([ADR 0005](0005-pan-is-a-balance-with-a-selectable-law.md)).

Each channel gets `PanLaw::gains` for its own position, and the two are added. So the output stage is a 2×2 matrix, `output_matrix` in `src/utility.rs`, where the pan alone needs only a gain per channel. It's still the last stage ([ADR 0003](0003-fixed-processing-order.md)), and its four coefficients glide like the others ([ADR 0004](0004-every-parameter-glides.md)).

- **Split is off by default**, and the knobs start at hard left and hard right, where every law passes the channels unchanged. Sessions saved before it sound the same.
- **The pan does nothing while Split is on**, and the split knobs do nothing while it's off. The window dims whichever isn't used.
- **The pan law applies to both.** With both knobs at the centre, -6 dB gives the same mono as the Mono switch. The default, 0 dB, adds the two channels at full level, so what they have in common comes out up to 6 dB louder.
- **Presets leave it alone**, like the pan, except Init ([ADR 0013](0013-factory-presets.md)).

## Considered Options

- **No switch, with the pan after the split knobs:** the pan law would then count twice, once for each, and its centre level with it.
- **A third choice of pan mode instead of a switch:** there are only two modes, and a choice's variants are saved identities too.
- **A law of its own for the split pan, or a level that makes up for the sum:** no surprise at 0 dB, but the same position would then mean two different levels in one plugin.

## Consequences

- `split-pan`, `pan-left` and `pan-right` are saved identities. They come last in `UtilityParams`, so the others keep their place in the host's list.
- `a_split_pan_at_its_defaults_changes_nothing` and `a_split_pan_places_each_channel_by_the_pan_law` check it under every law.
