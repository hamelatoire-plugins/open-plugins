//! What the family's compressors share (ADR 0005), each block tested on its own:
//!
//! - [`detector`]: how loud a signal is, in decibels (peak or RMS), and stereo linking.
//! - [`gain_computer`]: the static curve, from a level to the gain reduction it calls for.
//! - [`shaper`]: a saturation curve with odd and even harmonics, antialiased.
//!
//! The attack and release differ between the plugins, so each keeps its own `envelope.rs`, built
//! on [`coefficient`]. Nothing here allocates.

pub mod detector;
pub mod gain_computer;
pub mod shaper;

/// The quietest level the detector reports, in dB. Silence reads as this rather than -∞.
pub const FLOOR_DB: f32 = -120.0;

/// A level in decibels from a linear amplitude.
pub fn gain_to_db(gain: f32) -> f32 {
    if gain <= 1e-6 {
        FLOOR_DB
    } else {
        (20.0 * gain.log10()).max(FLOOR_DB)
    }
}

/// A linear amplitude from a level in decibels.
pub fn db_to_gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

/// A level in decibels from a power (a squared amplitude).
pub fn power_to_db(power: f32) -> f32 {
    if power <= 1e-12 {
        FLOOR_DB
    } else {
        (10.0 * power.log10()).max(FLOOR_DB)
    }
}

/// The one-pole coefficient for a time constant, at a sample rate. Zero for no smoothing.
pub fn coefficient(time_ms: f32, sample_rate: f32) -> f32 {
    if time_ms <= 0.0 {
        0.0
    } else {
        (-1.0 / (time_ms * 0.001 * sample_rate)).exp()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_decibels() {
        assert!((gain_to_db(1.0)).abs() < 1e-6);
        assert!((gain_to_db(0.5) + 6.0206).abs() < 1e-3);
        assert!((db_to_gain(-6.0206) - 0.5).abs() < 1e-4);
        assert!((power_to_db(0.25) - gain_to_db(0.5)).abs() < 1e-4);
        assert_eq!(gain_to_db(0.0), FLOOR_DB);
        assert_eq!(power_to_db(0.0), FLOOR_DB);
    }

    // Without this, `assert_no_alloc` checks nothing.
    #[global_allocator]
    static ALLOCATOR: nice_assert_no_alloc::AllocDisabler = nice_assert_no_alloc::AllocDisabler;

    #[test]
    fn processing_never_allocates() {
        use detector::{link, Detection, LevelDetector};
        nice_assert_no_alloc::assert_no_alloc(|| {
            let mut detectors = [LevelDetector::new(48_000.0), LevelDetector::new(48_000.0)];
            for i in 0..10_000 {
                let x = (i % 100) as f32 / 50.0 - 1.0;
                for d in &mut detectors {
                    d.set_mode(if i % 2 == 0 { Detection::Peak } else { Detection::Rms });
                }
                let mut levels = [detectors[0].process(x), detectors[1].process(-0.5 * x)];
                link(&mut levels, 0.5);
                let curve = gain_computer::GainComputer { threshold_db: -20.0, ratio: 4.0, knee_db: (i % 12) as f32 };
                assert!(db_to_gain(curve.gain_reduction(levels[0])) <= 1.0);
                if i % 1_000 == 0 {
                    detectors[0].reset();
                }
            }
        });
    }
}
