//! A metronome that follows the host. `clock` says where the clicks fall, `click` makes their
//! sound, and this file mixes them with the input.

use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

pub mod click;
pub mod clock;
mod editor;

use click::{Clicks, Sound, Stress};
use clock::{Clock, ClockSettings, HostTime, Meter, Source, MAX_BEATS, MAX_TEMPO, MIN_TEMPO};

/// How long the input takes to fade in or out when the output changes, in seconds.
const OUTPUT_FADE_SECONDS: f32 = 0.010;

/// Which clock the clicks follow (ADR 0002).
#[derive(Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Follow {
    #[id = "host"]
    #[name = "Host"]
    Host,
    #[id = "host-then-own"]
    #[name = "Host, then own"]
    HostThenOwn,
    #[id = "own"]
    #[name = "Own"]
    Own,
}

/// Clicks in each beat.
#[derive(Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subdivision {
    #[id = "1"]
    #[name = "1"]
    One,
    #[id = "2"]
    #[name = "2"]
    Two,
    #[id = "3"]
    #[name = "3"]
    Three,
    #[id = "4"]
    #[name = "4"]
    Four,
}

impl Subdivision {
    fn per_beat(self) -> u32 {
        match self {
            Subdivision::One => 1,
            Subdivision::Two => 2,
            Subdivision::Three => 3,
            Subdivision::Four => 4,
        }
    }
}

/// What one beat of the bar plays.
#[derive(Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Beat {
    #[id = "accent"]
    #[name = "Accent"]
    Accent,
    #[id = "normal"]
    #[name = "Normal"]
    Normal,
    #[id = "quiet"]
    #[name = "Quiet"]
    Quiet,
    #[id = "off"]
    #[name = "Off"]
    Off,
}

impl Beat {
    fn stress(self) -> Option<Stress> {
        match self {
            Beat::Accent => Some(Stress::Accent),
            Beat::Normal => Some(Stress::Normal),
            Beat::Quiet => Some(Stress::Quiet),
            Beat::Off => None,
        }
    }
}

#[derive(Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundChoice {
    #[id = "click"]
    #[name = "Click"]
    Click,
    #[id = "beep"]
    #[name = "Beep"]
    Beep,
    #[id = "wood"]
    #[name = "Wood"]
    Wood,
    #[id = "noise"]
    #[name = "Noise"]
    Noise,
}

impl SoundChoice {
    fn sound(self) -> Sound {
        match self {
            SoundChoice::Click => Sound::Click,
            SoundChoice::Beep => Sound::Beep,
            SoundChoice::Wood => Sound::Wood,
            SoundChoice::Noise => Sound::Noise,
        }
    }
}

/// What leaves the plugin.
#[derive(Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    #[id = "mix"]
    #[name = "Input and click"]
    Mix,
    #[id = "click"]
    #[name = "Click only"]
    ClickOnly,
}

#[derive(Params)]
pub struct BeatParams {
    #[id = "beat"]
    pub play: EnumParam<Beat>,
}

#[derive(Params)]
pub struct MetronomeParams {
    /// Whether it clicks. Off, the input still passes as `output` says.
    #[id = "on"]
    pub on: BoolParam,
    #[id = "follow"]
    pub follow: EnumParam<Follow>,
    /// The own clock's tempo, and the host's when it gives none.
    #[id = "tempo"]
    pub tempo: FloatParam,
    /// The own clock's beats in a bar.
    #[id = "beats"]
    pub beats: IntParam,
    #[id = "subdivision"]
    pub subdivision: EnumParam<Subdivision>,
    /// The subdivisions' peak, in dB under Level.
    #[id = "sub_level"]
    pub sub_level: FloatParam,
    #[id = "sound"]
    pub sound: EnumParam<SoundChoice>,
    /// An accent's peak, in dB below full scale.
    #[id = "level"]
    pub level: FloatParam,
    /// A balance: the centre is at full level on both sides.
    #[id = "pan"]
    pub pan: FloatParam,
    #[id = "output"]
    pub output: EnumParam<Output>,

    /// What each beat of the bar plays: `beat_1` to `beat_16`.
    #[nested(array, group = "Beats")]
    pub bar: [BeatParams; MAX_BEATS],
}

