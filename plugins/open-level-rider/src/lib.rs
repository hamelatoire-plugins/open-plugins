use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::sync::Arc;

mod editor;
pub mod rider;

use rider::{Reading, Reference, Rider, Settings, State, MAX_CHANNELS, READINGS_PER_SECOND};

/// How much of the ride the window shows, in readings: 15 seconds.
pub const SHOWN_READINGS: usize = 15 * READINGS_PER_SECOND;
/// How much is kept: more than is shown, so the audio thread doesn't write over what's drawn.
const KEPT_READINGS: usize = SHOWN_READINGS + READINGS_PER_SECOND;

/// What the track is held at. The saved ids are permanent (ADR 0002).
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReferenceParam {
    #[id = "level"]
    #[name = "Set level"]
    Level,
    #[id = "mix"]
    #[name = "Above the mix"]
    Mix,
}

#[derive(Params)]
pub struct RiderParams {
    #[id = "reference"]
    pub reference: EnumParam<ReferenceParam>,
    /// The loudness to hold the track at, in LUFS.
    #[id = "target"]
    pub target: FloatParam,
    /// How far above the mix in the sidechain to hold it, in LU.
    #[id = "distance"]
    pub distance: FloatParam,
    /// How far the gain goes, up and down.
    #[id = "range"]
    pub range: FloatParam,
    /// How fast it turns up. It turns down twice as fast.
    #[id = "speed"]
    pub speed: FloatParam,
    /// A track quieter than this is silent, and the gain holds.
    #[id = "hold_below"]
    pub hold_below: FloatParam,
}

/// A knob in steps of a tenth. Nothing here needs a smoother: only the gain is heard, and that
/// glides whatever the knobs do.
fn knob(name: &str, default: f32, min: f32, max: f32, unit: &'static str) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min, max })
        .with_step_size(0.1)
        .with_unit(unit)
        .with_value_to_string(formatters::v2s_f32_rounded(1))
}

impl Default for RiderParams {
    fn default() -> Self {
        let defaults = Settings::default();
        Self {
            reference: EnumParam::new("Hold at", ReferenceParam::Level),
            target: knob("Target", defaults.target_lufs, -40.0, -6.0, " LUFS"),
            distance: knob("Distance", defaults.distance_lu, -20.0, 20.0, " LU"),
            range: knob("Range", defaults.range_db, 0.0, 18.0, " dB"),
            speed: FloatParam::new(
                "Speed",
                defaults.speed_db_s,
                FloatRange::Skewed { min: 1.0, max: 40.0, factor: FloatRange::skew_factor(-1.0) },
            )
            .with_step_size(0.1)
            .with_unit(" dB/s")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),
            hold_below: knob("Hold below", defaults.hold_below_lufs, -70.0, -20.0, " LUFS"),
        }
    }
}

impl RiderParams {
    pub fn settings(&self) -> Settings {
        Settings {
            reference: match self.reference.value() {
                ReferenceParam::Level => Reference::Level,
                ReferenceParam::Mix => Reference::Mix,
            },
            target_lufs: self.target.value(),
            distance_lu: self.distance.value(),
            range_db: self.range.value(),
            speed_db_s: self.speed.value(),
            hold_below_lufs: self.hold_below.value(),
        }
    }
}

/// One reading of the ride, for the window.
struct Slot {
    track_lufs: AtomicF32,
    /// NaN while there's no mix to be above.
    target_lufs: AtomicF32,
    gain_db: AtomicF32,
    state: AtomicU8,
}

/// The ride so far, as a ring the audio thread writes and the window reads. Neither waits.
pub struct History {
    slots: Box<[Slot]>,
    written: AtomicUsize,
}

impl Default for History {
    fn default() -> Self {
        let slot = || Slot {
            track_lufs: AtomicF32::new(f32::NEG_INFINITY),
            target_lufs: AtomicF32::new(f32::NAN),
            gain_db: AtomicF32::new(0.0),
            state: AtomicU8::new(State::default() as u8),
        };
        Self { slots: (0..KEPT_READINGS).map(|_| slot()).collect(), written: AtomicUsize::new(0) }
    }
}

impl History {
    fn push(&self, reading: Reading) {
        let written = self.written.load(Ordering::Relaxed);
        let slot = &self.slots[written % KEPT_READINGS];
        slot.track_lufs.store(reading.track_lufs, Ordering::Relaxed);
        slot.target_lufs.store(reading.target_lufs.unwrap_or(f32::NAN), Ordering::Relaxed);
        slot.gain_db.store(reading.gain_db, Ordering::Relaxed);
        slot.state.store(reading.state as u8, Ordering::Relaxed);
        self.written.store(written.wrapping_add(1), Ordering::Release);
    }

    /// The last [`SHOWN_READINGS`], oldest first, each with how many came after it.
    fn shown(&self) -> impl Iterator<Item = (usize, Reading)> + '_ {
        let written = self.written.load(Ordering::Acquire);
        (0..SHOWN_READINGS.min(written)).rev().map(move |back| {
            let slot = &self.slots[(written - 1 - back) % KEPT_READINGS];
            let target = slot.target_lufs.load(Ordering::Relaxed);
            let state = slot.state.load(Ordering::Relaxed);
            let reading = Reading {
                track_lufs: slot.track_lufs.load(Ordering::Relaxed),
                target_lufs: (!target.is_nan()).then_some(target),
                gain_db: slot.gain_db.load(Ordering::Relaxed),
                state: [State::Riding, State::Silent, State::Unsteady, State::NoMix]
                    .into_iter()
                    .find(|s| *s as u8 == state)
                    .unwrap_or_default(),
            };
            (back, reading)
        })
    }
}

