//! The click sounds, synthesised from their age in samples (ADR 0003). Nothing here allocates.

use std::f32::consts::TAU;

/// Clicks that can ring at once. The shortest gap between clicks is shorter than the longest sound.
const VOICES: usize = 4;
/// The last part of every sound fades to nothing, so none ends on a step.
const FADE_SECONDS: f32 = 0.002;

/// What a click sounds like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    /// A short, bright tick.
    Click,
    /// A plain tone.
    Beep,
    /// Two hollow resonances, like a wood block.
    Wood,
    /// A burst of noise, like a shaker.
    Noise,
}

/// Which of a sound's three versions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stress {
    /// Higher than the others.
    Accent,
    Normal,
    /// The normal sound, played more quietly.
    Quiet,
}

impl Stress {
    /// The click's peak level under the Level control, in dB.
    pub fn db(self) -> f32 {
        match self {
            Stress::Accent => 0.0,
            Stress::Normal => -4.0,
            Stress::Quiet => -14.0,
        }
    }
}

impl Sound {
    /// How long the sound lasts, in seconds.
    pub fn seconds(self) -> f32 {
        match self {
            Sound::Click => 0.030,
            Sound::Beep => 0.045,
            Sound::Wood => 0.070,
            Sound::Noise => 0.050,
        }
    }

    /// Its pitch in Hz. An accent is higher, so it stands out on small speakers too.
    pub fn pitch_hz(self, stress: Stress) -> f32 {
        let (accent, other) = match self {
            Sound::Click => (2_600.0, 1_800.0),
            Sound::Beep => (1_320.0, 880.0),
            Sound::Wood => (1_150.0, 820.0),
            // The rate its noise changes at.
            Sound::Noise => (16_000.0, 9_000.0),
        };
        if stress == Stress::Accent {
            accent
        } else {
            other
        }
    }

    /// The sound `t` seconds after it starts, before the fade at its end. It peaks near 1.
    fn at(self, t: f32, pitch: f32) -> f32 {
        let sine = |hz: f32| (TAU * (hz * t).fract()).sin();
        match self {
            Sound::Click => 1.08 * (-t / 0.004).exp() * sine(pitch),
            Sound::Beep => (t / 0.001).min(1.0) * sine(pitch),
            Sound::Wood => 0.70 * (-t / 0.010).exp() * (sine(pitch) + 0.6 * sine(pitch * 1.52)),
            Sound::Noise => {
                // One random value for each step of its own rate, joined by lines, so it's the same
                // sound at any sample rate.
                let step = t * pitch;
                let (from, part) = (step.floor(), step.fract());
                1.16 * (-t / 0.009).exp() * (noise(from as u32) * (1.0 - part) + noise(from as u32 + 1) * part)
            }
        }
    }
}

/// -1 to 1, the same for the same `n`.
fn noise(n: u32) -> f32 {
    let mut z = n.wrapping_add(1).wrapping_mul(0x9e37_79b9);
    z = (z ^ (z >> 16)).wrapping_mul(0x21f0_aaad);
    z = (z ^ (z >> 15)).wrapping_mul(0x735a_2d97);
    ((z ^ (z >> 15)) >> 8) as f32 / (1 << 23) as f32 - 1.0
}

#[derive(Clone, Copy, Debug)]
struct Voice {
    sound: Sound,
    pitch: f32,
    gain: f32,
    /// Samples played.
    age: u32,
    /// Samples it lasts. It's silent from then on.
    length: u32,
}

/// Plays clicks, mono.
#[derive(Clone, Debug)]
pub struct Clicks {
    sample_rate: f32,
    voices: [Voice; VOICES],
    next: usize,
}

impl Clicks {
    pub fn new(sample_rate: f32) -> Self {
        let silent = Voice { sound: Sound::Click, pitch: 0.0, gain: 0.0, age: 0, length: 0 };
        Self { sample_rate, voices: [silent; VOICES], next: 0 }
    }

