---
status: proposed
---

# 0001: Looper design (proposed)

Not built on `main`.

## Context

Open Looper is the next plugin in the Hamelatoire set: a looper with tempo sync (board item
"New plugin: Looper"). Bass players use a looper to build a phrase over a bar count, so the loop
has to land on the host's bars, not on wall-clock time. The sibling plugins (Open Lo-fi,
Open Bass Pedalboard) set the pattern: real-time-safe `process`, no allocation on the audio
thread, bit-exact bypass, saved identities that never change.

## Decision

1. **Transport:** one record/overdub, play, stop, undo control. Record starts on the next bar
   (quantised to the host's position), so the loop length is a whole number of beats.
2. **Tempo sync:** the loop length is set in bars (1, 2, 4, 8) at the host tempo, read from
   `ProcessContext::transport()`. Without a host tempo, it falls back to a manual BPM parameter.
3. **Loop buffer:** stereo `f32`, allocated in `activate` for the longest loop at the current
   sample rate (60 s maximum, a fixed cap). Nothing is allocated in `process`.
4. **Overdub:** new input is summed into the loop with a feedback parameter (0 to 100 %, 100 %
   keeps everything). Undo restores the previous pass. One level of undo.
5. **Bypass:** when idle the input passes through unchanged, bit for bit. Playback mixes the
   loop with the input under a mix parameter.
6. **Latency:** zero. No footswitch changes the latency.
7. **Persistence:** loop audio is not saved with the session in version 0.1. The parameters
   (loop length, feedback, mix, output gain) are saved.

## Consequences

- Tempo changes after recording don't stretch the loop; the loop length is fixed in samples
  when recording stops. Time-stretching is out of scope for 0.1.
- The 60 s cap bounds memory: about 23 MB of stereo `f32` at 48 kHz.
- Saving audio in sessions is deferred; it would need a separate ADR (size and format).

## Open questions

- Whether the record start should quantise to the next bar or the next beat.
- Whether the editor shows the loop as a waveform (needs a background copy, not in `process`).
