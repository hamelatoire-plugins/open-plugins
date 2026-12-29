//! A plugin's bypass whose tail rings out: the input stops feeding the effect, the dry signal
//! passes, and the effect runs on until its tail is quiet. It began as Open Delay's (its ADR 0023),
//! from Open Bass Pedalboard's trails (its ADR 0062), and Open Reverb uses it too.
//!
//! It counts in samples, so it doesn't depend on how the host cuts its blocks. Nothing here
//! allocates.

use crate::TRAIL_PARK_LEVEL;

/// How long the effect's input takes to fade when the plugin is bypassed.
pub const BYPASS_FADE_MS: f32 = 10.0;
/// How long a tail that reaches its cap takes to fade out.
pub const TAIL_FADE_MS: f32 = 50.0;

/// What the effect does with a sample.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pass {
    /// Bypassed with nothing left to ring: pass the input on untouched and don't run the effect.
    Parked,
    /// The first sample after being parked: clear the effect's memory, so no old tail is
    /// replayed, then run it.
    Restart,
    /// Run the effect.
    Run,
}

/// The bypass of one plugin.
#[derive(Clone, Copy, Debug)]
pub struct Bypass {
    sample_rate: f32,
    on: bool,
    /// How much of the input feeds the effect and the mix: 1 normally, 0 once bypassed.
    send: f32,
    send_step: f32,
    /// True while the tail rings.
    tail: bool,
    /// The tail's gain: 1 while it rings, falling to 0 once it reaches its cap.
    tail_gain: f32,
    tail_fade_step: f32,
    /// How many samples the tail has been quiet, and how long it has rung.
    quiet: u32,
    age: u32,
    /// The tail parks after this many quiet samples, and fades out after `cap`.
    quiet_len: u32,
    cap: u32,
    parked: bool,
}

