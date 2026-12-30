---
status: accepted (built)
---

# 0001: Looper design

Built. The engine is `src/looper.rs`. Undo came later, in ADR 0002.

## Context

Open Looper is a looper with tempo sync. Bass players use one to build a phrase over a bar count, so
the loop has to land on the host's bars, not on wall-clock time. The plugin has no window yet, so
every control also has to make sense as a switch in the host's generic view, and in automation.

## Decision

1. **Record, Play and Clear are switches.** Record on an empty looper records a loop, and for as
   long as it stays on after that, overdubs. Play off stops the loop and keeps it. Turning Clear on
   throws the loop away; it can stay on. With Play off, Record doesn't overdub.
2. **Recording starts on the next bar line** while the host plays, not on the next beat, so the loop
   is made of the song's own bars. While the host is stopped there is no bar to wait for, and it
   starts at once.
3. **A loop is a whole number of bars,** at most Length (1, 2, 4 or 8). Turning Record off earlier
   ends it on the next bar line, or on the one just passed if that was within half a beat, because
   nobody presses a button exactly on the bar. The tempo and time signature are the host's. Without
   them it's the tempo parameter, in 4/4.
4. **The loop follows the song.** While the host plays at the loop's tempo, the loop is where the
   song's position says. It moves there when the host starts or jumps, when Play is turned on, and at
   the start of a lap that has drifted by 1 ms: a loop is a whole number of samples and a bar may not
   be. When the host stops, the loop goes on; Play is what stops it.
5. **Nothing clicks, and the first note keeps its attack.** Every switch and move fades over 5 ms. The
   last 5 ms of a loop fade into the input from just before the recording, which is always kept.
   Fading the start instead would soften the note on the first beat.
6. **Overdubs are summed,** and Feedback (0 to 100%, 100% keeps everything) scales what was there on
   each pass, only while overdubbing.
7. **Without a playing loop the input passes through bit for bit,** whatever the mix. While the loop
   plays, both are at full level at a mix of 50%, as in the family's reverbs.
8. **Zero latency.**
9. **The memory is allocated in `activate`:** 60 seconds of stereo `f32`, twice (ADR 0002), about
   46 MB at 48 kHz and 184 MB at 192 kHz. It's written once there, because the system only hands over zeroed memory when
   it's first touched, which would be in `process`. A loop that would be longer gets fewer bars.
10. **The loop outlives `activate` and `reset`** unless the sample rate changes: hosts call them when
    the block size changes or playback starts.
11. **The audio isn't saved with the session,** only the parameters. A session saved with Record or
    Clear on does nothing until it's turned on again (`a_looper_made_or_resumed_with_record_on_waits_until_its_pressed`).
    Hosts may load it after `activate`, and nothing is called on the plugin then, so `HostParams` notices the load
    (`a_session_saved_with_record_on_records_nothing_until_its_pressed`). A state loaded with Record on while a
    loop is recorded or overdubbed ends that, as turning Record off would.

## Considered Options

- **Start on the next beat:** a shorter wait, but the loop's first beat could then be the song's third.
- **One button that goes from record to play to overdub,** as on a pedal: what it does next depends on
  what came before, which a host's switch can't show and automation can't rely on.
- **Stop with the host's transport:** then it couldn't be played along to with the host stopped, or be
  told apart from Play.

## Consequences

- **A tempo change after recording doesn't stretch the loop.** It keeps its length, runs on its own, and
  goes back to following the song once the tempo is the loop's again.
- Saving the audio would need its own ADR, for its size and format.
- Whether an editor shows the loop as a waveform is open. It would need a copy made off the audio thread.
