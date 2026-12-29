//! Tests across the whole chain and the plugin's parameters.

use super::*;
use crate::dsp::engine::Module;
use crate::dsp::saturate::Kind;
use crate::dsp::wobble::MAX_EXCURSION_MS;
use crate::presets::PRESETS;
use crusher::quantize::{quantize, QuantizeMode};
use std::collections::BTreeMap;

const SR: f32 = 48_000.0;

/// The drifts that came after the wobble's and the wear's (ADR 0019).
const NEW_DRIFTS: [&str; 5] = ["sat_drift", "deg_drift", "noise_drift", "tone_drift", "space_drift"];

/// The noise settings that came after the drifts (ADR 0020).
const NEW_NOISE: [&str; 4] = ["noise_duck", "noise_kind", "rumble", "scratches"];

/// The presets from before the wear, the drifts, the new noises and the other distortions, which
/// keep the sound they had (ADR 0010).
fn first_presets() -> &'static [user_presets::Preset] {
    &PRESETS[..5]
}

/// Sets a parameter the way a host does.
fn set_plain<P: Param>(param: &P, value: P::Plain) {
    // SAFETY: the parameter outlives the call, and nothing else reads it meanwhile.
    unsafe { param.as_ptr()._internal_set_normalized_value(param.preview_normalized(value)) };
}

/// A test signal: two sines and a little noise-like wobble, different on each side.
fn signal(i: usize) -> [f32; 2] {
    let t = i as f32 / SR;
    let l = 0.5 * (t * 220.0 * std::f32::consts::TAU).sin() + 0.2 * (t * 3_300.0 * std::f32::consts::TAU).sin();
    let r = 0.4 * (t * 330.0 * std::f32::consts::TAU).sin() - 0.25 * (t * 5_100.0 * std::f32::consts::TAU).cos();
    [l, r]
}

/// Runs `samples` frames of `signal` through an engine with fixed settings.
fn run(settings: &Settings, factor: Factor, samples: usize) -> (Engine, Vec<[f32; 2]>) {
    let mut engine = Engine::new(SR, factor);
    engine.reset(settings);
    let mut out = Vec::with_capacity(samples);
    for i in 0..samples {
        let mut y = [0.0; 2];
        engine.process(settings, &signal(i), &mut y);
        out.push(y);
    }
    (engine, out)
}

/// Asserts `out` is `signal` delayed by `latency` samples, bit for bit.
fn assert_delayed(out: &[[f32; 2]], latency: usize, what: &str) {
    for (i, y) in out.iter().enumerate() {
        let expected = if i >= latency { signal(i - latency) } else { [0.0; 2] };
        assert_eq!(*y, expected, "{what}: sample {i}");
    }
}

/// Settings with every module switched on at full amount.
fn everything_on() -> Settings {
    let params = LofiParams::default();
    let mut s = params.settings();
    s.enabled = [true; MODULES];
    s.wobble.amount = 1.0;
    s.saturate.amount = 1.0;
    s.wear.amount = 1.0;
    s.degrade.amount = 1.0;
    s.noise.amount = 1.0;
    s.tone.amount = 1.0;
    s.space.amount = 1.0;
    s
}

/// Every module on with its drift at full.
fn everything_drifting() -> Settings {
    let mut s = everything_on();
    s.saturate.drift = 1.0;
    s.degrade.drift = 1.0;
    s.noise.drift = 1.0;
    s.tone.drift = 1.0;
    s.space.drift = 1.0;
    s.noise.duck = 1.0;
    s
}

/// Every module on with its drift at full, and the noise of this kind with every knob up.
fn everything_drifting_on_a(kind: NoiseKind) -> Settings {
    let mut s = everything_drifting();
    s.noise.kind = kind;
    s.noise.density = 1.0;
    s.noise.crackle = 1.0;
    s.noise.rumble = 1.0;
    s.noise.scratches = 1.0;
    s
}

#[test]
fn every_module_off_is_a_pure_delay() {
    for factor in [Factor::X1, Factor::X2, Factor::X4] {
        let mut s = everything_drifting();
        s.enabled = [false; MODULES];
        let (engine, out) = run(&s, factor, 4_000);
        assert_delayed(&out, engine.latency(), &format!("{factor:?}"));
    }
}

#[test]
fn every_module_at_zero_amount_is_a_pure_delay() {
    let mut s = everything_drifting();
    s.wobble.amount = 0.0;
    s.saturate.amount = 0.0;
    s.wear.amount = 0.0;
    s.degrade.amount = 0.0;
    s.noise.amount = 0.0;
    s.tone.amount = 0.0;
    s.space.amount = 0.0;
    let (engine, out) = run(&s, Factor::X2, 4_000);
    assert_delayed(&out, engine.latency(), "zero amounts");
}

#[test]
fn the_lofi_macro_at_zero_is_a_pure_delay() {
    let params = LofiParams::default();
    for p in
        [&params.wobble_on, &params.noise_on, &params.degrade_on, &params.saturate_on, &params.wear_on, &params.tone_on, &params.space_on]
    {
        set_plain(p, true);
    }
    set_plain(&params.lofi, 0.0);
    let (engine, out) = run(&params.settings(), Factor::X2, 4_000);
    assert_delayed(&out, engine.latency(), "macro at zero");
}

