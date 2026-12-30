//! A phase and polarity alignment plugin (VST3 and CLAP). It holds channel B back behind channel
//! A by a set delay, can flip B's polarity, and can turn the phase of its lows (ADR 0002). With Auto
//! on, it finds the delay and the polarity itself, and can hold back either channel (ADR 0001).

use nice_plug::params::persist::PersistentField;
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

pub mod alignment;
mod editor;
mod view;
use alignment::{turn_gain, AllPass, Delay, Search};
use view::{Shared, Watch};

/// The most a channel can be held back, in ms. The plugin reports this as its latency, and the
/// latency never changes (`docs/design.md`, "Latency").
pub const MAX_DELAY_MS: f32 = 10.0;

/// How long a change of delay, polarity or phase fades, in ms.
const FADE_MS: f32 = 10.0;

/// What Auto found.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Found {
    /// How far to hold B back behind A, in ms. Negative holds A back instead.
    pub delay_ms: f32,
    pub invert: bool,
}

/// What Auto last found, or nothing yet. It's saved with the session, and the audio thread writes
/// it, so it's one atomic: the delay's bits, then the polarity, then whether there is one.
#[derive(Default)]
pub struct FoundCell(AtomicU64);

impl FoundCell {
    pub fn get(&self) -> Option<Found> {
        let bits = self.0.load(Ordering::Relaxed);
        (bits & 1 == 1).then(|| Found { delay_ms: f32::from_bits((bits >> 32) as u32), invert: bits & 2 == 2 })
    }

    pub fn put(&self, found: Option<Found>) {
        let bits = found.map_or(0, |f| u64::from(f.delay_ms.to_bits()) << 32 | u64::from(f.invert) << 1 | 1);
        self.0.store(bits, Ordering::Relaxed);
    }
}

impl<'a> PersistentField<'a, Option<(f32, bool)>> for FoundCell {
    fn set(&self, saved: Option<(f32, bool)>) {
        self.put(saved.map(|(delay_ms, invert)| Found { delay_ms, invert }));
    }

    fn map<F, R>(&self, f: F) -> R
    where
        F: Fn(&Option<(f32, bool)>) -> R,
    {
        f(&self.get().map(|found| (found.delay_ms, found.invert)))
    }
}

#[derive(Params)]
pub struct PhaseParams {
    /// How far channel B is held back behind channel A, in ms.
    #[id = "delay"]
    pub delay: FloatParam,
    /// Flips channel B's polarity.
    #[id = "invert"]
    pub invert: BoolParam,
    /// How far B's phase is turned at `phase_frequency`, in degrees: ahead of A when it's positive,
    /// behind it when it's negative. 0 changes nothing.
    #[id = "phase"]
    pub phase: FloatParam,
    /// Where the phase is turned by exactly that much, in Hz. It turns further below, and less above.
    #[id = "phase_frequency"]
    pub phase_frequency: FloatParam,
    /// Finds the delay and the polarity, and uses them instead of `delay` and `invert`.
    #[id = "auto"]
    pub auto: BoolParam,
    /// What Auto found, so a session opens with it and doesn't search again.
    #[persist = "found"]
    pub found: FoundCell,
}

impl Default for PhaseParams {
    fn default() -> Self {
        Self {
            delay: FloatParam::new("Delay", 0.0, FloatRange::Linear { min: 0.0, max: MAX_DELAY_MS })
                .with_unit(" ms")
                .with_value_to_string(formatters::v2s_f32_rounded(2)),
            invert: BoolParam::new("Invert B", false),
            // Whole degrees, so a hand on the control finds 0 again.
            phase: FloatParam::new("Phase", 0.0, FloatRange::Linear { min: -180.0, max: 180.0 })
                .with_step_size(1.0)
                .with_unit("°")
                .with_value_to_string(formatters::v2s_f32_rounded(0)),
            phase_frequency: FloatParam::new(
                "Phase Frequency",
                100.0,
                FloatRange::Skewed { min: 20.0, max: 1_000.0, factor: FloatRange::skew_factor(-2.0) },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),
            auto: BoolParam::new("Auto", false),
            found: FoundCell::default(),
        }
    }
}

/// How the two channels are lined up: how late each comes out, in samples, B's polarity, and the
/// gain of each one's all-pass filter, which is 0 for no turn.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Setting {
    delay_a: usize,
    delay_b: usize,
    invert: bool,
    turn_a: f64,
    turn_b: f64,
}

