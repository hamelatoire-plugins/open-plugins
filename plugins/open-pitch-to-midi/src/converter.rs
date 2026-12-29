//! The whole path from samples to note events, without the plugin around it, so it can be tested
//! on synthetic audio.

use crate::analyzer::{Analyzer, Listening};
use crate::tracker::{Events, NoteTracker, Reading, Settings};

/// What one analysis produced.
#[derive(Debug, Clone, Copy)]
pub struct Update {
    pub reading: Reading,
    pub events: Events,
    /// The sounding note as heard, before transposition.
    pub note: Option<i32>,
    /// How far the pitch is from that note, in semitones.
    pub bend: f32,
}

pub struct Converter {
    analyzer: Analyzer,
    tracker: NoteTracker,
}

impl Converter {
    pub fn new(sample_rate: f32) -> Self {
        let analyzer = Analyzer::new(sample_rate);
        let tracker = NoteTracker::new(analyzer.hop_seconds());
        Self { analyzer, tracker }
    }

    pub fn reset(&mut self) {
        self.analyzer.reset();
        self.tracker.reset();
    }

    pub fn analyzer(&self) -> &Analyzer {
        &self.analyzer
    }

    /// Adds one mono sample. Returns an update at the end of every hop.
    pub fn push(&mut self, sample: f32, listening: &Listening, settings: &Settings) -> Option<Update> {
        let reading = self.analyzer.push(sample, listening)?;
        let holdoff = self.analyzer.half_frame_hops(listening.range);
        let events = self.tracker.update(reading, settings, holdoff);
        Some(Update { reading, events, note: self.tracker.current(), bend: self.tracker.bend() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analyzer::Range;
    use crate::tracker::Event;
    use std::f32::consts::TAU;

    const SAMPLE_RATE: f32 = 48_000.0;
    const SETTINGS: Settings = Settings { gate_db: -50.0, retrigger: true };

    fn freq(midi: i32) -> f32 {
        440.0 * 2f32.powf((midi - 69) as f32 / 12.0)
    }

    /// A plucked string: a 2 ms attack, then an exponential decay with `decay` seconds per
    /// e-fold, and a few harmonics.
    fn pluck(midi: i32, amplitude: f32, decay: f32, seconds: f32) -> Vec<f32> {
        let f = freq(midi);
        (0..(seconds * SAMPLE_RATE) as usize)
            .map(|i| {
                let t = i as f32 / SAMPLE_RATE;
                let env = (t / 0.002).min(1.0) * (-t / decay).exp();
                env * amplitude
                    * (0.6 * (TAU * f * t).sin() + 0.3 * (TAU * 2.0 * f * t + 0.5).sin() + 0.1 * (TAU * 3.0 * f * t + 1.0).sin())
            })
            .collect()
    }

    /// As a session from before the guard and the fine tuning listens.
    fn plain(range: Range) -> Listening {
        Listening { range, octave_guard: false, fine_tuning: false }
    }

    /// Runs `audio` through a converter and returns each event with its time in seconds.
    fn run(audio: &[f32], range: Range) -> Vec<(f32, Event)> {
        run_with(audio, &plain(range))
    }

    fn run_with(audio: &[f32], listening: &Listening) -> Vec<(f32, Event)> {
        let mut converter = Converter::new(SAMPLE_RATE);
        let mut out = Vec::new();
        for (i, &s) in audio.iter().enumerate() {
            if let Some(update) = converter.push(s, listening, &SETTINGS) {
                for e in update.events.iter() {
                    out.push((i as f32 / SAMPLE_RATE, e));
                }
            }
        }
        out
    }

    fn notes_on(events: &[(f32, Event)]) -> Vec<i32> {
        events
            .iter()
            .filter_map(|(_, e)| match e {
                Event::NoteOn { note, .. } => Some(*note),
                Event::NoteOff => None,
            })
            .collect()
    }

    /// Checks that note-ons and note-offs alternate, starting with an on and ending with an off.
    fn assert_balanced(events: &[(f32, Event)]) {
        let mut on = false;
        for (t, e) in events {
            match e {
                Event::NoteOn { .. } => assert!(!on, "two note-ons in a row at {t}s: {events:?}"),
                Event::NoteOff => assert!(on, "note-off with no note at {t}s: {events:?}"),
            }
            on = matches!(e, Event::NoteOn { .. });
        }
        assert!(!on, "a note never stopped: {events:?}");
    }

    fn silence(seconds: f32) -> Vec<f32> {
        vec![0.0; (seconds * SAMPLE_RATE) as usize]
    }

    #[test]
    fn a_guitar_note_starts_quickly_and_stops_when_it_dies_away() {
        let mut audio = pluck(40, 0.3, 0.3, 2.5);
        audio.extend(silence(0.3));
        let events = run(&audio, Range::GuitarFromD2);
        assert_eq!(notes_on(&events), [40]);
        assert_balanced(&events);
        let latency = events[0].0;
        assert!(latency < 0.045, "note-on after {latency}s");
    }

    #[test]
    fn every_guitar_string_reads_as_its_note() {
        for midi in [40, 45, 50, 55, 59, 64, 76, 88] {
            let mut audio = pluck(midi, 0.3, 0.4, 1.0);
            audio.extend(silence(0.5));
            let events = run(&audio, Range::GuitarFromD2);
            assert_eq!(notes_on(&events), [midi], "{events:?}");
        }
    }

    #[test]
    fn a_low_b_on_bass_reads_in_the_bass_range() {
        let mut audio = pluck(23, 0.3, 0.6, 1.5);
        audio.extend(silence(0.5));
        let events = run(&audio, Range::BassFromB0);
        assert_eq!(notes_on(&events), [23]);
        assert_balanced(&events);
        let latency = events[0].0;
        assert!(latency < 0.11, "note-on after {latency}s");
    }

    #[test]
    fn a_bass_line_plays_each_note_once() {
        let line = [33, 33, 36, 38, 40, 28];
        let mut audio = Vec::new();
        for &midi in &line {
            // Each new pluck cuts the last one off, as on a real bass.
            audio.extend(pluck(midi, 0.3, 0.5, 0.35));
        }
        audio.extend(silence(0.5));
        let events = run(&audio, Range::BassFromD1);
        assert_eq!(notes_on(&events), line, "{events:?}");
        assert_balanced(&events);
    }

    #[test]
    fn plucking_the_same_note_again_retriggers_it() {
        let mut audio = pluck(45, 0.15, 0.5, 0.5);
        audio.extend(pluck(45, 0.3, 0.5, 0.5));
        audio.extend(silence(0.5));
        let events = run(&audio, Range::GuitarFromD2);
        assert_eq!(notes_on(&events), [45, 45], "{events:?}");
        assert_balanced(&events);
    }

    #[test]
    fn a_held_low_note_never_retriggers_itself() {
        // No decay at all: the envelope's ripple on the slowest waveform mustn't look like plucks.
        for (midi, range) in [(23, Range::BassFromB0), (26, Range::BassFromD1), (38, Range::GuitarFromD2)] {
            let mut audio = pluck(midi, 0.3, 1e9, 2.0);
            audio.extend(silence(0.5));
            let events = run(&audio, range);
            assert_eq!(notes_on(&events), [midi], "{events:?}");
        }
    }

    #[test]
    fn a_quiet_signal_plays_nothing() {
        let audio = pluck(45, 0.002, 0.5, 1.0);
        assert!(run(&audio, Range::GuitarFromD2).is_empty());
    }

    #[test]
    fn a_soft_pluck_is_quieter_than_a_hard_one() {
        let velocity = |amplitude| {
            let events = run(&pluck(45, amplitude, 0.5, 0.3), Range::GuitarFromD2);
            match events.first() {
                Some((_, Event::NoteOn { velocity, .. })) => *velocity,
                other => panic!("{other:?}"),
            }
        };
        let (soft, hard) = (velocity(0.02), velocity(0.5));
        assert!(soft + 0.2 < hard, "{soft} vs {hard}");
    }

    /// A plucked low string whose second harmonic is far above its fundamental, as near the neck
    /// or through a small pickup.
    fn weak_pluck(midi: i32, fundamental: f32, seconds: f32) -> Vec<f32> {
        let f = freq(midi);
        (0..(seconds * SAMPLE_RATE) as usize)
            .map(|i| {
                let t = i as f32 / SAMPLE_RATE;
                let env = 0.3 * (t / 0.002).min(1.0) * (-t / 0.5).exp();
                let partial = |k: f32, level: f32| level * (TAU * k * f * t + 0.7 * k).sin();
                env * (partial(1.0, fundamental) + partial(2.0, 1.0) + partial(3.0, 0.05) + partial(4.0, 0.4))
            })
            .collect()
    }

    #[test]
    fn the_octave_guard_plays_weak_low_notes_at_their_own_octave() {
        for (range, line) in [(Range::BassFromB0, [23, 28]), (Range::GuitarFromD2, [38, 40])] {
            for midi in line {
                let mut audio = weak_pluck(midi, 0.15, 0.4);
                audio.extend(silence(0.2));
                assert_eq!(notes_on(&run(&audio, range)), [midi + 12], "without the guard");
                let guarded = run_with(&audio, &Listening { octave_guard: true, ..plain(range) });
                assert_eq!(notes_on(&guarded), [midi], "{guarded:?}");
                assert_balanced(&guarded);
            }
        }
    }

    #[test]
    fn the_octave_guard_leaves_a_line_with_octaves_alone() {
        let line = [28, 40, 28, 33, 45, 38, 26, 38];
        let mut audio = Vec::new();
        for &midi in &line {
            audio.extend(pluck(midi, 0.3, 0.5, 0.35));
        }
        audio.extend(silence(0.5));
        let guarded = run_with(&audio, &Listening { octave_guard: true, ..plain(Range::BassFromD1) });
        assert_eq!(notes_on(&guarded), line, "{guarded:?}");
        assert_balanced(&guarded);
        // A note the guard has to check still sounds within the time the window shows for the range.
        let frame = Analyzer::new(SAMPLE_RATE).frame_seconds(Range::BassFromD1);
        let first = |note: i32| guarded.iter().find(|(_, e)| matches!(e, Event::NoteOn { note: n, .. } if *n == note)).map(|(t, _)| *t);
        let late = first(40).expect("an E2") - 0.35;
        assert!(late < frame + 0.015, "E2 after {late}s");
    }

    /// A stiff string: partial `k` is sharp by the stiffness `b`, as `sqrt(1 + b k²)`.
    fn stiff(midi: i32, b: f32, seconds: f32) -> Vec<f32> {
        let f = freq(midi);
        (0..(seconds * SAMPLE_RATE) as usize)
            .map(|i| {
                let t = i as f64 / SAMPLE_RATE as f64;
                let partial = |k: i32| {
                    let hz = f as f64 * k as f64 * (1.0 + b as f64 * (k * k) as f64).sqrt();
                    let level = if k == 1 { 0.4 } else { 1.0 / k as f64 };
                    level * (std::f64::consts::TAU * hz * t).sin()
                };
                (0.2 * (-t / 1.5).exp() * (1..=8).map(partial).sum::<f64>()) as f32
            })
            .collect()
    }

    /// The last bend of a held note, in cents.
    fn held_cents(audio: &[f32], listening: &Listening, sample_rate: f32) -> f32 {
        let mut converter = Converter::new(sample_rate);
        let update = audio.iter().filter_map(|&s| converter.push(s, listening, &SETTINGS)).last().expect("a reading");
        assert!(update.note.is_some(), "no note");
        100.0 * update.bend
    }

    #[test]
    fn fine_tuning_reads_a_stiff_string_in_tune() {
        for (midi, range) in [(23, Range::BassFromB0), (40, Range::GuitarFromD2)] {
            let audio = stiff(midi, 2e-4, 0.8);
            let before = held_cents(&audio, &plain(range), SAMPLE_RATE);
            let after = held_cents(&audio, &Listening { fine_tuning: true, ..plain(range) }, SAMPLE_RATE);
            println!("note {midi}: {before:+.2} cents, {after:+.2} with the fine tuning");
            assert!(before > 3.0, "the stiffness should read sharp: {before:+.2} cents");
            assert!(after.abs() < 0.5, "note {midi}: {after:+.2} cents");
        }
    }

    #[test]
    fn fine_tuning_still_follows_a_bend() {
        // Half a semitone up over 0.2 s, after the note has been corrected.
        let f = freq(40);
        let mut phase = 0.0f32;
        let audio: Vec<f32> = (0..72_000)
            .map(|i| {
                let bend = ((i as f32 / SAMPLE_RATE - 1.0) / 0.2).clamp(0.0, 1.0) * 0.5;
                phase = (phase + f * 2f32.powf(bend / 12.0) / SAMPLE_RATE) % 1.0;
                0.2 * ((TAU * phase).sin() + 0.5 * (TAU * 2.0 * phase).sin() + 0.3 * (TAU * 3.0 * phase).sin())
            })
            .collect();
        let cents = held_cents(&audio, &Listening { fine_tuning: true, ..plain(Range::GuitarFromD2) }, SAMPLE_RATE);
        assert!((cents - 50.0).abs() < 1.0, "{cents:+.2} cents");
    }
}

/// `process` must never allocate (the same rule as the tuner's ADR 0004). nih-plug's
/// `assert_process_allocs` only checks inside a host, so this test runs real audio through the
/// converter under the same check.
#[cfg(test)]
mod no_allocations {
    use super::*;
    use crate::analyzer::Range;
    use std::f32::consts::TAU;

    #[test]
    fn pushing_samples_never_allocates() {
        let settings = Settings { gate_db: -50.0, retrigger: true };
        let mut converter = Converter::new(48_000.0);
        let audio: Vec<f32> = (0..48_000)
            .map(|i| {
                let t = i as f32 / 48_000.0;
                // A new note every 100 ms, so notes start, change and stop.
                let midi = 28 + (i / 4_800) * 3;
                let f = 440.0 * 2f32.powf((midi - 69) as f32 / 12.0);
                0.3 * (-(t % 0.1) / 0.2).exp() * (TAU * f * t).sin()
            })
            .collect();

        let events = nice_assert_no_alloc::assert_no_alloc(|| {
            let mut events = 0;
            for (range, extras) in [(Range::BassFromB0, false), (Range::GuitarFromD2, true), (Range::BassFromB0, true)] {
                let listening = Listening { range, octave_guard: extras, fine_tuning: extras };
                for &s in &audio {
                    if let Some(update) = converter.push(s, &listening, &settings) {
                        events += update.events.iter().count();
                    }
                }
            }
            events
        });
        assert!(events > 0, "the test audio should play notes");
    }
}