#[test]
fn each_module_alone_at_zero_amount_is_a_pure_delay() {
    for (i, module) in Module::ALL.iter().enumerate() {
        let mut s = everything_drifting();
        s.enabled = [false; MODULES];
        s.enabled[i] = true;
        match module {
            Module::Wobble => s.wobble.amount = 0.0,
            Module::Saturate => s.saturate.amount = 0.0,
            Module::Wear => s.wear.amount = 0.0,
            Module::Degrade => s.degrade.amount = 0.0,
            Module::Noise => s.noise.amount = 0.0,
            Module::Tone => s.tone.amount = 0.0,
            Module::Space => s.space.amount = 0.0,
        }
        let (engine, out) = run(&s, Factor::X2, 2_000);
        assert_delayed(&out, engine.latency(), &format!("{module:?} at zero"));
    }
}

#[test]
fn the_dry_mix_is_exact() {
    let mut s = everything_on();
    s.mix = 0.0;
    let (engine, out) = run(&s, Factor::X2, 4_000);
    assert_delayed(&out, engine.latency(), "mix 0");
}

#[test]
fn the_wobble_depth_is_bounded() {
    let mut s = everything_on();
    s.enabled = [true, false, false, false, false, false, false];
    s.wobble.wow = 1.0;
    s.wobble.flutter = 1.0;
    s.wobble.drift = 1.0;
    s.wobble.stereo = 1.0;
    let mut engine = Engine::new(SR, Factor::X1);
    engine.reset(&s);
    let mut most: f32 = 0.0;
    for i in 0..(SR as usize * 30) {
        engine.process(&s, &signal(i), &mut [0.0; 2]);
        for ms in engine.wobble_ms() {
            assert!(ms.abs() <= MAX_EXCURSION_MS + 1e-3, "{ms}");
            most = most.max(ms.abs());
        }
    }
    assert!(most > 1.0, "{most}");
}

#[test]
fn noise_is_silent_when_off() {
    let mut s = everything_on();
    s.enabled = [false; MODULES];
    s.enabled[4] = false;
    let mut engine = Engine::new(SR, Factor::X2);
    engine.reset(&s);
    for _ in 0..48_000 {
        let mut y = [1.0; 2];
        engine.process(&s, &[0.0, 0.0], &mut y);
        assert_eq!(y, [0.0, 0.0]);
    }
    // Switched on, the same silence turns into noise.
    s.enabled[4] = true;
    let mut energy = 0.0;
    for _ in 0..48_000 {
        let mut y = [0.0; 2];
        engine.process(&s, &[0.0, 0.0], &mut y);
        energy += y[0] * y[0] + y[1] * y[1];
    }
    assert!(energy > 1e-3, "{energy}");
}

#[test]
fn following_noise_is_silent_on_a_silent_input() {
    let mut s = everything_on();
    s.enabled = [false, false, false, false, true, false, false];
    s.noise.follow = true;
    let mut engine = Engine::new(SR, Factor::X2);
    engine.reset(&s);
    for i in 0..48_000 {
        let mut y = [0.0; 2];
        engine.process(&s, &[0.0, 0.0], &mut y);
        // Allow the follow switch's 50 ms fade.
        if i > 4_000 {
            assert_eq!(y, [0.0, 0.0], "{i}");
        }
    }
}

#[test]
fn degrade_quantizes_to_the_bit_depth() {
    let mut s = everything_on();
    s.enabled = [false, false, false, true, false, false, false];
    s.degrade.bits = 4.0;
    s.degrade.rate_hz = 48_000.0;
    let (engine, out) = run(&s, Factor::X1, 4_000);
    let latency = engine.latency();
    let mut levels = std::collections::BTreeSet::new();
    for (i, y) in out.iter().enumerate().skip(latency) {
        let x = signal(i - latency);
        for c in 0..2 {
            assert_eq!(y[c], quantize(x[c] as f64, 4.0, QuantizeMode::MidTread) as f32, "{i}");
            levels.insert(y[c].to_bits());
        }
    }
    assert!(levels.len() <= 16);
}

/// Neither NaN nor infinite nor subnormal.
fn healthy(v: f32) -> bool {
    v.is_finite() && (v == 0.0 || v.abs() >= f32::MIN_POSITIVE)
}

#[test]
fn no_nans_or_denormals_even_at_the_extremes() {
    stays_healthy_at_the_extremes_on_a(NoiseKind::Record);
}

#[test]
fn no_nans_or_denormals_even_at_the_extremes_of_the_radio() {
    stays_healthy_at_the_extremes_on_a(NoiseKind::Radio);
}

