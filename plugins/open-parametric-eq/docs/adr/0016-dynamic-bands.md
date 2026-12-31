---
status: accepted (built)
---

# A band's gain can follow its own part of the input, with one control for how far

A band with a gain has two more parameters. **Dynamics** is the most its gain moves when the input is loud, from -24 to +24 dB: down tames what sticks out, up makes it stick out more, and 0, the default, is the static band there was before. **Threshold** is the level where that starts.

- **What it measures** is the plugin's input, through a filter over the part of the spectrum the band works on (`design_region`): a band-pass at the band's frequency and Q for a bell, everything below a low shelf, and everything above a high shelf or a tilt. It follows the band's placement, and the louder of two channels moves both.
- **How it moves** is fixed: 3:1 above the threshold with a 6 dB knee, from `crates/dynamics`, a 10 ms attack and a 120 ms release. The gain is worked out every 16 samples, on the engine's own count, and the band's coefficients glide there as for any other change ([ADR 0003](0003-tpt-state-variable-filters.md)).
- **What it reaches** stays within ±24 dB, the band's own gain included.
- **Listening to a band** plays that same filter's output alone, so you hear what the band works on, and what its threshold measures. A cut plays the side it removes.

## Considered Options

- **A ratio, attack and release for every band:** more to set right, and 24 more parameters and three more rows in the strip. Open Dynamic EQ is the plugin for that.
- **Measuring what reaches the band, after the bands before it:** then moving one band shifts the thresholds of those after it.
- **A look-ahead:** catches the first few milliseconds, but adds latency, which this plugin has none of.

## Consequences

- A band that isn't dynamic or listened to doesn't run its filter, so it costs what it did.
- Listening is never saved, isn't a parameter, and ends when the window closes. It's ignored while the host renders, so it can't end up in a file.
- The curve in the editor is where the bands are now, and the handle is where they rest. A dashed line shows how far the selected band's dynamics can take it.
- `dyn_1` to `dyn_8` and `thresh_1` to `thresh_8` are saved identities.
