//! Chord shapes and voicings. Pure functions with no state, so the plugin and the tests share them.

use nice_plug::prelude::Enum;

/// The most notes a chord can have: the longest shape below, with room to spare.
pub const MAX_NOTES: usize = 6;

/// The chord shapes, as semitones above the root.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    #[id = "major"]
    #[name = "Major"]
    Major,
    #[id = "minor"]
    #[name = "Minor"]
    Minor,
    #[id = "dom7"]
    #[name = "Dominant 7"]
    Dominant7,
    #[id = "maj7"]
    #[name = "Major 7"]
    Major7,
    #[id = "min7"]
    #[name = "Minor 7"]
    Minor7,
    #[id = "sus2"]
    #[name = "Sus 2"]
    Sus2,
    #[id = "sus4"]
    #[name = "Sus 4"]
    Sus4,
    #[id = "power"]
    #[name = "Power 5"]
    Power,
}

impl Quality {
    /// The intervals above the root, in semitones, lowest first.
    pub fn intervals(self) -> &'static [u8] {
        match self {
            Quality::Major => &[0, 4, 7],
            Quality::Minor => &[0, 3, 7],
            Quality::Dominant7 => &[0, 4, 7, 10],
            Quality::Major7 => &[0, 4, 7, 11],
            Quality::Minor7 => &[0, 3, 7, 10],
            Quality::Sus2 => &[0, 2, 7],
            Quality::Sus4 => &[0, 5, 7],
            Quality::Power => &[0, 7],
        }
    }
}

/// A chord's notes, lowest first. Copied out of the plugin so it can be kept while it sounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Voicing {
    notes: [u8; MAX_NOTES],
    len: usize,
}

impl Voicing {
    pub fn notes(&self) -> &[u8] {
        &self.notes[..self.len]
    }
}

/// The chord on `root` (a MIDI note) in the given shape.
///
/// `inversion` moves the lowest notes up an octave, one at a time, so 1 puts the root on top.
/// `octave` shifts the whole chord by octaves. Notes that fall outside the MIDI range 0 to 127
/// are dropped, so a low bass note with a large inversion can't wrap around.
pub fn voicing(root: u8, quality: Quality, inversion: u8, octave: i32) -> Voicing {
    let mut out = Voicing {
        notes: [0; MAX_NOTES],
        len: 0,
    };
    let intervals = quality.intervals();
    let inversion = (inversion as usize).min(intervals.len() - 1);
    for (i, &interval) in intervals.iter().enumerate() {
        // Each inverted note moves up an octave, so it sounds after the notes below it.
        let shift = if i < inversion { 12 } else { 0 };
        let note = root as i32 + interval as i32 + shift + 12 * octave;
        if (0..=127).contains(&note) && out.len < MAX_NOTES {
            out.notes[out.len] = note as u8;
            out.len += 1;
        }
    }
    // Inverted notes went up, so sort them back into pitch order.
    out.notes[..out.len].sort_unstable();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn major_triad_sits_on_the_root() {
        let v = voicing(48, Quality::Major, 0, 0);
        assert_eq!(v.notes(), &[48, 52, 55]);
    }

    #[test]
    fn every_quality_starts_with_its_root() {
        for q in [
            Quality::Major,
            Quality::Minor,
            Quality::Dominant7,
            Quality::Major7,
            Quality::Minor7,
            Quality::Sus2,
            Quality::Sus4,
            Quality::Power,
        ] {
            assert_eq!(q.intervals()[0], 0, "{q:?} must start on the root");
            assert!(q.intervals().len() <= MAX_NOTES);
        }
    }

    #[test]
    fn first_inversion_moves_the_root_to_the_top() {
        let v = voicing(48, Quality::Major, 1, 0);
        assert_eq!(v.notes(), &[52, 55, 60]);
    }

    #[test]
    fn inversion_stops_at_the_last_note() {
        // Past the chord's length it stays at the last inversion, not off the end.
        let v = voicing(48, Quality::Power, 5, 0);
        assert_eq!(v.notes(), &[55, 60]);
    }

    #[test]
    fn octave_shifts_the_whole_chord() {
        let v = voicing(36, Quality::Minor, 0, 1);
        assert_eq!(v.notes(), &[48, 51, 55]);
    }

    #[test]
    fn notes_above_127_are_dropped() {
        let v = voicing(120, Quality::Major, 0, 1);
        assert!(v.notes().is_empty());
        let v = voicing(120, Quality::Major, 0, 0);
        assert_eq!(v.notes(), &[120, 124, 127]);
    }

    #[test]
    fn notes_below_zero_are_dropped() {
        // A root of 5 dropped an octave is -7, -3 and 0: only the last survives.
        let v = voicing(5, Quality::Major, 0, -1);
        assert_eq!(v.notes(), &[0]);
        let v = voicing(0, Quality::Major, 0, -1);
        assert!(v.notes().is_empty());
    }
}