fn stays_healthy_at_the_extremes_on_a(kind: NoiseKind) {
    let mut s = everything_drifting_on_a(kind);
    s.saturate.drive_db = MAX_DRIVE_DB;
    s.degrade.bits = MIN_BITS;
    s.degrade.rate_hz = MIN_RATE_HZ;
    s.tone.low_cut_hz = MAX_LOW_CUT_HZ;
    s.tone.high_cut_hz = MIN_HIGH_CUT_HZ;
    s.tone.tilt_db = MAX_TILT_DB;
    s.space.decay_s = MAX_DECAY_S;
    s.wobble.wow = 1.0;
    s.wobble.drift = 1.0;
    s.wear.drift = 1.0;
    s.wear.flutter = 1.0;
    s.wear.dropouts = 1.0;
    let mut engine = Engine::new(SR, Factor::X4);
    engine.reset(&s);
    for i in 0..(SR as usize * 2) {
        // Loud, then very quiet, then silent: the tails must decay to zero, not to denormals.
        let x = match i {
            0..=24_000 => signal(i).map(|v| v * 8.0),
            24_001..=48_000 => signal(i).map(|v| v * 1e-30),
            _ => [0.0; 2],
        };
        let mut y = [0.0; 2];
        engine.process(&s, &x, &mut y);
        assert!(y.iter().all(|&v| healthy(v)), "{i}: {y:?}");
    }
    // The tails of everything but the noise, with the noise off.
    s.enabled[4] = false;
    for i in 0..(SR as usize * 30) {
        let mut y = [0.0; 2];
        engine.process(&s, &[0.0, 0.0], &mut y);
        assert!(y.iter().all(|&v| healthy(v)), "{i}: {y:?}");
    }
}

#[test]
fn non_finite_input_is_treated_as_silence() {
    let s = everything_on();
    let mut engine = Engine::new(SR, Factor::X2);
    engine.reset(&s);
    for i in 0..48_000 {
        let x = if i % 100 == 0 { [f32::NAN, f32::INFINITY] } else { signal(i) };
        let mut y = [0.0; 2];
        engine.process(&s, &x, &mut y);
        assert!(y.iter().all(|&v| healthy(v)), "{i}: {y:?}");
    }
}

#[test]
fn nan_free_through_every_preset() {
    for preset in &presets::PRESETS {
        let params = LofiParams::default();
        for (ptr, t) in preset.targets(&params, &presets::KEPT) {
            unsafe { ptr._internal_set_normalized_value(t) };
        }
        let (_, out) = run(&params.settings(), Factor::X2, 48_000);
        assert!(out.iter().flatten().all(|&v| healthy(v)), "{}", preset.name);
        assert!(out.iter().flatten().any(|&v| v != 0.0));
    }
}

/// Projects and presets from before the wear leave its parameters at their defaults.
#[test]
fn the_wear_is_off_by_default_and_in_every_preset_from_before_it() {
    let params = LofiParams::default();
    assert!(!params.wear_on.value());
    for preset in first_presets() {
        assert!(!preset.values.iter().any(|(id, _)| id.starts_with("wear") || *id == "dropouts"), "{}", preset.name);
    }
}

#[test]
fn the_wear_switched_off_changes_no_bit_whatever_its_knobs_say() {
    let mut s = everything_on();
    s.enabled[Module::Wear as usize] = false;
    s.wear = Default::default();
    let (_, without) = run(&s, Factor::X2, 48_000);
    s.wear = dsp::wear::WearSettings { amount: 1.0, drift: 1.0, flutter: 1.0, dropouts: 1.0, linked: false };
    let (_, with) = run(&s, Factor::X2, 48_000);
    assert!(without == with);
    s.enabled[Module::Wear as usize] = true;
    let (_, worn) = run(&s, Factor::X2, 48_000);
    assert!(without != worn);
}

#[test]
fn the_wear_leaves_the_noise_alone() {
    let mut s = everything_on();
    s.enabled = [false, false, false, false, true, false, false];
    let silent = |s: &Settings| {
        let mut engine = Engine::new(SR, Factor::X1);
        engine.reset(s);
        let mut out = vec![[0.0; 2]; 48_000];
        for y in &mut out {
            engine.process(s, &[0.0; 2], y);
        }
        out
    };
    let without = silent(&s);
    s.enabled[Module::Wear as usize] = true;
    s.wear.dropouts = 1.0;
    assert!(without == silent(&s));
}

/// Projects and presets from before the drifts have no value for them, so they load at zero.
#[test]
fn the_drifts_are_zero_by_default_and_in_every_preset_from_before_them() {
    let params = LofiParams::default();
    for (id, ptr, _) in params.param_map() {
        if NEW_DRIFTS.contains(&id.as_str()) {
            assert_eq!(unsafe { ptr.unmodulated_plain_value() }, 0.0, "{id}");
        }
    }
    for preset in first_presets() {
        assert!(!preset.values.iter().any(|(id, _)| NEW_DRIFTS.contains(id)), "{}", preset.name);
    }
}

#[test]
fn a_project_from_before_the_drifts_loads_without_any() {
    let params = LofiParams::default();
    set_plain(&params.drive, 9.0);
    let mut old = save(&params);
    old.0.retain(|id, _| !NEW_DRIFTS.contains(&id.as_str()));
    assert_eq!(old.0.len(), params.param_map().len() - NEW_DRIFTS.len());

    let loaded = LofiParams::default();
    load(&loaded, &old);
    assert_eq!(save(&loaded), save(&params));
}