pub struct OpenLevelRider {
    params: Arc<RiderParams>,
    editor_state: Arc<EguiEditorState>,
    history: Arc<History>,
    /// Created in `activate()`, once the sample rate is known.
    rider: Option<Rider>,
}

impl Default for OpenLevelRider {
    fn default() -> Self {
        Self { params: Arc::default(), editor_state: editor::default_state(), history: Arc::default(), rider: None }
    }
}

/// The main input and output, with the mix on a sidechain input.
const fn layout(channels: u32, sidechain: &'static [NonZeroU32]) -> AudioIOLayout {
    AudioIOLayout {
        main_input_channels: NonZeroU32::new(channels),
        main_output_channels: NonZeroU32::new(channels),
        aux_input_ports: sidechain,
        names: PortNames { layout: None, main_input: Some("Input"), main_output: Some("Output"), aux_inputs: &["Mix"], aux_outputs: &[] },
        ..AudioIOLayout::const_default()
    }
}

/// Non-finite input is silence.
fn finite(x: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

impl Plugin for OpenLevelRider {
    const NAME: &'static str = "Open Level Rider";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    // The last is for a mono track beside a stereo mix.
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] =
        &[layout(2, &[new_nonzero_u32(2)]), layout(1, &[new_nonzero_u32(1)]), layout(1, &[new_nonzero_u32(2)])];

    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type Editor = editor::Editor;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        editor::create(self.editor_state.clone(), self.params.clone(), self.history.clone())
    }

    fn activate(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        // Only a gain is applied, and nothing looks ahead (ADR 0001).
        context.set_latency_samples(0);
        self.rider = Some(Rider::new(buffer_config.sample_rate));
        true
    }

    fn reset(&mut self) {
        if let Some(rider) = self.rider.as_mut() {
            rider.reset();
        }
    }

    fn process(&mut self, buffer: &mut Buffer, aux: &mut AuxiliaryBuffers, _context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        let Some(rider) = self.rider.as_mut() else {
            return ProcessStatus::Normal;
        };
        let settings = self.params.settings();
        let sidechain = aux.inputs.first().map(|b| b.as_slice_immutable()).unwrap_or_default();
        let mix_channels = sidechain.len().min(MAX_CHANNELS);

        let mut track = [0.0; MAX_CHANNELS];
        let mut mix = [0.0; MAX_CHANNELS];
        for (i, mut samples) in buffer.iter_samples().enumerate() {
            let channels = samples.len().min(MAX_CHANNELS);
            for (x, sample) in track.iter_mut().zip(samples.iter_mut()) {
                *x = finite(*sample);
            }
            for (x, channel) in mix.iter_mut().zip(sidechain) {
                *x = finite(channel.get(i).copied().unwrap_or_default());
            }
            let (gain, reading) = rider.process(&settings, &track[..channels], &mix[..mix_channels]);
            for (sample, x) in samples.iter_mut().zip(track) {
                *sample = x * gain;
            }
            if let Some(reading) = reading {
                self.history.push(reading);
            }
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for OpenLevelRider {
    const CLAP_ID: &'static str = "com.hamelatoire.level-rider";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Turns a voice, a bass or a solo up and down as a hand on the fader would");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::AudioEffect, ClapFeature::Mixing, ClapFeature::Mono, ClapFeature::Stereo];
}

impl Vst3Plugin for OpenLevelRider {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireLvRdr";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Dynamics];
}

nice_export_clap!(OpenLevelRider);
nice_export_vst3!(OpenLevelRider);

#[cfg(test)]
conformance::conforms!(OpenLevelRider);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_engine_defaults() {
        assert_eq!(RiderParams::default().settings(), Settings::default());
    }

    #[test]
    fn saved_identities_are_the_ones_the_adr_lists() {
        // ADR 0002.
        let ids: Vec<String> = RiderParams::default().param_map().into_iter().map(|(id, _, _)| id).collect();
        assert_eq!(ids, ["reference", "target", "distance", "range", "speed", "hold_below"]);
        assert_eq!(ReferenceParam::ids(), Some(&["level", "mix"][..]));
        assert_eq!(OpenLevelRider::CLAP_ID, "com.hamelatoire.level-rider");
        assert_eq!(&OpenLevelRider::VST3_CLASS_ID, b"HamelatoireLvRdr");
        assert_eq!(OpenLevelRider::NAME, "Open Level Rider");
    }

    #[test]
    fn with_no_range_the_track_passes_bit_for_bit() {
        let settings = Settings { range_db: 0.0, ..Settings::default() };
        let mut rider = Rider::new(48_000.0);
        for i in 0..96_000 {
            let x = (i as f32 * 0.03).sin() * if i < 48_000 { 0.9 } else { 0.02 };
            let (gain, _) = rider.process(&settings, &[x, -x], &[]);
            assert_eq!(x * gain, x);
        }
    }

    #[test]
    fn the_history_keeps_the_last_readings_in_order() {
        let history = History::default();
        let reading = |i: usize| Reading { track_lufs: i as f32, target_lufs: None, gain_db: 0.0, state: State::Unsteady };
        history.push(reading(0));
        assert_eq!(history.shown().collect::<Vec<_>>(), [(0, reading(0))]);
        let last = 2 * KEPT_READINGS + 7;
        (1..=last).for_each(|i| history.push(reading(i)));
        let shown: Vec<_> = history.shown().collect();
        assert_eq!(shown.len(), SHOWN_READINGS);
        assert_eq!(shown[SHOWN_READINGS - 1], (0, reading(last)));
        assert_eq!(shown[0], (SHOWN_READINGS - 1, reading(last + 1 - SHOWN_READINGS)));
    }
}
