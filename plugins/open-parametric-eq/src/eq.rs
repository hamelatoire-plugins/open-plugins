//! The equalizer: eight bands in series, each on both channels, the mid, the side or one
//! channel, with coefficients that glide every sample toward what the parameters ask for. A band's
//! gain can also follow its own part of the input, and that part can be played alone (ADR 0016).

use crate::filter::{design, design_region, BandSettings, Coefs, Svf, Tick, MAX_STAGES};
use crate::makeup::Makeup;
use crate::region::{Dynamics, Region};

pub const BANDS: usize = 8;
/// The most a band turns up or down, in dB, with its dynamics and the gain scale counted in.
pub const MAX_GAIN: f32 = 24.0;
/// The time constant of the coefficient glide, in seconds. Long enough that a jump in a
/// parameter is a sweep rather than a click, short enough that automation follows closely.
pub const GLIDE_SECONDS: f32 = 0.004;
/// A coefficient this close to its target, relative to it, has arrived. Much closer and an f32
/// glide stalls short of the target, as each step rounds away.
const SETTLED: f32 = 1e-4;
/// A fade this close to its end has arrived.
const FADED: f32 = 1e-4;

/// Which part of the stereo signal a band shapes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    Stereo,
    Mid,
    Side,
    Left,
    Right,
}

/// One stage's coefficients now and where they're headed.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Stage {
    now: Coefs,
    target: Coefs,
    tick: Tick,
    moving: bool,
}

impl Stage {
    pub(crate) fn new(c: Coefs) -> Self {
        Self { now: c, target: c, tick: Tick::new(&c), moving: false }
    }

    pub(crate) fn tick(&self) -> &Tick {
        &self.tick
    }

    /// Glides to `target` from here.
    pub(crate) fn aim(&mut self, target: Coefs) {
        self.target = target;
        self.moving = self.now != target;
    }

    /// Goes straight to the target.
    pub(crate) fn jump(&mut self) {
        *self = Self::new(self.target);
    }

    #[inline]
    pub(crate) fn advance(&mut self, alpha: f32) {
        if self.moving {
            self.glide(alpha);
        }
    }

    fn glide(&mut self, alpha: f32) {
        let step = |now: &mut f32, target: f32| -> bool {
            let d = target - *now;
            if d.abs() <= SETTLED * target.abs().max(1e-3) {
                *now = target;
                false
            } else {
                *now += alpha * d;
                true
            }
        };
        let (n, t) = (&mut self.now, &self.target);
        let mut moving = step(&mut n.g, t.g);
        moving |= step(&mut n.k, t.k);
        moving |= step(&mut n.m0, t.m0);
        moving |= step(&mut n.m1, t.m1);
        moving |= step(&mut n.m2, t.m2);
        self.moving = moving;
        self.tick = Tick::new(&self.now);
    }

    /// Passthrough and not about to change, so it can be skipped.
    fn idle(&self) -> bool {
        !self.moving && self.now.is_passthrough()
    }
}

struct Band {
    stages: [Stage; MAX_STAGES],
    /// Per channel (left or mid, then right or side), per stage.
    svf: [[Svf; MAX_STAGES]; 2],
    placement: Placement,
    /// What the band was last set to, so an unchanged one isn't redesigned.
    set: Option<(BandSettings, bool)>,
    dynamics: Dynamics,
    region: Region,
    /// How far the band is faded in as the one listened to, from 0 to 1.
    listening: f32,
    /// Every stage is idle, and cleared.
    quiet: bool,
    /// `Makeup` hasn't read the band's curve since it changed.
    unread: bool,
}

impl Band {
    fn new(sample_rate: f32) -> Self {
        Self {
            stages: [Stage::new(Coefs::passthrough(0.1, 1.0)); MAX_STAGES],
            svf: [[Svf::default(); MAX_STAGES]; 2],
            placement: Placement::Stereo,
            set: None,
            dynamics: Dynamics::default(),
            region: Region::new(sample_rate),
            listening: 0.0,
            quiet: false,
            unread: true,
        }
    }

    /// Whether the band's gain follows the sound.
    fn is_dynamic(&self) -> bool {
        self.dynamics.range_db != 0.0 && self.set.is_some_and(|(settings, enabled)| enabled && settings.kind.has_gain())
    }

