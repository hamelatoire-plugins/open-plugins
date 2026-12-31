//! The family rules as one test (ADR 0014). [`conforms!`] drives a plugin as a CLAP host does, through
//! nice-plug's `Plugin` trait, and reports every rule it breaks:
//!
//! ```ignore
//! #[cfg(test)]
//! conformance::conforms!(GatePlugin);
//!
//! #[cfg(test)]
//! conformance::conforms!(FuzzPlugin, except: [(Rule::ParameterText, "why it's allowed to")]);
//! ```
//!
//! An exception whose rule holds fails the test, so the exceptions can only shrink.
//!
//! It also makes an ignored test that prints what the plugin costs, without judging it:
//!
//! ```sh
//! cargo test --release -p <crate> --lib takes_this_long -- --ignored --nocapture
//! ```
//!
//! Test-only: a plugin has this as a dev-dependency.

mod alloc;
mod host;
mod signal;
pub mod sound;
pub mod timing;

pub use host::Host;
use nice_plug::prelude::*;
use signal::{Random, Signal};
use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// What every plugin in the family does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rule {
    /// Every parameter parses the text it shows, back to a value that shows the same text.
    ParameterText,
    /// At any settings, no output sample is NaN or infinite.
    FiniteOutput,
    /// That still holds while the input is NaN and infinite, and after, and the sound comes back.
    BrokenInput,
    /// Once the input is silent, the output never holds a subnormal.
    NoSubnormals,
    /// `reset` and `process` never allocate or free, from the first block on.
    NoAllocation,
    /// In CLAP, latency is reported from `activate`, never from `process`.
    LatencyFromActivate,
    /// However the host splits the audio into blocks, the output is the same.
    BlockSize,
}

const RULES: [Rule; 7] = [
    Rule::ParameterText,
    Rule::FiniteOutput,
    Rule::BrokenInput,
    Rule::NoSubnormals,
    Rule::NoAllocation,
    Rule::LatencyFromActivate,
    Rule::BlockSize,
];

const SAMPLE_RATES: [f32; 3] = [48_000.0, 44_100.0, 192_000.0];
/// How many random settings are tried, after the defaults and each parameter's two ends.
const RANDOM_CASES: usize = 24;
/// How many of the cases also decay to silence, which takes far longer than the rest.
const SILENT_CASES: usize = 3;
/// Samples played at each settings.
const STRETCH: usize = 1_000;
/// Long enough for a 20 Hz filter to decay from full scale through the subnormals.
const SILENCE_SECONDS: f32 = 2.0;
/// How long a plugin that is silent after a broken input has to sound again.
const RECOVERY_SECONDS: f32 = 2.0;
/// The two ways of splitting the audio that have to sound the same. Each starts with a block long
/// enough for the notes, so they land on the same samples.
const LONG_BLOCKS: &[usize] = &[host::MAX_BLOCK];
const MIXED_BLOCKS: &[usize] = &[37, 100, 1, 64, 256];
/// Samples played at each settings while comparing them.
const COMPARED: usize = 3_000;
/// How far apart two samples may be, -100 dB: room for rounding, and nothing anyone could hear.
const SAME: f32 = 1e-5;

/// Cases played at once. The child plays as many again.
const THREADS: usize = 4;

/// Settings to play, as one normalized value per parameter in `param_map` order.
struct Case {
    name: String,
    values: Vec<f32>,
}

