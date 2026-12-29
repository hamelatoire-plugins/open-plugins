//! The random offsets that humanize a note (ADR 0002).
//!
//! Every offset comes from a hash of the seed, the note and how many notes have come before
//! it, never from a generator that advances on its own. The same input therefore always
//! gives the same output, in every host and on every replay.

/// An offset in `-1.0..=1.0` for one note: `purpose` picks which of the note's values it
/// is (ADR 0002), so velocity, timing and length don't move together.
pub fn offset(seed: u32, note: u8, count: u32, purpose: u32) -> f32 {
    let mut h = (seed as u64) ^ ((note as u64) << 32) ^ ((count as u64) << 40) ^ ((purpose as u64) << 56);
    // SplitMix64 finaliser: every input bit reaches every output bit.
    h = h.wrapping_add(0x9E37_79B9_7F4A_7C15);
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 31;
    // The top 24 bits as a fraction in 0..1, then mapped to -1..1.
    let unit = (h >> 40) as f32 / (1u32 << 24) as f32;
    unit * 2.0 - 1.0
}

/// Purpose tags for [`offset`].
pub const PURPOSE_VELOCITY: u32 = 1;
pub const PURPOSE_TIMING: u32 = 2;
pub const PURPOSE_LENGTH: u32 = 3;

/// The same as [`offset`] but in `0.0..=1.0`, for what can only be added: a delay or a longer note
/// (ADR 0003).
pub fn amount(seed: u32, note: u8, count: u32, purpose: u32) -> f32 {
    (offset(seed, note, count, purpose) + 1.0) * 0.5
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_inputs_give_the_same_offset() {
        assert_eq!(offset(7, 40, 3, PURPOSE_VELOCITY), offset(7, 40, 3, PURPOSE_VELOCITY));
    }

    #[test]
    fn offsets_stay_in_range_and_centre_on_zero() {
        let mut sum = 0.0f64;
        let mut min = f32::MAX;
        let mut max = f32::MIN;
        let n = 20_000u32;
        for count in 0..n {
            let v = offset(1, (count % 128) as u8, count, PURPOSE_VELOCITY);
            assert!((-1.0..=1.0).contains(&v), "{v} out of range");
            sum += v as f64;
            min = min.min(v);
            max = max.max(v);
        }
        assert!((sum / n as f64).abs() < 0.02, "mean {}", sum / n as f64);
        assert!(min < -0.9 && max > 0.9, "does not span the range: {min}..{max}");
    }

    #[test]
    fn velocity_timing_and_length_do_not_move_together() {
        let n = 20_000u32;
        let purposes = [PURPOSE_VELOCITY, PURPOSE_TIMING, PURPOSE_LENGTH];
        for (a, b) in [(0, 1), (0, 2), (1, 2)] {
            let of = |i: usize, count| offset(1, 60, count, purposes[i]) as f64;
            // The offsets spread evenly over -1 to 1, so their variance is a third.
            let correlation = (0..n).map(|count| of(a, count) * of(b, count)).sum::<f64>() / n as f64 * 3.0;
            assert!(correlation.abs() < 0.03, "{} and {} correlate by {correlation}", purposes[a], purposes[b]);
        }
    }

    #[test]
    fn amounts_are_never_negative() {
        for count in 0..20_000 {
            let v = amount(1, 60, count, PURPOSE_TIMING);
            assert!((0.0..=1.0).contains(&v), "{v} out of range");
        }
    }

    #[test]
    fn a_different_seed_or_note_gives_a_different_offset() {
        let a = offset(1, 60, 0, PURPOSE_VELOCITY);
        assert_ne!(a, offset(2, 60, 0, PURPOSE_VELOCITY));
        assert_ne!(a, offset(1, 61, 0, PURPOSE_VELOCITY));
        assert_ne!(a, offset(1, 60, 1, PURPOSE_VELOCITY));
    }
}
