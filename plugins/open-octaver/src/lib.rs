use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;

pub mod octaver;

use octaver::{OctSettings, OctaveEngine, MAX_CHANNELS};

#[derive(Params)]
pub struct OctaverParams {
    /// Whether the octaver is on. Off, the sound passes through bit for bit.
    #[id = "on"]
    pub on: BoolParam,
    /// The note one octave down.
    #[id = "sub"]
    pub sub: FloatParam,
    /// The original note.
    #[id = "dry"]
    pub dry: FloatParam,
    /// The note one octave up.
    #[id = "up"]
    pub up: FloatParam,
    /// The note two octaves down.
    #[id = "sub2"]
    pub sub2: FloatParam,
}

fn level(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_unit("%")
        .with_value_to_string(formatters::v2s_f32_percentage(0))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

impl Default for OctaverParams {
    fn default() -> Self {
        let d = OctSettings::default();
        Self {
            on: BoolParam::new("On", d.on),
            sub: level("Octave down", d.sub),
            dry: level("Dry", d.dry),
            up: level("Octave up", d.up),
            sub2: level("Two octaves down", d.sub2),
        }
    }
}

impl OctaverParams {
    pub fn settings(&self) -> OctSettings {
        OctSettings { on: self.on.value(), sub: self.sub.value(), dry: self.dry.value(), up: self.up.value(), sub2: self.sub2.value() }
    }
}

pub struct Octaver {
    params: Arc<OctaverParams>,
    engine: Option<OctaveEngine>,
}

impl Default for Octaver {
    fn default() -> Self {
        Self { params: Arc::new(OctaverParams::default()), engine: None }
    }
}

const fn layout(channels: u32) -> AudioIOLayout {
    AudioIOLayout {
        main_input_channels: NonZeroU32::new(channels),
        main_output_channels: NonZeroU32::new(channels),
        names: PortNames { layout: None, main_input: Some("Input"), main_output: Some("Output"), aux_inputs: &[], aux_outputs: &[] },
        ..AudioIOLayout::const_default()
    }
}

impl Plugin for Octaver {
    const NAME: &'static str = "Open Octaver";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[layout(2), layout(1)];

    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    // No window yet: the host shows its generic controls (see README).
    type Editor = ();
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn activate(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        // Nothing is delayed by the octaver (ADR 0030), so the host gets no latency.
        context.set_latency_samples(0);
        let mut engine = OctaveEngine::new(buffer_config.sample_rate);
        engine.set(&self.params.settings());
        engine.reset();
        self.engine = Some(engine);
        true
    }

    fn reset(&mut self) {
        if let Some(engine) = self.engine.as_mut() {
            engine.reset();
        }
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, _context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        let Some(engine) = self.engine.as_mut() else {
            return ProcessStatus::Normal;
        };
        engine.set(&self.params.settings());
        for mut samples in buffer.iter_samples() {
            let channels = samples.len().min(MAX_CHANNELS);
            let mut frame = [0.0; MAX_CHANNELS];
            for (c, x) in frame.iter_mut().enumerate().take(channels) {
                *x = samples.get_mut(c).map_or(0.0, |s| *s);
            }
            engine.process(&mut frame[..channels]);
            for (c, x) in frame.iter().enumerate().take(channels) {
                if let Some(sample) = samples.get_mut(c) {
                    *sample = *x;
                }
            }
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for Octaver {
    const CLAP_ID: &'static str = "com.hamelatoire.octaver";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A bass octaver: tracked octave down and up, with a level gate and a lowest-note rule for chords");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::AudioEffect, ClapFeature::Stereo, ClapFeature::Mono];
}

impl Vst3Plugin for Octaver {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireOctav";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Modulation];
}

nice_export_clap!(Octaver);
nice_export_vst3!(Octaver);

#[cfg(test)]
conformance::conforms!(Octaver);

#[cfg(test)]
mod tests {
    use super::octaver::{OctSettings, OctaveEngine, MAX_CHANNELS};
    use std::f32::consts::TAU;

    const SR: f32 = 48_000.0;

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    /// Runs the octaver over a mono signal, one sample at a time.
    fn run(s: &OctSettings, input: &[f32]) -> Vec<f32> {
        let mut engine = OctaveEngine::new(SR);
        engine.set(s);
        input
            .iter()
            .map(|&x| {
                let mut f = [x; MAX_CHANNELS];
                engine.process(&mut f[..1]);
                f[0]
            })
            .collect()
    }

    /// Plucked bass notes: decaying harmonics, summed.
    fn plucks(hzs: &[f32], tau: f32, len: usize) -> Vec<f32> {
        (0..len)
            .map(|i| {
                let t = i as f32 / SR;
                let env = (-t / tau).exp();
                hzs.iter()
                    .map(|&hz| 0.2 * env * ((TAU * hz * t).sin() + 0.5 * (TAU * 2.0 * hz * t).sin() + 0.3 * (TAU * 3.0 * hz * t).sin()))
                    .sum()
            })
            .collect()
    }

    /// Rising-crossing frequencies in Hz for the cycles after `from` seconds.
    fn cycle_hz(x: &[f32], from: f32) -> Vec<f32> {
        let start = (from * SR) as usize;
        let rises: Vec<usize> = (start.max(1)..x.len()).filter(|&i| x[i - 1] <= 0.0 && x[i] > 0.0).collect();
        rises.windows(2).filter(|w| x[w[0]..w[1]].iter().any(|v| v.abs() > 1e-3)).map(|w| SR / (w[1] - w[0]) as f32).collect()
    }

    fn sub_only() -> OctSettings {
        OctSettings { on: true, sub: 1.0, dry: 0.0, up: 0.0, sub2: 0.0 }
    }

    #[test]
    fn off_is_a_bit_exact_bypass() {
        let input = plucks(&[55.0], 0.5, 48_000);
        let off = OctSettings { on: false, ..OctSettings::default() };
        let out = run(&off, &input);
        assert!(out.iter().zip(&input).all(|(a, b)| a.to_bits() == b.to_bits()));
    }

    #[test]
    fn nothing_non_finite_comes_out() {
        let mut input = plucks(&[41.2], 1.0, 24_000);
        input[100] = f32::NAN;
        input[200] = f32::INFINITY;
        let all = OctSettings { on: true, sub: 1.0, dry: 1.0, up: 1.0, sub2: 1.0 };
        assert!(run(&all, &input).iter().all(|v| v.is_finite()));
    }

    #[test]
    fn sub_is_one_octave_down() {
        let input: Vec<f32> = (0..96_000).map(|i| 0.5 * (TAU * 110.0 * i as f32 / SR).sin()).collect();
        let hz = cycle_hz(&run(&sub_only(), &input), 0.3);
        let mean = hz.iter().sum::<f32>() / hz.len() as f32;
        assert!((mean - 55.0).abs() < 3.0, "{mean}");
    }

    /// Tracked, a chord's octave follows its lowest note: the sub stays at E1 / 2 (20.6 Hz).
    #[test]
    fn octaver_follows_the_lowest_note_of_a_chord() {
        let input = plucks(&[41.2, 61.7], 1.0, 96_000);
        let hz = cycle_hz(&run(&sub_only(), &input), 0.3);
        assert!(hz.len() > 20, "{}", hz.len());
        let right = hz.iter().filter(|&&f| (1200.0 * (f / 20.6).log2()).abs() < 50.0).count();
        assert!(right as f32 > 0.9 * hz.len() as f32, "{right} of {}", hz.len());
    }

    /// The share of the sub's cycles that are right, an octave below `note`, from `from` seconds, and
    /// how many there are.
    fn right_cycles(out: &[f32], note: f32, from: f32) -> (f32, usize) {
        let hz = cycle_hz(out, from);
        let right = hz.iter().filter(|&&f| (1200.0 * (2.0 * f / note).log2()).abs() < 50.0).count();
        (right as f32 / hz.len().max(1) as f32, hz.len())
    }

    /// One note straight after another, half a second in, with no gap.
    #[test]
    fn octaver_follows_a_leap_up_or_down() {
        for (first, second) in [(41.2, 55.0), (41.2, 73.4), (41.2, 82.4), (41.2, 98.0), (55.0, 110.0), (98.0, 41.2), (110.0, 30.87)] {
            let mut input = plucks(&[first], 1.0, 24_000);
            input.extend(plucks(&[second], 1.0, 48_000));
            let (right, cycles) = right_cycles(&run(&sub_only(), &input), second, 0.65);
            assert!(cycles >= 10 && right > 0.9, "{first} to {second} Hz: {right} of {cycles} cycles");
        }
    }

    /// The same note again after silence, as a muted note or a gate leaves it.
    #[test]
    fn octaver_comes_back_after_a_rest() {
        for rest in [0.1, 0.5, 2.0] {
            let mut input = plucks(&[55.0], 1.0, 24_000);
            input.extend(vec![0.0; (rest * SR) as usize]);
            input.extend(plucks(&[55.0], 1.0, 48_000));
            let (right, cycles) = right_cycles(&run(&sub_only(), &input), 55.0, 0.5 + rest + 0.15);
            assert!(cycles >= 10 && right > 0.9, "after {rest} s: {right} of {cycles} cycles");
        }
    }

    /// The sub closes once a decaying note has gone (about 1.5 s after a 0.3 s pluck).
    #[test]
    fn octaver_gates_the_sub_after_the_note_stops() {
        let input = plucks(&[41.2], 0.3, 96_000);
        let gated = rms(&run(&sub_only(), &input)[72_000..76_800]);
        assert!(gated < 1e-5, "gated {gated}");
    }
}
