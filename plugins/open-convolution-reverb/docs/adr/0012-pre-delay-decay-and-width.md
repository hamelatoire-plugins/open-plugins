---
status: accepted (built)
---

# The reverb's own controls: Pre-delay, Decay and Width

The plugin began as a copy of Open IR Loader, which is made for cabinets. Three controls make it a reverb:

- **Pre-delay** (`predelay`, 0 to 250 ms, 0 by default) holds the sound back before the convolution, so the dry sound stays clear of the reverb. The dry sound is never delayed and the plugin still reports no latency. A new value fades in beside the old one over 30 ms, so the pitch doesn't bend.
- **Decay** (`decay`, 10 to 100%, 100% by default) is a share of the response's own reverb time. The loader measures that time from the file (RT60, from the fall between -5 and -25 dB of the energy still to come) and makes the response fall faster from Start on. It rebuilds the engine off the audio thread, as Length does (ADR 0004). Normalize comes after it, so a shorter reverb keeps its level.
- **Width** (`width`, 0 to 200%, 100% by default) sets how far apart the reverb's left and right are. 0% is mono and 100% changes nothing, bit for bit. It acts on the reverb only, after the filters.

With no response loaded the sound passes through, so none of the three does anything.

## Considered Options

- **Decay above 100%:** making a response last longer also lifts the noise at its end, and Length (ADR 0003) would cut the longest off.
- **Decay in seconds:** clearer to read, but its range would depend on the file, and a parameter's range can't change.
- **A Size that stretches the response:** it shifts the room's resonances and needs resampling on every turn of the knob. Added later, with Damping ([ADR 0013](0013-size-and-damping.md)).
- **Pre-delay synced to the tempo,** as in Open Reverb: two more controls. It can be added later beside this one.

## Consequences

- The filters now count their 16-sample steps across blocks, so the host's block size no longer changes the sound while a cutoff moves (`the_block_size_never_changes_the_sound`).
- Decay is one slope for the whole band. Real rooms lose their highs sooner, which the response already has in it, and Damping adds to it.
