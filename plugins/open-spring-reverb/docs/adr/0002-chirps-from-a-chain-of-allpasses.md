---
status: accepted (built)
---

# 0002: Each echo is a chirp from a chain of allpasses, and the drip is an extra push when a note starts

[ADR 0001](0001-spring-reverb-design.md) chose the model. This records how it's built, and answers the questions ADR 0001 first left open. The code is `src/spring.rs`.

## Context

A click sent down a hanging spring comes back as a series of evenly spaced echoes, each bent into a chirp: the lowest sound arrives first, and sound near the top of the spring's range, 3 to 5 kHz, last. Sound above that travels separately, faster and much quieter. This is from J. Parker, [Efficient Dispersion Generation Structures for Spring Reverb Emulation](https://doi.org/10.1155/2011/646134) (EURASIP 2011, open access), which describes the 2010 model by Välimäki, Parker and Abel. That article isn't free to read, so the numbers here are our own, chosen by measurement, except the shape of the chain.

## Decision

- **Four springs, two a side,** with trips of 39 to 57 ms there and back. Each is a loop: a chain of 80 allpasses `(a + z^-k) / (1 + a z^-k)`, a delay, a gentle damping and a gain. It's heard at the far end, half a trip in. The two of a side pass each other a little sound every trip, which thickens the tail. Mono plays all four.
- **`k` puts the top of the range near 4.3 kHz.** It's a whole number of samples, so the top is 4 kHz at 48 kHz, 4.41 kHz at 44.1 kHz and 4.36 kHz at 96 and 192 kHz. Above it the chain repeats itself, so a steep low-pass takes that away.
- **A second set of loops carries the sound above the range,** at half the trip and half the decay, 13 to 28 dB down. It gives the attack its fizz.
- **Each allpass is a rotation** between the sound and what it holds. That keeps the energy exactly, even while its coefficient moves, so Tension can be automated without the tail growing (`the_springs_never_add_energy_however_the_tension_moves`). The coupling is a rotation too, and every trip loses some, so nothing can run away.
- **Each chain runs as four segments side by side,** each a sample behind the one before. In one piece, every allpass has to wait for the one before it, which leaves the processor idle. Each segment uses the coefficient of the sample it's working on, so the chain gives the same output three samples later, even while Tension moves (`a_chain_in_segments_is_one_in_a_single_piece_a_little_later`), and the loop's delay is three samples shorter. The plugin takes 1.3% of an Apple M1 core at 48 kHz, where it took 2.2%.
- **Tension sets the chirp and the brightness together:** the coefficient from 0.35 to 0.77, and the low-pass from half the range to nearly all of it. The highest sound heard arrives about 1 ms after the lowest at 0%, 9 ms at 50% and more than 13 ms at 100%. The time between echoes doesn't move.
- **Tension doesn't change Decay.** On a real tank a tighter spring rings less, but then the Decay knob would no longer be true.
- **Drip is a push into the springs, not a stage of its own.** Where the level jumps, the sound above 1.5 kHz goes in again up to five times as loud, with three quick repeats over 25 ms, as loose coils do. The springs then chirp it. It follows the jump and not the level, so a quiet note drips like a loud one, and a held note not at all.
- **Decay is the RT60 of the range a guitar plays in** (measured from 200 Hz to 1 kHz). Sound at 3 kHz dies in 0.7 of it.
- **The mix is the family's:** both sounds are at full level at 50%. The wet level is corrected for half of what Decay adds, in dB.

## Considered Options

- **The article's cheaper chain,** a quarter of the rate with the lows split off. It saves most of the multiplications, but its split leaves a notch in the tail, and running the four springs side by side already keeps the cost down.
- **Fractional `k`,** for the same top at every sample rate. It needs another filter in every stage, for a difference of a tone.
- **A recording of a real tank, convolved.** It can't change its tension or its decay, and it needs a recording we may share.

## Consequences

- Each trip chirps the sound again, so the echoes blur into a tail by themselves. There is no diffuser.
- The first echo comes about 20 ms after the note, as it does from a real tank. The dry sound is never delayed.
- The tests measure the chirp, decay, drip, level, stability and clicks. They can't say whether it sounds like a tank: that needs a listening check.
