//! Each rule against a small plugin that breaks it, and one that breaks none.

use super::*;
use std::num::NonZeroU32;
use std::sync::{Arc, Mutex};

const NONE: u8 = 0;
const TEXT: u8 = 1;
const EXTREME: u8 = 2;
const PASSES_NAN: u8 = 3;
const DECAYS: u8 = 4;
const ALLOCATES_ONCE: u8 = 5;
const LATENCY: u8 = 6;
const PANICS: u8 = 7;
const STAYS_SILENT: u8 = 8;
const GLIDES_PER_BLOCK: u8 = 9;

#[derive(Params)]
struct GainParams {
    #[id = "gain"]
    gain: FloatParam,
}

/// A gain with a one-pole tail that breaks the rule `FAULT` names.
struct Gain<const FAULT: u8> {
    params: Arc<GainParams>,
    state: [f32; 2],
    blocks: usize,
    kept: Mutex<Vec<f32>>,
    last_gain: f32,
}

impl<const FAULT: u8> Default for Gain<FAULT> {
    fn default() -> Self {
        let gain = FloatParam::new("Gain", 0.5, FloatRange::Linear { min: 0.0, max: 1.0 });
        let gain = if FAULT == TEXT { gain.with_value_to_string(Arc::new(|_| "loud".into())) } else { gain };
        Self { params: Arc::new(GainParams { gain }), state: [0.0; 2], blocks: 0, kept: Mutex::default(), last_gain: 0.5 }
    }
}

impl<const FAULT: u8> Plugin for Gain<FAULT> {
    const NAME: &'static str = "Gain";
    const VENDOR: &'static str = "";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = "0.0.0";
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: NonZeroU32::new(2),
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];
    type Editor = ();
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn process(&mut self, buffer: &mut Buffer, _: &mut AuxiliaryBuffers, context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        let mut gain = self.params.gain.value();
        if FAULT == GLIDES_PER_BLOCK {
            gain = self.last_gain + 0.1 * (gain - self.last_gain);
        }
        self.blocks += 1;
        match FAULT {
            ALLOCATES_ONCE if self.blocks == 1 => self.kept.get_mut().unwrap_or_else(|e| e.into_inner()).push(1.0),
            LATENCY if gain != self.last_gain => context.set_latency_samples(64),
            PANICS => panic!("a fault"),
            _ => {}
        }
        self.last_gain = gain;
        for (channel, state) in buffer.as_slice().iter_mut().zip(&mut self.state) {
            for x in channel.iter_mut() {
                let input = if x.is_finite() || FAULT == PASSES_NAN || FAULT == STAYS_SILENT { *x } else { 0.0 };
                *state = 0.99 * *state + input;
                if state.abs() < 1e-20 && FAULT != DECAYS {
                    *state = 0.0;
                }
                *x = *state * gain;
                if FAULT == STAYS_SILENT && !x.is_finite() {
                    *x = 0.0;
                }
                if FAULT == EXTREME && gain == 1.0 {
                    *x = f32::INFINITY;
                }
            }
        }
        ProcessStatus::Normal
    }
}

fn error<const FAULT: u8>(test: &str) -> String {
    match check::<Gain<FAULT>>(&format!("tests::{test}"), &[]) {
        // The child stops here: only its parent has a report to look at.
        Ok(()) if alloc::is_child() => std::process::exit(0),
        result => result.unwrap_err(),
    }
}

fn breaks_only(report: &str, rule: Rule) {
    let broken: Vec<_> = RULES.into_iter().filter(|r| report.contains(&format!("breaks {r:?}"))).collect();
    assert_eq!(broken, [rule], "{report}");
}

#[test]
fn a_plugin_that_keeps_every_rule_conforms() {
    assert_eq!(check::<Gain<NONE>>("tests::a_plugin_that_keeps_every_rule_conforms", &[]), Ok(()));
}

#[test]
fn text_that_doesnt_read_back_is_caught() {
    let report = error::<TEXT>("text_that_doesnt_read_back_is_caught");
    breaks_only(&report, Rule::ParameterText);
    assert!(report.contains("gain can't read back its own text \"loud\""), "{report}");
}

#[test]
fn an_infinity_at_one_setting_is_caught_and_the_setting_named() {
    let report = error::<EXTREME>("an_infinity_at_one_setting_is_caught_and_the_setting_named");
    breaks_only(&report, Rule::FiniteOutput);
    assert!(report.contains("gain at its maximum"), "{report}");
}

#[test]
fn passing_nan_through_is_caught() {
    breaks_only(&error::<PASSES_NAN>("passing_nan_through_is_caught"), Rule::BrokenInput);
}

#[test]
fn staying_silent_after_nan_is_caught() {
    let report = error::<STAYS_SILENT>("staying_silent_after_nan_is_caught");
    breaks_only(&report, Rule::BrokenInput);
    assert!(report.contains("defaults: still silent"), "{report}");
    // At its minimum the gain is silent whatever the input, which is no fault.
    assert!(!report.contains("gain at its minimum"), "{report}");
}

#[test]
fn a_filter_that_decays_into_subnormals_is_caught() {
    breaks_only(&error::<DECAYS>("a_filter_that_decays_into_subnormals_is_caught"), Rule::NoSubnormals);
}

#[test]
fn an_allocation_in_the_first_block_only_is_caught() {
    breaks_only(&error::<ALLOCATES_ONCE>("an_allocation_in_the_first_block_only_is_caught"), Rule::NoAllocation);
}

#[test]
fn a_latency_reported_from_process_is_caught() {
    breaks_only(&error::<LATENCY>("a_latency_reported_from_process_is_caught"), Rule::LatencyFromActivate);
}

#[test]
fn a_glide_that_moves_once_per_block_is_caught() {
    let report = error::<GLIDES_PER_BLOCK>("a_glide_that_moves_once_per_block_is_caught");
    breaks_only(&report, Rule::BlockSize);
    // The defaults don't move the gain, so there's no glide to go wrong.
    assert!(!report.contains("defaults:"), "{report}");
}

#[test]
fn a_panic_fails_whatever_the_exceptions() {
    let every_rule = RULES.map(|r| (r, "any"));
    let report = check::<Gain<PANICS>>("tests::a_panic_fails_whatever_the_exceptions", &every_rule).unwrap_err();
    assert!(report.contains("panicked"), "{report}");
}

#[test]
fn an_exception_lets_its_rule_be_broken() {
    let result = check::<Gain<PASSES_NAN>>("tests::an_exception_lets_its_rule_be_broken", &[(Rule::BrokenInput, "a test")]);
    assert_eq!(result, Ok(()));
}

#[test]
fn an_exception_that_isnt_needed_fails() {
    let name = "tests::an_exception_that_isnt_needed_fails";
    let result = check::<Gain<NONE>>(name, &[(Rule::BrokenInput, "a test")]);
    if !alloc::is_child() {
        assert!(result.unwrap_err().contains("no longer breaks BrokenInput"));
    }
}

#[test]
fn the_timing_counts_every_block_and_names_the_plugin() {
    let mut host = Host::<Gain<NONE>>::new(Gain::<NONE>::AUDIO_IO_LAYOUTS[0], 48_000.0).with_blocks(&[64]);
    assert!(host.activate());
    assert_eq!(host.time(Signal::Music, 6_400).len(), 100);
    let report = timing::report::<Gain<NONE>>();
    assert!(report.starts_with("timing: Gain: ") && report.contains("% at 192 kHz"), "{report}");
}
