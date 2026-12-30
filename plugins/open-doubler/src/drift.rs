//! The random drift of a voice's timing and pitch, as a second take would have (ADR 0002).
//!
//! It's a function of the song's position and nothing else: random points a fixed time apart, joined
//! by smooth curves. So it's the same each time the same part of the song plays.

/// How far apart the random points are, in seconds: a singer's pitch moves faster than their timing.
const PITCH_POINTS_S: f64 = 0.4;
const TIMING_POINTS_S: f64 = 0.9;

/// How far voice `voice` is from its pitch at `seconds` into the song, from -1 to 1.
pub fn pitch(voice: usize, seconds: f64) -> f64 {
    curve(2 * voice as u64, seconds / PITCH_POINTS_S)
}

/// How far voice `voice` is from its delay at `seconds` into the song, from -1 to 1.
pub fn timing(voice: usize, seconds: f64) -> f64 {
    curve(2 * voice as u64 + 1, seconds / TIMING_POINTS_S)
}

/// Smooth between a random value at each whole number, so it never leaves -1 to 1.
fn curve(seed: u64, at: f64) -> f64 {
    let before = at.floor();
    let t = at - before;
    let (a, b) = (point(seed, before as i64), point(seed, before as i64 + 1));
    a + (b - a) * t * t * (3.0 - 2.0 * t)
}

/// The random value at `index`, from -1 to 1 (SplitMix64's mixer).
fn point(seed: u64, index: i64) -> f64 {
    let mut z = (index as u64).wrapping_add((seed + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    z as f64 / u64::MAX as f64 * 2.0 - 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_drift_uses_its_whole_range_and_never_leaves_it() {
        for voice in 0..4 {
            for drift in [pitch, timing] {
                let values: Vec<f64> = (-20_000..100_000).map(|i| drift(voice, i as f64 * 0.01)).collect();
                assert!(values.iter().all(|v| (-1.0..=1.0).contains(v)));
                let mean = values.iter().sum::<f64>() / values.len() as f64;
                assert!(mean.abs() < 0.1, "voice {voice} leans {mean}");
                assert!(values.iter().any(|v| *v > 0.9) && values.iter().any(|v| *v < -0.9));
            }
        }
    }

    #[test]
    fn no_two_voices_drift_together() {
        for a in 0..4 {
            for b in 0..4 {
                let dot = |f: fn(usize, f64) -> f64, g: fn(usize, f64) -> f64| {
                    (0..100_000).map(|i| f(a, i as f64 * 0.01) * g(b, i as f64 * 0.01)).sum::<f64>() / 100_000.0
                };
                // A curve against itself makes about 0.25.
                assert!(a == b || (dot(pitch, pitch).abs() < 0.05 && dot(timing, timing).abs() < 0.05));
                assert!(dot(pitch, timing).abs() < 0.05);
            }
        }
    }
}
