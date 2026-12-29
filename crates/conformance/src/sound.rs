//! Sounds for the pictures of a plugin's window at work ([`crate::Host::perform`]), as functions of
//! the time in seconds.

use std::f64::consts::TAU;

/// White noise: a different value at every sample, the same on every run.
pub fn noise(t: f64) -> f32 {
    let x = ((t * 192_000.0).round() * 12.9898).sin() * 43_758.545_3;
    ((x - x.floor()) * 2.0 - 1.0) as f32
}

/// A plucked or held note: eight harmonics, `age` seconds after its attack, fading by `decay` nepers
/// a second, the high ones faster.
pub fn note(hz: f64, t: f64, age: f64, decay: f64) -> f32 {
    if age < 0.0 {
        return 0.0;
    }
    let partial = |h: f64| (TAU * hz * h * t).sin() / h * (-decay * h.sqrt() * age).exp();
    (0.5 * (age * 200.0).min(1.0) * (1..=8).map(|h| partial(h as f64)).sum::<f64>()) as f32
}

/// A drum loop at 120 BPM that peaks near 0 dBFS: kick, snare and hi-hat.
pub fn drums(t: f64) -> f32 {
    let since = |every: f64, offset: f64| (t + every - offset).rem_euclid(every);
    let (kick, snare, hat) = (since(1.0, 0.0), since(1.0, 0.5), since(0.25, 0.0));
    let kick = 0.8 * (-8.0 * kick).exp() * (TAU * (50.0 * kick + 3.0 * (1.0 - (-40.0 * kick).exp()))).sin();
    let snare = (-14.0 * snare).exp() * (0.35 * noise(t) as f64 + 0.3 * (TAU * 185.0 * snare).sin());
    let hat = 0.12 * (-50.0 * hat).exp() * noise(t + 7.0) as f64;
    (kick + snare + hat) as f32
}

/// A bass line in A minor at 120 BPM, a note every quarter second, to play with [`drums`].
pub fn bass(t: f64) -> f32 {
    const LINE: [f64; 8] = [55.0, 55.0, 110.0, 55.0, 65.41, 65.41, 73.42, 82.41];
    note(LINE[(t / 0.25) as usize % LINE.len()], t, t % 0.25, 4.0)
}