/// Wherever the movement is, a drift of zero leaves the settings exactly at the knobs.
#[test]
fn a_drift_of_zero_changes_no_setting() {
    let s = everything_on();
    for w in [-1.0, -0.3, 0.0, 0.7, 1.0] {
        assert_eq!(format!("{:?}", s.saturate.drifted([w])), format!("{:?}", s.saturate));
        assert_eq!(format!("{:?}", s.degrade.drifted([w; 2])), format!("{:?}", s.degrade));
        assert_eq!(format!("{:?}", s.noise.drifted([w; 3])), format!("{:?}", s.noise));
        assert_eq!(format!("{:?}", s.tone.drifted([w; 2])), format!("{:?}", s.tone));
        assert_eq!(format!("{:?}", s.space.drifted([w; 2])), format!("{:?}", s.space));
    }
}

/// The drift moves a setting by as much as ADR 0019 says, and never past its knob's range.
#[test]
fn the_drift_moves_each_setting_by_a_bounded_amount() {
    let close = |a: f32, b: f32| assert!((a - b).abs() <= b.abs() * 1e-3 + 1e-6, "{a} isn't {b}");
    let mut s = everything_drifting();
    s.saturate.drive_db = 12.0;
    s.degrade.bits = 8.0;
    s.degrade.rate_hz = 8_000.0;
    s.tone.low_cut_hz = 100.0;
    s.tone.high_cut_hz = 5_000.0;
    s.space.amount = 0.5;
    s.space.decay_s = 1.0;
    s.space.tone_hz = 3_000.0;
    s.noise.density = 0.4;
    s.noise.hiss = 0.4;
    s.noise.hum = 0.4;
    for w in [-1.0f32, 1.0] {
        close(s.saturate.drifted([w]).drive_db, 12.0 + 9.0 * w);
        let degrade = s.degrade.drifted([w; 2]);
        close(degrade.bits, 8.0 + 2.0 * w);
        close(degrade.rate_hz, 8_000.0 * w.exp2());
        let noise = s.noise.drifted([w; 3]);
        close(noise.density, 0.4 * w.exp2());
        close((noise.hiss / 0.4).powi(2), (w).exp2());
        close(noise.hum, noise.hiss);
        let tone = s.tone.drifted([w; 2]);
        close(tone.low_cut_hz, 100.0 * (0.7 * w).exp2());
        close(tone.high_cut_hz, 5_000.0 * w.exp2());
        let space = s.space.drifted([w; 2]);
        close(gain_to_db(space.amount / 0.5), 4.0 * w);
        close(space.decay_s, (0.8 * w).exp2());
        close(space.tone_hz, 3_000.0 * w.exp2());
    }

    // With every knob at either end of its range, the drift stays inside.
    let params = LofiParams::default();
    for end in [0.0, 1.0] {
        for (id, ptr, _) in params.param_map() {
            unsafe { ptr._internal_set_normalized_value(if NEW_DRIFTS.contains(&id.as_str()) { 1.0 } else { end }) };
        }
        let s = params.settings();
        for w in [-1.0, 1.0] {
            assert!((0.0..=MAX_DRIVE_DB).contains(&s.saturate.drifted([w]).drive_db));
            let degrade = s.degrade.drifted([w; 2]);
            assert!((MIN_BITS..=MAX_BITS).contains(&degrade.bits) && (MIN_RATE_HZ..=MAX_RATE_HZ).contains(&degrade.rate_hz));
            let noise = s.noise.drifted([w; 3]);
            assert!([noise.density, noise.hiss, noise.hum].iter().all(|v| (0.0..=1.0).contains(v)));
            let tone = s.tone.drifted([w; 2]);
            assert!((OPEN_LOW_HZ..=MAX_LOW_CUT_HZ).contains(&tone.low_cut_hz));
            assert!((MIN_HIGH_CUT_HZ..=OPEN_HIGH_HZ).contains(&tone.high_cut_hz));
            let space = s.space.drifted([w; 2]);
            assert!((0.0..=1.0).contains(&space.amount) && (MIN_DECAY_S..=MAX_DECAY_S).contains(&space.decay_s));
            assert!((MIN_TONE_HZ..=MAX_TONE_HZ).contains(&space.tone_hz));
        }
    }
}

#[test]
fn each_modules_drift_changes_the_sound_and_nothing_when_the_module_is_off() {
    type TurnUp = fn(&mut Settings);
    let drifts: [(Module, TurnUp); 5] = [
        (Module::Saturate, |s| s.saturate.drift = 1.0),
        (Module::Degrade, |s| s.degrade.drift = 1.0),
        (Module::Noise, |s| s.noise.drift = 1.0),
        (Module::Tone, |s| s.tone.drift = 1.0),
        (Module::Space, |s| s.space.drift = 1.0),
    ];
    for (module, turn_up) in drifts {
        for on in [true, false] {
            let mut s = everything_on();
            s.enabled = [false; MODULES];
            s.enabled[module as usize] = on;
            let (_, still) = run(&s, Factor::X1, 48_000);
            turn_up(&mut s);
            let (_, moving) = run(&s, Factor::X1, 48_000);
            assert_eq!(still != moving, on, "{module:?}, on: {on}");
        }
    }
}

