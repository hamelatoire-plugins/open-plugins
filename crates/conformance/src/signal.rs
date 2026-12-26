//! The test signals, and the seeded random numbers. Everything here repeats exactly.

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Signal {
    /// A loud low note with a click every 1,000 samples and a little noise, different on each channel.
    Music,
    Silence,
    /// `Music` with NaN and both infinities in it.
    Broken,
}

pub fn fill(signal: Signal, channel: usize, position: usize, sample_rate: f32, out: &mut [f32]) {
    if signal == Signal::Silence {
        out.fill(0.0);
        return;
    }
    for (i, x) in out.iter_mut().enumerate() {
        let n = position + i;
        // Wrapped every ten seconds, which is whole cycles, to keep the phase exact in f32.
        let t = (n % (sample_rate as usize * 10)) as f32 / sample_rate;
        let tone = (std::f32::consts::TAU * (110.0 + 55.0 * channel as f32) * t).sin();
        let click = if n % 1_000 < 4 { 0.4 } else { 0.0 };
        *x = 0.5 * tone + click + 0.05 * (Random::new((n * 31 + channel) as u32).next() - 0.5);
        if signal == Signal::Broken {
            match n % 97 {
                0 => *x = f32::NAN,
                31 => *x = f32::INFINITY,
                62 => *x = f32::NEG_INFINITY,
                _ => {}
            }
        }
    }
}

/// SplitMix32: small, seeded and the same on every platform.
pub struct Random(u32);

impl Random {
    pub fn new(seed: u32) -> Self {
        Self(seed)
    }

    /// 0 to 1, never 1.
    pub fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9);
        let mut z = self.0;
        z = (z ^ (z >> 16)).wrapping_mul(0x21f0_aaad);
        z = (z ^ (z >> 15)).wrapping_mul(0x735a_2d97);
        ((z ^ (z >> 15)) >> 8) as f32 / (1 << 24) as f32
    }
}
