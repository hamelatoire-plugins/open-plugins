# Design: A/B level-matched comparator

Status: built, without a window. What A and B are is [ADR 0001](adr/0001-a-is-the-track-and-b-is-the-sidechain.md).

## The problem

A/B comparison is for hearing what a change does. Louder almost always sounds better, so an A/B
switch that changes level biases the listener. The comparator switches between two states and
matches their loudness, so only the sound differs.

## The constraint that shapes it

A plugin only sees what the host sends it. It can't read another plugin's output on the track, so
the second sound has to come from the host too: through a sidechain input.

## Rules carried over from the pedalboard repo

- No allocation and no locks on the audio thread in `process`; the loudness is kept in plain fields.
- Non-finite input is treated as silence; outputs are finite.
- Saved parameter ids are permanent once released: `compare` and `match`.
- No latency. Any future processing that adds some must report it to the host.

## Plan

1. Window: A/B buttons, a loudness readout for each, the match switch, and the screenshot for the
   README.
2. A listening check in a host, with a track routed to the sidechain.
3. The first release.
