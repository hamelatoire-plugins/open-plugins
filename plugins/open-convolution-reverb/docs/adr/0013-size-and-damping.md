---
status: accepted (built)
---

# Size stretches the response, and Damping shortens its highs

Two more controls shape the response in the loader, before the engine is built. At their defaults they aren't applied at all.

- **Size** (`size`, 50 to 200%, 100% by default, in the middle of the knob) stretches the response, as if the room were that much larger: echoes come later, the reverb lasts longer and the room's resonances move down. It's one resampling, from the file's own rate straight to the stretched response at the session's rate, so a file with a higher rate keeps its highs when it's stretched. The level is corrected by the square root of the size, so the reverb is as loud at every size with **Normalize** off.
- **Damping** (`damping`, 0 to 100%, 0 by default) makes the highs die away sooner. The highest frequencies last 1 - 0.9 × Damping of the reverb time Decay leaves, so a tenth at 100%. Half of the extra fading is reached at 4 kHz, about a sixteenth of it at 1 kHz, and below 200 Hz there's almost none. `src/damping.rs` applies it to overlapping frames of 21 ms, turning each one's spectrum down a little more than the last. It starts from **Start**, like Decay.

The order is Size, Decay, Damping, Start and Length, then Normalize. Decay's reverb time is measured after Size, so both stay shares of what Size gives.

The waveform's peaks are now taken from the response the loader prepared, since Damping isn't one gain that the editor could draw by itself.

## Considered Options

- **Damping as a low-pass filter on the reverb:** High cut does that already. It darkens the whole reverb alike, where a room starts bright and darkens as it rings.
- **Damping with a low-pass whose cutoff falls over time:** cheaper, but the shape of the filter sets how fast each frequency dies away. With frames each frequency gets the rate it should have.
- **A Damping frequency of its own:** one more knob for a small gain. It can be added later.
- **Size without moving the resonances,** by stretching time alone: it smears the first echoes, which are what makes a room's size heard.
- **Size down to 25% or up to 400%:** past an octave the highs of a stretched file are missing, and a shrunk one uses four times as much of the file.

## Consequences

- Turning either knob prepares the response again off the audio thread, with a crossfade, as Decay does. For ten seconds of stereo at 48 kHz, Damping takes about 30 ms and Size 270 ms; at 192 kHz, Size takes a second (`time_to_prepare_ten_seconds`, an ignored test). They're for setting a room, not for riding with automation.
- The loader keeps up to 20.5 s of the file, since that's what ten seconds need at 50%.
- A stretched response is darker: at 200%, a 48 kHz file has nothing above 12 kHz. Loaded at 96 kHz, it does.
- The window is wider, 1000 by 540 points and at least 920 by 500, for the two knobs.
