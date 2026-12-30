use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

mod editor;
pub mod feed;
pub mod history;
pub mod hold;
pub mod sweep;
#[cfg(test)]
mod tests;
pub mod view;

use feed::{Block, Clock, Frame, Ring};
use view::Settings;

/// Frames in the ring to the window: half is 0.17 s at 192 kHz, which covers a slow frame.
const RING_FRAMES: usize = 1 << 16;
/// The longest time shown, in milliseconds.
pub const MAX_MS: f32 = 1_000.0;

/// What the audio thread hands to the window.
pub struct Shared {
    pub ring: Ring,
    pub sample_rate: AtomicF32,
    /// Whether the newest beats come from the song, rather than running by themselves.
    pub in_song: AtomicBool,
}

/// What holds the picture still.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hold {
    #[id = "pitch"]
    Pitch,
    #[id = "level"]
    Level,
    #[id = "tempo"]
    Tempo,
}

/// Which signal is watched for a pitch or a crossing.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    #[id = "track"]
    Track,
    #[id = "sidechain"]
    Sidechain,
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slope {
    #[id = "rising"]
    Rising,
    #[id = "falling"]
    Falling,
}

/// How many beats Tempo shows.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Beats {
    #[id = "quarter"]
    #[name = "1/4"]
    Quarter,
    #[id = "half"]
    #[name = "1/2"]
    Half,
    #[id = "one"]
    #[name = "1"]
    One,
    #[id = "two"]
    #[name = "2"]
    Two,
    #[id = "three"]
    #[name = "3"]
    Three,
    #[id = "four"]
    #[name = "4"]
    Four,
    #[id = "eight"]
    #[name = "8"]
    Eight,
}

impl Beats {
    pub fn count(self) -> f64 {
        match self {
            Beats::Quarter => 0.25,
            Beats::Half => 0.5,
            Beats::One => 1.0,
            Beats::Two => 2.0,
            Beats::Three => 3.0,
            Beats::Four => 4.0,
            Beats::Eight => 8.0,
        }
    }
}

/// Which part of a stereo signal is drawn.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    #[id = "mid"]
    Mid,
    #[id = "left"]
    Left,
    #[id = "right"]
    Right,
    #[id = "side"]
    Side,
}

impl Channel {
    /// A mono signal is the same whichever is chosen. Non-finite input is silence.
    fn pick(self, signal: &[&[f32]], i: usize) -> f32 {
        let sample = |channel: usize| signal.get(channel).and_then(|c| c.get(i)).copied().filter(|x| x.is_finite());
        let left = sample(0).unwrap_or(0.0);
        if signal.len() < 2 {
            return left;
        }
        let right = sample(1).unwrap_or(0.0);
        match self {
            Channel::Mid => 0.5 * left + 0.5 * right,
            Channel::Left => left,
            Channel::Right => right,
            Channel::Side => 0.5 * left - 0.5 * right,
        }
    }
}

/// None of these changes the sound.
#[derive(Params)]
pub struct OscilloscopeParams {
    #[id = "hold"]
    pub hold: EnumParam<Hold>,
    #[id = "from"]
    pub from: EnumParam<Source>,
    /// The time shown with Pitch and Level, in ms.
    #[id = "time"]
    pub time: FloatParam,
    /// The beats shown with Tempo.
    #[id = "beats"]
    pub beats: EnumParam<Beats>,
    /// The level that holds the picture, in % of full scale.
    #[id = "level"]
    pub level: FloatParam,
    #[id = "slope"]
    pub slope: EnumParam<Slope>,
    #[id = "channel"]
    pub channel: EnumParam<Channel>,
    /// How far the track is magnified in the picture, in dB.
    #[id = "zoom"]
    pub zoom: FloatParam,
    /// Whether the sidechain is drawn.
    #[id = "sidechain"]
    pub sidechain: BoolParam,
    /// How far the sidechain is magnified in the picture, in dB.
    #[id = "sidechain-zoom"]
    pub sidechain_zoom: FloatParam,
}

impl Default for OscilloscopeParams {
    fn default() -> Self {
        let zoom = |name| FloatParam::new(name, 0.0, FloatRange::Linear { min: 0.0, max: 48.0 }).with_step_size(0.5).with_unit(" dB");
        Self {
            hold: EnumParam::new("Hold", Hold::Pitch),
            from: EnumParam::new("From", Source::Track),
            time: FloatParam::new("Time", 20.0, FloatRange::Skewed { min: 1.0, max: MAX_MS, factor: FloatRange::skew_factor(-2.0) })
                .with_step_size(0.1)
                .with_unit(" ms"),
            beats: EnumParam::new("Beats", Beats::One),
            level: FloatParam::new("Level", 0.0, FloatRange::Linear { min: -100.0, max: 100.0 })
                .with_step_size(1.0)
                .with_unit(" %")
                // Adding 0 turns -0 into 0.
                .with_value_to_string(Arc::new(|level| format!("{:.0}", level.round() + 0.0))),
            slope: EnumParam::new("Slope", Slope::Rising),
            channel: EnumParam::new("Channel", Channel::Mid),
            zoom: zoom("Zoom"),
            sidechain: BoolParam::new("Sidechain", true),
            sidechain_zoom: zoom("Sidechain Zoom"),
        }
    }
}