impl Setting {
    /// B held back `held_back` samples behind A, or A behind B when it's negative. The channel held
    /// back is always `max` late, the plugin's latency, and the other one less.
    fn new(held_back: isize, invert: bool, max: usize) -> Self {
        let less = max - held_back.unsigned_abs().min(max);
        let (delay_a, delay_b) = if held_back >= 0 { (less, max) } else { (max, less) };
        Self { delay_a, delay_b, invert, turn_a: 0.0, turn_b: 0.0 }
    }

    /// The same, with B's phase turned by `degrees` at `frequency_hz`. A filter can only turn the lows
    /// ahead, so B falls behind by turning A ahead instead (ADR 0002).
    fn turned(self, degrees: f32, frequency_hz: f32, sample_rate: f32) -> Self {
        let gain = turn_gain(degrees.abs(), frequency_hz, sample_rate);
        let (turn_a, turn_b) = if degrees >= 0.0 { (0.0, gain) } else { (gain, 0.0) };
        Self { turn_a, turn_b, ..self }
    }
}

/// A setting being played, with the memory of its filters.
#[derive(Debug, Clone, Copy, Default)]
struct Voice {
    setting: Setting,
    filter_a: AllPass,
    filter_b: AllPass,
}

impl Voice {
    /// The next sample of both channels.
    #[inline]
    fn play(&mut self, delay_a: &Delay, delay_b: &Delay) -> [f32; 2] {
        let s = self.setting;
        let a = self.filter_a.process(delay_a.read(s.delay_a), s.turn_a);
        let b = self.filter_b.process(delay_b.read(s.delay_b), s.turn_b);
        [a, if s.invert { -b } else { b }]
    }
}

pub struct PhaseAlignment {
    params: Arc<PhaseParams>,
    editor_state: Arc<EguiEditorState>,
    shared: Arc<Shared>,
    /// What the window is told.
    watch: Watch,
    sample_rate: f32,
    /// Both delay lines are sized to `max_delay` when the plugin activates, so the audio thread
    /// never allocates.
    max_delay: usize,
    delay_a: Delay,
    delay_b: Delay,
    /// The setting heard, and the one it's fading to, with how far that fade is, from 0 to 1.
    /// `None` until the first sample, which starts at its setting.
    heard: Option<Voice>,
    next: Voice,
    fade: f32,
    search: Search,
    /// Whether Auto was on in the last block, and what it had found then.
    auto: bool,
    found: Option<Found>,
}

impl Default for PhaseAlignment {
    fn default() -> Self {
        Self {
            params: Arc::new(PhaseParams::default()),
            editor_state: editor::default_state(),
            shared: Arc::new(Shared::default()),
            watch: Watch::new(48_000.0),
            sample_rate: 48_000.0,
            max_delay: 0,
            delay_a: Delay::new(0),
            delay_b: Delay::new(0),
            heard: None,
            next: Voice::default(),
            fade: 0.0,
            search: Search::new(0, 48_000.0),
            auto: false,
            found: None,
        }
    }
}

/// Converts a delay in ms to whole samples, clamped to the most the plugin can hold back.
pub fn delay_samples(ms: f32, sample_rate: f32, max_delay: usize) -> usize {
    ((ms * sample_rate / 1000.0).round().max(0.0) as usize).min(max_delay)
}

