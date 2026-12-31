//! Volume wear, as on worn tape: a slow random drift in level, a faster random flutter, and
//! short dropouts (ADR 0018).
//!
//! All three are losses in dB that add up, so the module only ever turns the signal down. Each
//! channel has its own random source, started from a fixed seed at `reset`, so the same settings
//! give the same wear every time. Linked, both channels use the left's.

use super::delay::flush;
use super::memo::Memo;
use super::wobble::SmoothRandom;
use crusher::quantize::Noise;

pub const MAX_CHANNELS: usize = 2;

/// The most each source takes away at full, in dB.
pub const DRIFT_DB: f32 = 8.0;
pub const FLUTTER_DB: f32 = 5.0;
pub const DROPOUT_DB: f32 = 36.0;
/// The most the module takes away with everything at full.
pub const MAX_LOSS_DB: f32 = DRIFT_DB + FLUTTER_DB + DROPOUT_DB;
/// The shallowest dropout at full amount, in dB.
const MIN_DROPOUT_DB: f32 = 10.0;

/// How often each source picks a new level to glide to.
const DRIFT_HZ: f64 = 0.8;
const FLUTTER_HZ: f64 = 13.0;

/// The average number of dropouts a second at full, counted in the time between them.
pub const MAX_DROPOUTS_HZ: f32 = 2.5;
/// How long a dropout takes to fall, stay down and come back, in seconds.
const FALL_S: (f32, f32) = (0.006, 0.02);
const HOLD_S: (f32, f32) = (0.02, 0.18);
const RISE_S: (f32, f32) = (0.015, 0.07);

/// How long linking or unlinking the channels takes.
const LINK_FADE_S: f32 = 0.05;

/// The module's settings, already smoothed and scaled by the macro.
#[derive(Debug, Clone, Copy, Default)]
pub struct WearSettings {
    /// 0 to 1: scales every loss, in dB.
    pub amount: f32,
    /// 0 to 1: how far the level drifts.
    pub drift: f32,
    /// 0 to 1: how far it flutters.
    pub flutter: f32,
    /// 0 to 1: how often the sound drops out.
    pub dropouts: f32,
    /// Both channels lose the same level at the same time.
    pub linked: bool,
}

#[inline]
fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// One dropout's shape, in samples.
#[derive(Debug, Clone, Copy)]
struct Dropout {
    at: f32,
    fall: f32,
    hold: f32,
    rise: f32,
    depth_db: f32,
}

impl Dropout {
    #[inline]
    fn loss_db(&self) -> f32 {
        self.depth_db * smoothstep(self.at / self.fall).min(smoothstep((self.length() - self.at) / self.rise))
    }

    #[inline]
    fn length(&self) -> f32 {
        self.fall + self.hold + self.rise
    }
}

/// One channel's wear.
#[derive(Debug, Clone)]
struct Source {
    drift: SmoothRandom,
    flutter: SmoothRandom,
    noise: Noise,
    /// How many average gaps are left before the next dropout.
    wait: f32,
    dropout: Option<Dropout>,
}

impl Source {
    fn new(seed: u32) -> Self {
        let mut noise = Noise::new(seed);
        let wait = gap(&mut noise);
        Self {
            drift: SmoothRandom::new(seed.rotate_left(11) ^ 0x5bd1_e995),
            flutter: SmoothRandom::new(seed.rotate_left(22) ^ 0x1b87_3593),
            noise,
            wait,
            dropout: None,
        }
    }

    /// The loss at the next sample, in dB, before the amount.
    #[inline]
    fn next(&mut self, s: &WearSettings, sample_rate: f32) -> f32 {
        let sr = sample_rate as f64;
        // From -1..1 to 0..1.
        let drift = 0.5 + 0.5 * self.drift.next(DRIFT_HZ / sr) as f32;
        let flutter = 0.5 + 0.5 * self.flutter.next(FLUTTER_HZ / sr) as f32;
        s.drift.clamp(0.0, 1.0) * DRIFT_DB * drift
            + s.flutter.clamp(0.0, 1.0) * FLUTTER_DB * flutter
            + self.next_dropout(s.dropouts.clamp(0.0, 1.0), sample_rate)
    }

