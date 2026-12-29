---
status: accepted (built)
---

# Clean lows below a crossover, off by default

Driven hard, a saturator turns a bass's lowest notes to mud and lets them modulate everything above them. **Clean Lows** (`clean_lows`) splits the input at a crossover (`clean_lows_hz`, "Below" in the window, 50 to 500 Hz, 150 Hz by default). What's below it skips the curve and comes back clean, and the rest is saturated as before. The idea comes from the bass overdrive and the fuzz in Open Bass Pedalboard.

- **Off by default.** A session, preset or automation lane from before sounds the same, bit for bit (`with_the_clean_lows_off_the_sound_is_bit_for_bit_the_old_one`), and the factory presets leave it off.
- **The split is `CleanLows` in `crates/crossover`,** shared with Open NAM Player: a fourth-order Linkwitz-Riley crossover, whose bands are in phase and add up flat. It switches over 30 ms.
- **The lows skip the whole wet path:** the emphasis, the drive, the curve, the DC filter and the auto gain. So Drive changes the dirt over the bass and not the bass (`drive_and_auto_gain_leave_the_level_of_the_clean_lows_alone`). They are delayed by the oversampling latency ([ADR 0004](0004-half-band-oversampling.md)), which stays as it was.
- **The dry signal for Mix is the two bands added back together,** delayed as much. That turns its phase as the crossover does, so no Mix setting comb-filters (`the_clean_lows_line_up_with_the_rest_and_the_dry_signal`).
- **Output still sets the level of everything.**

## Considered Options

- **Emphasis alone** ([ADR 0005](0005-emphasis-tilt.md)): a gentle tilt keeps the lows cleaner, but never clean. It stays, and shapes what's above the crossover.
- **Subtracting a low-pass from the input,** as the pedalboard's NAM Amp does: the rest is then 3.5 dB too loud at the crossover, in the opposite phase to the lows, and saturating it breaks the balance.
- **A level for the lows:** Output, Drive and Auto Gain already set the balance.

## Consequences

- With Clean Lows on, the sound's phase turns around the crossover, even with Mix at 0.
- With Auto Gain off, the rest gets louder with Drive and the lows don't.
- The DC filter turns the phase of what's just above the crossover a little, 11° at 50 Hz and 4° at 150 Hz. The lows don't get that turn, which costs less than 0.2 dB at the crossover.
- The transfer curve and the harmonics show what the curve does at the input's level, lows included, so with a bass they show more dirt than is heard.
- It has been measured, not heard.