impl Default for MetronomeParams {
    fn default() -> Self {
        let clock = ClockSettings::default();
        Self {
            on: BoolParam::new("Click", clock.on),
            follow: EnumParam::new("Follow", Follow::Host),
            tempo: FloatParam::new(
                "Own Tempo",
                clock.own_tempo as f32,
                FloatRange::Linear { min: MIN_TEMPO as f32, max: MAX_TEMPO as f32 },
            )
            .with_step_size(0.1)
            .with_unit(" BPM"),
            beats: IntParam::new("Own Beats", clock.own_beats as i32, IntRange::Linear { min: 1, max: MAX_BEATS as i32 }),
            subdivision: EnumParam::new("Clicks per Beat", Subdivision::One),
            sub_level: FloatParam::new("Subdivision Level", -10.0, FloatRange::Linear { min: -30.0, max: 0.0 })
                .with_step_size(0.1)
                .with_unit(" dB")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
            sound: EnumParam::new("Sound", SoundChoice::Click),
            level: FloatParam::new("Level", -12.0, FloatRange::Linear { min: -60.0, max: 0.0 })
                .with_smoother(SmoothingStyle::Linear(20.0))
                .with_step_size(0.1)
                .with_unit(" dB")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
            pan: FloatParam::new("Pan", 0.0, FloatRange::Linear { min: -1.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(20.0))
                .with_step_size(0.01)
                .with_value_to_string(formatters::v2s_f32_panning())
                .with_string_to_value(formatters::s2v_f32_panning()),
            output: EnumParam::new("Output", Output::Mix),
            bar: std::array::from_fn(|i| BeatParams {
                play: EnumParam::new(format!("Beat {}", i + 1), if i == 0 { Beat::Accent } else { Beat::Normal }),
            }),
        }
    }
}

impl MetronomeParams {
    pub fn clock(&self) -> ClockSettings {
        ClockSettings {
            on: self.on.value(),
            source: match self.follow.value() {
                Follow::Host => Source::Host,
                Follow::HostThenOwn => Source::HostThenOwn,
                Follow::Own => Source::Own,
            },
            // A tenth of a BPM exactly, which f32 can't hold: 133.7 would drift by a sample in minutes.
            own_tempo: (self.tempo.value() as f64 * 10.0).round() / 10.0,
            own_beats: self.beats.value().max(1) as u32,
            per_beat: self.subdivision.value().per_beat(),
        }
    }

    /// The stress and level in dB under Level of a click, or `None` where the bar has a rest. Beats past
    /// the 16th are normal ones.
    fn click(&self, beat: u32, part: u32) -> Option<(Stress, f32)> {
        if part > 0 {
            return Some((Stress::Normal, self.sub_level.value()));
        }
        let play = self.bar.get(beat as usize).map_or(Beat::Normal, |b| b.play.value());
        play.stress().map(|stress| (stress, stress.db()))
    }
}

/// What the window shows of the audio thread's state.
pub struct Shared {
    /// The beat that last clicked, or `NO_BEAT`.
    beat: AtomicU32,
    beats: AtomicU32,
    /// The note that is one beat.
    unit: AtomicU32,
    /// In quarter notes per minute.
    tempo: AtomicF32,
}

const NO_BEAT: u32 = u32::MAX;

impl Default for Shared {
    fn default() -> Self {
        let own = Meter::own(&ClockSettings::default());
        Self {
            beat: AtomicU32::new(NO_BEAT),
            beats: AtomicU32::new(own.beats),
            unit: AtomicU32::new(own.unit),
            tempo: AtomicF32::new(own.tempo as f32),
        }
    }
}

pub struct Metronome {
    params: Arc<MetronomeParams>,
    shared: Arc<Shared>,
    editor_state: Arc<EguiEditorState>,
    /// Both are remade in `activate`, once the sample rate is known.
    clock: Clock,
    clicks: Clicks,
    /// The input's gain, 0 to 1, on its way to what the output parameter asks for.
    input_gain: f32,
    input_step: f32,
}

impl Default for Metronome {
    fn default() -> Self {
        Self {
            params: Arc::new(MetronomeParams::default()),
            shared: Arc::new(Shared::default()),
            editor_state: editor::default_state(),
            clock: Clock::new(48_000.0),
            clicks: Clicks::new(48_000.0),
            input_gain: 1.0,
            input_step: 1.0,
        }
    }
}

impl Metronome {
    fn input_target(&self) -> f32 {
        match self.params.output.value() {
            Output::Mix => 1.0,
            Output::ClickOnly => 0.0,
        }
    }
}

/// Mixes the clicks into `channels` from sample `from` to `to`.
fn render(channels: &mut [&mut [f32]], from: usize, to: usize, params: &MetronomeParams, clicks: &mut Clicks, input: (&mut f32, f32, f32)) {
    let (input_gain, input_target, input_step) = input;
    let stereo = channels.len() > 1;
    for i in from..to {
        *input_gain += (input_target - *input_gain).clamp(-input_step, input_step);
        let click = clicks.next_sample() * util::db_to_gain(params.level.smoothed.next());
        let pan = params.pan.smoothed.next();
        for (side, channel) in channels.iter_mut().enumerate() {
            let Some(sample) = channel.get_mut(i) else { continue };
            // Panning turns the other side down.
            let balance = match side {
                _ if !stereo => 1.0,
                0 => 1.0 - pan.max(0.0),
                _ => 1.0 + pan.min(0.0),
            };
            // Non-finite input is silence.
            let dry = if sample.is_finite() { *sample * *input_gain } else { 0.0 };
            *sample = dry + click * balance;
        }
    }
}

const fn layout(channels: u32) -> AudioIOLayout {
    AudioIOLayout {
        main_input_channels: NonZeroU32::new(channels),
        main_output_channels: NonZeroU32::new(channels),
        ..AudioIOLayout::const_default()
    }
}

impl Plugin for Metronome {
    const NAME: &'static str = "Open Metronome";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[layout(2), layout(1)];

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