    /// Points the stages at the band's settings, with what its dynamics add to the gain now.
    fn retarget(&mut self, sample_rate: f32, jump: bool) {
        let Some((mut settings, enabled)) = self.set else {
            return;
        };
        if self.region.offset_db() != 0.0 {
            settings.gain_db = (settings.gain_db + self.region.offset_db()).clamp(-MAX_GAIN, MAX_GAIN);
        }
        for (stage, mut target) in self.stages.iter_mut().zip(design(&settings, sample_rate)) {
            if !enabled {
                target = Coefs::passthrough(target.g, target.k);
            }
            if jump {
                *stage = Stage::new(target);
            } else {
                if stage.idle() {
                    // Nothing audible yet: start from the new cutoff and only fade the mix in.
                    *stage = Stage::new(Coefs::passthrough(target.g, target.k));
                }
                stage.aim(target);
            }
        }
        self.quiet = false;
    }

    #[inline]
    fn run(&mut self, channel: usize, mut x: f32) -> f32 {
        for (svf, stage) in self.svf[channel].iter_mut().zip(&self.stages) {
            if !stage.idle() {
                x = svf.process(&stage.tick, x);
            }
        }
        x
    }

    #[inline]
    fn process(&mut self, left: f32, right: f32, alpha: f32) -> (f32, f32) {
        if self.quiet {
            return (left, right);
        }
        let mut any = false;
        for (i, stage) in self.stages.iter_mut().enumerate() {
            stage.advance(alpha);
            if stage.idle() {
                // Start from silence when it comes back, rather than from stale state.
                self.svf[0][i].reset();
                self.svf[1][i].reset();
            } else {
                any = true;
            }
        }
        if !any {
            self.quiet = true;
            return (left, right);
        }
        let out = match self.placement {
            Placement::Stereo => (self.run(0, left), self.run(1, right)),
            Placement::Left => (self.run(0, left), right),
            Placement::Right => (left, self.run(1, right)),
            Placement::Mid | Placement::Side => {
                let (mid, side) = (0.5 * (left + right), 0.5 * (left - right));
                let (mid, side) = if self.placement == Placement::Mid { (self.run(0, mid), side) } else { (mid, self.run(1, side)) };
                (mid + side, mid - side)
            }
        };
        for svf in self.svf.iter_mut().flatten() {
            svf.flush();
        }
        out
    }
}

/// Eight bands in series.
pub struct Equalizer {
    sample_rate: f32,
    alpha: f32,
    bands: [Band; BANDS],
    /// The band listened to on its own.
    listen: Option<usize>,
    makeup: Makeup,
    makeup_gain: f32,
    makeup_target: f32,
}

