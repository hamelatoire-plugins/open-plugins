---
status: accepted (built)
---

# A first-order all-pass turns the lows, and the user sets it

Two controls, **Phase** (`phase`, -180 to 180 degrees, 0 by default, in whole degrees) and **Phase Frequency** (`phase_frequency`, 20 Hz to 1 kHz, 100 Hz by default), turn B's phase against A's. An amp and its cabinet shift the phase of the lows and hardly touch the rest. A delay moves every frequency by the same time, so it can match one or the other.

- **The filter is one first-order all-pass per channel:** the signal less twice its lows, (s - c) / (s + c). It leaves the highs as they are, turns the lows, and never changes the level.
- **Phase is exact at Phase Frequency.** The filter's corner `c` is worked out from both controls (`turn_gain`). The turn grows below that frequency, up to 180 degrees, and fades out above it: 90 degrees at 100 Hz is 127 at 50 Hz, 53 at 200 Hz and 6 at 2 kHz.
- **Above 0, B is turned ahead of A. Below 0, A is turned ahead instead,** so B falls behind it. A filter of this shape can only turn the lows ahead. It's what **Auto** does with the delay, which holds back whichever channel is early.
- **At 180 it's as good as Invert B,** and at -180 as inverting A. The corner has an upper limit (`MAX_CORNER`), so the filter always settles.
- **At 0 there is no filter,** and the sound is bit for bit what it was, whatever **Phase Frequency** says.
- **A move fades over 10 ms,** as a change of delay or polarity does. The new filter starts from the old one's memory, so it has no silence to settle from.
- **It adds no latency.**
- **Auto doesn't set the phase, and Phase works on top of what Auto found.** Auto listens to the channels before the filters, so moving **Phase** never changes its result.

On a modelled amp (a coupling capacitor at 30 Hz, a cabinet that falls away below 60 Hz, a speaker that does above 4 kHz, 1.2 ms late), the best delay and polarity still lose over 5 dB at some note between 40 Hz and 1.5 kHz when the two are summed. With the phase turned, the worst loss is 0.3 dB.

## Considered Options

- **The other first-order all-pass,** (c - s) / (c + s): it leaves the lows alone and turns the highs over, so every turn of the lows would need **Invert B** as well.
- **A second-order all-pass with a width:** it leaves both ends alone, but it always passes through 180 degrees on the way. Lining up the lows would put the notes just above them out of step, and it's a third control to set by ear.
- **Several filters in a row, for more than 180 degrees:** the modelled amps didn't need it.
- **Only ever filtering B:** B could then be turned ahead but never behind, and an amp's lows are ahead. The user would have to swap the channels.
- **Auto finding the phase too:** one second of sound would have to give a trustworthy phase for each band, and a bass line may hold only a few notes in that time. It can come later, after **Auto** has been checked on real recordings. **Phase** and **Phase Frequency** would keep their meaning.
- **Auto replacing Phase, as it does Delay and Invert B:** the two could then never be used together, and Auto finds nothing to put in Phase's place.

## Consequences

- Below 0, it's A that changes. Neither channel changes level, so it only matters to someone using A alone.
- **Auto** can be misled by the lows this control is for. On the modelled amp, with a sound that has nearly all its energy in the lows, it lined up the turned lows with the wrong delay and polarity, and no phase setting made up for it. Then **Auto** goes off, and the delay is set by hand from the highs first.
- Halfway through a fade between two very different turns, the level of the lows can dip for a few milliseconds.
- The ranges were chosen on models. They need checking by ear on a real DI and amp.
- `a_di_lines_up_with_an_amp_that_no_delay_can_match`, `the_phase_turns_by_the_angle_asked_for_at_the_chosen_frequency`, `turning_the_phase_never_changes_the_level`, `no_turn_is_bit_exact_whatever_the_frequency_even_after_one` and `moving_the_phase_never_clicks` hold all this.