/// The defaults, each parameter at its minimum and maximum with the others at their defaults, then random settings.
fn cases(params: &dyn Params) -> Vec<Case> {
    let map = params.param_map();
    // SAFETY: the pointers point into `params`, which outlives them here and below.
    let defaults: Vec<f32> = map.iter().map(|(_, ptr, _)| unsafe { ptr.default_normalized_value() }).collect();
    let mut cases = vec![Case { name: "defaults".into(), values: defaults.clone() }];
    for (i, (id, _, _)) in map.iter().enumerate() {
        for (end, value) in [("minimum", 0.0), ("maximum", 1.0)] {
            let mut values = defaults.clone();
            values[i] = value;
            cases.push(Case { name: format!("{id} at its {end}"), values });
        }
    }
    let mut random = Random::new(1);
    for n in 0..RANDOM_CASES {
        let mut values = defaults.clone();
        for (value, (_, ptr, _)) in values.iter_mut().zip(&map) {
            // The bypass has its own two cases, and here would leave nothing to test.
            if !unsafe { ptr.flags() }.contains(ParamFlags::BYPASS) {
                *value = random.next();
            }
        }
        let text: Vec<_> = map
            .iter()
            .zip(&values)
            .map(|((id, ptr, _), v)| format!("{id}={}", unsafe { ptr.normalized_value_to_string(*v, true) }))
            .collect();
        cases.push(Case { name: format!("random settings {n} ({})", text.join(", ")), values });
    }
    cases
}

/// The rules broken so far, with what broke them.
#[derive(Default)]
struct Broken(BTreeMap<Rule, Vec<String>>);

impl Broken {
    fn add(&mut self, rule: Rule, what: String) {
        self.0.entry(rule).or_default().push(what);
    }
}

fn check_text(params: &dyn Params, broken: &mut Broken) {
    for (id, ptr, _) in params.param_map() {
        for i in 0..=1_000 {
            // SAFETY: the pointers point into `params`, which outlives this loop.
            let (text, back) = unsafe {
                let text = ptr.normalized_value_to_string(i as f32 / 1_000.0, true);
                let back = ptr.string_to_normalized_value(&text).map(|v| ptr.normalized_value_to_string(v, true));
                (text, back)
            };
            let what = match back {
                None => format!("{id} can't read back its own text {text:?}"),
                Some(back) if back != text => format!("{id} shows {text:?}, which reads back as {back:?}"),
                Some(_) => continue,
            };
            broken.add(Rule::ParameterText, what);
            // One line per parameter is enough to fix it.
            break;
        }
    }
}

/// Plays one case: its settings from the first block, a change to the defaults and back while
/// playing, a broken input, and for some cases a decay to silence.
fn play<P: Plugin>(at: &str, values: &[f32], defaults: &[f32], layout: AudioIOLayout, sample_rate: f32, silent: bool, broken: &mut Broken) {
    let mut host = Host::<P>::new(layout, sample_rate);
    host.set(values);
    if !host.activate() {
        panic!("activate returned false");
    }
    let mut finite = true;
    for settings in [values, defaults, values] {
        host.set(settings);
        if let Some(sample) = host.play(Signal::Music, STRETCH).non_finite {
            broken.add(Rule::FiniteOutput, format!("{at}: sample {sample} isn't finite"));
            finite = false;
            break;
        }
    }
    if silent && finite {
        host.play(Signal::Music, sample_rate as usize / 10);
        if let Some(sample) = host.play(Signal::Silence, (sample_rate * SILENCE_SECONDS) as usize).subnormal {
            broken.add(Rule::NoSubnormals, format!("{at}: subnormal {sample} samples into the silence"));
        }
    }
    if let Some(samples) = host.take_latency_from_process() {
        broken.add(Rule::LatencyFromActivate, format!("{at}: process reported {samples} samples"));
    }
    if finite {
        let recovery = (sample_rate * RECOVERY_SECONDS) as usize;
        let during = host.play(Signal::Broken, STRETCH);
        let after = host.play(Signal::Music, STRETCH);
        if let Some(n) = during.non_finite {
            broken.add(Rule::BrokenInput, format!("{at}: sample {n} of a broken input isn't finite"));
        } else if let Some(n) = after.non_finite {
            broken.add(Rule::BrokenInput, format!("{at}: sample {n} after a broken input isn't finite"));
        } else if !after.sound
            // Settings that are silent anyway have nothing to recover, so they're ruled out first. A
            // child only looks for allocations, so it plays on without asking.
            && (alloc::is_child() || sounds_without_a_broken_input::<P>(values, defaults, layout, sample_rate, silent))
            && !host.sounds_within(Signal::Music, recovery)
        {
            broken.add(Rule::BrokenInput, format!("{at}: still silent {RECOVERY_SECONDS} seconds after a broken input"));
        }
    }
}