    #[inline]
    fn next_dropout(&mut self, dropouts: f32, sample_rate: f32) -> f32 {
        if let Some(d) = &mut self.dropout {
            d.at += 1.0;
            if d.at < d.length() {
                return d.loss_db();
            }
            self.dropout = None;
            self.wait = gap(&mut self.noise);
            return 0.0;
        }
        // Squared, so the lower half of the knob covers the rare dropouts of a decent tape.
        self.wait -= MAX_DROPOUTS_HZ * dropouts * dropouts / sample_rate;
        if self.wait <= 0.0 {
            let mut between = |(low, high): (f32, f32)| low + (high - low) * (self.noise.uniform() as f32 + 0.5);
            self.dropout = Some(Dropout {
                at: 0.0,
                fall: between(FALL_S) * sample_rate,
                hold: between(HOLD_S) * sample_rate,
                rise: between(RISE_S) * sample_rate,
                depth_db: between((MIN_DROPOUT_DB, DROPOUT_DB)),
            });
        }
        0.0
    }
}

/// The time to the next dropout as a share of the average, exponentially spread, so dropouts
/// come independently of each other. `uniform` never reaches -0.5, so this is finite.
fn gap(noise: &mut Noise) -> f32 {
    -(noise.uniform() + 0.5).ln() as f32
}

#[derive(Debug, Clone)]
pub struct Wear {
    sample_rate: f32,
    sources: [Source; MAX_CHANNELS],
    /// How far the right channel follows the left's wear, 0 to 1.
    link: f32,
    /// What each channel lost at the last sample, in dB, for the editor.
    loss_db: [f32; MAX_CHANNELS],
    /// The last loss as a gain.
    gain: Memo<f32, f32>,
}

impl Wear {
    pub fn new(sample_rate: f32) -> Self {
        Self { sample_rate, sources: Self::sources(), link: 1.0, loss_db: [0.0; MAX_CHANNELS], gain: Memo::default() }
    }

    fn sources() -> [Source; MAX_CHANNELS] {
        [Source::new(0x2545_f491), Source::new(0x6c07_8965)]
    }

    /// Starts the wear from the beginning, with the channels already linked or not.
    pub fn reset(&mut self, linked: bool) {
        self.sources = Self::sources();
        self.link = if linked { 1.0 } else { 0.0 };
        self.loss_db = [0.0; MAX_CHANNELS];
    }

    /// What each channel lost at the last sample, in dB: 0 or more.
    pub fn loss_db(&self) -> [f32; MAX_CHANNELS] {
        self.loss_db
    }

