use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;

pub mod biquad;

use biquad::{Biquad, Coeffs};

/// How often the parameters are read and the sections redesigned, in samples.
const CONTROL_BLOCK: usize = 16;
/// The passive EQ's cut is a bell this wide, in octaves of Q 0.7.
const PASSIVE_CUT_Q: f32 = 0.7;

#[derive(Params)]
pub struct TiltEqParams {
    /// The tilt section's on switch. Off, it does nothing, bit for bit.
    #[id = "tilt_on"]
    pub tilt_on: BoolParam,
    /// Positive brightens and darkens the low end by the same amount, around the pivot.
    #[id = "tilt_gain"]
    pub tilt_gain: FloatParam,
    /// The frequency the tilt turns around.
    #[id = "tilt_pivot"]
    pub tilt_pivot: FloatParam,

    #[id = "passive_on"]
    pub passive_on: BoolParam,
    /// The one band both the boost and the cut work on.
    #[id = "passive_freq"]
    pub passive_freq: FloatParam,
    /// A low shelf of this many dB at the band's frequency.
    #[id = "passive_boost"]
    pub passive_boost: FloatParam,
    /// A dip of this many dB at the same frequency, cut into the boost.
    #[id = "passive_cut"]
    pub passive_cut: FloatParam,
}

impl Default for TiltEqParams {
    fn default() -> Self {
        Self {
            tilt_on: BoolParam::new("Tilt On", false),
            tilt_gain: FloatParam::new("Tilt", 0.0, FloatRange::Linear { min: -6.0, max: 6.0 })
                .with_step_size(0.1)
                .with_unit(" dB")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
            tilt_pivot: FloatParam::new(
                "Tilt Pivot",
                500.0,
                FloatRange::Skewed { min: 100.0, max: 5000.0, factor: FloatRange::skew_factor(-2.0) },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            passive_on: BoolParam::new("Passive On", false),
            passive_freq: FloatParam::new(
                "Passive Frequency",
                80.0,
                FloatRange::Skewed { min: 20.0, max: 400.0, factor: FloatRange::skew_factor(-2.0) },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),
            passive_boost: FloatParam::new("Passive Boost", 0.0, FloatRange::Linear { min: 0.0, max: 12.0 })
                .with_step_size(0.1)
                .with_unit(" dB"),
            passive_cut: FloatParam::new("Passive Cut", 0.0, FloatRange::Linear { min: 0.0, max: 12.0 })
                .with_step_size(0.1)
                .with_unit(" dB"),
        }
    }
}

/// The sections of one channel: the tilt's low and high shelf, then the passive boost and cut.
#[derive(Default, Clone, Copy)]
struct Channel {
    tilt_low: Biquad,
    tilt_high: Biquad,
    boost: Biquad,
    cut: Biquad,
}

pub struct TiltEq {
    params: Arc<TiltEqParams>,
    sample_rate: f32,
    coeffs: [Coeffs; 4],
    channels: [Channel; 2],
}

impl Default for TiltEq {
    fn default() -> Self {
        Self {
            params: Arc::new(TiltEqParams::default()),
            sample_rate: 48_000.0,
            coeffs: [Coeffs::UNITY; 4],
            channels: [Channel::default(); 2],
        }
    }
}

impl TiltEq {
    /// Redesigns the four sections from the parameters. Off sections get a 0 dB design, which
    /// is exactly unity.
    fn update_coefficients(&mut self) {
        let fs = self.sample_rate;
        let (tilt, pivot) = if self.params.tilt_on.value() {
            (self.params.tilt_gain.value(), self.params.tilt_pivot.value())
        } else {
            (0.0, 500.0)
        };
        // Half the tilt goes down below the pivot and half up above it, so the pivot stays put.
        self.coeffs[0] = Coeffs::low_shelf(fs, pivot, -tilt / 2.0);
        self.coeffs[1] = Coeffs::high_shelf(fs, pivot, tilt / 2.0);

        let (freq, boost, cut) = if self.params.passive_on.value() {
            (
                self.params.passive_freq.value(),
                self.params.passive_boost.value(),
                self.params.passive_cut.value(),
            )
        } else {
            (80.0, 0.0, 0.0)
        };
        self.coeffs[2] = Coeffs::low_shelf(fs, freq, boost);
        self.coeffs[3] = Coeffs::bell(fs, freq, PASSIVE_CUT_Q, -cut);
    }
}

impl Plugin for TiltEq {
    const NAME: &'static str = "Open Tilt EQ";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(1),
            ..AudioIOLayout::const_default()
        },
    ];

    // No editor yet: the controls are reachable from the host's generic view.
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
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.sample_rate = buffer_config.sample_rate;
        self.update_coefficients();
        true
    }

    fn reset(&mut self) {
        self.channels = [Channel::default(); 2];
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let mut since_update = CONTROL_BLOCK;
        for mut samples in buffer.iter_samples() {
            if since_update >= CONTROL_BLOCK {
                self.update_coefficients();
                since_update = 0;
            }
            since_update += 1;

            let [c_tilt_low, c_tilt_high, c_boost, c_cut] = self.coeffs;
            for ch in 0..samples.len().min(2) {
                if let Some(s) = samples.get_mut(ch) {
                    let ch_state = &mut self.channels[ch];
                    let mut x = *s;
                    x = ch_state.tilt_low.process(&c_tilt_low, x);
                    x = ch_state.tilt_high.process(&c_tilt_high, x);
                    x = ch_state.boost.process(&c_boost, x);
                    x = ch_state.cut.process(&c_cut, x);
                    *s = if x.is_finite() { x } else { 0.0 };
                }
            }
        }

        ProcessStatus::Normal
    }
}

