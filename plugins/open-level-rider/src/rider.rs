//! The rider: how loud the track and the mix are, and the slow gain that follows from it (ADR
//! 0001). Levels are read every 10 ms, counted in samples across blocks, and the gain moves on
//! every sample. Nothing here allocates after [`Rider::new`].

use k_weighting::{energy_to_lufs, KWeighting};

pub const MAX_CHANNELS: usize = 2;
/// How many times a second the levels are read.
pub const READINGS_PER_SECOND: usize = 100;

/// The track's level is momentary loudness: the last 400 ms, in readings.
const TRACK_WINDOW: usize = 40;
/// The mix is measured over a second, so one drum hit doesn't move the track.
const MIX_WINDOW: usize = 100;
/// A phrase is as loud as its loudest reading in this many: 400 ms, longer than the gaps between
/// syllables and notes.
const PHRASE_READINGS: usize = 40;
/// A phrase falling more than this over `FALL_READINGS`, about 1 dB a second, is a note ringing
/// out or a word ending.
const FALL_DB: f32 = 0.3;
const FALL_READINGS: usize = 30;
/// A phrase climbing more than this over `RISE_READINGS` hasn't shown its level yet.
const RISE_DB: f32 = 0.5;
const RISE_READINGS: usize = 10;
/// A track this far under its phrase, or silent for the last `GAP_READINGS`, is in a gap or has
/// just stopped, so what's heard now may be a breath.
const GAP_DB: f32 = 3.0;
const GAP_READINGS: usize = 5;
/// A mix quieter than this, in LUFS, is silent.
pub const MIX_FLOOR_LUFS: f32 = -60.0;
/// Turning down is this many times faster than turning up.
pub const DOWN_SPEED: f32 = 2.0;
/// How long the gain takes to settle once it's close to its goal, in seconds.
const SETTLE_SECONDS: f64 = 0.1;

/// What the track is held at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reference {
    /// A loudness.
    Level,
    /// A distance above the mix in the sidechain.
    Mix,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub reference: Reference,
    pub target_lufs: f32,
    /// How far above the mix, in LU. Below zero is under it.
    pub distance_lu: f32,
    /// How far the gain goes, up and down.
    pub range_db: f32,
    /// How fast it turns up, in dB a second.
    pub speed_db_s: f32,
    /// A track quieter than this is silent, and the gain holds.
    pub hold_below_lufs: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self { reference: Reference::Level, target_lufs: -20.0, distance_lu: 3.0, range_db: 6.0, speed_db_s: 10.0, hold_below_lufs: -40.0 }
    }
}

/// What the rider is doing, for the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    /// Following the track.
    Riding,
    /// The track is silent, so the gain holds.
    #[default]
    Silent,
    /// The gain would turn up, but the phrase is falling or climbing, or in a gap.
    Unsteady,
    /// The mix has never had sound.
    NoMix,
}

/// What the rider heard and did in the last 10 ms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    /// The track's momentary loudness before the gain.
    pub track_lufs: f32,
    /// Where the track should be, or `None` while there's no mix to be above.
    pub target_lufs: Option<f32>,
    pub gain_db: f32,
    pub state: State,
}

/// The last `N` values, oldest overwritten first.
struct Ring<const N: usize> {
    values: [f32; N],
    next: usize,
}

impl<const N: usize> Ring<N> {
    fn new() -> Self {
        Self { values: [f32::NEG_INFINITY; N], next: 0 }
    }

    fn push(&mut self, value: f32) {
        self.values[self.next % N] = value;
        self.next = (self.next + 1) % N;
    }

    /// The value pushed `back` pushes before the last one, for `back` below `N`.
    fn ago(&self, back: usize) -> f32 {
        self.values[(self.next + 2 * N - 1 - back) % N]
    }

    fn loudest(&self) -> f32 {
        self.values.iter().copied().fold(f32::NEG_INFINITY, f32::max)
    }
}