#[test]
fn the_same_settings_give_the_same_drift_after_a_reset() {
    let s = everything_drifting();
    let mut engine = Engine::new(SR, Factor::X1);
    let mut run = || {
        engine.reset(&s);
        (0..96_000)
            .map(|i| {
                engine.process(&s, &signal(i), &mut [0.0; 2]);
                (engine.saturate_wander(), engine.degrade_wander(), engine.tone_wander(), engine.space_wander())
            })
            .collect::<Vec<_>>()
    };
    let first = run();
    assert!(first == run());
}

/// A drift that jumped would click: on a steady low sine, no step is far from the sine's own.
#[test]
fn the_drift_never_clicks() {
    let mut s = everything_drifting();
    s.enabled = [false, true, false, false, false, true, false];
    s.tone.high_cut_hz = 1_500.0;
    let mut engine = Engine::new(SR, Factor::X1);
    engine.reset(&s);
    let mut last = [0.0; 2];
    let sine = |i: usize| 0.5 * (i as f32 / SR * 100.0 * std::f32::consts::TAU).sin();
    // A saturated sine is steeper than a clean one: at 24 dB of drive, up to 4 times.
    let steepest = 4.0 * 0.5 * 100.0 * std::f32::consts::TAU / SR;
    for i in 0..(SR as usize * 10) {
        let mut y = [0.0; 2];
        engine.process(&s, &[sine(i); 2], &mut y);
        assert!(i < 4_800 || (y[0] - last[0]).abs() < steepest, "sample {i}: {last:?} to {y:?}");
        last = y;
    }
}

/// Projects and presets from before the new noise settings have no value for them, so they load at
/// the defaults, which change nothing.
#[test]
fn a_project_from_before_the_new_noise_settings_loads_with_none_of_them() {
    let params = LofiParams::default();
    set_plain(&params.hiss, 0.9);
    let mut old = save(&params);
    old.0.retain(|id, _| !NEW_NOISE.contains(&id.as_str()));
    assert_eq!(old.0.len(), params.param_map().len() - NEW_NOISE.len());

    let loaded = LofiParams::default();
    load(&loaded, &old);
    assert_eq!(save(&loaded), save(&params));
    let noise = loaded.settings().noise;
    assert_eq!((noise.kind, noise.duck, noise.rumble, noise.scratches), (NoiseKind::Original, 0.0, 0.0, 0.0));
    for preset in first_presets() {
        assert!(!preset.values.iter().any(|(id, _)| NEW_NOISE.contains(id)), "{}", preset.name);
    }
}

/// Hosts save the choice by its ID and presets by its place, so neither may change.
#[test]
fn each_kind_of_noise_keeps_its_place_and_its_id() {
    assert_eq!(NoiseKindParam::ids(), Some(&["original", "record", "radio"][..]));
    let params = LofiParams::default();
    for (place, kind) in [NoiseKind::Original, NoiseKind::Record, NoiseKind::Radio].into_iter().enumerate() {
        let param = params.noise_kind.as_ptr();
        // SAFETY: the parameter outlives the calls, and nothing else reads it meanwhile.
        unsafe { param._internal_set_normalized_value(param.preview_normalized(place as f32)) };
        assert_eq!(params.settings().noise.kind, kind);
    }
}

#[test]
fn processing_never_allocates() {
    let mut s = everything_drifting_on_a(NoiseKind::Record);
    let mut engine = Engine::new(96_000.0, Factor::X4);
    engine.reset(&s);
    nice_assert_no_alloc::assert_no_alloc(|| {
        for i in 0..20_000 {
            if i == 10_000 {
                engine.set_oversampling(Factor::X2);
            }
            s.saturate.kind = Kind::ALL[i / 3_000 % 3];
            s.noise.kind = [NoiseKind::Radio, NoiseKind::Record, NoiseKind::Original][i / 3_000 % 3];
            engine.process(&s, &signal(i), &mut [0.0; 2]);
        }
    });
}

/// The state a host saves: every parameter's normalized value by ID, plus persisted fields.
fn save(params: &LofiParams) -> (BTreeMap<String, f32>, BTreeMap<String, String>) {
    let values = params.param_map().into_iter().map(|(id, ptr, _)| (id, unsafe { ptr.unmodulated_normalized_value() })).collect();
    (values, params.serialize_fields())
}

fn load(params: &LofiParams, state: &(BTreeMap<String, f32>, BTreeMap<String, String>)) {
    for (id, ptr, _) in params.param_map() {
        if let Some(&v) = state.0.get(&id) {
            unsafe { ptr._internal_set_normalized_value(v) };
        }
    }
    params.deserialize_fields(&state.1);
}

