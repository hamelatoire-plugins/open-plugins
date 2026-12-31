---
status: accepted (built)
---

# Characters: four more ways to compress

**A Character choice adds an optical, a FET, a VCA and a valve compressor beside the clean one of ADR 0003. Saturation sets how much of the character's harmonics there is, and Compression compresses more while the loudness stays about the same. Clean stays the default, and with both new knobs at zero its output is bit for bit what v0.8.0 made. None of it adds latency.**

The names describe a kind of circuit, never a brand or a model, as in Open Channel Strip's ADR 0009.

## The characters

Each one is a `Profile` of numbers in `src/characters.rs`:

| | Measures | Detector | Knee | Attack | Release | Saturation at full amount |
|---|---|---|---|---|---|---|
| **Clean** | the input | the Detection setting | the knob | the knob | the knob, or ADR 0004's two stages | odd only |
| **Optical** | the output | RMS | the knob + 6 dB | the knob | half at the knob's time, half 4 to 20 times slower | light, mostly even |
| **FET** | the output | peak | a quarter of the knob | the knob | 70% at the knob's time, 30% 1 to 6 times slower | strong, odd with some even |
| **VCA** | the input | RMS | half the knob | faster on bigger jumps: twice as fast 10 dB away | a steady 10 dB per release time | the lightest |
| **Valve** | the output | RMS | the knob + 12 dB | the knob | all of it 1 to 4 times slower | the most even |

- **The knobs keep their meaning.** A character never scales the attack or release time behind the knob, so the time shown is the time you get. Times that suit each kind are in four factory presets: Optical Voice, FET Drums, VCA Punch and Valve Glue.
- **A release that slows down does so with a memory,** which fills while it compresses and fades while it doesn't. It fills over 2 s for optical, 0.3 s for FET and 1 s for valve, and is full at 6 dB of reduction.
- **Auto release** gives a character its own typical time in place of the Release knob: 60, 100, 150 and 300 ms in the table's order. The rest of its release is the same.
- **The Detection choice is dimmed** with a character that has its own detector, and the one it uses is lit.

Time for the reduction to fall to a tenth, with Release at 100 ms:

| | After a 50 ms hit | After 4 s |
|---|---:|---:|
| Clean | 230 ms | 230 ms |
| VCA | 188 ms | 188 ms |
| FET | 409 ms | 670 ms |
| Valve | 366 ms | 911 ms |
| Optical | 1.2 s | 2.9 s |

## Measuring the output

Three of the characters measure their own output, which ADR 0003 turned down for the clean one. Its three reasons are answered here, not ignored:

- **The curve depending on the times:** each sample's reduction is solved together with the output it leads to, in closed form (`Feedback::solve`). So it settles on one curve whatever the times, the editor draws that curve, and nothing rings at fast attacks. The loop settles faster the higher the ratio, so its attack is slowed by as much, and the Attack knob means the same everywhere.
- **High ratios:** the loop stops at 20:1. Higher settings, ∞:1 among them, act as 20:1, which the drawn curve shows.
- **Lookahead:** what is measured is the undelayed key with the reduction so far added to it, not the delayed output. Lookahead and the external sidechain both work as they do with Clean.

The threshold and knee then sit on the output's level, which climbs through the knee slowly. That stretches the knee upwards, so the ratio grows with the level, most of all with the valve.

## Saturation

It uses Open Channel Strip's curve, now `Shaper` in `crates/dynamics`, after the gain reduction and the Compression knob's match, and before the makeup. So neither the makeup nor a harder compression changes its colour.

- **Aliasing** is kept down by averaging the curve over each step, as in the strip's ADR 0007, with no oversampling and so no latency. A 7 kHz tone at -12 dBFS and full saturation leaves its loudest alias at -45 dB (valve), -50 (FET), -55 (optical), -61 (clean) and -77 (VCA). At half, the worst is -60 dB.
- **Only what the curve adds goes through that averaging** and the 8 Hz filter for the even harmonics' offset. The sound passes beside them, so a little saturation loses no treble and lines up with the dry sound at any Mix.
- **The level holds** for a -12 dBFS peak. Quieter sounds rise by up to 3.5 dB at full, and louder ones round off.

## Compression

The knob lowers the threshold by up to 30 dB. To hold the loudness, the compressor also works out the reduction there would be with the knob at zero, and compares the energy of both, K-weighted. The difference is made up.

The comparison looks back 10 ms at first and 30 ms after a setting moves, growing to 3 s of sound. In silence it waits. On made-up drums, voice and mix, at three levels, half and full Compression settle within 0.6 dB of the loudness at zero. In the first second they're at most 2.2 dB quieter and 1.1 dB louder.

ADR 0005 turned down measuring for Auto makeup, because it moves while playing. Here only the difference between two reductions is measured, and that moves far less than the sound does. A guess from the curve alone, which wouldn't move, came out up to 10 dB too loud on drums, which are over before the reduction gets as deep as the curve says.

Auto makeup keeps ADR 0005's formula, on the character's curve with Compression at zero.

## Open Multiband Compressor

It should have the characters and the saturation, one choice for all bands, but not yet. The order: the owner settles these by ear, then `characters.rs`, `feedback.rs`, `programme.rs` and `saturation.rs` move to `crates/dynamics` (root ADR 0005). A choice per band would be four more controls in a full window, with little to gain. The Compression knob fits it less: a match in each band would undo the balance the bands are there to change.

## Considered Options

- **Modelling circuits:** it would mean picking models to copy. The profiles aim at how each kind behaves.
- **Scaling the knobs to each kind's range,** so FET would be fast at once: the host would then show a time that isn't the one in use.
- **Feedback from the last sample's reduction:** simpler, but it rings at fast attacks and high ratios.
- **Oversampling the saturation:** fewer aliases, but latency, which only Lookahead may add (ADR 0007).
- **Compression as makeup for a fixed amount:** steady, but right for one level of input only.

## Consequences

- **The IDs `character`, `saturation` and `compression`, the variants' IDs and their order are saved.** The profiles' numbers are too, in effect: once released, add a character rather than retune one.
- With Compression up, a bounce that starts in another place can differ by a dB or so until the match settles. For a level that never moves, lower Threshold and set Makeup instead.
- Turning Compression down can dip for a second or two with the slow releases, while the reduction lets go.
- `src/character_tests.rs` measures all of this, and `clean_with_the_new_knobs_at_zero_is_bit_for_bit_the_old_compressor` holds the old sound.
- None of this has been judged by ear yet: the checks are in `docs/roadmap.md`.
