---
status: accepted (built)
---

# Saturate has three kinds of distortion: tape, a broken speaker and a cassette four-track

A choice in Saturate says what it distorts like. The other settings mean the same for each: the drive is how hard the signal is pushed, the amount blends the result with the clean signal, and the drift moves the drive ([ADR 0019](0019-drift-in-every-module.md)).

- **Tape** is the curve that was there before ([ADR 0008](0008-tape-saturation-oversampled.md)), unchanged.
- **Broken speaker** is a torn cone. Pushed outwards it gives way and sags back, and inwards it hits a stop, so the two halves of the wave break up differently. When the lows push the cone far enough out, it knocks something loose, which rings at 1.35 and 2.9 kHz. How loosely that sits changes at random, 25 times a second, so the knocks aren't all alike. A quiet signal or a high one doesn't shake it.
- **Four-track** is a small cassette recorder with its input turned up too far. The mixer clips with a firm knee, sooner on one side than the other. Then the tape gets the highs lifted by up to 12 dB between 2 and 8 kHz, as a recorder does against hiss, and playback takes the lift off again. So loud highs are crushed and dulled first, while quiet ones come back as they went in.

**Each is as loud as the tape** at a level of 0.25 (-12 dBFS) at any drive, so changing the kind compares the sounds and not their levels. Quieter signals come out louder than with the tape, and louder ones quieter, because both kinds squash more.

**Both add no delay and leave a quiet signal's tone alone,** so they stay in phase with the clean signal in the blend, and the latency is the oversampler's as before ([ADR 0003](0003-module-chain-and-fixed-latency.md)). They run inside the oversampler. A 5 Hz high-pass takes out the offset their uneven curves leave.

**Changing the kind fades** over 20 ms. The one coming in starts from silence.

**The default is the tape,** so projects and presets saved before the choice, which have no value for it, sound the same. The parameter is `sat_kind`, with the values `tape`, `speaker` and `four_track`, all permanent (root ADR 0010). New kinds go at the end. The first five factory presets don't use the new ones; later ones do ([ADR 0010](0010-factory-presets-in-the-editor.md)).

## Considered Options

- **A new module for the broken speaker:** it could then follow the tape, as in a real chain. But the window has no room for an eighth panel, and it would need an oversampler and a latency of its own.
- **The speaker's narrow band as part of its distortion:** a cheap speaker has no lows or highs either, but Tone does that already, with a choice of band.
- **Rattle made of noise:** closer to torn paper, but its level would depend on the sample rate, and a knock that rings already has the buzz.
- **Recordings of real gear, or a trained model:** nearer to one real machine, but far heavier, and what the recordings allow would have to be settled.

## Consequences

- With the new kinds at a high drive, noise and tails in the input come up a lot: 12 to 22 dB from 12 to 24 dB of drive, against the tape's 6 to 12.
- Changing the curves, the levels or the rattle changes how saved projects sound.
- The curve in the window leaves out what depends on the past: the rattle, and the four-track's highs.
