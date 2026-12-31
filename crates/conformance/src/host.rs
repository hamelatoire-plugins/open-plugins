//! The fake Host: activates a plugin, sends it transport, notes and audio, and keeps what it asks for.

use crate::signal::{self, Signal};
use nice_plug::context::process::{SendEventError, Transport};
use nice_plug::context::PluginApi;
use nice_plug::midi::{Channel, Key, VoiceID};
use nice_plug::prelude::*;
use std::cell::Cell;
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The longest block the plugin is told to expect, in samples.
pub const MAX_BLOCK: usize = 512;
/// Block sizes in the order they're used, so every run has long, short and odd ones.
const BLOCKS: [usize; 6] = [MAX_BLOCK, 1, 37, 256, 100, 64];
const TEMPO: f64 = 120.0;

/// What the plugin sees through nice-plug's contexts: a CLAP host that is playing.
struct Context<P: Plugin> {
    transport: Transport,
    events: VecDeque<PluginNoteEvent<P>>,
    /// The latency reported from `process`, which CLAP doesn't allow.
    latency_from_process: Cell<Option<u32>>,
    restart: Cell<bool>,
}

impl<P: Plugin> ActivateContext<P> for Context<P> {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Clap
    }
    fn execute(&self, _: P::BackgroundTask) {}
    fn set_latency_samples(&self, _: u32) {}
    fn set_current_voice_capacity(&self, _: u32) {}
}

impl<P: Plugin> ProcessContext<P> for Context<P> {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Clap
    }
    fn execute_background(&self, _: P::BackgroundTask) {}
    fn execute_gui(&self, _: P::BackgroundTask) {}
    fn transport(&self) -> &Transport {
        &self.transport
    }
    fn next_event(&mut self) -> Option<PluginNoteEvent<P>> {
        self.events.pop_front()
    }
    fn try_send_event(&mut self, _: PluginNoteEvent<P>) -> Result<(), (PluginNoteEvent<P>, SendEventError)> {
        Ok(())
    }
    fn set_latency_samples(&self, samples: u32) {
        self.latency_from_process.set(Some(samples));
    }
    fn request_restart(&self) {
        self.restart.set(true);
    }
    fn set_current_voice_capacity(&self, _: u32) {}
}

/// One port's channels, the length of the longest block.
type Port = Vec<Vec<f32>>;

fn ports(channels: &[std::num::NonZeroU32]) -> Vec<Port> {
    channels.iter().map(|n| vec![vec![0.0; MAX_BLOCK]; n.get() as usize]).collect()
}

fn buffers(ports: &mut [Port], samples: usize) -> Vec<Buffer<'_>> {
    ports
        .iter_mut()
        .map(|port| {
            let mut buffer = Buffer::default();
            // SAFETY: every slice has `samples` samples and outlives the buffer.
            unsafe { buffer.set_slices(samples, |slices| slices.extend(port.iter_mut().map(|c| &mut c[..samples]))) };
            buffer
        })
        .collect()
}

/// What one stretch of output held.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Output {
    /// The first sample, counted from the start of the stretch, that was NaN or infinite.
    pub non_finite: Option<usize>,
    /// The first sample that was subnormal.
    pub subnormal: Option<usize>,
    /// Whether any sample was loud enough to call a sound.
    pub sound: bool,
}

/// -120 dB: anything quieter is silence.
const AUDIBLE: f32 = 1e-6;

pub struct Host<P: Plugin> {
    pub plugin: P,
    params: Arc<dyn Params>,
    layout: AudioIOLayout,
    config: BufferConfig,
    context: Context<P>,
    main: Port,
    aux_inputs: Vec<Port>,
    aux_outputs: Vec<Port>,
    blocks: &'static [usize],
    block: usize,
    position: usize,
    /// Whether the plugin has asked for a restart.
    pub restarted: bool,
    /// Every output sample, frame by frame, while [`Host::record`] plays.
    recording: Option<Vec<f32>>,
    /// How long each block took, while [`Host::time`] plays.
    times: Option<Vec<Duration>>,
}

