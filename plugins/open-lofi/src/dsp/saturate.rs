//! The Saturate module: Open Saturator's tape curve, run oversampled so the harmonics it adds
//! above the host's Nyquist frequency don't fold back down (ADR 0008).
//!
//! The drive pushes the signal into `x / √(1 + x²)`, and the output is scaled by the geometric
//! mean of the curve's small-signal and full-scale gains, so turning the drive up thickens the
//! sound without making it much louder or quieter. The amount blends the shaped signal in
//! against the clean one, inside the oversampler, so the two stay in phase.
//!
//! The tape is one of three kinds of distortion. The other two are in `distortion.rs` (ADR 0021).

use super::delay::flush;
use super::distortion::{four_track_curve, speaker_curve, FourTrack, FourTrackCoefficients, Push, Speaker, SpeakerCoefficients};
use super::movement::Wander;
use super::oversampling::{Factor, Oversampler};

pub const MAX_CHANNELS: usize = 2;
pub const MAX_DRIVE_DB: f32 = 24.0;
/// How far drift moves the drive at full, either way.
pub const DRIFT_DRIVE_DB: f32 = 9.0;

/// How long changing the kind of distortion takes.
const KIND_FADE_S: f32 = 0.02;
/// The seed of how loosely the speaker's rattling part sits, and how many new places it picks a second.
const LOOSE_WANDER: [(u32, f64); 1] = [(0x6a09_e667, 25.0)];

/// The kinds of distortion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    Tape,
    /// A torn cone with a part that rattles.
    Speaker,
    /// A small cassette recorder's mixer, turned up too far.
    FourTrack,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Tape, Kind::Speaker, Kind::FourTrack];

    /// The kind's curve at `drive` (a gain), level-compensated. For the last two it leaves out what
    /// depends on the past.
    pub fn curve(self, x: f32, drive: f32) -> f32 {
        match self {
            Kind::Tape => shape(x, drive),
            Kind::Speaker => speaker_curve(x, &Push::speaker(drive)),
            Kind::FourTrack => four_track_curve(x, &Push::four_track(drive)),
        }
    }
}

/// The tape curve: the gentlest knee, which starts compressing early and never quite
/// flattens. Unity slope at 0.
#[inline]
pub fn tape(x: f32) -> f32 {
    x / (1.0 + x * x).sqrt()
}

/// The module's settings, already smoothed and scaled by the macro.
#[derive(Debug, Clone, Copy, Default)]
pub struct SaturateSettings {
    /// 0 to 1: how much of the shaped signal.
    pub amount: f32,
    pub drive_db: f32,
    /// 0 to 1: how far the module's settings wander, see `drifted`.
    pub drift: f32,
    pub kind: Kind,
}

impl SaturateSettings {
    /// The settings with the drive moved to where `wander` (-1 to 1) has it, within the knob's range
    /// (ADR 0019).
    #[inline]
    pub fn drifted(&self, [drive]: [f32; 1]) -> Self {
        if self.drift <= 0.0 {
            return *self;
        }
        Self { drive_db: (self.drive_db + self.drift * drive * DRIFT_DRIVE_DB).clamp(0.0, MAX_DRIVE_DB), ..*self }
    }
}

/// The shaped sample at `drive` (a gain), level-compensated.
#[inline]
pub fn shape(x: f32, drive: f32) -> f32 {
    // Small signals come out `drive / norm` louder, full scale `tape(drive) / norm`: the
    // norm sits between them.
    let norm = (drive * tape(drive)).sqrt();
    tape(drive * x) / norm
}

#[derive(Debug, Clone)]
pub struct Saturate {
    sample_rate: f32,
    oversamplers: [Oversampler; MAX_CHANNELS],
    /// How much of each kind is heard, in `Kind::ALL` order: one at 1, but while the kind changes.
    levels: [f32; 3],
    speakers: [Speaker; MAX_CHANNELS],
    speaker: SpeakerCoefficients,
    /// Shared by the channels, so a mono signal stays in the middle.
    loose: Wander<1>,
    four_tracks: [FourTrack; MAX_CHANNELS],
    four_track: FourTrackCoefficients,
}

impl Saturate {
    pub fn new(factor: Factor, sample_rate: f32) -> Self {
        let rate = sample_rate * factor.ratio() as f32;
        Self {
            sample_rate,
            oversamplers: std::array::from_fn(|_| Oversampler::new(factor)),
            levels: [1.0, 0.0, 0.0],
            speakers: Default::default(),
            speaker: SpeakerCoefficients::new(rate),
            loose: Wander::new(LOOSE_WANDER, sample_rate),
            four_tracks: Default::default(),
            four_track: FourTrackCoefficients::new(rate),
        }
    }

    pub fn latency(&self) -> usize {
        self.oversamplers[0].latency()
    }

    pub fn factor(&self) -> Factor {
        self.oversamplers[0].factor()
    }

