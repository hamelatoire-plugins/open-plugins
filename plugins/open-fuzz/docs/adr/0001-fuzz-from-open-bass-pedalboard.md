---
status: accepted
---

# A standalone fuzz, ported from Open Bass Pedalboard

Open Fuzz is the fuzz from Open Bass Pedalboard (ADR 0018 there, with the bias from ADR 0036 there and the anti-aliasing from ADR 0025 and ADR 0053), on its own as a VST3 and CLAP plugin. An Audio Unit through clap-wrapper, as in Open Bitcrusher (ADR 0012 there), is planned and not built.

## What it is

- A transistor-style asymmetric clipper (`fuzz_curve`, soft on the positive side, hard at -0.75 on the negative), run through first-order ADAA and a 2x polyphase IIR half-band (`Oversampler`, 3 samples of latency).
- **Bias** (`bias`, 0 to 100 %, default 100 %): the coupling capacitor's charge follows the clipper's output, 5 ms up and 250 ms down, and shifts the operating point, so a loud note sags and a decaying one sputters. At 0 the clipper is the static curve. A low-pass at 9 kHz after the clip keeps the even harmonics the bias adds from folding back.
- Fuzz, Tone (a low-pass from 500 Hz to 8 kHz), Blend (clean fundamental below 250 Hz under the fuzz) and Level.
- A constant latency of 3 samples, the oversampler's, reported from `activate`. Off, the fuzz is a bit-exact bypass delayed by the same 3 samples: CLAP forbids a latency change outside `activate`, so the footswitch can't be allowed to change it. Leaving it unreported would put the track 3 samples late in the host.
- No NaNs or denormals out.

## Why a separate plugin

The pedalboard is one plugin with seven slots. A fuzz on its own is what a bass player puts in front of an amp, so it is one plugin per effect, like the other Open plugins in this group.

## Built in this first version

The DSP, the parameters and the plugin shell. The library builds and its tests cover the bypass, the latency, the footswitch's fade, finite output at the extremes and the bias changing a steady note. There is no editor yet: the plugin has no window, so it is driven from the host's generic parameter view.

## Next

1. The editor: a stompbox per the pedalboard's fuzz, with the knobs, the footswitch and the bias display (ADR 0014 and ADR 0068 there for the layout and colour rules).
2. Per-sample smoothing of the knobs, as the pedalboard does, instead of one value per block.
3. More tests ported from the pedalboard's `src/effects.rs` (aliasing and level tests named in ADR 0036 and ADR 0052 there), and a `processing_never_allocates` check.
4. Listen on a real bass. The tests check the levels, the aliasing and the stability; not how it sounds.
