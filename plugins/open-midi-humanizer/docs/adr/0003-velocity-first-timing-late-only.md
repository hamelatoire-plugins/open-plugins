---
status: accepted (built)
---

# 0003: Velocity first; timing only later, and late only

The first version humanised velocity only: the one jitter that needs no look-ahead and adds no
latency. Timing and length followed, before any release.

**Timing is late only.** A note can be pushed late for free, but pulling it early needs look-ahead,
and look-ahead is latency the host must be told about. Pedalboard's rule (its ADR 0078) is that no
parameter change may alter latency, which CLAP 1.2 forbids outside `activate`. So each note-on is
late by a seeded part of **Timing** (0 to 50 ms, 10 ms by default), and its note-off by the same, so
the length stays as played. The plugin reports no latency.

**Length only adds.** The note-off comes later still, by a seeded part of **Length** (0 to 100 ms,
20 ms by default). So a note never ends before it starts, however short it is.

`src/queue.rs` holds the notes that are waiting. Its rules:

- **Two events of one key never change places.** A lengthened note ends where the next note on its
  key starts. If the next note's own delay would start it before the last one has had its length, it
  waits for that. It is still never later than Timing's setting.
- **A note keeps the delay and the lengthening it started with** when a control moves.
- **The queue holds 1,024 events,** allocated when the plugin is made. When it is full, the event due
  first is sent early. Nothing is dropped.
- **Times count samples since the plugin started,** so the host's block size changes nothing.

What happens at the edges:

| When | What is waiting | Notes still held |
| --- | --- | --- |
| Stop, or Bypass turned on | Is sent at once, in order | End as soon as they are released |
| Loop or jump | Is sent when it is due, over the new place | End as late as they started |
| `reset()` | Note-offs are sent in the next block, note-ons are dropped | End as soon as they are released |
| All Notes Off or All Sound Off | Is sent at once, before the message | End as soon as they are released |

After a stop the host may stop calling the plugin, and after a reset it may never send the note-offs,
so a delayed note could hang. Nothing like that happens at a loop.

Pressure, choke and the other messages about one note are as late as their note. Controllers, pitch
bend and program changes are not delayed: they belong to the channel, not to a note.

A note-on with velocity 0 is taken as a note-off, as Open Arpeggiator does. Humanising its velocity
would raise it above 0 and leave the note on.

## Considered options

- **Early and late, with a fixed look-ahead:** closer to a player, who is also early. It costs latency
  at all times, even with Timing at 0. It can still be added as an option read in `activate`.
- **Shorter notes as well as longer ones:** needs no look-ahead either, but a short note could vanish,
  and the played length isn't known until the note-off, when it is too late to shorten it.
- **Delay the controllers too:** a pitch bend would stay with its note, but notes have different
  delays, so there is no one delay for the channel.

## Consequences

- Played live, the plugin feels up to Timing's setting late. Set Timing to 0 to play through it.
- A pitch bend or a pedal lands up to that much early against the notes.

Nothing in the plugin is a placeholder that does nothing.