impl<P: Plugin> Host<P> {
    pub fn new(layout: AudioIOLayout, sample_rate: f32) -> Self {
        let plugin = P::default();
        let params = plugin.params();
        let inputs = layout.main_input_channels.map_or(0, |n| n.get());
        let outputs = layout.main_output_channels.map_or(0, |n| n.get());
        let mut transport = Transport::new(sample_rate);
        transport.playing = true;
        transport.tempo = Some(TEMPO);
        transport.time_sig_numerator = Some(4);
        transport.time_sig_denominator = Some(4);
        Self {
            plugin,
            params,
            layout,
            config: BufferConfig {
                sample_rate,
                min_buffer_size: Some(1),
                max_buffer_size: MAX_BLOCK as u32,
                process_mode: ProcessMode::Realtime,
            },
            context: Context {
                transport,
                events: VecDeque::with_capacity(16),
                latency_from_process: Cell::new(None),
                restart: Cell::new(false),
            },
            main: vec![vec![0.0; MAX_BLOCK]; inputs.max(outputs) as usize],
            aux_inputs: ports(layout.aux_input_ports),
            aux_outputs: ports(layout.aux_output_ports),
            blocks: &BLOCKS,
            block: 0,
            position: 0,
            restarted: false,
            recording: None,
            times: None,
        }
    }

    /// Plays in these block sizes, in turn, instead of [`BLOCKS`].
    pub fn with_blocks(mut self, blocks: &'static [usize]) -> Self {
        self.blocks = blocks;
        self
    }

    /// Sets every parameter to its normalized value, in `param_map` order, as automation does.
    pub fn set(&self, values: &[f32]) {
        for ((_, ptr, _), value) in self.params.param_map().iter().zip(values) {
            // SAFETY: `self.params` keeps the parameters alive, and nothing else uses them here.
            unsafe {
                if ptr._internal_set_normalized_value(*value) {
                    ptr._internal_update_smoother(self.config.sample_rate, false);
                }
            }
        }
    }

    /// Sets one parameter, as automation does.
    pub fn set_plain<T: Param>(&self, param: &T, value: T::Plain) {
        // SAFETY: the borrow keeps the parameter alive, and nothing else uses it here.
        unsafe {
            if param.as_ptr()._internal_set_normalized_value(param.preview_normalized(value)) {
                param.as_ptr()._internal_update_smoother(self.config.sample_rate, false);
            }
        }
    }

    /// Activates and starts the plugin in the order nice-plug's CLAP wrapper does. False if the
    /// plugin refuses.
    pub fn activate(&mut self) -> bool {
        for (_, ptr, _) in self.params.param_map() {
            // SAFETY: as in `set`.
            unsafe { ptr._internal_update_smoother(self.config.sample_rate, true) };
        }
        if !self.plugin.activate(&self.layout, &self.config, &mut self.context) {
            return false;
        }
        crate::alloc::forbid(|| self.plugin.reset());
        true
    }

    fn restart(&mut self) {
        self.plugin.stop_processing();
        self.plugin.deactivate();
        self.activate();
    }

    /// Plays `samples` of `signal` and says what came out. Restarts the plugin when it asks.
    pub fn play(&mut self, signal: Signal, samples: usize) -> Output {
        self.play_until(signal, samples, |_| false)
    }

    /// Whether playing `samples` of `signal` makes a sound. Stops at the first block that does.
    pub fn sounds_within(&mut self, signal: Signal, samples: usize) -> bool {
        self.play_until(signal, samples, |output| output.sound).sound
    }

    fn play_until(&mut self, signal: Signal, samples: usize, stop: impl Fn(&Output) -> bool) -> Output {
        let mut output = Output::default();
        let mut done = 0;
        while done < samples && !stop(&output) {
            let n = self.blocks[self.block % self.blocks.len()].min(samples - done);
            self.block += 1;
            self.fill(signal, n);
            self.send_notes(signal, done, n);
            self.process(n);
            let outputs = self.layout.main_output_channels.map_or(0, |c| c.get() as usize);
            for channel in self.main[..outputs].iter().chain(self.aux_outputs.iter().flatten()) {
                for (i, x) in channel[..n].iter().enumerate() {
                    output.sound |= x.is_finite() && x.abs() > AUDIBLE;
                    if !x.is_finite() {
                        output.non_finite.get_or_insert(done + i);
                    } else if x.is_subnormal() {
                        output.subnormal.get_or_insert(done + i);
                    }
                }
            }
            if let Some(recording) = &mut self.recording {
                for i in 0..n {
                    recording.extend(self.main[..outputs].iter().chain(self.aux_outputs.iter().flatten()).map(|c| c[i]));
                }
            }
            done += n;
            self.position += n;
            if self.context.restart.take() {
                self.restarted = true;
                self.restart();
            }
        }
        output
    }