/// Plays one case twice, in long blocks and in mixed ones, and compares every sample: at its
/// settings, then changed to the defaults, then back.
fn compare_blocks<P: Plugin>(at: &str, values: &[f32], defaults: &[f32], layout: AudioIOLayout, sample_rate: f32, broken: &mut Broken) {
    let mut hosts = [LONG_BLOCKS, MIXED_BLOCKS].map(|blocks| Host::<P>::new(layout, sample_rate).with_blocks(blocks));
    for host in &mut hosts {
        host.set(values);
        if !host.activate() {
            return;
        }
    }
    for (settings, when) in [(values, "at these settings"), (defaults, "after a change to the defaults"), (values, "after a change back")] {
        let [long, mixed] = hosts.each_mut().map(|host| {
            host.set(settings);
            host.record(Signal::Music, COMPARED)
        });
        // A restart comes at the end of a block, so it can't come at the same sample in both.
        if hosts.iter().any(|h| h.restarted) {
            return;
        }
        // A sample that isn't finite breaks another rule.
        let apart = |(a, b): (&f32, &f32)| (a - b).abs() > SAME;
        if let Some(i) = long.iter().zip(&mixed).position(apart) {
            let most = long.iter().zip(&mixed).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            let sample = i * COMPARED / long.len();
            let db = 20.0 * most.log10();
            broken.add(Rule::BlockSize, format!("{at}: {when}, another block size differs from sample {sample}, by up to {db:.0} dB"));
            return;
        }
    }
}

/// Whether these settings make a sound by the time [`play`] gives up on one. Some are silent anyway:
/// a mute, or an output at its minimum.
fn sounds_without_a_broken_input<P: Plugin>(
    values: &[f32],
    defaults: &[f32],
    layout: AudioIOLayout,
    sample_rate: f32,
    silent: bool,
) -> bool {
    let mut host = Host::<P>::new(layout, sample_rate);
    host.set(values);
    if !host.activate() {
        return false;
    }
    // As `play` does, with music for the broken input. Every length must match: a fade to a mute or
    // a tape stopping would otherwise still sound here, and look like a fault there.
    for settings in [values, defaults, values] {
        host.set(settings);
        host.play(Signal::Music, STRETCH);
    }
    if silent {
        host.play(Signal::Music, sample_rate as usize / 10);
        host.play(Signal::Silence, (sample_rate * SILENCE_SECONDS) as usize);
    }
    host.play(Signal::Music, STRETCH);
    host.play(Signal::Music, STRETCH);
    host.sounds_within(Signal::Music, (sample_rate * RECOVERY_SECONDS) as usize)
}

/// Plays every case, a few at a time. What broke is in the cases' order, whichever finished first.
fn play_all<P: Plugin>() -> (Broken, Vec<String>) {
    let params = P::default().params();
    let cases = cases(&*params);
    let layouts = P::AUDIO_IO_LAYOUTS;
    // Every layout and sample rate at the defaults, then one of each per case, in turn.
    let everywhere = layouts.iter().flat_map(|l| SAMPLE_RATES.map(|sr| (&cases[0], *l, sr)));
    let in_turn = cases.iter().enumerate().skip(1).map(|(i, c)| (c, layouts[i % layouts.len()], SAMPLE_RATES[i / 2 % SAMPLE_RATES.len()]));
    let runs: Vec<_> = everywhere.chain(in_turn).collect();

    let next = AtomicUsize::new(0);
    let results = Mutex::new(BTreeMap::new());
    let work = || loop {
        let i = next.fetch_add(1, Ordering::Relaxed);
        let Some((case, layout, sample_rate)) = runs.get(i) else { break };
        // The defaults, and the last random settings. A child only looks for allocations.
        let silent = !alloc::is_child() && (i == 0 || runs.len() - i < SILENT_CASES);
        let sample_rate = if silent { 44_100.0 } else { *sample_rate };
        let at = format!("{sample_rate} Hz, {}, {}", layout.name(), case.name);
        alloc::announce(&at);
        let mut broken = Broken::default();
        let run = || {
            play::<P>(&at, &case.values, &cases[0].values, *layout, sample_rate, silent, &mut broken);
            // A child only looks for allocations.
            if !alloc::is_child() {
                compare_blocks::<P>(&at, &case.values, &cases[0].values, *layout, sample_rate, &mut broken);
            }
        };
        let panicked = catch_unwind(AssertUnwindSafe(run)).is_err().then_some(at.clone());
        results.lock().expect("no run panics while holding this").insert(i, (broken, panicked));
    };
    std::thread::scope(|scope| {
        for _ in 0..THREADS {
            scope.spawn(work);
        }
    });

    let (mut broken, mut panics) = (Broken::default(), Vec::new());
    for (run, panicked) in results.into_inner().expect("as above").into_values() {
        for (rule, what) in run.0 {
            broken.0.entry(rule).or_default().extend(what);
        }
        panics.extend(panicked);
    }
    (broken, panics)
}

