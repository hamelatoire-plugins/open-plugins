//! Damping: makes the highs of a response die away sooner than its lows, as soft walls and air do
//! (ADR 0013). Off the audio thread.
//!
//! The response is cut into short overlapping frames, and each frame's spectrum is turned down a
//! little more than the one before, the more so the higher the frequency.

use convolution::engine::block_for;
use convolution::ir::Ir;
use realfft::RealFftPlanner;
use std::f32::consts::PI;

/// How much of their reverb time Damping can take from the highest frequencies, at most.
const MOST: f32 = 0.9;
/// Where half of the extra fading is reached. The lows are left alone and the highest get all of it.
const HALF_HZ: f32 = 4_000.0;
/// How many frames overlap at each sample.
const OVERLAP: usize = 4;

/// How much faster `hz` fades than without Damping, as a share of the response's own rate: 0 in the
/// lows, up to 9 in the highs at a damping of 1.
fn extra_rate(hz: f32, damping: f32) -> f32 {
    let high = hz * hz / (hz * hz + HALF_HZ * HALF_HZ);
    (1.0 / (1.0 - MOST * damping.clamp(0.0, 1.0)) - 1.0) * high
}

/// The response with its highs dying away sooner from `start_ms` on, where Start begins it.
/// `reverb_seconds` is its reverb time by now, after Decay. `None` when Damping leaves it as it is.
pub fn damp(ir: &Ir, reverb_seconds: f32, start_ms: f32, damping: f32) -> Option<Ir> {
    if reverb_seconds <= 0.0 || damping <= 0.0 {
        return None;
    }
    // 21 ms at 48 kHz.
    let size = 8 * block_for(ir.sample_rate);
    let hop = size / OVERLAP;
    let mut planner = RealFftPlanner::<f32>::new();
    let (fft, ifft) = (planner.plan_fft_forward(size), planner.plan_fft_inverse(size));
    let window: Vec<f32> = (0..size).map(|i| 0.5 - 0.5 * (2.0 * PI * i as f32 / size as f32).cos()).collect();
    // The windows are applied before and after, and their squares add up to 3/8 of the overlap.
    let scale = 1.0 / (0.375 * OVERLAP as f32 * size as f32);
    // In nepers per second: 60 dB is ln(1000) of them.
    let rates: Vec<f32> =
        (0..=size / 2).map(|bin| 1000f32.ln() / reverb_seconds * extra_rate(bin as f32 * ir.sample_rate / size as f32, damping)).collect();
    let mut frame = fft.make_input_vec();
    let mut spectrum = fft.make_output_vec();

    let channels = ir.channels.iter().map(|channel| {
        let mut out = vec![0.0; channel.len()];
        // The first frame ends one hop in, so every sample is in as many frames.
        for end in (hop..channel.len() + size).step_by(hop) {
            let from = end.saturating_sub(size);
            let to = end.min(channel.len());
            if from >= to {
                break;
            }
            let at = from + size - end;
            frame.fill(0.0);
            for ((f, x), w) in frame[at..].iter_mut().zip(&channel[from..to]).zip(&window[at..]) {
                *f = x * w;
            }
            let _ = fft.process(&mut frame, &mut spectrum);
            let seconds = ((end as f32 - size as f32 / 2.0) / ir.sample_rate - start_ms / 1000.0).max(0.0);
            for (s, rate) in spectrum.iter_mut().zip(&rates) {
                *s *= (-rate * seconds).exp() * scale;
            }
            let _ = ifft.process(&mut spectrum, &mut frame);
            for ((o, f), w) in out[from..to].iter_mut().zip(&frame[at..]).zip(&window[at..]) {
                *o += f * w;
            }
        }
        out
    });
    Some(Ir { channels: channels.collect(), sample_rate: ir.sample_rate })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decay::reverb_seconds;
    use crate::tests::{hall, SR};

    /// The reverb time of what's around `hz`, about an octave of it.
    fn reverb_seconds_at(ir: &Ir, hz: f32) -> f32 {
        // A resonance, twice, so that what's far away is well down.
        let (r, angle) = (1.0 - PI * hz * 0.4 / SR, 2.0 * PI * hz / SR);
        let mut x = ir.channels[0].clone();
        for _ in 0..2 {
            let (mut a, mut b) = (0.0f32, 0.0f32);
            let mut last = [0.0f32; 2];
            for v in &mut x {
                let y = *v - last[1] + 2.0 * r * angle.cos() * a - r * r * b;
                last = [*v, last[0]];
                (a, b) = (y, a);
                *v = y;
            }
        }
        reverb_seconds(&Ir { channels: vec![x], sample_rate: SR })
    }

    #[test]
    fn the_highs_die_away_sooner_and_the_lows_as_before() {
        let ir = Ir { channels: vec![hall(2.0)], sample_rate: SR };
        for damping in [0.3, 0.7, 1.0] {
            let damped = damp(&ir, 2.0, 0.0, damping).expect("damped");
            let mut last = f32::MAX;
            for hz in [150.0, 1_000.0, 4_000.0, 12_000.0] {
                let share = reverb_seconds_at(&damped, hz) / reverb_seconds_at(&ir, hz);
                let expected = 1.0 / (1.0 + extra_rate(hz, damping));
                assert!((share / expected - 1.0).abs() < 0.2, "{hz} Hz at {damping}: {share}, not {expected}");
                assert!(share < last, "{hz} Hz lasts longer than what's below it");
                last = share;
            }
            assert!(reverb_seconds_at(&damped, 150.0) / reverb_seconds_at(&ir, 150.0) > 0.95);
        }
    }

    #[test]
    fn no_damping_leaves_the_response_alone_and_the_start_keeps_its_sound() {
        let ir = Ir { channels: vec![hall(1.0), hall(0.5)], sample_rate: SR };
        assert!(damp(&ir, 1.0, 0.0, 0.0).is_none());
        assert!(damp(&ir, 0.0, 0.0, 1.0).is_none());
        // Everything before Start's 100 ms, but for the frames that reach past it, comes out as it went in.
        let damped = damp(&ir, 1.0, 100.0, 1.0).expect("damped");
        for (before, after) in ir.channels.iter().zip(&damped.channels) {
            assert_eq!(before.len(), after.len());
            for i in 0..4_800 - 512 {
                assert!((before[i] - after[i]).abs() < 1e-5, "sample {i}: {} and then {}", before[i], after[i]);
            }
        }
    }
}