    /// No latency, so none is reported.
    fn activate(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.clock = Clock::new(buffer_config.sample_rate as f64);
        self.clicks = Clicks::new(buffer_config.sample_rate);
        self.input_step = 1.0 / (OUTPUT_FADE_SECONDS * buffer_config.sample_rate);
        self.input_gain = self.input_target();
        true
    }

    fn reset(&mut self) {
        self.clock.reset();
        self.clicks.reset();
        self.input_gain = self.input_target();
        self.shared.beat.store(NO_BEAT, Ordering::Relaxed);
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        let transport = context.transport();
        let host = HostTime {
            playing: transport.playing,
            tempo: transport.tempo,
            pos_beats: transport.pos_beats(),
            bar_start: transport.bar_start_pos_beats(),
            signature: transport.time_sig_numerator.zip(transport.time_sig_denominator),
            loop_range: transport.loop_range_beats(),
        };
        let settings = self.params.clock();
        let input_target = self.input_target();
        let Self { params, shared, clock, clicks, input_gain, input_step, .. } = self;
        let samples = buffer.samples();
        let channels = buffer.as_slice();
        let sound = params.sound.value().sound();

        let mut done = 0;
        let meter = clock.run(&host, &settings, samples, |tick| {
            render(channels, done, tick.offset, params, clicks, (&mut *input_gain, input_target, *input_step));
            done = tick.offset;
            if let Some((stress, db)) = params.click(tick.beat, tick.part) {
                clicks.start(sound, stress, util::db_to_gain(db));
            }
            shared.beat.store(tick.beat, Ordering::Relaxed);
        });
        render(channels, done, samples, params, clicks, (input_gain, input_target, *input_step));

        if meter.is_none() {
            shared.beat.store(NO_BEAT, Ordering::Relaxed);
        }
        // While it's silent, the window shows what would play next.
        let shown = meter.unwrap_or_else(|| match settings.source {
            Source::Host => Meter::of_host(&host, &settings),
            Source::HostThenOwn | Source::Own => Meter::own(&settings),
        });
        shared.beats.store(shown.beats, Ordering::Relaxed);
        shared.unit.store(shown.unit, Ordering::Relaxed);
        shared.tempo.store(shown.tempo as f32, Ordering::Relaxed);

        // It clicks with no input at all, so a host mustn't put it to sleep when the input is silent.
        ProcessStatus::KeepAlive
    }
}

impl ClapPlugin for Metronome {
    const CLAP_ID: &'static str = "com.hamelatoire.metronome";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("A metronome that follows the host's tempo, time signature and song position");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::AudioEffect, ClapFeature::Stereo, ClapFeature::Mono, ClapFeature::Utility];
}

impl Vst3Plugin for Metronome {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireMetro";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Tools];
}

nice_export_clap!(Metronome);
nice_export_vst3!(Metronome);

#[cfg(test)]
conformance::conforms!(Metronome);

#[cfg(test)]
mod tests;