impl Equalizer {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            alpha: 1.0 - (-1.0 / (GLIDE_SECONDS * sample_rate)).exp(),
            bands: std::array::from_fn(|_| Band::new(sample_rate)),
            listen: None,
            makeup: Makeup::new(sample_rate),
            makeup_gain: 1.0,
            makeup_target: 1.0,
        }
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// Clears the filters' memory and jumps everything to its target.
    pub fn reset(&mut self) {
        for (i, band) in self.bands.iter_mut().enumerate() {
            band.region.stop();
            band.retarget(self.sample_rate, true);
            for svf in band.svf.iter_mut().flatten() {
                svf.reset();
            }
            band.listening = if self.listen == Some(i) { 1.0 } else { 0.0 };
        }
        self.makeup_gain = self.makeup_target;
    }

    /// Points a band at new settings. It glides there over the next few milliseconds, unless
    /// this is the first time it's set, when it jumps.
    pub fn set_band(&mut self, index: usize, settings: BandSettings, enabled: bool, placement: Placement) {
        let band = &mut self.bands[index];
        if band.placement != placement {
            band.placement = placement;
            for svf in band.svf.iter_mut().flatten() {
                svf.reset();
            }
            band.region.stop();
            band.unread = true;
        }
        if band.set == Some((settings, enabled)) {
            return;
        }
        let first = band.set.is_none();
        band.set = Some((settings, enabled));
        band.unread = true;
        band.region.aim(design_region(&settings, self.sample_rate));
        band.retarget(self.sample_rate, first);
    }

    /// Sets how a band's gain follows its part of the input.
    pub fn set_dynamics(&mut self, index: usize, dynamics: Dynamics) {
        self.bands[index].dynamics = dynamics;
    }

    /// What a band's dynamics add to its gain now, in dB.
    pub fn offset_db(&self, index: usize) -> f32 {
        self.bands[index].region.offset_db()
    }

    /// Plays only the part of the input one band works on, or everything again with `None`.
    pub fn listen_to(&mut self, band: Option<usize>) {
        self.listen = band;
    }

    /// Turns auto gain on or off. Call it after the bands are set, as it reads their curves.
    pub fn set_auto_gain(&mut self, on: bool) {
        if !on {
            self.makeup_target = 1.0;
            return;
        }
        let mut changed = self.makeup_target == 1.0;
        for (i, band) in self.bands.iter_mut().enumerate().filter(|(_, band)| band.unread) {
            band.unread = false;
            changed = true;
            // The settings and not the stages, so a band's dynamics don't move it.
            let stages = band.set.filter(|(_, enabled)| *enabled).map(|(settings, _)| design(&settings, self.sample_rate));
            self.makeup.set_band(i, stages.as_ref().map(|stages| stages.as_slice()), band.placement);
        }
        if changed {
            self.makeup_target = self.makeup.gain();
        }
    }

    #[inline]
    pub fn process(&mut self, left: f32, right: f32) -> (f32, f32) {
        let (mut out_l, mut out_r) = (left, right);
        let (mut heard_l, mut heard_r, mut heard) = (0.0, 0.0, 0.0);
        for (i, band) in self.bands.iter_mut().enumerate() {
            fade(&mut band.listening, if self.listen == Some(i) { 1.0 } else { 0.0 }, self.alpha);
            let dynamic = band.is_dynamic();
            if dynamic || band.listening > 0.0 {
                let (l, r) = band.region.process(left, right, band.placement, self.alpha);
                heard_l += band.listening * l;
                heard_r += band.listening * r;
                heard += band.listening;
            }
            if dynamic {
                if band.region.follow(&band.dynamics) {
                    band.retarget(self.sample_rate, false);
                }
            } else if band.region.offset_db() != 0.0 {
                // The dynamics were just switched off: glide back to the band's own gain.
                band.region.stop();
                band.retarget(self.sample_rate, false);
            } else if band.listening == 0.0 {
                band.region.stop();
            }
            (out_l, out_r) = band.process(out_l, out_r, self.alpha);
        }
        fade(&mut self.makeup_gain, self.makeup_target, self.alpha);
        (out_l, out_r) = (out_l * self.makeup_gain, out_r * self.makeup_gain);
        if heard > 0.0 {
            let rest = (1.0 - heard).max(0.0);
            (out_l, out_r) = (rest * out_l + heard_l, rest * out_r + heard_r);
        }
        (out_l, out_r)
    }

    /// Whether any band is still gliding.
    pub fn is_moving(&self) -> bool {
        self.bands.iter().flat_map(|b| &b.stages).any(|s| s.moving)
    }
}