    /// Wears one frame, one sample per channel.
    #[inline]
    pub fn process(&mut self, s: &WearSettings, frame: &mut [f32]) {
        let step = 1.0 / (LINK_FADE_S * self.sample_rate).max(1.0);
        self.link = if s.linked { (self.link + step).min(1.0) } else { (self.link - step).max(0.0) };

        // Both sources always run, so linking doesn't change what either does later.
        let left = self.sources[0].next(s, self.sample_rate);
        let own = self.sources[1].next(s, self.sample_rate);
        let right = if self.link >= 1.0 { left } else { own + self.link * (left - own) };

        let amount = s.amount.clamp(0.0, 1.0);
        self.loss_db = [amount * left, amount * right];
        for (x, &loss) in frame.iter_mut().zip(&self.loss_db) {
            // No loss leaves the sample as it is, bit for bit.
            if loss > 0.0 {
                // Linked channels lose the same.
                *x = flush(*x * self.gain.get(loss, |loss| (-loss * std::f32::consts::LN_10 / 20.0).exp()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn full() -> WearSettings {
        WearSettings { amount: 1.0, drift: 1.0, flutter: 1.0, dropouts: 1.0, linked: false }
    }

    /// The loss of each channel over `seconds`, in dB.
    fn losses(s: &WearSettings, sample_rate: f32, seconds: usize) -> Vec<[f32; 2]> {
        let mut wear = Wear::new(sample_rate);
        wear.reset(s.linked);
        let mut frame = [1.0; 2];
        (0..seconds * sample_rate as usize)
            .map(|_| {
                wear.process(s, &mut frame);
                wear.loss_db()
            })
            .collect()
    }

    /// How often the left channel's loss starts a new dropout, with only dropouts on.
    fn dropouts(s: &WearSettings, sample_rate: f32, seconds: usize) -> usize {
        let losses = losses(s, sample_rate, seconds);
        losses.windows(2).filter(|w| w[0][0] == 0.0 && w[1][0] > 0.0).count()
    }

    #[test]
    fn the_wear_only_turns_down_and_by_a_bounded_amount() {
        for sr in [44_100.0, 48_000.0, 96_000.0] {
            let losses = losses(&full(), sr, 60);
            let most = losses.iter().flatten().copied().fold(0.0, f32::max);
            assert!(losses.iter().flatten().all(|l| (0.0..=MAX_LOSS_DB + 1e-3).contains(l)), "{most} dB at {sr}");
            // A deep dropout really does happen within a minute.
            assert!(most > 25.0, "{most} dB at {sr}");
        }
    }

    #[test]
    fn nothing_turned_up_leaves_the_signal_untouched() {
        let s = WearSettings { drift: 0.0, flutter: 0.0, dropouts: 0.0, ..full() };
        let mut wear = Wear::new(SR);
        for i in 0..96_000 {
            let x = [(i as f32 * 0.01).sin(), (i as f32 * 0.02).cos()];
            let mut y = x;
            wear.process(&s, &mut y);
            assert_eq!(x.map(f32::to_bits), y.map(f32::to_bits), "sample {i}");
        }
    }

    #[test]
    fn the_same_settings_give_the_same_wear_after_a_reset() {
        let mut wear = Wear::new(SR);
        let mut run = || {
            wear.reset(false);
            (0..480_000)
                .map(|_| {
                    let mut y = [0.5, -0.5];
                    wear.process(&full(), &mut y);
                    y.map(f32::to_bits)
                })
                .collect::<Vec<_>>()
        };
        let first = run();
        assert!(first == run());
    }

    #[test]
    fn linked_channels_wear_together_and_unlinked_ones_apart() {
        assert!(losses(&WearSettings { linked: true, ..full() }, SR, 20).iter().all(|l| l[0] == l[1]));

        // Each source on its own is different in each channel, too.
        let none = WearSettings { drift: 0.0, flutter: 0.0, dropouts: 0.0, ..full() };
        for s in [WearSettings { drift: 1.0, ..none }, WearSettings { flutter: 1.0, ..none }, WearSettings { dropouts: 1.0, ..none }] {
            let losses = losses(&s, SR, 20);
            let (mut both, mut left, mut right) = (0.0f64, 0.0f64, 0.0f64);
            let mean = |c: usize| losses.iter().map(|l| l[c] as f64).sum::<f64>() / losses.len() as f64;
            let (left_mean, right_mean) = (mean(0), mean(1));
            for l in &losses {
                let (a, b) = (l[0] as f64 - left_mean, l[1] as f64 - right_mean);
                both += a * b;
                left += a * a;
                right += b * b;
            }
            let correlation = both / (left * right).sqrt();
            assert!(correlation.abs() < 0.5, "{s:?}: {correlation}");
        }
    }

    #[test]
    fn linking_while_playing_fades_instead_of_jumping() {
        let mut wear = Wear::new(SR);
        let mut s = full();
        wear.reset(false);
        let mut last: Option<[f32; 2]> = None;
        for i in 0..480_000 {
            s.linked = (i / 5_000) % 2 == 1;
            wear.process(&s, &mut [1.0; 2]);
            let now = wear.loss_db();
            if let Some(last) = last {
                // The fastest dropout falls 36 dB in 6 ms, 0.19 dB a sample at its steepest.
                assert!((0..2).all(|c| (now[c] - last[c]).abs() < 0.25), "sample {i}: {last:?} to {now:?}");
            }
            last = Some(now);
        }
    }

    #[test]
    fn dropouts_are_short_and_come_as_often_as_the_knob_says() {
        let only = |dropouts| WearSettings { drift: 0.0, flutter: 0.0, dropouts, ..full() };
        assert_eq!(dropouts(&only(0.0), SR, 60), 0);
        let some = dropouts(&only(0.5), SR, 200);
        let many = dropouts(&only(1.0), SR, 200);
        // 0.625 and 2.5 a second between dropouts that last 0.17 s on average: about 113 and 350.
        assert!((80..150).contains(&some), "{some}");
        assert!((290..410).contains(&many), "{many}");

        let mut length = 0;
        for loss in losses(&only(1.0), SR, 60) {
            length = if loss[0] > 0.0 { length + 1 } else { 0 };
            assert!(length as f32 <= 0.271 * SR, "a dropout of {length} samples");
        }
    }

    #[test]
    fn the_flutter_moves_faster_than_the_drift() {
        let turns = |s: &WearSettings| {
            let losses = losses(s, SR, 30);
            // Every 10 ms, how often the level changes direction.
            let steps: Vec<f32> = losses.iter().step_by(480).map(|l| l[0]).collect();
            steps.windows(3).filter(|w| (w[1] - w[0]) * (w[2] - w[1]) < 0.0).count()
        };
        let drift = turns(&WearSettings { flutter: 0.0, dropouts: 0.0, ..full() });
        let flutter = turns(&WearSettings { drift: 0.0, dropouts: 0.0, ..full() });
        assert!(drift > 5 && flutter > 8 * drift, "{drift} and {flutter}");
    }
}