impl Bypass {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            on: false,
            send: 1.0,
            send_step: 1.0 / (BYPASS_FADE_MS * 0.001 * sample_rate),
            tail: false,
            tail_gain: 0.0,
            tail_fade_step: 1.0 / (TAIL_FADE_MS * 0.001 * sample_rate),
            quiet: 0,
            age: 0,
            quiet_len: 0,
            cap: 0,
            parked: false,
        }
    }

    /// Switches the bypass on or off. With `trails`, the tail rings out when it comes on.
    pub fn set(&mut self, on: bool, trails: bool) {
        if on && !self.on && trails {
            self.tail = true;
            self.tail_gain = 1.0;
            self.quiet = 0;
            self.age = 0;
        }
        self.on = on;
    }

    /// The tail parks once it has been under -80 dB for `quiet_ms`, which must be longer than any
    /// gap in it. After `cap_ms` it fades out.
    pub fn set_lengths(&mut self, quiet_ms: f32, cap_ms: f32) {
        let samples = |ms: f32| (ms * 0.001 * self.sample_rate) as u32;
        self.quiet_len = samples(quiet_ms);
        self.cap = samples(cap_ms);
    }

    /// Jumps to where `on` leads, with no fade and no tail: for a fresh start, such as a session
    /// that opens bypassed.
    pub fn settle(&mut self, on: bool) {
        self.on = on;
        self.send = if on { 0.0 } else { 1.0 };
        self.parked = on;
        self.tail = false;
    }

    /// Whether the plugin is bypassed with no tail left, so its output is its input.
    pub fn parked(&self) -> bool {
        self.parked
    }

    /// Whether the plugin is bypassed and its tail is ringing.
    pub fn ringing(&self) -> bool {
        self.on && self.tail
    }

    /// Call once per sample, first.
    #[inline]
    pub fn advance(&mut self) -> Pass {
        let restart = self.parked;
        if self.parked {
            if self.on {
                return Pass::Parked;
            }
            self.parked = false;
        }
        let target = if self.on { 0.0 } else { 1.0 };
        if self.send < target {
            self.send = (self.send + self.send_step).min(1.0);
        } else if self.send > target {
            self.send = (self.send - self.send_step).max(0.0);
        }
        if self.send >= 1.0 {
            // Back on fully: a tail still ringing has been handed back to the mix.
            self.tail = false;
        }
        if restart {
            Pass::Restart
        } else {
            Pass::Run
        }
    }

    /// How much of the input feeds the effect now, 0 to 1.
    #[inline]
    pub fn send(&self) -> f32 {
        self.send
    }

    /// The plugin's output: `processed` when it's on. Bypassed, it fades to `dry`, while `wet`
    /// (the effect's part of `processed`, at its level there) keeps its level as it rings out.
    #[inline]
    pub fn mix(&self, dry: f32, processed: f32, wet: f32) -> f32 {
        if self.send >= 1.0 {
            return processed;
        }
        let tail = if self.tail { wet * (1.0 - self.send) * self.tail_gain } else { 0.0 };
        dry * (1.0 - self.send) + processed * self.send + tail
    }

    /// Call once per sample, last, with the effect's peak `level`. Parks a tail that has been
    /// quiet long enough, or has faded out at its cap.
    #[inline]
    pub fn step(&mut self, level: f32) {
        if !self.on || self.send > 0.0 {
            return;
        }
        if self.tail {
            self.age = self.age.saturating_add(1);
            self.quiet = if level < TRAIL_PARK_LEVEL { self.quiet.saturating_add(1) } else { 0 };
            if self.quiet >= self.quiet_len {
                self.tail = false;
            } else if self.age >= self.cap {
                self.tail_gain -= self.tail_fade_step;
                self.tail = self.tail_gain > 0.0;
            }
        }
        self.parked = !self.tail;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    /// Counts the samples from the bypass until it parks, with an effect that peaks at `level`.
    fn samples_until_parked(trails: bool, level: f32) -> usize {
        let mut bypass = Bypass::new(SR);
        bypass.set_lengths(200.0, 1_000.0);
        bypass.set(true, trails);
        (0..SR as usize * 5)
            .find(|_| {
                bypass.advance();
                bypass.step(level);
                bypass.parked()
            })
            .expect("parks")
    }

    #[test]
    fn a_tail_parks_when_quiet_and_fades_out_at_its_cap() {
        let ms = |samples: usize| samples as f32 * 1000.0 / SR;
        assert!((ms(samples_until_parked(false, 0.5)) - 10.0).abs() < 0.1);
        assert!((ms(samples_until_parked(true, 0.0)) - 210.0).abs() < 0.1);
        assert!((ms(samples_until_parked(true, 0.5)) - 1_060.0).abs() < 0.2);
    }

    #[test]
    fn it_passes_the_sound_untouched_when_on_and_restarts_after_being_parked() {
        let mut bypass = Bypass::new(SR);
        assert_eq!(bypass.advance(), Pass::Run);
        assert_eq!(bypass.mix(0.3, 0.7, 0.4), 0.7);
        bypass.settle(true);
        assert_eq!(bypass.advance(), Pass::Parked);
        bypass.set(false, true);
        assert_eq!(bypass.advance(), Pass::Restart);
        assert_eq!(bypass.advance(), Pass::Run);
    }

    #[test]
    fn the_wet_keeps_its_level_while_the_dry_fades_in() {
        let mut bypass = Bypass::new(SR);
        bypass.set_lengths(200.0, 1_000.0);
        bypass.set(true, true);
        // A silent dry signal, and an effect whose whole output is its tail.
        for _ in 0..2_000 {
            bypass.advance();
            assert!((bypass.mix(0.0, 0.5, 0.5) - 0.5).abs() < 1e-6);
            bypass.step(0.5);
        }
        assert!(bypass.ringing());
    }

    #[test]
    fn processing_never_allocates() {
        let mut bypass = Bypass::new(SR);
        nice_assert_no_alloc::assert_no_alloc(|| {
            for i in 0..100_000 {
                bypass.set_lengths(20.0, 100.0);
                bypass.set((i / 9_000) % 2 == 1, true);
                bypass.advance();
                std::hint::black_box(bypass.mix(0.1, 0.2, 0.3));
                bypass.step(0.1);
            }
        });
    }
}
