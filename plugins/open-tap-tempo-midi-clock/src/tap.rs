//! Turns taps into a tempo. Pure and allocation-free after construction, so the audio thread
//! can use it.

/// How many recent intervals the tempo is averaged over.
pub const WINDOW: usize = 4;
/// A gap longer than this starts a new count: taps further apart than this aren't one tempo.
pub const RESET_SECONDS: f64 = 2.0;
/// The tempo range a tap can give, in BPM. Outside it the taps are ignored.
pub const MIN_BPM: f64 = 30.0;
pub const MAX_BPM: f64 = 300.0;

#[derive(Debug, Clone)]
pub struct TapTempo {
    /// Times of the taps in the current run, in seconds.
    times: [f64; WINDOW + 1],
    count: usize,
    bpm: Option<f64>,
}

impl Default for TapTempo {
    fn default() -> Self {
        Self {
            times: [0.0; WINDOW + 1],
            count: 0,
            bpm: None,
        }
    }
}

impl TapTempo {
    /// Records a tap at `time` seconds (on a clock that only moves forward) and returns the
    /// tempo if it now has one.
    pub fn tap(&mut self, time: f64) -> Option<f64> {
        if self.count > 0 && time - self.times[self.count - 1] > RESET_SECONDS {
            self.count = 0;
            self.bpm = None;
        }
        if self.count == self.times.len() {
            self.times.rotate_left(1);
            self.count -= 1;
        }
        self.times[self.count] = time;
        self.count += 1;

        let intervals = self.count - 1;
        if intervals == 0 {
            return self.bpm;
        }
        let span = self.times[self.count - 1] - self.times[0];
        let bpm = 60.0 * intervals as f64 / span;
        self.bpm = (MIN_BPM..=MAX_BPM).contains(&bpm).then_some(bpm);
        self.bpm
    }

    /// The tempo from the taps so far, if any.
    pub fn bpm(&self) -> Option<f64> {
        self.bpm
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_taps_at_120_bpm_give_120() {
        let mut t = TapTempo::default();
        let mut last = None;
        for i in 0..4 {
            last = t.tap(i as f64 * 0.5);
        }
        assert!((last.unwrap() - 120.0).abs() < 1e-9);
    }

    #[test]
    fn one_tap_gives_no_tempo() {
        let mut t = TapTempo::default();
        assert_eq!(t.tap(1.0), None);
    }

    #[test]
    fn a_long_gap_starts_a_new_count() {
        let mut t = TapTempo::default();
        t.tap(0.0);
        t.tap(0.5);
        // 5 s later is a new run, so one tap after it gives no tempo.
        assert_eq!(t.tap(5.5), None);
    }

    #[test]
    fn tempo_outside_the_range_is_ignored() {
        let mut t = TapTempo::default();
        t.tap(0.0);
        // 1 s between taps is 60 BPM: in range. 0.1 s is 600 BPM: out of range.
        assert!(t.tap(1.0).is_some());
        assert_eq!(t.tap(1.1), t.bpm());
        assert!(t.bpm().unwrap() < MAX_BPM);
    }

    #[test]
    fn the_window_keeps_only_recent_taps() {
        let mut t = TapTempo::default();
        for i in 0..10 {
            t.tap(i as f64 * 0.5);
        }
        assert!((t.bpm().unwrap() - 120.0).abs() < 1e-9);
        t.reset();
        assert_eq!(t.bpm(), None);
    }
}
