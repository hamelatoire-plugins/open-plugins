//! The order an arpeggio plays the held notes in. Pure functions, no state, so the audio
//! thread can call them without allocating.

use nice_plug::prelude::Enum;

/// How the held notes are walked through.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    #[id = "up"]
    #[name = "Up"]
    Up,
    #[id = "down"]
    #[name = "Down"]
    Down,
    #[id = "up-down"]
    #[name = "Up-down"]
    UpDown,
    #[id = "as-played"]
    #[name = "As played"]
    AsPlayed,
    #[id = "random"]
    #[name = "Random"]
    Random,
}

/// The most notes one arpeggio can hold.
pub const MAX_NOTES: usize = 16;

/// The position in the cycle that step `step` lands on, for a cycle of `len` notes.
/// `Up-down` walks up then down again without repeating the top and bottom notes, so
/// it has `2 * len - 2` positions (and `1` when only one note is held).
pub fn cycle_index(direction: Direction, step: usize, len: usize, seed_index: usize) -> usize {
    if len == 0 {
        return 0;
    }
    match direction {
        Direction::Up | Direction::AsPlayed => step % len,
        Direction::Down => len - 1 - (step % len),
        Direction::UpDown => {
            if len == 1 {
                return 0;
            }
            let period = 2 * len - 2;
            let p = step % period;
            if p < len {
                p
            } else {
                period - p
            }
        }
        Direction::Random => hash(seed_index as u64 ^ (step as u64).wrapping_mul(0x9E37_79B9)) as usize % len,
    }
}

/// A small integer hash, so the random order is the same from the same seed and step.
fn hash(mut x: u64) -> u64 {
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^= x >> 33;
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    fn walk(d: Direction, len: usize, steps: usize) -> Vec<usize> {
        (0..steps).map(|s| cycle_index(d, s, len, 7)).collect()
    }

    #[test]
    fn up_and_down_walk_the_notes_in_order() {
        assert_eq!(walk(Direction::Up, 3, 6), vec![0, 1, 2, 0, 1, 2]);
        assert_eq!(walk(Direction::Down, 3, 6), vec![2, 1, 0, 2, 1, 0]);
    }

    #[test]
    fn up_down_does_not_repeat_the_ends() {
        assert_eq!(walk(Direction::UpDown, 3, 8), vec![0, 1, 2, 1, 0, 1, 2, 1]);
        assert_eq!(walk(Direction::UpDown, 1, 3), vec![0, 0, 0]);
    }

    #[test]
    fn random_stays_in_range_and_repeats_from_the_same_seed() {
        for step in 0..200 {
            let a = cycle_index(Direction::Random, step, 5, 42);
            assert!(a < 5);
            assert_eq!(a, cycle_index(Direction::Random, step, 5, 42));
        }
    }

    #[test]
    fn an_empty_cycle_plays_index_zero() {
        for d in [Direction::Up, Direction::Down, Direction::UpDown, Direction::Random] {
            assert_eq!(cycle_index(d, 9, 0, 0), 0);
        }
    }
}