    /// Stops every click.
    pub fn reset(&mut self) {
        *self = Self::new(self.sample_rate);
    }

    /// Starts a click on the next sample, at a linear `gain`. The others ring on.
    pub fn start(&mut self, sound: Sound, stress: Stress, gain: f32) {
        let length = (sound.seconds() * self.sample_rate) as u32;
        self.voices[self.next] = Voice { sound, pitch: sound.pitch_hz(stress), gain, age: 0, length };
        self.next = (self.next + 1) % VOICES;
    }

    /// The next sample of every click that's ringing. It's 0 exactly when none is.
    #[inline]
    pub fn next_sample(&mut self) -> f32 {
        let mut out = 0.0;
        for voice in self.voices.iter_mut().filter(|v| v.age < v.length) {
            // From one sample in, since every sound starts at zero: its first sample is heard.
            let t = (voice.age + 1) as f32 / self.sample_rate;
            let left = (voice.length - voice.age) as f32 / self.sample_rate;
            out += voice.gain * voice.sound.at(t, voice.pitch) * (left / FADE_SECONDS).min(1.0);
            voice.age += 1;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOUNDS: [Sound; 4] = [Sound::Click, Sound::Beep, Sound::Wood, Sound::Noise];

    fn play(sound: Sound, stress: Stress, sample_rate: f32) -> Vec<f32> {
        let mut clicks = Clicks::new(sample_rate);
        clicks.start(sound, stress, 1.0);
        (0..(0.1 * sample_rate) as usize).map(|_| clicks.next_sample()).collect()
    }

    fn peak(samples: &[f32]) -> f32 {
        samples.iter().fold(0.0, |peak, x| peak.max(x.abs()))
    }

    #[test]
    fn every_sound_is_heard_from_its_first_sample_and_ends_in_silence() {
        for sound in SOUNDS {
            for sample_rate in [44_100.0, 48_000.0, 192_000.0] {
                let played = play(sound, Stress::Normal, sample_rate);
                assert!(played[0].abs() > 1e-4, "{sound:?} at {sample_rate} Hz starts with {}", played[0]);
                let end = (sound.seconds() * sample_rate) as usize;
                assert!(played[end..].iter().all(|x| *x == 0.0), "{sound:?}");
                // No step at the end: the last samples are far below the peak.
                assert!(peak(&played[end - 2..end]) < 0.03, "{sound:?} ends at {}", peak(&played[end - 2..end]));
            }
        }
    }

    #[test]
    fn every_sound_peaks_within_1_db_of_full_scale() {
        for sound in SOUNDS {
            for stress in [Stress::Accent, Stress::Normal] {
                for sample_rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
                    let db = 20.0 * peak(&play(sound, stress, sample_rate)).log10();
                    assert!(db.abs() < 1.0, "{sound:?} {stress:?} at {sample_rate} Hz peaks at {db:.2} dB");
                }
            }
        }
    }

    #[test]
    fn an_accent_is_higher_than_a_normal_beat() {
        // Zero crossings in the first 10 ms go up with the pitch.
        for sound in SOUNDS {
            let crossings = |stress| play(sound, stress, 48_000.0)[..480].windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0)).count();
            assert!(crossings(Stress::Accent) > crossings(Stress::Normal), "{sound:?}");
        }
    }

    #[test]
    fn a_click_does_not_cut_the_one_before_it() {
        let mut both = Clicks::new(48_000.0);
        both.start(Sound::Beep, Stress::Normal, 1.0);
        let alone = play(Sound::Beep, Stress::Normal, 48_000.0);
        for (n, first) in alone.iter().enumerate() {
            if n == 1_000 {
                both.start(Sound::Beep, Stress::Normal, 0.5);
            }
            let second = if n >= 1_000 { 0.5 * alone[n - 1_000] } else { 0.0 };
            assert!((both.next_sample() - first - second).abs() < 1e-6, "sample {n}");
        }
    }
}