impl ClapPlugin for TiltEq {
    const CLAP_ID: &'static str = "com.hamelatoire.tilt-eq";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("A tilt EQ and a passive-style boost and cut EQ");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Equalizer,
        ClapFeature::Filter,
        ClapFeature::Mono,
        ClapFeature::Stereo,
    ];
}

impl Vst3Plugin for TiltEq {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoirTiltEq";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Eq];
}

nice_export_clap!(TiltEq);
nice_export_vst3!(TiltEq);

#[cfg(test)]
mod tests {
    use super::*;

    /// Sets a parameter the way a host does.
    fn set_plain<P: Param>(param: &P, value: P::Plain) {
        // SAFETY: the parameter outlives the call, and nothing else reads it meanwhile.
        unsafe { param.as_ptr()._internal_set_normalized_value(param.preview_normalized(value)) };
    }

    #[test]
    fn everything_off_is_a_bit_exact_bypass() {
        let mut eq = TiltEq::default();
        eq.activate_for_tests(48_000.0);
        for i in 0..2000 {
            let input = (i as f32 * 0.1).sin() * 0.5;
            assert_eq!(eq.process_sample_for_tests(0, input), input);
        }
    }

    #[test]
    fn tilt_turns_around_its_pivot() {
        let mut eq = TiltEq::default();
        set_plain(&eq.params.tilt_on, true);
        set_plain(&eq.params.tilt_gain, 6.0);
        set_plain(&eq.params.tilt_pivot, 1000.0);
        eq.activate_for_tests(48_000.0);
        // Positive tilt: lows down by 3 dB, highs up by 3 dB, with 1 kHz as the turning point.
        let low = eq.response_db(100.0);
        let high = eq.response_db(10_000.0);
        assert!(low < -2.5 && low > -4.5, "low tilt {low} dB");
        assert!(high > 2.5 && high < 4.5, "high tilt {high} dB");
    }

    #[test]
    fn passive_boost_and_cut_share_one_frequency() {
        let mut eq = TiltEq::default();
        set_plain(&eq.params.passive_on, true);
        set_plain(&eq.params.passive_freq, 80.0);
        set_plain(&eq.params.passive_boost, 6.0);
        set_plain(&eq.params.passive_cut, 6.0);
        eq.activate_for_tests(48_000.0);
        // The cut at 80 Hz takes back the boost there, but the shelf still lifts the deep lows.
        let at_band = eq.response_db(80.0);
        let deep = eq.response_db(30.0);
        assert!(deep > at_band + 1.0, "deep {deep} dB, band {at_band} dB");
    }

    #[test]
    fn output_stays_finite_at_the_extremes() {
        let mut eq = TiltEq::default();
        set_plain(&eq.params.tilt_on, true);
        set_plain(&eq.params.tilt_gain, -6.0);
        set_plain(&eq.params.tilt_pivot, 100.0);
        set_plain(&eq.params.passive_on, true);
        set_plain(&eq.params.passive_freq, 20.0);
        set_plain(&eq.params.passive_boost, 12.0);
        set_plain(&eq.params.passive_cut, 12.0);
        eq.activate_for_tests(44_100.0);
        for i in 0..5000 {
            let y = eq.process_sample_for_tests(i % 2, if i % 97 == 0 { 1.0 } else { -1.0 });
            assert!(y.is_finite());
        }
    }

    impl TiltEq {
        /// Sets up the sections as `activate` does, without a host.
        fn activate_for_tests(&mut self, sample_rate: f32) {
            self.sample_rate = sample_rate;
            self.update_coefficients();
        }

        /// Runs one sample through channel `ch` and returns it.
        fn process_sample_for_tests(&mut self, ch: usize, x: f32) -> f32 {
            let [c_tilt_low, c_tilt_high, c_boost, c_cut] = self.coeffs;
            let st = &mut self.channels[ch];
            let mut y = st.tilt_low.process(&c_tilt_low, x);
            y = st.tilt_high.process(&c_tilt_high, y);
            y = st.boost.process(&c_boost, y);
            st.cut.process(&c_cut, y)
        }

        /// The steady response in dB at `freq`, from the current coefficients.
        fn response_db(&self, freq: f32) -> f32 {
            let w = 2.0 * std::f32::consts::PI * freq / self.sample_rate;
            let mut mag = 1.0f32;
            for c in self.coeffs {
                let (cw, sw) = (w.cos(), w.sin());
                let (c2w, s2w) = ((2.0 * w).cos(), (2.0 * w).sin());
                let num_re = c.b0 + c.b1 * cw + c.b2 * c2w;
                let num_im = -(c.b1 * sw + c.b2 * s2w);
                let den_re = 1.0 + c.a1 * cw + c.a2 * c2w;
                let den_im = -(c.a1 * sw + c.a2 * s2w);
                mag *= ((num_re * num_re + num_im * num_im) / (den_re * den_re + den_im * den_im)).sqrt();
            }
            20.0 * mag.log10()
        }
    }

    /// clap-validator's `param-conversions`, over more values.
    #[test]
    fn every_parameter_text_round_trips() {
        let params = TiltEqParams::default();
        for (id, ptr, _) in params.param_map() {
            for i in 0..=1000 {
                // SAFETY: the pointers point into `params`, which outlives this loop.
                let text = unsafe { ptr.normalized_value_to_string(i as f32 / 1000.0, true) };
                let back = unsafe { ptr.string_to_normalized_value(&text) }
                    .unwrap_or_else(|| panic!("{id} doesn't parse its own text {text:?}"));
                let again = unsafe { ptr.normalized_value_to_string(back, true) };
                assert_eq!(again, text, "{id} at {i}/1000");
            }
        }
    }
}