#[test]
fn state_round_trips() {
    let params = LofiParams::default();
    set_plain(&params.wow, 0.9);
    set_plain(&params.drift, 0.15);
    set_plain(&params.bits, 6.5);
    set_plain(&params.rate, 11_025.0);
    set_plain(&params.mains, MainsParam::Hz60);
    set_plain(&params.follow, true);
    set_plain(&params.degrade_on, true);
    set_plain(&params.space_on, true);
    set_plain(&params.tilt, -3.5);
    set_plain(&params.oversampling, OversamplingParam::X4);
    set_plain(&params.lofi, 0.7);
    set_plain(&params.wear_on, true);
    set_plain(&params.dropouts, 0.85);
    set_plain(&params.wear_link, false);
    set_plain(&params.tone_drift, 0.65);
    set_plain(&params.noise_duck, 0.8);
    set_plain(&params.noise_kind, NoiseKindParam::Record);
    set_plain(&params.rumble, 0.35);
    set_plain(&params.scratches, 0.55);
    set_plain(&params.saturate_kind, DistortionParam::FourTrack);
    *params.user_preset.write().unwrap() = "My Tape".to_owned();
    let saved = save(&params);

    let loaded = LofiParams::default();
    assert_ne!(save(&loaded), saved);
    load(&loaded, &saved);
    assert_eq!(save(&loaded), saved);
    assert_eq!(loaded.mains.value(), MainsParam::Hz60);
    assert_eq!(loaded.oversampling.value(), OversamplingParam::X4);
    assert!((loaded.rate.value() - 11_025.0).abs() < 0.5);
    assert!((loaded.bits.value() - 6.5).abs() < 1e-4);
    assert!(loaded.wear_on.value() && !loaded.wear_link.value());
    assert!(loaded.follow.value() && loaded.degrade_on.value());
    assert_eq!(*loaded.user_preset.read().unwrap(), "My Tape");
}

#[test]
fn parameter_ids_are_unique() {
    let params = LofiParams::default();
    let ids: Vec<String> = params.param_map().into_iter().map(|(id, _, _)| id).collect();
    let unique: std::collections::BTreeSet<_> = ids.iter().collect();
    assert_eq!(ids.len(), unique.len());
}

#[test]
fn presets_name_real_parameters_in_range() {
    let params = LofiParams::default();
    let map = params.param_map();
    let names: Vec<_> = PRESETS.iter().map(|p| p.name).collect();
    assert_eq!(names[..5], ["Cassette", "Vinyl", "Old Radio", "Dusty Sampler", "Broken Tape"]);
    let unique: std::collections::BTreeSet<_> = names.iter().collect();
    assert_eq!(unique.len(), names.len(), "preset names must be unique");
    for preset in &presets::PRESETS {
        for &(id, plain) in preset.values {
            let (_, ptr, _) = map.iter().find(|(i, _, _)| i == id).unwrap_or_else(|| panic!("{}: no parameter {id}", preset.name));
            let back = unsafe { ptr.preview_plain(ptr.preview_normalized(plain)) };
            assert!((back - plain).abs() <= plain.abs() * 1e-3 + 1e-3, "{}: {id} = {plain} comes back as {back}", preset.name);
        }
    }
}

#[test]
fn an_applied_preset_is_recognised_until_a_knob_moves() {
    let params = LofiParams::default();
    assert!(user_presets::current(&presets::PRESETS, &params, &presets::KEPT).is_none());
    for preset in &presets::PRESETS {
        for (ptr, t) in preset.targets(&params, &presets::KEPT) {
            unsafe { ptr._internal_set_normalized_value(t) };
        }
        assert_eq!(user_presets::current(&presets::PRESETS, &params, &presets::KEPT).map(|p| p.name), Some(preset.name));
        // The global controls don't count.
        set_plain(&params.mix, 0.3);
        assert_eq!(user_presets::current(&presets::PRESETS, &params, &presets::KEPT).map(|p| p.name), Some(preset.name));
    }
    set_plain(&params.hiss, 0.99);
    assert!(user_presets::current(&presets::PRESETS, &params, &presets::KEPT).is_none());
}

#[test]
fn defaults() {
    let params = LofiParams::default();
    assert_eq!(params.lofi.value(), 1.0);
    assert_eq!(params.mix.value(), 1.0);
    assert_eq!(params.oversampling.value(), OversamplingParam::X2);
    assert_eq!(util::db_to_gain(0.0), 1.0);
    assert_eq!(string_to_hz("2k"), Some(2000.0));
    assert_eq!(hz_to_string(800.0), "800 Hz");
}

/// What the plugin asks of the host.
struct Host {
    api: PluginApi,
    transport: Transport,
    latency: std::cell::Cell<Option<u32>>,
    restarts: std::cell::Cell<u32>,
}

impl ActivateContext<OpenLofi> for Host {
    fn plugin_api(&self) -> PluginApi {
        self.api
    }
    fn execute(&self, _task: ()) {}
    fn set_latency_samples(&self, samples: u32) {
        self.latency.set(Some(samples));
    }
    fn set_current_voice_capacity(&self, _capacity: u32) {}
}

