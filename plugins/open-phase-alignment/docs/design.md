# Design: phase and polarity alignment

Status: the delay, the polarity switch, the search that finds both, the phase control and the window are built.

## What it is for

Two signals of the same source that don't line up: two microphones on one cabinet, or a DI and
an amp. When they're out of step, the low end cancels or doubles, and the mix sounds thin or
boomy. The tool lines them up in time and polarity so they add up, and the user can hear the
result on the bass.

## Inputs

Both cases use the stereo input: **left is A, right is B**. The user puts the first signal on
the left and the second on the right (for a DI and an amp, that's DI left and amp right). A
mono track can't be aligned, so the plugin is stereo-only.

Sidechain input (a separate second signal) is left for later. It would let a DI and an amp sit
on two tracks, but it needs a second input bus and a host routing decision, and the stereo
pair covers the common case.

## Decisions

### 1. Hold B back behind A, with a fixed latency

The plugin shifts B later than A by a set delay, in ms, up to `MAX_DELAY_MS` (10 ms for now).
Both channels are always delayed by the full maximum, and A by less of it by the set delay, so
the plugin's latency is constant: the maximum, reported once in `activate`.

**Why:** the pedalboard's rule (AGENTS.md, "Latency") is that a control never changes the
latency: nice-plug can only tell a CLAP host about a change outside `activate`, and CLAP 1.2
forbids that. A delay that moved its own latency would break that. The cost is that the plugin
adds its maximum latency even at zero delay. At 10 ms that's about 3.4 m of mic spacing,
enough for close-miking a cabinet; the cost is a shift the host compensates for, not a sound
change.

### 2. Polarity is a switch, and the analysis suggests it

The polarity switch flips B. The search (step 4) finds a setting from the sign of the correlation
at the best lag, and the user decides whether to use it, by turning **Auto** on or off.

### 3. Time alignment first, then the phase of the lows

Aligning by a delay fixes the phase at the frequencies the delay is a whole number of periods
of: at the low end, where the bass lives, a few samples of error is a large phase error.
The delay is in samples, so at 48 kHz the step is about 0.02 ms: fine for the bass.

What a delay can't match is a phase that differs only in the lows, as an amp's does. One all-pass
filter turns those, by an amount and around a frequency the user sets
([ADR 0002](adr/0002-a-first-order-all-pass-turns-the-lows.md)). An all-pass network that matches
the phase across the whole band is still out of scope: it's harder to set by eye and to test.

### 4. The analysis

Built as **Auto**, which [ADR 0001](adr/0001-auto-finds-the-delay-and-the-polarity.md) describes: one
second of sound, correlated at every lag the delay can reach, a little with every sample on the audio
thread.

### 5. Real-time safety

The delay lines are sized in `activate`, which may allocate. `process` allocates nothing and
never locks. Non-finite input is silence (as in the pedalboard).

## Milestones

1. **Skeleton (built):** the crate, the delay and polarity controls, the constant latency
   and the `alignment` maths with tests. It builds and passes audio through.
2. **Analysis (built):** the search that finds the lag and sign, with tests on synthetic signals.
3. **Phase (built):** the all-pass filter that turns the lows, set by the user.
4. **Editor (built):** both channels and their correlation before and after, what Auto found, what is in
   use, and the controls. Still to be checked at the minimum size in a host.
5. **Release:** VST3, CLAP, AU and the installers, following the other `open-*` plugins.

Each milestone is listed in its own pull request.

## Not decided

- Mono input, and a sidechain second input.
- Whether to keep the 10 ms maximum or raise it for the DI-and-amp case, where an amp's latency
  can be larger. That's to decide on real DI and amp recordings.
- Whether **Auto** should set the phase too (ADR 0002).
- Whether one second, the full band and a correlation of 0.4 suit real mics and a real DI and amp.