    pub fn set_factor(&mut self, factor: Factor) {
        for o in &mut self.oversamplers {
            o.set_factor(factor);
        }
        let rate = self.sample_rate * factor.ratio() as f32;
        self.speaker = SpeakerCoefficients::new(rate);
        self.four_track = FourTrackCoefficients::new(rate);
        self.clear();
    }

    /// Clears the two stateful kinds.
    fn clear(&mut self) {
        self.speakers.iter_mut().for_each(Speaker::reset);
        self.four_tracks.iter_mut().for_each(FourTrack::reset);
    }

    /// Starts from silence, already at `kind`.
    pub fn reset(&mut self, kind: Kind) {
        for o in &mut self.oversamplers {
            o.reset();
        }
        self.clear();
        self.loose.reset();
        self.levels = Kind::ALL.map(|k| if k == kind { 1.0 } else { 0.0 });
    }

    /// Saturates one frame in place.
    #[inline]
    pub fn process(&mut self, s: &SaturateSettings, frame: &mut [f32]) {
        let drive = 10f32.powf(s.drive_db.clamp(0.0, MAX_DRIVE_DB) / 20.0);
        let amount = s.amount.clamp(0.0, 1.0);
        self.fade_to(s.kind);
        if self.levels == [1.0, 0.0, 0.0] {
            for (x, o) in frame.iter_mut().zip(&mut self.oversamplers) {
                // The oversampler's filters can leave a denormal behind a very quiet signal.
                *x = flush(o.process(*x, |v| v + amount * (shape(v, drive) - v)));
            }
            return;
        }
        let total: f32 = self.levels.iter().sum();
        let [tape, speaker, four_track] = self.levels.map(|level| level / total);
        let [loose] = self.loose.step();
        let (speaker_push, four_track_push) = (Push::speaker(drive), Push::four_track(drive));
        let (speaker_c, four_track_c) = (&self.speaker, &self.four_track);
        let channels = self.oversamplers.iter_mut().zip(&mut self.speakers).zip(&mut self.four_tracks);
        for (x, ((o, torn), recorder)) in frame.iter_mut().zip(channels) {
            let y = o.process(*x, |v| {
                let mut shaped = 0.0;
                if tape > 0.0 {
                    shaped += tape * shape(v, drive);
                }
                if speaker > 0.0 {
                    shaped += speaker * torn.process(v, &speaker_push, loose, speaker_c);
                }
                if four_track > 0.0 {
                    shaped += four_track * recorder.process(v, &four_track_push, four_track_c);
                }
                v + amount * (shaped - v)
            });
            *x = flush(y);
        }
    }

    /// Moves the levels a sample towards `kind` alone. One coming back in starts from silence.
    #[inline]
    fn fade_to(&mut self, kind: Kind) {
        if self.levels[kind as usize] >= 1.0 && self.levels.iter().sum::<f32>() <= 1.0 {
            return;
        }
        if self.levels[kind as usize] <= 0.0 {
            match kind {
                Kind::Tape => {}
                Kind::Speaker => self.speakers.iter_mut().for_each(Speaker::reset),
                Kind::FourTrack => self.four_tracks.iter_mut().for_each(FourTrack::reset),
            }
        }
        let step = 1.0 / (KIND_FADE_S * self.sample_rate).max(1.0);
        for (level, k) in self.levels.iter_mut().zip(Kind::ALL) {
            *level = if k == kind { (*level + step).min(1.0) } else { (*level - step).max(0.0) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curve_has_unity_slope_and_stays_bounded() {
        assert_eq!(tape(0.0), 0.0);
        assert!((tape(1e-4) - 1e-4).abs() < 1e-10);
        for x in [-100.0, -1.0, 1.0, 100.0] {
            assert!(tape(x).abs() < 1.0);
        }
    }

    #[test]
    fn compensation_sits_between_the_quiet_and_loud_gains() {
        for db in [0.0f32, 6.0, 12.0, 24.0] {
            let drive = 10f32.powf(db / 20.0);
            let quiet = shape(1e-4, drive) / 1e-4;
            let loud = shape(1.0, drive);
            assert!(quiet >= 1.0 - 1e-3 && loud <= 1.0 + 1e-3, "{db}: {quiet} {loud}");
            assert!((quiet * loud - 1.0).abs() < 1e-3, "{db}: {quiet} {loud}");
        }
    }

    #[test]
    fn zero_amount_is_the_oversampler_round_trip() {
        let mut sat = Saturate::new(Factor::X1, 48_000.0);
        let s = SaturateSettings { amount: 0.0, drive_db: 24.0, drift: 0.0, kind: Kind::Tape };
        for i in 0..100 {
            let x = (i as f32 * 0.1).sin();
            let mut f = [x, -x];
            sat.process(&s, &mut f);
            assert_eq!(f, [x, -x]);
        }
    }
}