/// Moves `now` a sample's glide toward `target`, and onto it once it's close.
#[inline]
fn fade(now: &mut f32, target: f32, alpha: f32) {
    if *now != target {
        *now += alpha * (target - *now);
        if (target - *now).abs() < FADED {
            *now = target;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filter::{response_db, FilterType, Slope};
    use std::f32::consts::TAU;

    const SR: f32 = 48_000.0;

    fn bell(freq: f32, gain_db: f32) -> BandSettings {
        BandSettings { kind: FilterType::Bell, slope: Slope::Db12, freq, gain_db, q: 1.0 }
    }

    fn flat_eq() -> Equalizer {
        let mut eq = Equalizer::new(SR);
        for i in 0..BANDS {
            eq.set_band(i, bell(1000.0, 0.0), false, Placement::Stereo);
        }
        eq
    }

    /// The gain in dB of a sine at `freq` through the EQ, on each channel, from the RMS of the
    /// second half second.
    fn sine_gain(eq: &mut Equalizer, freq: f32, left_amp: f32, right_amp: f32) -> (f32, f32) {
        let n = SR as usize;
        let (mut sum_in, mut sum_l, mut sum_r) = (0.0f64, 0.0f64, 0.0f64);
        for i in 0..n {
            let x = (TAU * freq * i as f32 / SR).sin();
            let (l, r) = eq.process(left_amp * x, right_amp * x);
            if i >= n / 2 {
                sum_in += (x * x) as f64;
                sum_l += (l * l) as f64;
                sum_r += (r * r) as f64;
            }
        }
        let db = |sum: f64, amp: f32| (10.0 * (sum / (sum_in * (amp * amp) as f64)).log10()) as f32;
        (db(sum_l, left_amp), db(sum_r, right_amp))
    }

    #[test]
    fn disabled_bands_pass_audio_through_bit_for_bit() {
        let mut eq = flat_eq();
        for i in 0..1000 {
            let x = (i as f32 * 0.37).sin();
            assert_eq!(eq.process(x, -x), (x, -x));
        }
    }

    #[test]
    fn bands_add_up_in_series() {
        let mut eq = flat_eq();
        let a = bell(1000.0, 6.0);
        let b = BandSettings { kind: FilterType::HighShelf, freq: 4000.0, gain_db: -4.0, ..a };
        eq.set_band(2, a, true, Placement::Stereo);
        eq.set_band(5, b, true, Placement::Stereo);
        for freq in [200.0, 1000.0, 3000.0, 9000.0] {
            let want = response_db(&design(&a, SR), freq, SR) + response_db(&design(&b, SR), freq, SR);
            let (l, r) = sine_gain(&mut eq, freq, 0.5, 0.5);
            assert!((l - want).abs() < 0.05 && (r - want).abs() < 0.05, "{freq} Hz: {l} {r}, want {want}");
        }
    }

    #[test]
    fn placement_picks_the_part_of_the_signal() {
        let boost = bell(1000.0, 12.0);
        let run = |placement, left, right| {
            let mut eq = flat_eq();
            eq.set_band(0, boost, true, placement);
            sine_gain(&mut eq, 1000.0, left, right)
        };
        let close = |(l, r): (f32, f32), want: (f32, f32)| (l - want.0).abs() < 0.05 && (r - want.1).abs() < 0.05;
        assert!(close(run(Placement::Stereo, 0.25, 0.25), (12.0, 12.0)));
        assert!(close(run(Placement::Left, 0.25, 0.25), (12.0, 0.0)));
        assert!(close(run(Placement::Right, 0.25, 0.25), (0.0, 12.0)));
        // A mono signal is all mid and no side.
        assert!(close(run(Placement::Mid, 0.25, 0.25), (12.0, 12.0)));
        assert!(close(run(Placement::Side, 0.25, 0.25), (0.0, 0.0)));
        // An out-of-phase signal is all side.
        assert!(close(run(Placement::Side, 0.25, -0.25), (12.0, 12.0)));
        assert!(close(run(Placement::Mid, 0.25, -0.25), (0.0, 0.0)));
    }

    /// The biggest jump between neighbouring output samples while a band changes under a sine.
    fn largest_step(change: impl Fn(&mut Equalizer)) -> f32 {
        let mut eq = flat_eq();
        eq.set_band(0, bell(200.0, 0.0), true, Placement::Stereo);
        let freq = 440.0;
        let mut last = 0.0;
        let mut largest = 0.0f32;
        for i in 0..(SR as usize / 2) {
            if i == SR as usize / 4 {
                change(&mut eq);
            }
            let x = 0.25 * (TAU * freq * i as f32 / SR).sin();
            let (y, _) = eq.process(x, x);
            if i > 1000 {
                largest = largest.max((y - last).abs());
            }
            last = y;
        }
        largest
    }

    #[test]
    fn a_sudden_change_glides_instead_of_clicking() {
        // A sine at 440 Hz and 0.25 changes by at most 0.0144 per sample; with 18 dB of boost
        // at most 0.115. A click would jump far more.
        let jumps = [
            |eq: &mut Equalizer| eq.set_band(0, bell(440.0, 18.0), true, Placement::Stereo),
            |eq: &mut Equalizer| eq.set_band(0, bell(200.0, 18.0), true, Placement::Stereo),
            |eq: &mut Equalizer| eq.set_band(0, bell(200.0, 0.0), false, Placement::Stereo),
            |eq: &mut Equalizer| eq.set_dynamics(0, Dynamics { range_db: 18.0, threshold_db: -60.0 }),
            |eq: &mut Equalizer| eq.listen_to(Some(0)),
            |eq: &mut Equalizer| {
                eq.set_band(0, bell(200.0, -18.0), true, Placement::Stereo);
                eq.set_auto_gain(true);
            },
        ];
        let bound = 0.25 * TAU * 440.0 / SR * 8.0;
        for (i, jump) in jumps.iter().enumerate() {
            let step = largest_step(jump);
            assert!(step < bound * 1.05, "jump {i}: step {step}, bound {bound}");
        }
    }

    #[test]
    fn it_settles_on_the_new_response() {
        let mut eq = flat_eq();
        eq.set_band(0, bell(300.0, -9.0), true, Placement::Stereo);
        eq.set_band(0, bell(2000.0, 9.0), true, Placement::Stereo);
        let (l, _) = sine_gain(&mut eq, 2000.0, 0.1, 0.1);
        assert!((l - 9.0).abs() < 0.05, "{l}");
        assert!(!eq.is_moving());
    }

    #[test]
    fn a_dynamic_band_moves_with_the_level_and_leaves_a_quiet_signal_alone() {
        let run = |range_db: f32, amp: f32| {
            let mut eq = flat_eq();
            eq.set_band(0, bell(1000.0, 3.0), true, Placement::Stereo);
            eq.set_dynamics(0, Dynamics { range_db, threshold_db: -30.0 });
            sine_gain(&mut eq, 1000.0, amp, amp).0
        };
        // -40 dB is under the threshold, so the band is at its own gain.
        assert!((run(-6.0, 0.01) - 3.0).abs() < 0.05);
        // -24 dB is 6 dB over, which moves it by 4, and at -6 dB it's stopped by the range.
        assert!((run(-6.0, 10f32.powf(-24.0 / 20.0)) + 1.0).abs() < 0.2);
        assert!((run(-6.0, 0.5) + 3.0).abs() < 0.05);
        assert!((run(6.0, 0.5) - 9.0).abs() < 0.05);
    }

    #[test]
    fn a_dynamic_band_only_hears_its_own_frequencies() {
        let mut eq = flat_eq();
        eq.set_band(0, BandSettings { q: 4.0, ..bell(5000.0, 0.0) }, true, Placement::Stereo);
        eq.set_dynamics(0, Dynamics { range_db: -12.0, threshold_db: -30.0 });
        sine_gain(&mut eq, 100.0, 0.5, 0.5);
        assert_eq!(eq.offset_db(0), 0.0);
        sine_gain(&mut eq, 5000.0, 0.5, 0.5);
        assert!((eq.offset_db(0) + 12.0).abs() < 0.01);
        // Switched off, it goes back to its own gain.
        eq.set_dynamics(0, Dynamics::default());
        assert!(sine_gain(&mut eq, 5000.0, 0.5, 0.5).0.abs() < 0.01);
    }

    #[test]
    fn listening_plays_the_bands_part_of_the_input_and_nothing_else() {
        let mut eq = flat_eq();
        eq.set_band(0, BandSettings { q: 4.0, ..bell(1000.0, 12.0) }, true, Placement::Stereo);
        eq.listen_to(Some(0));
        // The input there, without the band's own boost.
        assert!(sine_gain(&mut eq, 1000.0, 0.25, 0.25).0.abs() < 0.05);
        assert!(sine_gain(&mut eq, 100.0, 0.25, 0.25).0 < -30.0);
        eq.listen_to(None);
        assert!((sine_gain(&mut eq, 1000.0, 0.25, 0.25).0 - 12.0).abs() < 0.05);
        // On the side, a mono signal has nothing to hear.
        eq.set_band(0, bell(1000.0, 12.0), true, Placement::Side);
        eq.listen_to(Some(0));
        assert!(sine_gain(&mut eq, 1000.0, 0.25, 0.25).0 < -60.0);
    }

    #[test]
    fn auto_gain_puts_back_what_a_curve_adds() {
        let level = |settings: BandSettings, placement| {
            let mut eq = flat_eq();
            eq.set_band(0, settings, true, placement);
            eq.set_auto_gain(true);
            eq.reset();
            20.0 * eq.makeup_gain.log10()
        };
        assert_eq!(level(bell(1000.0, 0.0), Placement::Stereo), 0.0);
        // A shelf far below everything it reads lifts the whole spectrum, or half of the sound.
        let lift = BandSettings { kind: FilterType::HighShelf, freq: 20.0, gain_db: 6.0, q: 0.707, ..bell(20.0, 6.0) };
        assert!((level(lift, Placement::Stereo) + 6.0).abs() < 0.3);
        assert!((level(lift, Placement::Left) + 3.96).abs() < 0.3);
        assert_eq!(level(lift, Placement::Side), 0.0);
        // It never turns up by more than its limit.
        let narrow = BandSettings { kind: FilterType::BandPass, q: 18.0, ..bell(1000.0, 0.0) };
        assert!((level(narrow, Placement::Stereo) - crate::makeup::MAX_MAKEUP_DB).abs() < 0.01);
    }
}
