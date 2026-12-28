---
status: proposed (not built yet)
---

# 0003: Velocity first; timing only later, and late only

The first version humanises velocity only. It is the one jitter that needs no look-ahead and
adds no latency, so it can ship on its own and be checked against a real keyboard.

Timing is next. A note can be pushed late for free, but pulling it early needs look-ahead, and
look-ahead is latency the host must be told about. Pedalboard's rule (its ADR 0078) is that no
parameter change may alter latency, which CLAP 1.2 forbids outside `activate`. So timing jitter
will be late-only: each note is delayed by a seeded amount from a fixed-size pending queue, and
its note-off is delayed by the same amount so the length stays the same. Length jitter is then
a separate, non-negative shift of the note-off, never before its note-on.

Until timing lands, the Timing and Length controls don't exist. Nothing in the plugin is a
placeholder that does nothing.
