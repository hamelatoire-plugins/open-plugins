//! The attack and release of the characters (ADR 0023): how the gain reduction moves when it depends
//! on what the music did before. The clean compressor keeps [`super::envelope`].

use super::feedback::Feedback;
use super::gain_computer::GainComputer;
use ::dynamics::coefficient;

/// The memory is full once this much gain reduction, in dB, has lasted.
const FULL_MEMORY_DB: f32 = 6.0;
/// How many dB a steady release recovers in the release time.
pub const STEADY_RELEASE_DB: f32 = 10.0;
/// A reduction under this, in dB, is none, so a release ends and never decays into subnormals.
const NONE_DB: f32 = 1e-6;
/// Samples between two updates of the tail's release, which the memory moves slowly.
const CONTROL_BLOCK: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Attack {
    /// The attack time is how long 63 % of any step takes.
    Steady,
    /// Quicker the farther it has to go: twice as fast at `double_db` away, three times at twice that.
    FasterWhenFar { double_db: f32 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Release {
    /// The same number of dB each second, however deep the reduction is.
    Steady,
    /// A `share` of the reduction, 0 to 1, lets go later than the rest: `scale` times the release
    /// time, plus `stretch` times it once the memory is full. The memory fills while it compresses
    /// and fades while it doesn't.
    Tail { share: f32, scale: f32, stretch: f32, build_ms: f32, fade_ms: f32 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timing {
    pub attack: Attack,
    pub release: Release,
}

/// Smooths one channel's gain reduction, in dB, zero or negative.
#[derive(Debug, Clone)]
pub struct Programme {
    sample_rate: f32,
    timing: Timing,
    attack_ms: f32,
    release_ms: f32,
    /// The coefficients of the attack, of a loop's attack that is `loop_speed` times slower, of the
    /// release, the tail's release and the memory.
    attack: f32,
    loop_attack: f32,
    loop_speed: f32,
    release: f32,
    tail_release: f32,
    since_update: usize,
    build: f32,
    fade: f32,
    /// The share that lets go first, and the tail.
    main: f32,
    tail: f32,
    /// How long and how deep it has been compressing, 0 to 1.
    memory: f32,
}

impl Programme {
    pub fn new(timing: Timing, sample_rate: f32) -> Self {
        let mut programme = Self {
            sample_rate,
            timing,
            attack_ms: 0.0,
            release_ms: 0.0,
            attack: 0.0,
            loop_attack: 0.0,
            loop_speed: 1.0,
            release: 0.0,
            tail_release: 0.0,
            since_update: 0,
            build: 0.0,
            fade: 0.0,
            main: 0.0,
            tail: 0.0,
            memory: 0.0,
        };
        programme.set(timing, 0.0, 0.0);
        programme
    }

    /// The times in ms. The attack is how long 63 % of a step takes, with the loop's own speed counted
    /// in. A change of timing keeps the reduction so far.
    pub fn set(&mut self, timing: Timing, attack_ms: f32, release_ms: f32) {
        if timing != self.timing {
            self.timing = timing;
            self.start_from(self.reduction());
        }
        self.attack_ms = attack_ms;
        self.release_ms = release_ms;
        self.attack = coefficient(attack_ms, self.sample_rate);
        self.loop_attack = coefficient(attack_ms * self.loop_speed, self.sample_rate);
        self.release = coefficient(release_ms, self.sample_rate);
        self.update_tail();
        if let Release::Tail { build_ms, fade_ms, .. } = timing.release {
            self.build = coefficient(build_ms, self.sample_rate);
            self.fade = coefficient(fade_ms, self.sample_rate);
        }
    }

    fn update_tail(&mut self) {
        if let Release::Tail { scale, stretch, .. } = self.timing.release {
            self.tail_release = coefficient(self.release_ms * (scale + stretch * self.memory), self.sample_rate);
        }
    }

    fn reduction(&self) -> f32 {
        self.main + self.tail
    }

    fn share(&self) -> f32 {
        match self.timing.release {
            Release::Steady => 0.0,
            Release::Tail { share, .. } => share,
        }
    }

    /// Carries on from another envelope's reduction, in dB.
    pub fn start_from(&mut self, reduction_db: f32) {
        let share = self.share();
        self.main = reduction_db * (1.0 - share);
        self.tail = reduction_db * share;
    }

    pub fn reset(&mut self) {
        self.main = 0.0;
        self.tail = 0.0;
        self.memory = 0.0;
        self.since_update = 0;
        self.update_tail();
    }

    /// Follows a curve measured on the input: `level_db` is the input's.
    pub fn follow_input(&mut self, curve: &GainComputer, level_db: f32) -> f32 {
        let target = curve.gain_reduction(level_db);
        let [main, tail] = self.keep(target, self.attack);
        let share = self.share();
        self.main = main * self.main + (1.0 - main) * (1.0 - share) * target;
        self.tail = tail * self.tail + (1.0 - tail) * share * target;
        self.finish(target)
    }

    /// Follows a curve measured on the output: `level_db` is the input's, and the output's is that
    /// plus the reduction this returns.
    pub fn follow_output(&mut self, curve: &Feedback, level_db: f32) -> f32 {
        // A loop settles this many times faster than its parts do.
        if curve.loop_speed() != self.loop_speed {
            self.loop_speed = curve.loop_speed();
            self.loop_attack = coefficient(self.attack_ms * self.loop_speed, self.sample_rate);
        }
        // Whether it attacks or lets go, from where the output would be if nothing moved.
        let [main, tail] = self.keep(curve.target(level_db + self.reduction()), self.loop_attack);
        let share = self.share();
        let held = main * self.main + tail * self.tail;
        let step = (1.0 - main) * (1.0 - share) + (1.0 - tail) * share;
        let target = curve.target(level_db + curve.solve(level_db, held, step));
        self.main = main * self.main + (1.0 - main) * (1.0 - share) * target;
        self.tail = tail * self.tail + (1.0 - tail) * share * target;
        self.finish(target)
    }

    /// How much of the main share and of the tail stays this sample, on the way to a target.
    fn keep(&self, target: f32, attack: f32) -> [f32; 2] {
        let now = self.reduction();
        let attack = match self.timing.attack {
            Attack::FasterWhenFar { double_db } if target < now => attack.powf(1.0 + (now - target) / double_db),
            _ => attack,
        };
        match self.timing.release {
            Release::Steady if target < now => [attack, 0.0],
            Release::Steady => {
                // Whatever fraction makes it a fixed number of dB.
                let rate = STEADY_RELEASE_DB / (self.release_ms.max(0.01) * 0.001 * self.sample_rate);
                let left = target - now;
                [if left > rate { 1.0 - rate / left } else { 0.0 }, 0.0]
            }
            Release::Tail { share, .. } => {
                let main = if (1.0 - share) * target < self.main { attack } else { self.release };
                let tail = if share * target < self.tail { attack } else { self.tail_release };
                [main, tail]
            }
        }
    }

    /// Keeps the memory, and ends a release that is over.
    fn finish(&mut self, target: f32) -> f32 {
        let reduction = self.reduction();
        if let Release::Tail { .. } = self.timing.release {
            let full = (-reduction / FULL_MEMORY_DB).clamp(0.0, 1.0);
            let keep = if full > self.memory { self.build } else { self.fade };
            self.memory = full + keep * (self.memory - full);
            if self.memory < NONE_DB {
                self.memory = 0.0;
            }
            self.since_update += 1;
            if self.since_update >= CONTROL_BLOCK {
                self.since_update = 0;
                self.update_tail();
            }
        }
        if target == 0.0 && reduction > -NONE_DB {
            self.main = 0.0;
            self.tail = 0.0;
            return 0.0;
        }
        reduction
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;
    const TAIL: Release = Release::Tail { share: 0.5, scale: 4.0, stretch: 16.0, build_ms: 2_000.0, fade_ms: 4_000.0 };

    fn curve(ratio: f32) -> GainComputer {
        GainComputer { threshold_db: -40.0, ratio, knee_db: 0.0 }
    }

    /// The share of a step's reduction reached after `ms`.
    fn reached(attack: Attack, ratio: f32, over_db: f32, attack_ms: f32, output: bool) -> f32 {
        let mut programme = Programme::new(Timing { attack, release: TAIL }, RATE);
        programme.set(Timing { attack, release: TAIL }, attack_ms, 500.0);
        let feedback = Feedback::new(curve(ratio));
        let mut reduction = 0.0;
        for _ in 0..(attack_ms * 0.001 * RATE).round() as usize {
            let level = -40.0 + over_db;
            reduction = if output { programme.follow_output(&feedback, level) } else { programme.follow_input(&curve(ratio), level) };
        }
        reduction / curve(ratio).gain_reduction(-40.0 + over_db)
    }

    #[test]
    fn the_attack_knob_means_the_same_measured_on_the_input_or_the_output() {
        for output in [false, true] {
            for ratio in [2.0, 4.0, 20.0] {
                for attack_ms in [0.2, 1.0, 10.0, 80.0] {
                    let share = reached(Attack::Steady, ratio, 20.0, attack_ms, output);
                    assert!((share - 0.632).abs() < 0.03, "output {output}, {ratio}:1, {attack_ms} ms: {share}");
                }
            }
        }
    }

    #[test]
    fn an_attack_that_hurries_is_faster_on_a_bigger_step() {
        let attack = Attack::FasterWhenFar { double_db: 10.0 };
        let [small, big] = [2.0, 30.0].map(|over| reached(attack, 20.0, over, 10.0, false));
        assert!((small - 0.66).abs() < 0.03 && big > 0.8, "{small} and {big}");
    }
}