impl OscilloscopeParams {
    fn settings(&self) -> Settings {
        Settings {
            hold: self.hold.value(),
            from: usize::from(self.from.value() == Source::Sidechain),
            time_ms: self.time.value(),
            beats: self.beats.value().count(),
            level: self.level.value() / 100.0,
            rising: self.slope.value() == Slope::Rising,
        }
    }
}

pub struct Oscilloscope {
    params: Arc<OscilloscopeParams>,
    editor_state: Arc<EguiEditorState>,
    shared: Arc<Shared>,
    clock: Clock,
}

impl Default for Oscilloscope {
    fn default() -> Self {
        Self {
            params: Arc::new(OscilloscopeParams::default()),
            editor_state: editor::default_state(),
            shared: Arc::new(Shared {
                ring: Ring::new(RING_FRAMES),
                sample_rate: AtomicF32::new(48_000.0),
                in_song: AtomicBool::new(false),
            }),
            clock: Clock::default(),
        }
    }
}

const fn layout(channels: u32, sidechain: &'static [NonZeroU32], name: &'static str) -> AudioIOLayout {
    AudioIOLayout {
        main_input_channels: NonZeroU32::new(channels),
        main_output_channels: NonZeroU32::new(channels),
        aux_input_ports: sidechain,
        names: PortNames { layout: Some(name), main_input: None, main_output: None, aux_inputs: &["Sidechain"], aux_outputs: &[] },
        ..AudioIOLayout::const_default()
    }
}

/// Hands a block to the window. Both signals of a frame are from the same sample.
fn feed(shared: &Shared, block: &Block, channel: Channel, track: &[&[f32]], sidechain: &[&[f32]], samples: usize) {
    shared.in_song.store(block.in_song, Ordering::Relaxed);
    for i in 0..samples {
        let signals = [track, sidechain].map(|signal| channel.pick(signal, i));
        shared.ring.push(Frame { signals, beat: block.beat(i) });
    }
}

/// A buffer's channels, without allocating. No layout has more than two.
fn channels<'a>(buffer: &'a Buffer, slices: &'a mut [&'a [f32]; 2]) -> &'a [&'a [f32]] {
    let channels = buffer.as_slice_immutable();
    let count = channels.len().min(2);
    for (slice, channel) in slices.iter_mut().zip(channels) {
        *slice = channel;
    }
    &slices[..count]
}

impl Oscilloscope {
    /// Passes a block through and, while `watched`, hands it to the window.
    fn play(&mut self, buffer: &mut Buffer, aux: &AuxiliaryBuffers, transport: &Transport, watched: bool) {
        // Kept up while nobody watches, so the beats don't start again with the window.
        let block = self.clock.next(transport, buffer.samples());
        if watched {
            let (mut track, mut sidechain) = ([&[][..]; 2], [&[][..]; 2]);
            let track = channels(buffer, &mut track);
            let sidechain = aux.inputs.first().map_or(&[][..], |port| channels(port, &mut sidechain));
            feed(&self.shared, &block, self.params.channel.value(), track, sidechain, buffer.samples());
        }
        // The sound is left alone, but for what isn't a number.
        for sample in buffer.as_slice().iter_mut().flat_map(|channel| channel.iter_mut()) {
            if !sample.is_finite() {
                *sample = 0.0;
            }
        }
    }
}

impl Plugin for Oscilloscope {
    const NAME: &'static str = "Open Oscilloscope";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] =
        &[layout(2, &[new_nonzero_u32(2)], "Stereo"), layout(1, &[new_nonzero_u32(1)], "Mono")];

    type Editor = editor::Editor;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        editor::create(self.editor_state.clone(), self.params.clone(), self.shared.clone())
    }

    fn activate(&mut self, _layout: &AudioIOLayout, config: &BufferConfig, _context: &mut impl ActivateContext<Self>) -> bool {
        self.shared.sample_rate.store(config.sample_rate, Ordering::Relaxed);
        true
    }

    fn process(&mut self, buffer: &mut Buffer, aux: &mut AuxiliaryBuffers, context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        let watched = self.editor_state.is_open();
        self.play(buffer, aux, context.transport(), watched);
        ProcessStatus::Normal
    }
}

impl ClapPlugin for Oscilloscope {
    const CLAP_ID: &'static str = "com.hamelatoire.oscilloscope";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("An oscilloscope held still by the pitch, a level or the song's tempo");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::Analyzer, ClapFeature::Stereo, ClapFeature::Mono];
}

impl Vst3Plugin for Oscilloscope {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireOscil";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Analyzer];
}

nice_export_clap!(Oscilloscope);
nice_export_vst3!(Oscilloscope);

#[cfg(test)]
conformance::conforms!(Oscilloscope);
