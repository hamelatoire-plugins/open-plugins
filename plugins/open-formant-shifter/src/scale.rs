//! The scales the harmony can snap to (ADR 0015). Nothing here allocates.

use nice_plug::prelude::Enum;

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scale {
    #[id = "major"]
    #[name = "Major"]
    Major,
    #[id = "minor"]
    #[name = "Minor"]
    Minor,
    #[id = "harmonic-minor"]
    #[name = "Harmonic minor"]
    HarmonicMinor,
    #[id = "major-pentatonic"]
    #[name = "Major pentatonic"]
    MajorPentatonic,
    #[id = "minor-pentatonic"]
    #[name = "Minor pentatonic"]
    MinorPentatonic,
    #[id = "blues"]
    #[name = "Blues"]
    Blues,
}

impl Scale {
    /// The steps above the key, in semitones.
    fn steps(self) -> &'static [i32] {
        match self {
            Scale::Major => &[0, 2, 4, 5, 7, 9, 11],
            Scale::Minor => &[0, 2, 3, 5, 7, 8, 10],
            Scale::HarmonicMinor => &[0, 2, 3, 5, 7, 8, 11],
            Scale::MajorPentatonic => &[0, 2, 4, 7, 9],
            Scale::MinorPentatonic => &[0, 3, 5, 7, 10],
            Scale::Blues => &[0, 3, 5, 6, 7, 10],
        }
    }

    /// The scale's note nearest `note`, both MIDI numbers, with `key` from 0 (C) to 11 (B).
    /// Halfway between two, it's the lower one, so four semitones up is always a third.
    pub fn nearest(self, key: i32, note: i32) -> i32 {
        let steps = self.steps();
        let holds = |n: i32| steps.contains(&(n - key).rem_euclid(12));
        (0..12).flat_map(|d| [note - d, note + d]).find(|&n| holds(n)).unwrap_or(note)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_semitones_up_is_a_third_on_every_note_of_the_major_scale() {
        // C D E F G A B, and the third above each.
        let thirds = [(60, 64), (62, 65), (64, 67), (65, 69), (67, 71), (69, 72), (71, 74)];
        for (note, third) in thirds {
            assert_eq!(Scale::Major.nearest(0, note + 4), third, "above {note}");
        }
    }

    #[test]
    fn a_note_in_the_scale_stays_and_the_key_moves_the_scale() {
        assert_eq!(Scale::Major.nearest(0, 64), 64);
        assert_eq!(Scale::Major.nearest(2, 65), 64, "F isn't in D major: E and F# are as near, so the lower");
        assert_eq!(Scale::MinorPentatonic.nearest(4, 54), 55, "F# to G in E minor pentatonic");
    }
}