/// Checks `P` against every rule but those in `except`. `test` is the calling test's full name.
/// The error lists every rule broken without an exception, and every exception no longer needed.
pub fn check<P: Plugin>(test: &str, except: &[(Rule, &str)]) -> Result<(), String> {
    if alloc::is_child() {
        alloc::start_child();
        play_all::<P>();
        return Ok(());
    }
    // The allocator only counts in a debug build. The child plays the same cases meanwhile.
    let test = test.to_owned();
    let child = cfg!(debug_assertions).then(|| std::thread::spawn(move || alloc::run_child(&test)));
    let (mut broken, panics) = play_all::<P>();
    check_text(&*P::default().params(), &mut broken);
    let allocated = child.map(|c| c.join().expect("the allocation check panicked: see above"));
    // A panic allocates, so it would show here a second time.
    let checks_allocations = allocated.is_some() && panics.is_empty();
    if let (Some(Err(what)), true) = (allocated, checks_allocations) {
        broken.add(Rule::NoAllocation, what);
    }

    let mut report: Vec<_> = panics.first().map(|at| format!("panicked: {at}")).into_iter().collect();
    for rule in RULES {
        let reason = except.iter().find(|(r, _)| *r == rule).map(|(_, reason)| reason);
        match (broken.0.get(&rule), reason) {
            (Some(what), None) => {
                let shown = what.iter().take(5).map(|w| format!("\n    {w}")).collect::<String>();
                let more = if what.len() > 5 { format!("\n    and {} more", what.len() - 5) } else { String::new() };
                report.push(format!("breaks {rule:?}:{shown}{more}"));
            }
            (None, Some(reason)) if panics.is_empty() && (rule != Rule::NoAllocation || checks_allocations) => {
                report.push(format!("no longer breaks {rule:?}, so delete its exception ({reason:?})"));
            }
            _ => {}
        }
    }
    if report.is_empty() {
        Ok(())
    } else {
        Err(format!("{}\n  {}", P::NAME, report.join("\n  ")))
    }
}

/// Adds the test `conforms_to_the_family_rules` for a plugin type, and the ignored `takes_this_long`. Use it at the crate's root, under
/// `#[cfg(test)]`. After `except:`, a list of the rules it may break, each with the reason.
#[macro_export]
macro_rules! conforms {
    ($plugin:ty) => {
        $crate::conforms!($plugin, except: []);
    };
    ($plugin:ty, except: [$(($rule:expr, $reason:expr)),* $(,)?]) => {
        #[test]
        fn conforms_to_the_family_rules() {
            #[allow(unused_imports)]
            use $crate::Rule;
            if let Err(report) = $crate::check::<$plugin>("conforms_to_the_family_rules", &[$(($rule, $reason)),*]) {
                panic!("{report}");
            }
        }

        /// Prints the plugin's cost. Needs `--release`.
        #[test]
        #[ignore]
        fn takes_this_long() {
            $crate::timing::print::<$plugin>();
        }
    };
}

#[cfg(test)]
mod tests;