/// How loud a signal's phrases are, from its loudness over a sliding window of `W` readings.
struct Phrase<const W: usize> {
    filters: [KWeighting; MAX_CHANNELS],
    /// The energy since the last reading, and of each of the last `W`.
    energy: f64,
    energies: [f64; W],
    next: usize,
    loudness: Ring<PHRASE_READINGS>,
    phrase: Ring<{ FALL_READINGS + 1 }>,
    /// The loudness now, in LUFS.
    now: f32,
    sounding: bool,
    /// The phrase is neither falling nor climbing, nor in a gap.
    steady: bool,
    /// The level to go by: the last steady one, or a louder one since. `None` before the first.
    level: Option<f32>,
}

impl<const W: usize> Phrase<W> {
    fn new(sample_rate: f32) -> Self {
        Self {
            filters: [KWeighting::new(sample_rate as f64); MAX_CHANNELS],
            energy: 0.0,
            energies: [0.0; W],
            next: 0,
            loudness: Ring::new(),
            phrase: Ring::new(),
            now: f32::NEG_INFINITY,
            sounding: false,
            steady: false,
            level: None,
        }
    }

    #[inline]
    fn listen(&mut self, frame: &[f32]) {
        for (filter, &x) in self.filters.iter_mut().zip(frame) {
            let y = filter.process(x as f64);
            self.energy += y * y;
        }
    }

    /// Takes the reading of the last `samples` samples. Quieter than `floor_lufs` is silence.
    fn read(&mut self, samples: usize, floor_lufs: f32) {
        self.energies[self.next % W] = self.energy / samples as f64;
        self.next = (self.next + 1) % W;
        self.energy = 0.0;
        self.now = self.last(W);
        self.sounding = self.now > floor_lufs;

        self.loudness.push(if self.sounding { self.now } else { f32::NEG_INFINITY });
        let phrase = self.loudness.loudest();
        self.phrase.push(phrase);
        let climbing = phrase > self.phrase.ago(RISE_READINGS) + RISE_DB;
        let falling = phrase < self.phrase.ago(FALL_READINGS) - FALL_DB;
        let in_a_gap = self.now < phrase - GAP_DB || self.last(GAP_READINGS) <= floor_lufs;
        self.steady = self.sounding && !climbing && !falling && !in_a_gap;
        if self.steady || self.level.is_some_and(|level| phrase > level) {
            self.level = Some(phrase);
        }
    }

    /// The loudness of the last `readings`, at most `W`.
    fn last(&self, readings: usize) -> f32 {
        let energy: f64 = (1..=readings).map(|back| self.energies[(self.next + W - back) % W]).sum();
        energy_to_lufs(energy / readings as f64) as f32
    }

    /// The level to go by, or while the first phrase is still climbing, how loud it is already.
    fn level_so_far(&self) -> Option<f32> {
        self.level.or_else(|| Some(self.phrase.ago(0)).filter(|level| level.is_finite()))
    }
}

/// Everything of one track: feed it each frame, and apply the gain it gives.
pub struct Rider {
    settings: Settings,
    track: Phrase<TRACK_WINDOW>,
    mix: Phrase<MIX_WINDOW>,
    /// Samples in a reading, and how many of the next one have been heard.
    reading_len: usize,
    heard: usize,
    sample_rate: f64,
    settle: f64,
    /// Where the gain is going. Its own value while it holds.
    goal_db: f64,
    gain_db: f64,
    gain: f32,
}

