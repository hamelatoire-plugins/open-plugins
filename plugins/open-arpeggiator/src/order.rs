//! The held keys, and the order an arpeggio plays them in. Nothing here allocates, so the audio
//! thread can call all of it.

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

/// The most keys one arpeggio can hold.
pub const MAX_NOTES: usize = 16;
/// The most octaves it can span.
pub const MAX_OCTAVES: usize = 4;

/// A key that is held, with what its notes are played with.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Note {
    /// The MIDI note, 0 to 127.
    pub key: u8,
    /// The MIDI channel, 0 to 15.
    pub channel: u8,
    /// 0 to 1.
    pub velocity: f32,
}

/// The keys held, in the order they were pressed.
#[derive(Debug, Clone, Default)]
pub struct Held {
    notes: [Note; MAX_NOTES],
    len: usize,
}

impl Held {
    pub fn as_slice(&self) -> &[Note] {
        &self.notes[..self.len]
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn clear(&mut self) {
        self.len = 0;
    }

    /// Adds a key at the end. One that is already held moves there, and a full hold drops its oldest.
    pub fn press(&mut self, note: Note) {
        self.release(Some(note.key), Some(note.channel));
        if self.len == MAX_NOTES {
            self.notes.copy_within(1.., 0);
            self.len -= 1;
        }
        self.notes[self.len] = note;
        self.len += 1;
    }

    /// Drops a key. `None` stands for every key or every channel, as CLAP's wildcards do.
    pub fn release(&mut self, key: Option<u8>, channel: Option<u8>) {
        let mut kept = 0;
        for i in 0..self.len {
            let note = self.notes[i];
            if key.is_some_and(|k| k != note.key) || channel.is_some_and(|c| c != note.channel) {
                self.notes[kept] = note;
                kept += 1;
            }
        }
        self.len = kept;
    }
}

/// The note to play, or `None` when no key is held. `position` counts the steps since the pattern
/// started; `song_step` is the step's number in the song, which Random uses instead.
pub fn pick(held: &Held, direction: Direction, octaves: usize, position: u64, song_step: i64, seed: u32) -> Option<Note> {
    let mut keys = held.notes;
    let keys = &mut keys[..held.len];
    if direction != Direction::AsPlayed {
        // By pitch. An unstable sort doesn't allocate, and the channel settles equal keys.
        keys.sort_unstable_by_key(|note| (note.key, note.channel));
    }
    let mut cycle = [Note::default(); MAX_NOTES * MAX_OCTAVES];
    let mut len = 0;
    for octave in 0..octaves.clamp(1, MAX_OCTAVES) as u8 {
        for note in keys.iter() {
            // Above MIDI's top note there is nothing to play, so the cycle is shorter.
            if note.key + 12 * octave <= 127 {
                cycle[len] = Note { key: note.key + 12 * octave, ..*note };
                len += 1;
            }
        }
    }
    cycle[..len].get(cycle_index(direction, position, song_step, len, seed)).copied()
}

/// The place in a cycle of `len` notes that a step lands on. `Up-down` doesn't repeat the top and
/// bottom notes, so it takes `2 * len - 2` steps to come round.
fn cycle_index(direction: Direction, position: u64, song_step: i64, len: usize, seed: u32) -> usize {
    if len <= 1 {
        return 0;
    }
    let len = len as u64;
    let index = match direction {
        Direction::Up | Direction::AsPlayed => position % len,
        Direction::Down => len - 1 - position % len,
        Direction::UpDown => {
            let period = 2 * len - 2;
            let p = position % period;
            p.min(period - p)
        }
        Direction::Random => hash((seed as u64) << 40 ^ song_step as u64) % len,
    };
    index as usize
}

/// SplitMix64's mixing: the random order depends only on the seed and the step.
fn hash(x: u64) -> u64 {
    let x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let x = (x ^ x >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let x = (x ^ x >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ x >> 31
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hold(keys: &[u8]) -> Held {
        let mut held = Held::default();
        for &key in keys {
            held.press(Note { key, channel: 0, velocity: 0.8 });
        }
        held
    }

    fn keys(held: &Held) -> Vec<u8> {
        held.as_slice().iter().map(|n| n.key).collect()
    }

    fn walk(keys: &[u8], direction: Direction, octaves: usize, steps: u64) -> Vec<u8> {
        let held = hold(keys);
        (0..steps).map(|s| pick(&held, direction, octaves, s, s as i64, 7).unwrap().key).collect()
    }

    #[test]
    fn the_held_keys_keep_their_press_order_and_drop_on_release() {
        let mut held = hold(&[60, 64, 67]);
        held.release(Some(64), Some(0));
        assert_eq!(keys(&held), [60, 67]);
        // Pressing a key already held moves it to the end.
        held.press(Note { key: 60, channel: 0, velocity: 0.8 });
        assert_eq!(keys(&held), [67, 60]);
        // The same key on another channel is another key.
        held.release(Some(60), Some(1));
        assert_eq!(keys(&held), [67, 60]);
        held.release(None, None);
        assert!(held.is_empty());
    }

    #[test]
    fn a_full_hold_drops_the_oldest_key() {
        let held = hold(&(40..40 + MAX_NOTES as u8 + 2).collect::<Vec<_>>());
        assert_eq!(held.as_slice().len(), MAX_NOTES);
        assert_eq!(held.as_slice()[0].key, 42);
    }

    #[test]
    fn up_down_and_up_down_go_by_pitch_and_as_played_by_press_order() {
        let pressed = [64, 60, 67];
        assert_eq!(walk(&pressed, Direction::Up, 1, 6), [60, 64, 67, 60, 64, 67]);
        assert_eq!(walk(&pressed, Direction::Down, 1, 6), [67, 64, 60, 67, 64, 60]);
        assert_eq!(walk(&pressed, Direction::UpDown, 1, 8), [60, 64, 67, 64, 60, 64, 67, 64]);
        assert_eq!(walk(&pressed, Direction::AsPlayed, 1, 6), [64, 60, 67, 64, 60, 67]);
        assert_eq!(walk(&[60], Direction::UpDown, 1, 3), [60, 60, 60]);
        assert_eq!(walk(&[60, 64], Direction::UpDown, 1, 4), [60, 64, 60, 64]);
    }

    #[test]
    fn octaves_repeat_the_keys_higher_and_stop_at_the_top_note() {
        assert_eq!(walk(&[60, 64], Direction::Up, 3, 7), [60, 64, 72, 76, 84, 88, 60]);
        assert_eq!(walk(&[60, 64], Direction::Down, 2, 5), [76, 72, 64, 60, 76]);
        assert_eq!(walk(&[110, 120], Direction::Up, 4, 4), [110, 120, 122, 110]);
    }

    #[test]
    fn random_plays_every_key_and_only_depends_on_the_seed_and_the_step() {
        let held = hold(&[60, 62, 64, 65, 67]);
        let run =
            |held: &Held, seed| -> Vec<u8> { (-100..400).map(|s| pick(held, Direction::Random, 1, 0, s, seed).unwrap().key).collect() };
        let notes = run(&held, 1);
        for key in [60, 62, 64, 65, 67] {
            let share = notes.iter().filter(|n| **n == key).count();
            assert!((60..140).contains(&share), "{key} played {share} times out of 500");
        }
        assert_eq!(notes, run(&hold(&[67, 60, 65, 62, 64]), 1), "the press order changed it");
        assert_ne!(notes, run(&held, 2));
    }

    #[test]
    fn no_held_keys_play_nothing() {
        assert_eq!(pick(&Held::default(), Direction::Up, 4, 9, 9, 0), None);
    }
}