impl ProcessContext<OpenLofi> for Host {
    fn plugin_api(&self) -> PluginApi {
        self.api
    }
    fn execute_background(&self, _task: ()) {}
    fn execute_gui(&self, _task: ()) {}
    fn transport(&self) -> &Transport {
        &self.transport
    }
    fn next_event(&mut self) -> Option<PluginNoteEvent<OpenLofi>> {
        None
    }
    fn try_send_event(
        &mut self,
        event: PluginNoteEvent<OpenLofi>,
    ) -> Result<(), (PluginNoteEvent<OpenLofi>, nice_plug::context::process::SendEventError)> {
        Err((event, nice_plug::context::process::SendEventError::NoOutputBuffer))
    }
    fn set_latency_samples(&self, samples: u32) {
        self.latency.set(Some(samples));
    }
    fn request_restart(&self) {
        self.restarts.set(self.restarts.get() + 1);
    }
    fn set_current_voice_capacity(&self, _capacity: u32) {}
}

/// CLAP lets a plugin report a latency change only from `activate`.
#[test]
fn a_latency_change_while_processing_restarts_a_clap_host() {
    for api in [PluginApi::Clap, PluginApi::Vst3] {
        let mut host = Host { api, transport: Transport::new(48_000.0), latency: Default::default(), restarts: Default::default() };
        let mut plugin = OpenLofi::default();
        let layout = OpenLofi::AUDIO_IO_LAYOUTS[0];
        let config =
            BufferConfig { sample_rate: 48_000.0, min_buffer_size: None, max_buffer_size: 64, process_mode: ProcessMode::Realtime };
        assert!(plugin.activate(&layout, &config, &mut host));
        let before = host.latency.take().expect("activate reports the latency");

        let run = |plugin: &mut OpenLofi, host: &mut Host| {
            let mut aux = AuxiliaryBuffers { inputs: &mut [], outputs: &mut [] };
            plugin.process(&mut Buffer::default(), &mut aux, host);
        };
        run(&mut plugin, &mut host);
        assert_eq!((host.latency.get(), host.restarts.get()), (None, 0), "nothing changed");

        set_plain(&plugin.params.oversampling, OversamplingParam::X4);
        run(&mut plugin, &mut host);
        run(&mut plugin, &mut host);
        if api == PluginApi::Clap {
            assert_eq!((host.latency.get(), host.restarts.get()), (None, 1), "one restart, and no report from process");
            assert!(plugin.activate(&layout, &config, &mut host));
        } else {
            assert_eq!(host.restarts.get(), 0);
        }
        assert!(host.latency.get().is_some_and(|after| after != before), "the new latency is reported");
    }
}

/// Only Saturate, at full amount, with this kind and drive.
fn only_saturate(kind: Kind, drive_db: f32) -> Settings {
    let mut s = everything_on();
    s.enabled = [false; MODULES];
    s.enabled[Module::Saturate as usize] = true;
    s.saturate.kind = kind;
    s.saturate.drive_db = drive_db;
    s
}

/// A second of a sine through `s`, once it has settled.
fn sine_through(s: &Settings, hz: f32, level: f32) -> Vec<f32> {
    let mut engine = Engine::new(SR, Factor::X2);
    engine.reset(s);
    let mut out = Vec::with_capacity(72_000);
    for i in 0..72_000 {
        let mut y = [0.0];
        engine.process(s, &[level * (i as f32 / SR * hz * std::f32::consts::TAU).sin()], &mut y);
        out.push(y[0]);
    }
    out.split_off(24_000)
}

fn rms_db(out: &[f32]) -> f32 {
    gain_to_db((out.iter().map(|v| v * v).sum::<f32>() / out.len() as f32).sqrt())
}

/// Projects and presets from before the other kinds have no value for the choice.
#[test]
fn the_distortion_is_the_tape_by_default_and_in_every_preset_from_before_the_others() {
    let params = LofiParams::default();
    assert_eq!(params.saturate_kind.value(), DistortionParam::Tape);
    assert_eq!(params.settings().saturate.kind, Kind::Tape);
    for preset in first_presets() {
        assert!(!preset.values.iter().any(|(id, _)| *id == "sat_kind"), "{}", preset.name);
    }
    let mut old = save(&params);
    assert!(old.0.remove("sat_kind").is_some());
    let loaded = LofiParams::default();
    load(&loaded, &old);
    assert_eq!(loaded.saturate_kind.value(), DistortionParam::Tape);
}

#[test]
fn every_kind_is_about_as_loud_as_the_tape() {
    for drive in [0.0, 6.0, 12.0, 24.0] {
        let tape = rms_db(&sine_through(&only_saturate(Kind::Tape, drive), 440.0, 0.35));
        for kind in [Kind::Speaker, Kind::FourTrack] {
            let level = rms_db(&sine_through(&only_saturate(kind, drive), 440.0, 0.35));
            assert!((level - tape).abs() < 3.0, "{kind:?} at {drive} dB: {level} against {tape}");
        }
    }
}

/// A quiet signal is only made louder, by the same at every frequency.
#[test]
fn every_kind_leaves_a_quiet_signals_tone_alone() {
    for kind in Kind::ALL {
        let gain = |hz| rms_db(&sine_through(&only_saturate(kind, 0.0), hz, 0.003));
        for hz in [100.0, 3_000.0, 10_000.0] {
            assert!((gain(hz) - gain(1_000.0)).abs() < 0.2, "{kind:?} at {hz} Hz: {} against {}", gain(hz), gain(1_000.0));
        }
    }
}

