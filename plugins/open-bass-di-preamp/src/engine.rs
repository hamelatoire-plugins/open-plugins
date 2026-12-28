//! The preamp as the plugin plays it: `crates/di-preamp`, with every change made without a click
//! (ADR 0001). The settings arrive smoothed, one set per sample. The voicing and the low cut can
//! only jump, so a copy of the preamp takes the new ones and is faded in.
//!
//! No latency, and nothing here allocates.

use di_preamp::{DiPreamp, Settings};

/// How often the tone bands are recalculated, in samples.
const CONTROL_BLOCK: usize = 16;
/// How long a change of voicing or low cut takes, in seconds.
const CROSSFADE_S: f32 = 0.02;

/// The choices that jump: the voicing and the low cut in Hz.
type Switches = (bool, f32);

pub struct Engine {
    /// The preamp that plays, and during a crossfade the one that takes over.
    live: DiPreamp,
    next: DiPreamp,
    /// The switches of the newest preamp of the two.
    switches: Switches,
    /// How much of `next` is heard, 0 to 1. `None` when there's no crossfade.
    cross: Option<f32>,
    cross_step: f32,
    /// Samples since the tone bands were recalculated. Kept between blocks, so a glide takes as
    /// long at any block size.
    since_update: usize,
}

impl Engine {
    /// Starts at `s`, with nothing fading.
    pub fn new(sample_rate: f32, s: &Settings) -> Self {
        let mut live = DiPreamp::new(sample_rate);
        live.set(s);
        live.settle();
        Self {
            live,
            next: live,
            switches: (s.valve, s.low_cut_hz),
            cross: None,
            cross_step: 1.0 / (CROSSFADE_S * sample_rate),
            since_update: CONTROL_BLOCK,
        }
    }

    /// Clears the memory and ends the fades. The settings stay.
    pub fn reset(&mut self) {
        if self.cross.take().is_some() {
            self.live = self.next;
        }
        self.live.reset();
        self.live.settle();
        self.since_update = CONTROL_BLOCK;
    }

    /// Runs one sample of each channel. Off, it's a bit-exact bypass.
    #[inline]
    pub fn process(&mut self, s: &Settings, frame: &mut [f32]) {
        if s.on && self.live.off() {
            // It wasn't running, so its memory is of an old note.
            self.live.reset();
            self.next.reset();
        }
        if self.cross.is_none() && self.switches != (s.valve, s.low_cut_hz) {
            self.switches = (s.valve, s.low_cut_hz);
            self.next = self.live;
            self.next.set_switches(s.valve, s.low_cut_hz);
            self.cross = Some(0.0);
        }

        let retune = self.since_update >= CONTROL_BLOCK;
        self.since_update = if retune { 1 } else { self.since_update + 1 };
        prepare(&mut self.live, s, retune);
        let Some(cross) = self.cross.as_mut() else {
            self.live.process(frame);
            return;
        };
        prepare(&mut self.next, s, retune);
        let mut new = [0.0; di_preamp::MAX_CHANNELS];
        for (n, x) in new.iter_mut().zip(frame.iter()) {
            *n = *x;
        }
        self.live.process(frame);
        self.next.process(&mut new);
        *cross += self.cross_step;
        let done = *cross >= 1.0;
        for (x, n) in frame.iter_mut().zip(new) {
            *x = if done { n } else { *x + (n - *x) * *cross };
        }
        if done {
            self.live = self.next;
            self.cross = None;
        }
    }
}

/// Everything that moves smoothly.
fn prepare(preamp: &mut DiPreamp, s: &Settings, retune: bool) {
    preamp.set_on(s.on);
    preamp.set_amounts(s.drive, s.blend, s.level_db);
    if retune {
        preamp.set_tone(s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    const SR: f32 = 48_000.0;

    fn settings() -> Settings {
        crate::PreampParams::default().settings()
    }

    fn bass(i: usize) -> f32 {
        let t = i as f32 / SR;
        0.3 * (TAU * 41.2 * t).sin() + 0.1 * (TAU * 82.4 * t).sin() + 0.05 * (TAU * 700.0 * t).sin()
    }

    /// Plays 0.2 s at `from`, then 0.2 s at `to`.
    fn change(from: Settings, to: Settings) -> Vec<f32> {
        let mut engine = Engine::new(SR, &from);
        (0..19_200)
            .map(|i| {
                let mut x = [bass(i)];
                engine.process(if i < 9_600 { &from } else { &to }, &mut x);
                x[0]
            })
            .collect()
    }

    /// The largest bend between three neighbouring samples: small in a smooth sound, however loud,
    /// and large at a click.
    fn roughest(x: &[f32]) -> f32 {
        x.windows(3).fold(0.0, |a, w| a.max((w[2] - 2.0 * w[1] + w[0]).abs()))
    }

    #[test]
    fn it_sounds_exactly_like_the_pedalboards_preamp() {
        // The pedal sets everything at once, with the mid at 500 or 800 Hz.
        for (valve, low_cut_hz, mid_hz) in [(false, 120.0, 500.0), (true, 0.0, 800.0)] {
            let s = Settings { valve, low_cut_hz, mid_hz, mid_db: 5.0, grunt_db: -3.0, blend: 0.3, ..settings() };
            let mut pedal = DiPreamp::new(SR);
            pedal.set(&s);
            pedal.settle();
            let mut engine = Engine::new(SR, &s);
            for i in 0..9_600 {
                let (mut a, mut b) = ([bass(i), -bass(i)], [bass(i), -bass(i)]);
                pedal.process(&mut a);
                engine.process(&s, &mut b);
                assert_eq!(a, b, "sample {i}");
            }
        }
    }

    #[test]
    fn switches_and_the_bypass_fade_instead_of_clicking() {
        let from = Settings { drive: 0.5, ..settings() };
        for to in [
            Settings { valve: true, ..from },
            Settings { low_cut_hz: 0.0, ..from },
            Settings { valve: true, low_cut_hz: 160.0, ..from },
            Settings { on: false, ..from },
        ] {
            for (a, b) in [(from, to), (to, from)] {
                let y = change(a, b);
                // Either side of the change, once each has settled.
                let steady = roughest(&y[4_800..9_590]).max(roughest(&y[14_400..]));
                let during = roughest(&y[9_590..11_000]);
                assert!(during < 1.5 * steady, "{a:?} to {b:?}: {during} during, {steady} steady");
            }
        }
    }

    #[test]
    fn a_switch_turned_twice_quickly_ends_at_the_last_choice() {
        let start = settings();
        let mut engine = Engine::new(SR, &start);
        let end = Settings { valve: true, low_cut_hz: 0.0, ..start };
        for i in 0..19_200 {
            let s = match i {
                0..=4_799 => start,
                4_800..=5_000 => Settings { valve: true, ..start },
                _ => end,
            };
            engine.process(&s, &mut [bass(i)]);
        }
        assert!(engine.cross.is_none());
        assert_eq!(engine.switches, (true, 0.0));
    }

    #[test]
    fn off_is_a_bit_exact_bypass_once_faded() {
        let on = settings();
        let y = change(on, Settings { on: false, valve: !on.valve, ..on });
        for (i, y) in y.iter().enumerate().skip(9_600 + 1_000) {
            assert_eq!(y.to_bits(), bass(i).to_bits(), "sample {i}");
        }
    }
}
