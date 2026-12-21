# Design: phase and polarity alignment

Status: proposed. The skeleton on this branch holds the delay and the polarity switch, and the
lag estimator is tested but not yet wired to the plugin.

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
the plugin's latency is constant: the maximum, reported once in `initialize`.

**Why:** the pedalboard's rule (AGENTS.md, "Latency") is that a control never changes the
latency: nice-plug can only tell a CLAP host about a change outside `activate`, and CLAP 1.2
forbids that. A delay that moved its own latency would break that. The cost is that the plugin
adds its maximum latency even at zero delay. At 10 ms that's about 3.4 m of mic spacing,
enough for close-miking a cabinet; the cost is a shift the host compensates for, not a sound
change.

### 2. Polarity is a switch, and the analysis suggests it

The polarity switch flips B. Automatic analysis (step 4) suggests a setting from the sign of the
correlation at the best lag, but the user decides. A switch is the honest first version: it's
what a mixer's phase button does.

### 3. Time alignment first, not per-frequency phase

Aligning by a delay fixes the phase at the frequencies the delay is a whole number of periods
of: at the low end, where the bass lives, a few samples of error is a large phase error.
The alternative, an all-pass network that rotates phase per frequency, can match phase
across the band but is harder to set by eye and to test. It's out of scope until the time
alignment is solid on real bass. The delay is in samples, so at 48 kHz the step is about
0.02 ms: fine for the bass.

### 4. The analysis

- A brute-force normalised correlation over `±max_lag` samples (`alignment::best_lag`), taken
  on the magnitude so an inverted match counts. The search window is `±MAX_DELAY_MS`, the range
  the delay can reach, so the analysis and the delay agree.
- The analysis runs off the audio thread, on a copy of the recent audio, and the result goes to
  the editor. It must never block `process`.
- A bass-specific caution: the correlation is only trustworthy over a window long enough for the
  lowest notes. A bass low E is about 41 Hz (about 24 ms a cycle), so a window of at least a few
  hundred ms is needed for a stable lag. Short windows will chase the highs.
- **Open:** whether to low-pass the analysis (say below 500 Hz) so the estimate follows the
  low end, which is what matters for cancellation, or use the full band. This needs listening
  on real mics and a real DI and amp before it's chosen.

### 5. Real-time safety

The delay lines are sized in `initialize`, which may allocate. `process` allocates nothing and
never locks. Non-finite input is silence (as in the pedalboard).

## Milestones

1. **Skeleton (this branch):** the crate, the delay and polarity controls, the constant latency
   and the `alignment` maths with tests. It builds and passes audio through.
2. **Analysis:** an analysis thread that finds the lag and sign, wired to the editor, with
   tests on synthetic signals (known lag, known inversion, silence).
3. **Editor:** two channel meters, the correlation, the suggested delay and polarity, and the
   manual controls. Checked at the minimum size in a host.
4. **Release:** VST3, CLAP, AU and the installers, following the other `open-*` plugins.

Each milestone is listed in its own pull request.

## Not decided

- Mono input, and a sidechain second input.
- Whether to keep the 10 ms maximum or raise it for the DI-and-amp case, where an amp's latency
  can be larger. That's to decide on real DI and amp recordings.
- Whether the analysis window is fixed or follows the transport.