/// A value the audio can use: NaN and infinities become silence.
#[inline]
fn finite(x: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

impl PhaseAlignment {
    /// The setting to use now. The phase is always the control's, whether Auto is on or not.
    fn target(&self) -> Setting {
        self.lined_up().turned(self.params.phase.value(), self.params.phase_frequency.value(), self.sample_rate)
    }

    /// The delay and polarity to use now: what Auto found, or the controls. Until it finds something,
    /// Auto leaves the channels as they came.
    fn lined_up(&self) -> Setting {
        if !self.auto {
            let held_back = delay_samples(self.params.delay.value(), self.sample_rate, self.max_delay);
            return Setting::new(held_back as isize, self.params.invert.value(), self.max_delay);
        }
        let Some(found) = self.found else { return Setting::new(0, false, self.max_delay) };
        // A cast from a float saturates, and NaN is 0, so nothing in a saved session can break this.
        Setting::new((found.delay_ms * self.sample_rate / 1000.0).round() as isize, found.invert, self.max_delay)
    }

    /// Follows the Auto switch. Turning it on forgets the last result and searches again, unless a
    /// session or a preset has just brought both the switch and a result.
    fn follow_auto(&mut self) {
        let auto = self.params.auto.value();
        let saved = self.params.found.get();
        if auto && !self.auto {
            if saved.is_some() && saved == self.found {
                self.params.found.put(None);
            }
            self.search.restart();
        }
        self.auto = auto;
        let found = self.params.found.get();
        if found != self.found {
            // How well it matched isn't saved, so what a session brings has none.
            self.shared.set_match(None);
        }
        self.found = found;
    }
}

const fn stereo() -> AudioIOLayout {
    AudioIOLayout {
        main_input_channels: NonZeroU32::new(2),
        main_output_channels: NonZeroU32::new(2),
        aux_input_ports: &[],
        aux_output_ports: &[],
        names: PortNames { layout: None, main_input: None, main_output: None, aux_inputs: &[], aux_outputs: &[] },
    }
}

impl Plugin for PhaseAlignment {
    const NAME: &'static str = "Phase Alignment";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[stereo()];

    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type Editor = editor::Editor;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        editor::create(self.editor_state.clone(), self.params.clone(), self.shared.clone())
    }

    fn activate(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.sample_rate = buffer_config.sample_rate;
        self.max_delay = delay_samples(MAX_DELAY_MS, self.sample_rate, usize::MAX);
        self.delay_a = Delay::new(self.max_delay);
        self.delay_b = Delay::new(self.max_delay);
        self.search = Search::new(self.max_delay, self.sample_rate);
        self.watch = Watch::new(self.sample_rate);
        self.heard = None;
        self.fade = 0.0;
        // The saved session is loaded by now, so an Auto that's on keeps what it found.
        self.auto = self.params.auto.value();
        self.found = self.params.found.get();
        // Reported once, here, and never again: a footswitch-style change would need a
        // restart in CLAP hosts (docs/design.md, "Latency").
        context.set_latency_samples(self.max_delay as u32);
        true
    }

    fn reset(&mut self) {
        self.delay_a.clear();
        self.delay_b.clear();
        self.search.restart();
        self.heard = None;
        self.fade = 0.0;
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, _context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        self.follow_auto();
        let mut target = self.target();
        let step = 1000.0 / (FADE_MS * self.sample_rate);

        for mut frame in buffer.iter_samples() {
            let a = finite(frame.get_mut(0).map_or(0.0, |s| *s));
            let b = finite(frame.get_mut(1).map_or(0.0, |s| *s));
            self.delay_a.push(a);
            self.delay_b.push(b);

            if self.auto && self.found.is_none() {
                if let Some(found) = self.search.process(a, b) {
                    // `b` arriving late means `a` has to wait for it.
                    let delay_ms = -(found.lag as f32) * 1000.0 / self.sample_rate;
                    self.found = Some(Found { delay_ms, invert: found.correlation < 0.0 });
                    self.params.found.put(self.found);
                    self.shared.set_match(Some(found.correlation));
                    target = self.target();
                }
            }

            let heard = self.heard.get_or_insert(Voice { setting: target, ..Voice::default() });
            if self.fade == 0.0 && heard.setting != target {
                // The filters carry on from where they are, so they have no silence to settle from.
                self.next = Voice { setting: target, ..*heard };
                self.fade = step;
            }
            let mut out = heard.play(&self.delay_a, &self.delay_b);
            if self.fade > 0.0 {
                for (out, next) in out.iter_mut().zip(self.next.play(&self.delay_a, &self.delay_b)) {
                    *out += (next - *out) * self.fade;
                }
                self.fade += step;
                if self.fade >= 1.0 {
                    *heard = self.next;
                    self.fade = 0.0;
                }
            }
            // The channels as they came, as late as the latency, so both pictures are of the same moment.
            self.watch.hear(&self.shared, [self.delay_a.read(self.max_delay), self.delay_b.read(self.max_delay)], out);
            for (i, value) in out.into_iter().enumerate() {
                if let Some(s) = frame.get_mut(i) {
                    *s = value;
                }
            }
        }
        let in_use = self.heard.map_or(target, |heard| if self.fade > 0.0 { self.next.setting } else { heard.setting });
        let held_back = in_use.delay_b as f32 - in_use.delay_a as f32;
        self.watch.tell(&self.shared, held_back * 1000.0 / self.sample_rate, in_use.invert, &self.search);
        ProcessStatus::Normal
    }
}

impl ClapPlugin for PhaseAlignment {
    const CLAP_ID: &'static str = "com.hamelatoire.phase-alignment";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("A phase and polarity alignment plugin for two mics or a DI and an amp");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::AudioEffect, ClapFeature::Utility, ClapFeature::Stereo];
}

impl Vst3Plugin for PhaseAlignment {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoirePhAl_";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Tools];
}

nice_export_clap!(PhaseAlignment);
nice_export_vst3!(PhaseAlignment);

#[cfg(test)]
conformance::conforms!(PhaseAlignment);

#[cfg(test)]
mod tests;
