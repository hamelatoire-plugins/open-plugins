//! Tap a tempo and send it out as MIDI clock. The audio passes through. The taps are counted in
//! `tap`, the clock's timing is in `clock`, and this is the parameters, where the tempo comes from,
//! and how each plugin format carries a clock message (docs/adr/0001-design.md).

use nice_plug::context::PluginApi;
use nice_plug::midi::sysex::SysExMessage;
use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

pub mod clock;
pub mod tap;

use clock::{Clock, Message, Stretch};

type Midi = NoteEvent<Message>;

/// Where the clock takes its tempo from.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The taps, or the Tempo control.
    #[id = "tap"]
    #[name = "Tap"]
    Tap,
    /// The host's tempo and song position.
    #[id = "host"]
    #[name = "Host"]
    Host,
}

#[derive(Params)]
pub struct TapTempoClockParams {
    /// The tempo until there are taps. Moving it replaces a tapped tempo.
    #[id = "tempo"]
    pub tempo: FloatParam,
    /// Each time it turns on is a tap.
    #[id = "tap"]
    pub tap: BoolParam,
    #[id = "source"]
    pub source: EnumParam<Source>,
    #[id = "bypass"]
    pub bypass: BoolParam,
    /// The tapped tempo, so it's saved with the project.
    #[persist = "tapped"]
    tapped: Tapped,
}

impl Default for TapTempoClockParams {
    fn default() -> Self {
        Self {
            tempo: FloatParam::new("Tempo", 120.0, FloatRange::Linear { min: tap::MIN_BPM as f32, max: tap::MAX_BPM as f32 })
                .with_unit(" BPM")
                .with_step_size(0.1),
            tap: BoolParam::new("Tap", false),
            source: EnumParam::new("Source", Source::Tap),
            bypass: BoolParam::new("Bypass", false).make_bypass(),
            tapped: Tapped::default(),
        }
    }
}

/// The tapped tempo's bits in the low half, and in the high half those of the Tempo control when it
/// was tapped. It counts while the control still has that value, so moving the control replaces it
/// and loading a project, which moves the control too, doesn't. 0 is no tapped tempo.
type Tapped = Arc<AtomicU64>;

impl TapTempoClockParams {
    fn set_tapped(&self, bpm: f64) {
        let control = self.tempo.value().to_bits() as u64;
        self.tapped.store(control << 32 | (bpm as f32).to_bits() as u64, Ordering::Relaxed);
    }

    /// The tempo the taps gave, or else the Tempo control's, in BPM.
    pub fn bpm(&self) -> f64 {
        let (control, tapped) = (self.tempo.value(), self.tapped.load(Ordering::Relaxed));
        let bpm = f32::from_bits(tapped as u32) as f64;
        if (tapped >> 32) as u32 == control.to_bits() && (tap::MIN_BPM..=tap::MAX_BPM).contains(&bpm) {
            bpm
        } else {
            control as f64
        }
    }
}

pub struct TapTempoClock {
    params: Arc<TapTempoClockParams>,
    taps: tap::TapTempo,
    clock: Clock,
    sample_rate: f32,
    /// Samples played since the plugin was activated, to time the taps.
    now: u64,
    /// Whether the Tap control was on.
    tap_was_on: bool,
    last_source: Source,
    /// The clock's own position, in beats since it started, for when the song has none.
    beat: f64,
    /// `reset()` can't send events, so the next block stops the devices.
    stop_on_next_block: bool,
}

impl Default for TapTempoClock {
    fn default() -> Self {
        Self {
            params: Arc::new(TapTempoClockParams::default()),
            taps: tap::TapTempo::default(),
            clock: Clock::default(),
            sample_rate: 48_000.0,
            now: 0,
            tap_was_on: false,
            last_source: Source::Tap,
            beat: 0.0,
            stop_on_next_block: false,
        }
    }
}

/// nice-plug's SysEx messages may be any MIDI bytes. Nothing is read from this type: the plugin
/// follows no clock.
impl SysExMessage for Message {
    type Buffer = [u8; 3];

    fn from_buffer(_: &[u8]) -> Option<Self> {
        None
    }

    fn as_buffer(&self) -> ([u8; 3], usize) {
        self.bytes()
    }
}

/// The event that carries a clock message out of the plugin, or `None` in VST3, which has no
/// message for a clock tick (ADR 0001).
fn clock_event(api: PluginApi, timing: u32, message: Message) -> Option<Midi> {
    match api {
        // Goes to the MIDI port byte for byte.
        PluginApi::Standalone => Some(NoteEvent::MidiSysEx { timing, message }),
        // CLAP's raw MIDI event holds any message, but nice-plug would send the above as a SysEx
        // event. It makes a raw event from a controller, with the first byte 0xb0 | channel, and
        // the clock's first bytes contain 0xb0. `clap_events_hold_the_clocks_own_bytes` checks it.
        PluginApi::Clap => {
            let ([status, low, high], _) = message.bytes();
            Some(NoteEvent::MidiCC { timing, channel: status, cc: low, value: high as f32 / 127.0 })
        }
        PluginApi::Vst3 => None,
    }
}

