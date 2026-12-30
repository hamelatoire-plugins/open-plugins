//! How long a plugin takes to process, for [`conforms!`][crate::conforms!]'s ignored test
//! `takes_this_long`. It only measures: no time is too long, because it depends on the machine.
//!
//! Every block is played several times over, by a new plugin each time, and its quickest time counts.
//! The signals and settings repeat exactly, so whatever is slower than that is the machine.

use crate::host::{Host, MAX_BLOCK};
use crate::signal::Signal;
use crate::{cases, Case};
use nice_plug::prelude::*;
use std::time::Duration;

const SAMPLE_RATE: f32 = 48_000.0;
const HIGH_SAMPLE_RATE: f32 = 192_000.0;
const LONG_BLOCKS: &[usize] = &[MAX_BLOCK];
const SHORT_BLOCKS: &[usize] = &[64];
/// How many times each block is played.
const RUNS: usize = 5;
/// Played before the clock starts, so fades and gliding settings have arrived, in seconds.
const SETTLE_SECONDS: f32 = 0.2;
/// Long enough for work that comes round twice a second, such as a tuner's.
const SECONDS: f32 = 2.0;
/// How long each settings is played to find the costliest.
const TRIAL_SECONDS: f32 = 0.25;
/// This many of the costliest are timed again, properly.
const FINALISTS: usize = 4;

/// How long each block took, and how much sound was in all of them.
struct Times {
    blocks: Vec<Duration>,
    seconds: f32,
}

impl Times {
    /// The share of one core it takes to keep up, in percent.
    fn percent(&self) -> f32 {
        100.0 * self.blocks.iter().sum::<Duration>().as_secs_f32() / self.seconds
    }

    fn worst(&self) -> Duration {
        self.blocks.iter().copied().max().unwrap_or_default()
    }
}

/// Plays music at `values` and times each block, or `None` if the plugin refuses to start.
fn time<P: Plugin>(values: &[f32], sample_rate: f32, blocks: &'static [usize], seconds: f32, runs: usize) -> Option<Times> {
    let samples = (sample_rate * seconds) as usize;
    let mut quickest: Vec<Duration> = Vec::new();
    for _ in 0..runs {
        let mut host = Host::<P>::new(P::AUDIO_IO_LAYOUTS[0], sample_rate).with_blocks(blocks);
        host.set(values);
        if !host.activate() {
            return None;
        }
        host.play(Signal::Music, (sample_rate * SETTLE_SECONDS) as usize);
        let times = host.time(Signal::Music, samples);
        if quickest.is_empty() {
            quickest = times;
        } else {
            quickest.iter_mut().zip(times).for_each(|(a, b)| *a = b.min(*a));
        }
    }
    Some(Times { blocks: quickest, seconds })
}

/// The costliest of `cases` in long blocks, by a quick trial of each and then a proper one of a few.
fn costliest<P: Plugin>(cases: &[Case]) -> Option<(f32, &str)> {
    let mut trials: Vec<(f32, &Case)> = cases
        .iter()
        .filter_map(|case| Some((time::<P>(&case.values, SAMPLE_RATE, LONG_BLOCKS, TRIAL_SECONDS, 1)?.percent(), case)))
        .collect();
    trials.sort_by(|a, b| b.0.total_cmp(&a.0));
    trials
        .into_iter()
        .take(FINALISTS)
        .filter_map(|(_, case)| Some((time::<P>(&case.values, SAMPLE_RATE, LONG_BLOCKS, SECONDS, RUNS)?.percent(), case)))
        .max_by(|a, b| a.0.total_cmp(&b.0))
        // Random settings list every value in brackets, too long for a line.
        .map(|(percent, case)| (percent, case.name.split(" (").next().unwrap_or(&case.name)))
}

/// One line with what `P` costs, or why it couldn't be timed.
pub fn report<P: Plugin>() -> String {
    let params = P::default().params();
    let cases = cases(&*params);
    let defaults = &cases[0].values;
    let measured = (|| {
        let long = time::<P>(defaults, SAMPLE_RATE, LONG_BLOCKS, SECONDS, RUNS)?;
        let short = time::<P>(defaults, SAMPLE_RATE, SHORT_BLOCKS, SECONDS, RUNS)?;
        let high = time::<P>(defaults, HIGH_SAMPLE_RATE, LONG_BLOCKS, SECONDS, RUNS)?;
        Some((long, short, high, costliest::<P>(&cases)?))
    })();
    let Some((long, short, high, (most, settings))) = measured else {
        return format!("timing: {}: activate returned false", P::NAME);
    };
    let worst = short.worst();
    let share = 100.0 * worst.as_secs_f32() * SAMPLE_RATE / SHORT_BLOCKS[0] as f32;
    format!(
        "timing: {}: {:.2}% of a core, {:.2}% in blocks of {}, {:.2}% at 192 kHz, {most:.2}% at its costliest ({settings}); \
         worst block of {} {:.0} us, {share:.0}% of its time",
        P::NAME,
        long.percent(),
        short.percent(),
        SHORT_BLOCKS[0],
        high.percent(),
        SHORT_BLOCKS[0],
        worst.as_secs_f32() * 1e6,
    )
}

/// Prints [`report`]. Panics in a debug build, whose times say nothing about the plugin.
pub fn print<P: Plugin>() {
    if cfg!(debug_assertions) {
        panic!("run it with --release");
    }
    println!("{}", report::<P>());
}