    /// Plays `seconds` of `sound`, which gives the left and right samples at a time in seconds, with
    /// no notes and silent sidechains. For the pictures of a plugin's window at work.
    pub fn perform(&mut self, seconds: f64, mut sound: impl FnMut(f64) -> [f32; 2]) {
        let mut left = (seconds * self.config.sample_rate as f64).round() as usize;
        self.context.events.clear();
        while left > 0 {
            let n = self.blocks[self.block % self.blocks.len()].min(left);
            self.block += 1;
            self.fill(Signal::Silence, n);
            for i in 0..n {
                let frame = sound((self.position + i) as f64 / self.config.sample_rate as f64);
                for (channel, x) in self.main.iter_mut().zip(frame) {
                    channel[i] = x;
                }
            }
            self.process(n);
            self.position += n;
            left -= n;
            if self.context.restart.take() {
                self.restart();
            }
        }
    }

    /// Plays as [`Host::play`] does, from the first of its block sizes, and returns every output sample, frame by frame.
    pub fn record(&mut self, signal: Signal, samples: usize) -> Vec<f32> {
        self.block = 0;
        self.recording = Some(Vec::new());
        self.play(signal, samples);
        self.recording.take().unwrap_or_default()
    }

    /// Plays as [`Host::play`] does, from the first of its block sizes, and returns how long each block took to process.
    pub fn time(&mut self, signal: Signal, samples: usize) -> Vec<Duration> {
        self.block = 0;
        self.times = Some(Vec::with_capacity(samples));
        self.play(signal, samples);
        self.times.take().unwrap_or_default()
    }

    /// The latency the plugin reported from `process` since the last call, if it did.
    pub fn take_latency_from_process(&mut self) -> Option<u32> {
        self.context.latency_from_process.take()
    }

    fn fill(&mut self, signal: Signal, samples: usize) {
        let inputs = self.layout.main_input_channels.map_or(0, |n| n.get() as usize);
        for (ch, channel) in self.main.iter_mut().enumerate() {
            // An output with no input starts silent.
            let signal = if ch < inputs { signal } else { Signal::Silence };
            signal::fill(signal, ch, self.position, self.config.sample_rate, &mut channel[..samples]);
        }
        for (ch, channel) in self.aux_inputs.iter_mut().flatten().enumerate() {
            signal::fill(signal, ch + 7, self.position, self.config.sample_rate, &mut channel[..samples]);
        }
        for channel in self.aux_outputs.iter_mut().flatten() {
            channel[..samples].fill(0.0);
        }
    }

    /// A chord at the start of each stretch, released when silence starts.
    fn send_notes(&mut self, signal: Signal, done: usize, samples: usize) {
        self.context.events.clear();
        if P::MIDI_INPUT < MidiConfig::Basic || done > 0 {
            return;
        }
        let last = samples as u32 - 1;
        for (i, note) in [36, 60, 67].into_iter().enumerate() {
            let (timing, voice_id, channel, key) = ((i as u32).min(last), VoiceID::ID(i as i32), Channel::Number(0), Key::Number(note));
            self.context.events.push_back(match signal {
                Signal::Silence => NoteEvent::NoteOff { timing, voice_id, channel, key, velocity: 0.0 },
                _ => NoteEvent::NoteOn { timing, voice_id, channel, key, velocity: 0.8 },
            });
        }
        if P::MIDI_INPUT >= MidiConfig::MidiCCs {
            let value = if signal == Signal::Silence { 0.5 } else { 1.0 };
            // Within the first few samples, so it lands on the same one at any block size.
            self.context.events.push_back(NoteEvent::MidiPitchBend { timing: last.min(3), channel: 0, value });
        }
    }

    fn process(&mut self, samples: usize) {
        let seconds = self.position as f64 / self.config.sample_rate as f64;
        let transport = &mut self.context.transport;
        transport.pos_samples = Some(self.position as i64);
        transport.pos_seconds = Some(seconds);
        transport.pos_beats = Some(seconds * TEMPO / 60.0);
        transport.bar_start_pos_beats = Some((seconds * TEMPO / 240.0).floor() * 4.0);
        transport.bar_number = Some((seconds * TEMPO / 240.0) as i32);

        let mut main = Buffer::default();
        // SAFETY: every slice has `samples` samples and outlives the buffer.
        unsafe { main.set_slices(samples, |slices| slices.extend(self.main.iter_mut().map(|c| &mut c[..samples]))) };
        let mut inputs = buffers(&mut self.aux_inputs, samples);
        let mut outputs = buffers(&mut self.aux_outputs, samples);
        let mut aux = AuxiliaryBuffers { inputs: &mut inputs, outputs: &mut outputs };
        let (plugin, context) = (&mut self.plugin, &mut self.context);
        let started = self.times.is_some().then(Instant::now);
        crate::alloc::forbid(|| plugin.process(&mut main, &mut aux, context));
        if let (Some(times), Some(started)) = (&mut self.times, started) {
            times.push(started.elapsed());
        }
    }
}