fn send(context: &mut impl ProcessContext<TapTempoClock>, timing: u32, message: Message) {
    if let Some(event) = clock_event(context.plugin_api(), timing, message) {
        let _ = context.try_send_event(event);
    }
}

/// The host's transport at the start of a block.
#[derive(Clone, Copy)]
struct Host {
    tempo: Option<f64>,
    beat: Option<f64>,
}

impl TapTempoClock {
    /// Counts a tap, `offset` samples into the block.
    fn tap(&mut self, offset: u32) {
        let seconds = (self.now + offset as u64) as f64 / self.sample_rate as f64;
        if let Some(bpm) = self.taps.tap(seconds) {
            self.params.set_tapped(bpm);
        }
    }

    fn stop(&mut self, context: &mut impl ProcessContext<Self>) {
        self.clock.stop(0, |timing, message| send(context, timing, message));
        self.beat = 0.0;
    }

    /// Runs the clock for the block's samples `from` to `to`.
    fn run(&mut self, from: u32, to: u32, host: Host, context: &mut impl ProcessContext<Self>) {
        let follows_host = self.last_source == Source::Host;
        let bpm = host.tempo.filter(|_| follows_host).unwrap_or_else(|| self.params.bpm());
        let samples_per_beat = self.sample_rate as f64 * 60.0 / bpm;
        let song = host.beat.filter(|_| follows_host).map(|beat| beat + from as f64 / samples_per_beat);
        let stretch = Stretch { offset: from, len: to - from, beat: song.unwrap_or(self.beat), samples_per_beat };
        self.clock.run(&stretch, |timing, message| send(context, timing, message));
        self.beat += stretch.len as f64 / samples_per_beat;
    }
}

impl Plugin for TapTempoClock {
    const NAME: &'static str = "Tap Tempo Clock";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: NonZeroU32::new(2),
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];

    const MIDI_INPUT: MidiConfig = MidiConfig::Basic;
    const MIDI_OUTPUT: MidiConfig = MidiConfig::MidiCCs;
    // The host's blocks are split where a control changes, so the Tap control is timed to the sample.
    const SAMPLE_ACCURATE_AUTOMATION: bool = true;

    type SysExMessage = Message;
    type BackgroundTask = ();
    type Editor = ();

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
        true
    }

    fn reset(&mut self) {
        self.taps.reset();
        self.now = 0;
        self.tap_was_on = self.params.tap.value();
        self.stop_on_next_block = true;
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        let block_len = buffer.samples() as u32;
        // The sound passes through. Non-finite input is silence.
        for sample in buffer.as_slice().iter_mut().flat_map(|channel| channel.iter_mut()) {
            if !sample.is_finite() {
                *sample = 0.0;
            }
        }

        let transport = context.transport();
        let runs = transport.playing && !self.params.bypass.value();
        let host = Host {
            tempo: transport.tempo.filter(|bpm| bpm.is_finite() && *bpm > 0.0),
            beat: transport.pos_beats().filter(|beat| beat.is_finite()),
        };
        let source = self.params.source.value();
        if self.stop_on_next_block || !runs || source != self.last_source {
            self.stop(context);
        }
        self.stop_on_next_block = false;
        self.last_source = source;

        let tap_is_on = self.params.tap.value();
        if tap_is_on && !self.tap_was_on {
            self.tap(0);
        }
        self.tap_was_on = tap_is_on;

        // Split the block at each tap, so the clock changes its tempo on that sample.
        let mut from = 0;
        while let Some(event) = context.next_event() {
            if let NoteEvent::NoteOn { timing, velocity, .. } = event {
                let timing = timing.min(block_len);
                if velocity > 0.0 {
                    if runs && timing > from {
                        self.run(from, timing, host, context);
                        from = timing;
                    }
                    self.tap(timing);
                }
            }
        }
        if runs && block_len > from {
            self.run(from, block_len, host, context);
        }
        self.now += block_len as u64;

        // Never asleep, even in silence: the clock has to go on, and the taps are timed by it.
        ProcessStatus::KeepAlive
    }
}

impl ClapPlugin for TapTempoClock {
    const CLAP_ID: &'static str = "com.hamelatoire.tap-tempo-clock";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Tap a tempo and send it out as MIDI clock");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::AudioEffect, ClapFeature::Utility];
}

impl Vst3Plugin for TapTempoClock {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireTapCk";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Tools];
}

nice_export_clap!(TapTempoClock);
nice_export_vst3!(TapTempoClock);

#[cfg(test)]
conformance::conforms!(TapTempoClock);

#[cfg(test)]
mod tests;
