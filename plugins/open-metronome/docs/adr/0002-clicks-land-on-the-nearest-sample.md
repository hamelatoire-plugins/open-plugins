---
status: accepted (built)
---

# Clicks land on the sample nearest the beat

`src/clock.rs` finds every click from the song position the host gives at the start of each block. A click goes on the sample nearest its place in the song, at any block size.

- **The host's position is always right.** The clock reads it again at each block, so it can't drift.
- **Clicks are counted from the host's bar.** A new time signature starts where the host says its bar does, and a host that never moves its bar still gets the right beats.
- **A position close to where the last block ended follows on from it.** Clicks already played aren't repeated, and one that a tempo change skipped plays at once. Close means within the block's own length, and never more than an eighth of a quarter note. Anything further is a jump: the clicks in between are dropped.
- **After a jump, a click up to a sample behind still plays.** A host that loops on whole samples can land that far past the loop's start.
- **A block may run over the loop's end.** If the host gives the loop's range, the clock turns round inside the block.
- **Two clicks within two samples across a jump are one.** Without the loop's range, a loop's end and start can otherwise both click.
- **The own clock starts on beat one** each time it takes over, and keeps its place in the bar when its number of beats changes.
- **Half samples round down,** with a margin of a thousandth of a sample. A sixteenth at 120 BPM and 44.1 kHz is 5,512.5 samples, and a rounding error in the host's position would otherwise move clicks between two samples.

The tests in `src/clock/tests.rs` hold each of these, in blocks of 512, 1, 441 and 4,096 samples and in mixed sizes.

## Consequences

- **Tempo automation inside a block:** nice-plug gives the tempo at the block's start only. A click in that block is out by what the tempo does before it, which is nothing where a host changes tempo between blocks. `a_tempo_ramp_inside_the_blocks_neither_drops_nor_doubles_a_click` bounds it.
- **A time signature that changes inside a block** is known from the next one, so a click before that can have the old grid.
- **A jump shorter than the margin** isn't seen as one, so a loop shorter than about an eighth of a quarter note can lose clicks unless the host gives its range.
