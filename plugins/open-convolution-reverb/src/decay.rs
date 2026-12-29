//! Decay: measures how fast a response dies away, and makes it die away faster (ADR 0012). Off the
//! audio thread, but for `gain`, which the editor draws with.

use convolution::ir::Ir;

/// The shortest Decay can make a response's reverb time, as a share of its own.
pub const DECAY_MIN: f32 = 0.1;

/// The reverb time of a response, RT60 in seconds: how long it takes to fade by 60 dB. It's three
/// times the time from -5 to -25 dB on the curve of the energy still to come (Schroeder's
/// integral), so neither the direct sound nor the noise at the end counts. 0 for silence.
pub fn reverb_seconds(ir: &Ir) -> f32 {
    let energy = |i: usize| ir.channels.iter().map(|c| f64::from(c[i]).powi(2)).sum::<f64>();
    let total: f64 = (0..ir.len()).map(energy).sum();
    if total <= 0.0 {
        return 0.0;
    }
    let (early, late) = (total * 10f64.powf(-0.5), total * 10f64.powf(-2.5));
    let mut left = total;
    let mut from = None;
    for i in 0..ir.len() {
        left -= energy(i);
        if from.is_none() && left <= early {
            from = Some(i);
        }
        if left <= late {
            return 3.0 * (i - from.unwrap_or(i)) as f32 / ir.sample_rate;
        }
    }
    0.0
}

/// The gain that makes a response with a reverb time of `reverb_seconds` last `decay` times as long
/// (0.1 to 1), `seconds` after its start.
pub fn gain(seconds: f32, reverb_seconds: f32, decay: f32) -> f32 {
    if reverb_seconds <= 0.0 || decay >= 1.0 {
        return 1.0;
    }
    // -60 dB after `decay * reverb_seconds` in all, of which the response does its own part.
    let extra_db_per_second = 60.0 / reverb_seconds * (1.0 / decay.max(DECAY_MIN) - 1.0);
    10f32.powf(-extra_db_per_second * seconds.max(0.0) / 20.0)
}

/// The response dying away faster from `start_ms` on, where Start begins it. `None` when Decay
/// leaves it as it is.
pub fn faster_decay(ir: &Ir, reverb_seconds: f32, start_ms: f32, decay: f32) -> Option<Ir> {
    if reverb_seconds <= 0.0 || decay >= 1.0 {
        return None;
    }
    let shorten = |(i, v): (usize, &f32)| v * gain(i as f32 / ir.sample_rate - start_ms / 1000.0, reverb_seconds, decay);
    let channels = ir.channels.iter().map(|c| c.iter().enumerate().map(shorten).collect()).collect();
    Some(Ir { channels, sample_rate: ir.sample_rate })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    /// Two seconds of noise that fades by 60 dB in `seconds`, after `silence` samples.
    fn hall(seconds: f32, silence: usize) -> Ir {
        let mut seed = 1u32;
        let noise = (0..2 * SR as usize).map(|i| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let white = (seed >> 8) as f32 / (1u32 << 23) as f32 - 1.0;
            white * 10f32.powf(-3.0 * i as f32 / SR / seconds)
        });
        Ir { channels: vec![std::iter::repeat_n(0.0, silence).chain(noise).collect()], sample_rate: SR }
    }

    #[test]
    fn measures_a_reverb_time_whatever_comes_before_it() {
        for (seconds, silence) in [(0.3, 0), (1.0, 4_800), (1.8, 0)] {
            let measured = reverb_seconds(&hall(seconds, silence));
            assert!((measured / seconds - 1.0).abs() < 0.05, "{measured} s for {seconds} s");
        }
    }

    #[test]
    fn decay_is_a_share_of_the_responses_own_time() {
        let ir = hall(1.2, 0);
        let own = reverb_seconds(&ir);
        for decay in [0.8, 0.5, 0.1] {
            let shorter = reverb_seconds(&faster_decay(&ir, own, 0.0, decay).expect("shorter"));
            assert!((shorter / (own * decay) - 1.0).abs() < 0.07, "{shorter} s at {decay} of {own} s");
        }
    }

    #[test]
    fn full_decay_leaves_the_response_alone_and_the_start_keeps_its_level() {
        let ir = hall(1.0, 0);
        assert!(faster_decay(&ir, 1.0, 0.0, 1.0).is_none());
        let shorter = faster_decay(&ir, 1.0, 100.0, 0.5).expect("shorter");
        let start = 4_800;
        assert_eq!(shorter.channels[0][..=start], ir.channels[0][..=start]);
        assert!(shorter.channels[0][start + 4_800].abs() < ir.channels[0][start + 4_800].abs());
    }

    #[test]
    fn silence_and_a_single_click_have_no_reverb_time() {
        for x in [0.0, 1.0] {
            let ir = Ir { channels: vec![vec![x, 0.0, 0.0]], sample_rate: SR };
            assert_eq!(reverb_seconds(&ir), 0.0);
            assert!(faster_decay(&ir, 0.0, 0.0, 0.1).is_none());
        }
    }
}