impl Rider {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            settings: Settings::default(),
            track: Phrase::new(sample_rate),
            mix: Phrase::new(sample_rate),
            reading_len: ((sample_rate / READINGS_PER_SECOND as f32).round() as usize).max(1),
            heard: 0,
            sample_rate: sample_rate as f64,
            settle: 1.0 - (-1.0 / (SETTLE_SECONDS * sample_rate as f64)).exp(),
            goal_db: 0.0,
            gain_db: 0.0,
            gain: 1.0,
        }
    }

    /// Takes effect from the next sample. The gain glides to where it now belongs.
    pub fn set(&mut self, settings: &Settings) {
        self.settings = *settings;
    }

    /// Forgets the levels and goes back to 0 dB.
    pub fn reset(&mut self) {
        *self = Self { settings: self.settings, ..Self::new(self.sample_rate as f32) };
    }

    /// The gain for one frame of the track, from it and the frame of the mix beside it, which is
    /// empty without a sidechain. Every sample is finite. Every 10 ms there's a reading too.
    #[inline]
    pub fn process(&mut self, track: &[f32], mix: &[f32]) -> (f32, Option<Reading>) {
        self.track.listen(track);
        self.mix.listen(mix);
        self.heard += 1;
        let read = self.heard >= self.reading_len;
        let reading = read.then(|| self.read());
        self.step();
        (self.gain, reading)
    }

    fn read(&mut self) -> Reading {
        let settings = self.settings;
        self.track.read(self.heard, settings.hold_below_lufs);
        self.mix.read(self.heard, MIX_FLOOR_LUFS);
        self.heard = 0;

        let target_lufs = match settings.reference {
            Reference::Level => Some(settings.target_lufs),
            Reference::Mix => self.mix.level.map(|mix| mix + settings.distance_lu),
        };
        let range = settings.range_db as f64;
        let wanted = target_lufs.zip(self.track.level_so_far()).map(|(target, level)| ((target - level) as f64).clamp(-range, range));
        let (state, goal) = match wanted {
            _ if target_lufs.is_none() => (State::NoMix, self.gain_db),
            Some(wanted) if self.track.sounding => {
                if wanted <= self.gain_db || self.track.steady {
                    (State::Riding, wanted)
                } else {
                    (State::Unsteady, self.gain_db)
                }
            }
            _ => (State::Silent, self.gain_db),
        };
        self.goal_db = goal;
        Reading { track_lufs: self.track.now, target_lufs, gain_db: self.gain_db as f32, state }
    }

    /// Moves the gain one sample towards its goal.
    #[inline]
    fn step(&mut self) {
        // A smaller range brings the gain back into it, whatever else is going on.
        let range = self.settings.range_db as f64;
        let left = self.goal_db.clamp(-range, range) - self.gain_db;
        if left == 0.0 {
            return;
        }
        let up = self.settings.speed_db_s as f64 / self.sample_rate;
        // The last millionth of a dB in one step, so it arrives, and at 0 dB is exactly unity.
        self.gain_db += if left.abs() < 1e-6 { left } else { (left * self.settle).clamp(-up * DOWN_SPEED as f64, up) };
        self.gain = 10f64.powf(self.gain_db / 20.0) as f32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    const RATE: f32 = 48_000.0;

    /// A small generator of noise from -1 to 1, the same on every run.
    struct Noise(u32);

    impl Noise {
        fn next(&mut self) -> f32 {
            self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
        }
    }

    fn gain(db: f32) -> f32 {
        10f32.powf(db / 20.0)
    }

    /// `seconds` of a sound, from its value at each time in seconds.
    fn sound(rate: f32, seconds: f32, mut at: impl FnMut(f32) -> f32) -> Vec<f32> {
        (0..(seconds * rate) as usize).map(|i| at(i as f32 / rate)).collect()
    }

    /// A made-up sung or spoken phrase: a buzz at 160 Hz in four syllables a second, with short
    /// gaps between them. Its momentary loudness is about `lufs`.
    fn phrase(rate: f32, seconds: f32, lufs: f32) -> Vec<f32> {
        let voice = |t: f32| {
            let buzz: f32 = (1..12).map(|h| (TAU * 160.0 * h as f32 * t).sin() / h as f32).sum();
            let syllable = (TAU * 4.0 * t).cos().mul_add(-0.5, 0.5).powf(0.7);
            0.3 * buzz * syllable * (t / 0.01).min(1.0) * ((seconds - t) / 0.01).clamp(0.0, 1.0)
        };
        let measured = loudness(rate, &sound(rate, 2.0, voice));
        sound(rate, seconds, |t| voice(t) * gain(lufs - measured))
    }

    /// A plucked string at `hz`, starting at `peak` and losing `fall` dB a second.
    fn pluck(rate: f32, seconds: f32, hz: f32, peak: f32, fall: f32) -> Vec<f32> {
        sound(rate, seconds, |t| {
            let string: f32 = (1..8).map(|h| (TAU * hz * h as f32 * t).sin() / h as f32).sum();
            peak * string * gain(-fall * t) * (t / 0.003).min(1.0)
        })
    }

    fn silence(seconds: f32) -> Vec<f32> {
        vec![0.0; (seconds * RATE) as usize]
    }

    /// The loudness of a whole sound, in LUFS, ungated.
    fn loudness(rate: f32, sound: &[f32]) -> f32 {
        let mut filter = KWeighting::new(rate as f64);
        let energy: f64 = sound.iter().map(|&x| filter.process(x as f64).powi(2)).sum();
        energy_to_lufs(energy / sound.len() as f64) as f32
    }

    /// The gain of every sample, in dB, and every reading.
    fn ride(settings: &Settings, rate: f32, track: &[f32], mix: &[f32]) -> (Vec<f32>, Vec<Reading>) {
        let mut rider = Rider::new(rate);
        rider.set(settings);
        let mut readings = Vec::new();
        let gains = track
            .iter()
            .enumerate()
            .map(|(i, &x)| {
                let mix = mix.get(i..=i).unwrap_or_default();
                let (gain, reading) = rider.process(&[x], mix);
                readings.extend(reading);
                20.0 * gain.log10()
            })
            .collect();
        (gains, readings)
    }

    fn apply(track: &[f32], gains: &[f32]) -> Vec<f32> {
        track.iter().zip(gains).map(|(x, db)| x * gain(*db)).collect()
    }

    fn at(seconds: f32) -> usize {
        (seconds * RATE) as usize
    }

    #[test]
    fn phrases_of_different_levels_come_out_closer_together() {
        let levels = [-20.0, -26.0, -15.0, -24.0, -17.0, -20.0];
        // Four seconds each, half of them with a gap before the next.
        let mut track = Vec::new();
        let mut spans = Vec::new();
        for (i, lufs) in levels.into_iter().enumerate() {
            let start = track.len();
            track.extend(phrase(RATE, 4.0, lufs));
            spans.push(start..track.len());
            if i % 2 == 0 {
                track.extend(silence(0.6));
            }
        }
        let out = apply(&track, &ride(&Settings::default(), RATE, &track, &[]).0);
        let spread = |sound: &[f32], skip: usize| {
            let levels: Vec<f32> = spans.iter().map(|span| loudness(RATE, &sound[span.start + skip..span.end])).collect();
            levels.iter().copied().fold(f32::MIN, f32::max) - levels.iter().copied().fold(f32::MAX, f32::min)
        };
        let (before, whole, settled) = (spread(&track, 0), spread(&out, 0), spread(&out, at(2.0)));
        println!("{before} dB, {whole} whole, {settled} settled");
        assert!(before > 10.0, "{before}");
        // The phrases from their first word on, and once the rider has caught up with each.
        assert!(whole < before / 2.0, "{whole} of {before}");
        assert!(settled < 1.5, "{settled}");
    }

    #[test]
    fn a_steady_phrase_ends_at_the_target() {
        for lufs in [-25.0, -20.0, -15.0] {
            let track = phrase(RATE, 5.0, lufs);
            let out = apply(&track, &ride(&Settings::default(), RATE, &track, &[]).0);
            let settled = loudness(RATE, &out[at(3.0)..]);
            // The phrase is as loud as its loudest reading, a little over its mean.
            assert!((settled + 20.0).abs() < 1.0, "{settled} from {lufs}");
        }
    }

    #[test]
    fn the_gain_stays_in_its_range_and_comes_back_into_a_smaller_one() {
        for range_db in [0.0, 3.0, 12.0] {
            let settings = Settings { range_db, ..Default::default() };
            let track = [phrase(RATE, 4.0, -36.0), phrase(RATE, 4.0, -3.0)].concat();
            let (gains, _) = ride(&settings, RATE, &track, &[]);
            let highest = gains.iter().copied().fold(f32::MIN, f32::max);
            let lowest = gains.iter().copied().fold(f32::MAX, f32::min);
            assert!((highest - range_db).abs() < 0.01 && (lowest + range_db).abs() < 0.01, "{lowest} to {highest} of {range_db}");
        }

        let mut rider = Rider::new(RATE);
        for &x in &phrase(RATE, 4.0, -36.0) {
            rider.process(&[x], &[]);
        }
        assert!(rider.gain_db > 5.9);
        let smaller = Settings { range_db: 2.0, ..Default::default() };
        rider.set(&smaller);
        for _ in 0..at(1.0) {
            rider.process(&[0.0], &[]);
        }
        assert!((rider.gain_db - 2.0).abs() < 0.01, "{}", rider.gain_db);
    }

    #[test]
    fn silence_and_room_noise_hold_the_gain_where_it_is() {
        // The phrase stops while the gain is still on its way up.
        let mut noise = Noise(1);
        let room = sound(RATE, 10.0, |_| noise.next() * gain(-48.0));
        assert!(loudness(RATE, &room) < -45.0);
        for quiet in [silence(10.0), room] {
            let mut track = phrase(RATE, 0.9, -28.0);
            let end = track.len();
            track.extend(quiet);
            let (gains, readings) = ride(&Settings::default(), RATE, &track, &[]);
            assert!((1.0..5.0).contains(&gains[end]), "the gain isn't on its way: {}", gains[end]);
            // It takes 50 ms of silence to tell.
            let held = gains[end + at(0.07)];
            assert!(held < gains[end] + 0.6, "{} went up to {held}", gains[end]);
            assert!(gains[end + at(0.07)..].iter().all(|&db| db == held));
            assert_eq!(readings.last().unwrap().state, State::Silent);
        }
    }

    #[test]
    fn a_breath_after_a_phrase_is_not_turned_up() {
        // Louder than "Hold below", so it's the end of the phrase that has to hold it.
        // And whether the phrase was at its level or on its way up when it ended.
        for (breath_lufs, seconds) in [(-45.0, 4.0), (-36.0, 4.0), (-32.0, 4.0), (-45.0, 1.0), (-36.0, 1.0), (-32.0, 1.0)] {
            let mut noise = Noise(7);
            let level = loudness(RATE, &sound(RATE, 2.0, |_| noise.next()));
            let breath = sound(RATE, 0.5, |t| noise.next() * gain(breath_lufs - level) * (TAU * t).sin());
            let track = [phrase(RATE, seconds, -24.0), silence(0.1), breath, silence(0.1), phrase(RATE, 2.0, -24.0)].concat();
            let (gains, _) = ride(&Settings::default(), RATE, &track, &[]);
            let before = gains[at(seconds + 0.07)];
            let highest = gains[at(seconds + 0.07)..at(seconds + 0.7)].iter().copied().fold(f32::MIN, f32::max);
            assert!(highest < before + 0.1, "a breath at {breath_lufs}: {before} went up to {highest}");
        }
    }

    #[test]
    fn a_note_that_rings_out_is_not_pushed_up() {
        for fall in [2.0, 4.0, 8.0, 16.0] {
            for hz in [41.2, 110.0, 440.0] {
                // Loud enough to stay over "Hold below" for the whole note.
                let settings = Settings { hold_below_lufs: -70.0, range_db: 18.0, ..Default::default() };
                let note = pluck(RATE, 6.0, hz, 0.25, fall);
                let (gains, _) = ride(&settings, RATE, &note, &[]);
                // Where the gain is once the note's own level is known.
                let known = gains[at(1.0)];
                let highest = gains[at(1.0)..].iter().copied().fold(f32::MIN, f32::max);
                assert!(highest < known + 0.1, "{hz} Hz falling {fall} dB a second: {known} went up to {highest}");
            }
        }
    }

    #[test]
    fn quiet_notes_are_turned_up_by_their_attacks() {
        // A bass line a note a half second, each losing 8 dB a second, 8 dB quieter from the middle.
        let bar = |peak: f32| -> Vec<f32> { (0..12).flat_map(|_| pluck(RATE, 0.5, 55.0, peak, 8.0)).collect() };
        let track = [bar(0.2), bar(0.2 * gain(-8.0))].concat();
        let settings = Settings { target_lufs: loudness(RATE, &bar(0.2)), range_db: 12.0, ..Default::default() };
        let out = apply(&track, &ride(&settings, RATE, &track, &[]).0);
        let first = loudness(RATE, &out[at(3.0)..at(6.0)]);
        let second = loudness(RATE, &out[at(9.0)..at(12.0)]);
        assert!((first - second).abs() < 1.0, "{first} then {second}");
    }

    #[test]
    fn the_shape_of_a_note_is_left_alone() {
        // Once settled on a steady line, the gain barely moves within a note.
        let line: Vec<f32> = (0..16).flat_map(|_| pluck(RATE, 0.5, 55.0, 0.2, 12.0)).collect();
        let (gains, _) = ride(&Settings::default(), RATE, &line, &[]);
        let settled = &gains[at(4.0)..];
        let moved = settled.iter().copied().fold(f32::MIN, f32::max) - settled.iter().copied().fold(f32::MAX, f32::min);
        assert!(moved < 0.5, "{moved}");
    }

    /// Two bars of drums and a chord at about `lufs`.
    fn mix(seconds: f32, lufs: f32) -> Vec<f32> {
        let mut noise = Noise(3);
        let mut band = |t: f32| {
            let beat = t % 0.5;
            let kick = (TAU * 55.0 * beat).sin() * (-beat * 12.0).exp();
            let hat = noise.next() * (-(t % 0.25) * 60.0).exp() * 0.3;
            let chord: f32 = [220.0, 277.2, 329.6].iter().map(|hz| (TAU * hz * t).sin()).sum::<f32>() * 0.2;
            kick + hat + chord
        };
        let measured = loudness(RATE, &sound(RATE, 4.0, &mut band));
        sound(RATE, seconds, |t| band(t) * gain(lufs - measured))
    }

    #[test]
    fn above_the_mix_it_keeps_its_distance_as_the_song_gets_louder_and_quieter() {
        let settings = Settings { reference: Reference::Mix, distance_lu: 3.0, range_db: 12.0, ..Default::default() };
        let song = [mix(6.0, -24.0), mix(6.0, -16.0), mix(6.0, -26.0)].concat();
        let track = phrase(RATE, 18.0, -20.0);
        let out = apply(&track, &ride(&settings, RATE, &track, &song).0);
        for part in [3.0..6.0, 9.0..12.0, 15.0..18.0] {
            let span = at(part.start)..at(part.end);
            let distance = loudness(RATE, &out[span.clone()]) - loudness(RATE, &song[span]);
            assert!((distance - 3.0).abs() < 1.0, "{distance} at {part:?}");
        }
    }

    #[test]
    fn a_mix_that_stops_or_fades_does_not_take_the_track_with_it() {
        let settings = Settings { reference: Reference::Mix, range_db: 12.0, ..Default::default() };
        let faded: Vec<f32> = mix(8.0, -20.0).iter().enumerate().map(|(i, x)| x * gain(-8.0 * i as f32 / RATE)).collect();
        for ending in [silence(8.0), faded] {
            let song = [mix(5.0, -20.0), ending].concat();
            let track = phrase(RATE, 13.0, -20.0);
            let (gains, readings) = ride(&settings, RATE, &track, &song);
            let (before, after) = (gains[at(5.0)], *gains.last().unwrap());
            assert!((after - before).abs() < 0.5, "{before} went to {after}");
            assert_eq!(readings.last().unwrap().state, State::Riding);
        }
    }

    #[test]
    fn with_no_mix_the_track_passes_untouched() {
        let settings = Settings { reference: Reference::Mix, ..Default::default() };
        let track = phrase(RATE, 5.0, -30.0);
        for mix in [vec![], silence(5.0)] {
            let (gains, readings) = ride(&settings, RATE, &track, &mix);
            assert!(gains.iter().all(|&db| db == 0.0));
            assert!(readings.iter().all(|r| r.state == State::NoMix && r.target_lufs.is_none()));
        }
    }

    #[test]
    fn it_turns_up_at_its_speed_and_down_twice_as_fast() {
        for speed_db_s in [2.0, 10.0, 30.0] {
            let settings = Settings { speed_db_s, range_db: 18.0, ..Default::default() };
            let track = [phrase(RATE, 6.0, -36.0), phrase(RATE, 6.0, -8.0)].concat();
            let (gains, _) = ride(&settings, RATE, &track, &[]);
            // Over 100 ms, which the rounding of one sample doesn't reach.
            let moves: Vec<f32> = gains.windows(at(0.1) + 1).map(|w| (w[at(0.1)] - w[0]) * 10.0).collect();
            let up = moves.iter().copied().fold(f32::MIN, f32::max);
            let down = moves.iter().copied().fold(f32::MAX, f32::min);
            assert!((up / speed_db_s - 1.0).abs() < 0.02, "{up} dB a second up for {speed_db_s}");
            assert!((down / (speed_db_s * DOWN_SPEED) + 1.0).abs() < 0.02, "{down} dB a second down for {speed_db_s}");
        }
    }

    #[test]
    fn the_gain_never_jumps_even_when_every_knob_does() {
        let loud = Settings { target_lufs: -6.0, range_db: 18.0, speed_db_s: 40.0, hold_below_lufs: -70.0, ..Default::default() };
        let quiet = Settings { target_lufs: -40.0, range_db: 1.0, speed_db_s: 40.0, reference: Reference::Mix, ..Default::default() };
        let track = phrase(RATE, 8.0, -20.0);
        let mut rider = Rider::new(RATE);
        let mut last = 0.0;
        for (i, &x) in track.iter().enumerate() {
            rider.set(if (i / at(0.7)).is_multiple_of(2) { &loud } else { &quiet });
            rider.process(&[x], &[x]);
            let moved = (rider.gain_db - last).abs();
            // 80 dB a second is under two thousandths of a dB a sample: no step to hear.
            assert!(moved <= 80.0 / RATE as f64 + 1e-9, "{moved} dB at sample {i}");
            last = rider.gain_db;
        }
    }

    #[test]
    fn the_ride_is_the_same_at_every_sample_rate() {
        let ride_at = |rate: f32| {
            let track = [phrase(rate, 3.0, -27.0), phrase(rate, 3.0, -14.0), pluck(rate, 2.0, 110.0, 0.2, 6.0)].concat();
            ride(&Settings::default(), rate, &track, &[]).0
        };
        let reference = ride_at(RATE);
        for rate in [44_100.0, 96_000.0, 192_000.0] {
            let gains = ride_at(rate);
            for ms in (0..8_000).step_by(20) {
                let of = |gains: &[f32], rate: f32| gains[(ms as f32 * rate / 1_000.0) as usize];
                let (a, b) = (of(&reference, RATE), of(&gains, rate));
                // A reading that comes 10 ms sooner or later at 10 to 20 dB a second.
                assert!((a - b).abs() < 0.25, "{a} and {b} at {ms} ms and {rate} Hz");
            }
        }
    }

    #[test]
    fn both_channels_count_as_on_a_loudness_meter() {
        let track = phrase(RATE, 2.0, -20.0);
        let read = |channels: usize| {
            let mut rider = Rider::new(RATE);
            track.iter().filter_map(|&x| rider.process(&[x; MAX_CHANNELS][..channels], &[]).1).last().unwrap().track_lufs
        };
        let (mono, stereo) = (read(1), read(2));
        assert!((stereo - mono - 3.01).abs() < 0.01, "{mono} and {stereo}");
    }
}
