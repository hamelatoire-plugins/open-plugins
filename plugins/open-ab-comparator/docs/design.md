# Design: A/B level-matched comparator

Status: proposed. Backlog item "New plugin: A/B level-matched comparator" (project 1, Backlog).
The backlog body says only "New tool.", so the reading below is a choice, to confirm.

## The problem

A/B comparison is for hearing what a change does. Louder almost always sounds better, so an A/B
switch that changes level biases the listener. The comparator switches between two states and
matches their loudness, so only the sound differs.

## The constraint that shapes it

A plugin only sees its own input and output. It cannot read another plugin's output on the track,
so "A = the signal before an effect, B = after it" can't be done from a single insert.

## Chosen reading (proposed)

One plugin holds two states, A and B, and switches which one is audible. It measures the loudness
of the audible state over each block (RMS in dB) and keeps the last loudness measured for the
other state. With level match on, the audible state is turned by the difference, limited to
±24 dB, so both sound equally loud. Until both have been heard there is nothing to match, so the
gain is 0 dB. A silent block isn't a measurement: a pause keeps the last loudness. The gain steps
will be smoothed so switching doesn't click; the skeleton doesn't do that yet.

The skeleton in this repository implements the measurement and the matching with passthrough
audio. The states' own processing is not decided yet.

## Open questions (for the user)

1. **What is compared?** Options:
   a. The plugin's own settings: a processor lives inside this plugin and A/B are two parameter
      snapshots (the usual meaning in plugin compare buttons). Recommended.
   b. Two inserts: a "send" plugin captures the signal and a "receive" plugin on another track
      or the same chain plays it back for comparison. Needs a shared buffer between instances,
      which the host doesn't guarantee. Not recommended.
2. **Matching method.** RMS over a block (simple, fast) or a K-weighted loudness with a gate
   (closer to what people hear, costs a little more). Start with RMS; add K-weighting later.
3. **Which loudness is kept for the inactive state** when it is not playing: the last measured
   value (current skeleton) or a value measured from a reference signal the user plays.
4. **Latency.** None planned. Any future processing that adds latency must be reported to the host
   (see AGENTS.md rules in the pedalboard repo for the same concern).

## Rules carried over from the pedalboard repo

- No allocation and no locks on the audio thread in `process`; the loudness is kept in plain
  fields.
- Non-finite input is treated as silence; outputs are finite.
- Saved parameter ids are permanent once released: the skeleton's ids are `compare`, `match`.

## Plan

1. (this PR) Skeleton: plugin, level-matching maths, unit tests, design note, licence, build
   template from open-bitcrusher without the release workflows.
2. CI: a build job for Windows, Linux and macOS, and the bundle, modelled on open-bitcrusher's
   `build.yml` without the installers and AU at first.
3. Editor: A/B buttons, a level readout for each state, the match switch, and the screenshot for
   the README.
4. Decide question 1 and add the processing the comparison is for.
5. Release as 0.1.0 with a release label on the pull request (ADR 0006 pattern).
