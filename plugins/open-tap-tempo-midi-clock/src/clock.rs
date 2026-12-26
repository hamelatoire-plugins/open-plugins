//! Where MIDI clock's ticks fall. MIDI clock is 24 pulses per quarter note.

pub const PULSES_PER_QUARTER: f64 = 24.0;

/// Seconds between two MIDI clock pulses at `bpm`.
pub fn pulse_seconds(bpm: f64) -> f64 {
    60.0 / (bpm * PULSES_PER_QUARTER)
}

/// The sample offsets, within a block, of the pulses that fall in it. `next_pulse` is the sample
/// at which the next pulse is due, measured from the block's start (it may be negative, meaning
/// it is already past); `period` is the pulse length in samples. Calls `emit` once per pulse.
/// Returns the sample of the next pulse after the block.
pub fn pulses_in_block(
    block_len: usize,
    mut next_pulse: f64,
    period: f64,
    mut emit: impl FnMut(usize),
) -> f64 {
    while next_pulse < block_len as f64 {
        if next_pulse >= 0.0 {
            emit(next_pulse as usize);
        }
        next_pulse += period;
    }
    next_pulse - block_len as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quarter_note_at_120_is_24_pulses() {
        let period = pulse_seconds(120.0) * 48_000.0;
        let mut count = 0;
        let mut next = 0.0;
        for _ in 0..(48_000 / 512 + 1) {
            let mut seen = 0;
            next = pulses_in_block(512, next, period, |_| seen += 1);
            count += seen;
        }
        // One second at 120 BPM is two quarter notes, so 48 pulses (up to rounding of the block).
        assert!((count as i64 - 48).abs() <= 1, "got {count}");
    }
}