#[test]
fn the_four_track_crushes_loud_highs_more_than_loud_mids() {
    let lost = |kind| {
        let level = |hz| rms_db(&sine_through(&only_saturate(kind, 6.0), hz, 0.5));
        level(440.0) - level(6_000.0)
    };
    assert!(lost(Kind::Tape).abs() < 0.5, "{}", lost(Kind::Tape));
    assert!(lost(Kind::FourTrack) > 4.0, "{}", lost(Kind::FourTrack));
}

/// The level above about 2 kHz: twice differenced, which takes a low note's own waveform out.
fn buzz_db(out: &[f32]) -> f32 {
    let bent: Vec<f32> = out.windows(3).map(|w| w[2] - 2.0 * w[1] + w[0]).collect();
    rms_db(&bent)
}

#[test]
fn the_speaker_rattles_on_loud_low_notes_and_not_on_quiet_ones() {
    let s = only_saturate(Kind::Speaker, 6.0);
    let push = dsp::distortion::Push::speaker(10f32.powf(6.0 / 20.0));
    let curve_only = |level: f32| -> Vec<f32> {
        let sine = |i: usize| level * (i as f32 / SR * 80.0 * std::f32::consts::TAU).sin();
        (0..48_000).map(|i| dsp::distortion::speaker_curve(sine(i), &push)).collect()
    };
    let (loud, loud_curve) = (buzz_db(&sine_through(&s, 80.0, 0.7)), buzz_db(&curve_only(0.7)));
    assert!(loud > loud_curve + 6.0, "{loud} against {loud_curve}");
    let (quiet, quiet_curve) = (buzz_db(&sine_through(&s, 80.0, 0.03)), buzz_db(&curve_only(0.03)));
    assert!((quiet - quiet_curve).abs() < 1.0, "{quiet} against {quiet_curve}");
}

#[test]
fn an_uneven_curve_leaves_no_offset() {
    for kind in Kind::ALL {
        let out = sine_through(&only_saturate(kind, MAX_DRIVE_DB), 100.0, 0.8);
        let offset = out.iter().sum::<f32>() / out.len() as f32;
        assert!(offset.abs() < 0.002, "{kind:?}: {offset}");
    }
}

#[test]
fn a_mono_signal_stays_in_the_middle_with_every_kind() {
    for kind in Kind::ALL {
        let s = only_saturate(kind, 12.0);
        let mut engine = Engine::new(SR, Factor::X2);
        engine.reset(&s);
        for i in 0..48_000 {
            let mut y = [0.0; 2];
            engine.process(&s, &[signal(i)[0]; 2], &mut y);
            assert_eq!(y[0], y[1], "{kind:?}: sample {i}");
        }
    }
}

#[test]
fn every_kind_stays_finite_and_falls_silent() {
    for kind in Kind::ALL {
        for factor in [Factor::X1, Factor::X2, Factor::X4] {
            let s = only_saturate(kind, MAX_DRIVE_DB);
            let mut engine = Engine::new(SR, factor);
            engine.reset(&s);
            let mut y = [0.0; 2];
            for i in 0..(SR as usize * 4) {
                let x = match i {
                    0..=12_000 => signal(i).map(|v| v * 100.0),
                    12_001..=24_000 => signal(i).map(|v| v * 1e-30),
                    _ => [0.0; 2],
                };
                engine.process(&s, &x, &mut y);
                assert!(y.iter().all(|&v| healthy(v) && v.abs() < 4.0), "{kind:?} {factor:?} {i}: {y:?}");
            }
            assert_eq!(y, [0.0; 2], "{kind:?} {factor:?}");
        }
    }
}

/// The fade moves the output by at most the kinds' distance apart, a 960th of it a sample.
#[test]
fn changing_the_kind_fades_instead_of_clicking() {
    let steepest = |change: bool| {
        let mut s = only_saturate(Kind::Tape, 6.0);
        let mut most = [0.0f32; 3];
        let kinds: &[usize] = if change { &[0] } else { &[0, 1, 2] };
        for &first in kinds {
            s.saturate.kind = Kind::ALL[first];
            let mut engine = Engine::new(SR, Factor::X2);
            engine.reset(&s);
            let mut last = 0.0;
            for i in 0..96_000 {
                if change {
                    // Sometimes before the last change has finished.
                    s.saturate.kind = Kind::ALL[(i / 700) % 3];
                }
                let mut y = [0.0];
                engine.process(&s, &[0.5 * (i as f32 / SR * 100.0 * std::f32::consts::TAU).sin()], &mut y);
                most[first] = most[first].max((y[0] - last).abs());
                last = y[0];
            }
        }
        most.into_iter().fold(0.0, f32::max)
    };
    let (still, changing) = (steepest(false), steepest(true));
    assert!(changing < still + 2.0 / 960.0, "{changing} against {still}");
}
