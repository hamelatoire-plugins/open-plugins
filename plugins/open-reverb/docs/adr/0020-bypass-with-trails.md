---
status: accepted (built)
---

# The host's bypass can let the tail ring out

From Open Bass Pedalboard's spillover trails (its ADR 0062), as Open Delay has it (its ADR 0023). The plugin declares its own `bypass` parameter as the host's bypass, so hosts keep running it while bypassed.

- Bypassing fades the reverb's input and the plugin's output to the dry input over 10 ms.
- With **Trails** on (`trails`) the tail keeps its level and falls at its own decay, with ducking and width as set.
- The tail parks once it has been under -80 dB for the pre-delay plus 840 ms, longer than any gap between its reflections. One that is still ringing after 6 s, or after the pre-delay plus one and a half times the decay if that's longer, fades out over 50 ms.
- Once parked, or at once with Trails off, the output is the input bit for bit and the reverb isn't run.
- Coming back after it has parked clears the reverb first, so an old tail is never replayed. Coming back while it rings carries on with it.
- A session that opens bypassed starts parked.

**Trails is off by default,** unlike in Open Delay. The plugin was already released without it, and a project that automates the bypass has to sound as it did: the tail stopped.

**A frozen tail** would ring for ever. With Trails on, the bypass lets it go, so it falls at the decay time while new sound still stays out. With Trails off it's held, silent, and is there again when the plugin comes back.

Factory and user presets leave the bypass and Trails alone.

The bypass is `Bypass` in `crates/pedal-blocks`, shared with Open Delay (the root's ADR 0005).

## Considered Options

- **On by default:** what most people expect of a new reverb, but saved projects would change.
- **The pedalboard's 6 s cap for every tail:** it would cut a decay of more than about 4.5 s while it can still be heard.
- **Keep a frozen tail ringing while bypassed:** then the bypass doesn't silence the plugin.

## Consequences

- A bypassed plugin still costs CPU while it rings.
- A host that stops processing a bypassed plugin itself, instead of using the parameter, gets no tail.
- The dry signal is never delayed: the plugin still has no latency.
- Not heard yet: the tests check levels, not how the ring-out sounds.
