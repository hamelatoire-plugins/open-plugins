use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

mod editor;
pub mod loader;
pub mod tone;
pub mod tuner;

use crossover::CleanLows;
use loader::Loader;
use nam::engine::{CabEngine, Mailbox, ModelEngine, MAX_CHANNELS};
use tone::{Biquad, Coefficients, Gate, GATE_MAX_DB, GATE_OFF_DB, TONE_RANGE_DB};
use tuner::Analyzer;

/// How long a new model or IR crossfades with the old one, and Cab fades in and out, in seconds.
const CROSSFADE_SECONDS: f32 = 0.03;
/// How often the tone stack follows its smoothed controls, in samples.
const TONE_UPDATE: usize = 16;
/// How many samples the model runs at once: one block of its network.
const CHUNK: usize = nam::layers::BLOCK;
/// The high-pass after the model that takes out any DC its biases leave.
const DC_BLOCK_HZ: f32 = 10.0;
/// The range of the clean lows' crossover, and where it starts (ADR 0016).
const MIN_LOWS_HZ: f32 = 50.0;
const MAX_LOWS_HZ: f32 = 500.0;
const DEFAULT_LOWS_HZ: f32 = 150.0;

/// The plugin's background tasks: rebuild the model or the cabinet from their files.
#[derive(Clone, Copy, Debug)]
pub enum Task {
    LoadModel,
    LoadCab,
}

#[derive(Params)]
pub struct NamPlayerParams {
    /// The .nam file, saved with the session and loaded again when it opens (ADR 0007).
    #[persist = "model-path"]
    pub model_path: Mutex<String>,
    /// The cabinet IR's WAV file.
    #[persist = "ir-path"]
    pub ir_path: Mutex<String>,

    /// The gain into the model: how hard the amp is driven.
    #[id = "input"]
    pub input: FloatParam,
    /// The noise gate's threshold on the model's input.
    #[id = "gate"]
    pub gate: FloatParam,
    #[id = "bass"]
    pub bass: FloatParam,
    #[id = "middle"]
    pub middle: FloatParam,
    #[id = "treble"]
    pub treble: FloatParam,
    /// The gain after everything else.
    #[id = "output"]
    pub output: FloatParam,
    /// Bring every model to the same loudness, from the loudness its file records.
    #[id = "normalize"]
    pub normalize: BoolParam,
    /// Play through the cabinet IR, when one is loaded.
    #[id = "cab"]
    pub cab: BoolParam,
    /// Let the sound below the crossover skip the model (ADR 0016).
    #[id = "clean_lows"]
    pub clean_lows: BoolParam,
    /// The clean lows' crossover, in Hz.
    #[id = "clean_lows_hz"]
    pub clean_lows_hz: FloatParam,
}

fn decibels(name: &str, min: f32, max: f32) -> FloatParam {
    FloatParam::new(
        name,
        util::db_to_gain(0.0),
        FloatRange::Skewed { min: util::db_to_gain(min), max: util::db_to_gain(max), factor: FloatRange::gain_skew_factor(min, max) },
    )
    .with_smoother(SmoothingStyle::Logarithmic(30.0))
    .with_unit(" dB")
    .with_value_to_string(formatters::v2s_f32_gain_to_db(1))
    .with_string_to_value(formatters::s2v_f32_gain_to_db())
}

fn tone(name: &str) -> FloatParam {
    FloatParam::new(name, 0.0, FloatRange::Linear { min: -TONE_RANGE_DB, max: TONE_RANGE_DB })
        .with_smoother(SmoothingStyle::Linear(30.0))
        .with_unit(" dB")
        .with_value_to_string(Arc::new(|v| if v.abs() < 0.05 { "0.0".to_owned() } else { format!("{v:+.1}") }))
}

impl Default for NamPlayerParams {
    fn default() -> Self {
        Self {
            model_path: Mutex::new(String::new()),
            ir_path: Mutex::new(String::new()),
            input: decibels("Input", -24.0, 24.0),
            gate: FloatParam::new("Gate", GATE_OFF_DB, FloatRange::Linear { min: GATE_OFF_DB, max: GATE_MAX_DB })
                .with_value_to_string(Arc::new(|v| {
                    // Also where it would show as "-100 dB", which reads back as "Off".
                    if v < GATE_OFF_DB + 0.5 {
                        "Off".to_owned()
                    } else {
                        format!("{v:.0} dB")
                    }
                }))
                .with_string_to_value(Arc::new(|s| {
                    let s = s.trim().trim_end_matches("dB").trim();
                    if s.eq_ignore_ascii_case("off") {
                        Some(GATE_OFF_DB)
                    } else {
                        s.parse().ok()
                    }
                })),
            bass: tone("Bass"),
            middle: tone("Middle"),
            treble: tone("Treble"),
            output: decibels("Output", -24.0, 24.0),
            normalize: BoolParam::new("Normalize", true),
            cab: BoolParam::new("Cab", true),
            clean_lows: BoolParam::new("Clean Lows", false),
            clean_lows_hz: FloatParam::new(
                "Clean Lows Crossover",
                DEFAULT_LOWS_HZ,
                FloatRange::Skewed { min: MIN_LOWS_HZ, max: MAX_LOWS_HZ, factor: FloatRange::skew_factor(-1.0) },
            )
            .with_smoother(SmoothingStyle::Logarithmic(30.0))
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),
        }
    }
}

/// Levels the editor's meters show, written by the audio thread.
#[derive(Default)]
pub struct Meters {
    /// The peak into the model since the editor last read it.
    pub input: AtomicF32,
    pub output: AtomicF32,
    /// How open the gate is, from 0 to 1.
    pub gate: AtomicF32,
    /// The tuner's pitch in Hz, or 0 when no clear note is playing (ADR 0014).
    pub tuner: AtomicF32,
    /// Set by the editor while it shows the tuner, so the audio thread only listens then.
    pub tuner_shown: AtomicBool,
}

impl Meters {
    fn raise(meter: &AtomicF32, peak: f32) {
        if peak > meter.load(Ordering::Relaxed) {
            meter.store(peak, Ordering::Relaxed);
        }
    }
}

/// An engine playing, and the one it replaced while they crossfade.
struct Slot<T> {
    current: Option<Box<T>>,
    fading: Option<Box<T>>,
    /// An engine done with, waiting for the mailbox's retired slot to be free.
    retiring: Option<Box<T>>,
    fade_pos: usize,
}

impl<T> Default for Slot<T> {
    fn default() -> Self {
        Self { current: None, fading: None, retiring: None, fade_pos: 0 }
    }
}

impl<T> Slot<T> {
    fn retire(&mut self, mailbox: &Mailbox<T>, engine: Box<T>) {
        if let Err(engine) = mailbox.retire(engine) {
            self.retiring = Some(engine);
        }
    }

    /// Picks up a new engine, unless one is still fading out or waiting to be retired. Says
    /// whether it did.
    fn swap(&mut self, mailbox: &Mailbox<T>) -> bool {
        if let Some(engine) = self.retiring.take() {
            self.retire(mailbox, engine);
        }
        if self.fading.is_some() || self.retiring.is_some() {
            return false;
        }
        let Some(new) = mailbox.take() else { return false };
        if let Some(old) = self.current.replace(new) {
            self.fading = Some(old);
            self.fade_pos = 0;
        }
        true
    }

    /// Moves the crossfade on one sample and gives the new engine's share, or 1 when there's no
    /// crossfade.
    #[inline]
    fn fade(&mut self, mailbox: &Mailbox<T>, len: usize) -> f32 {
        if self.fading.is_none() {
            return 1.0;
        }
        self.fade_pos += 1;
        if self.fade_pos >= len {
            if let Some(old) = self.fading.take() {
                self.retire(mailbox, old);
            }
            return 1.0;
        }
        self.fade_pos as f32 / len as f32
    }

    fn clear_fade(&mut self, mailbox: &Mailbox<T>) {
        if let Some(old) = self.fading.take() {
            self.retire(mailbox, old);
        }
    }
}

pub struct NamPlayer {
    params: Arc<NamPlayerParams>,
    editor_state: Arc<EguiEditorState>,
    loader: Arc<Loader>,
    meters: Arc<Meters>,
    sample_rate: f32,
    fade_len: usize,
    model: Slot<ModelEngine>,
    cab: Slot<CabEngine>,
    /// How much of the cabinet is heard, following the Cab switch.
    cab_mix: f32,
    gate: Gate,
    /// The sound below a crossover, which skips the model (ADR 0016).
    lows: CleanLows<1>,
    dc: Biquad,
    dc_coefficients: Coefficients,
    tone: [Biquad; 3],
    tone_coefficients: [Coefficients; 3],
    /// Samples until the tone controls are read again. Kept between blocks, so a glide takes as
    /// long at any block size.
    until_tone_update: usize,
    latency: u32,
    /// The tuner, which reads the input before the model. Replaced in `activate()` for the rate.
    tuner: Analyzer,
    /// Whether the tuner heard anything last block, so it can be reset when the editor closes.
    tuner_listening: bool,
}

impl Default for NamPlayer {
    fn default() -> Self {
        let params = Arc::new(NamPlayerParams::default());
        Self {
            loader: Arc::new(Loader::new(params.clone())),
            params,
            editor_state: editor::default_state(),
            meters: Arc::new(Meters::default()),
            sample_rate: 48_000.0,
            fade_len: 1,
            model: Slot::default(),
            cab: Slot::default(),
            cab_mix: 1.0,
            gate: Gate::new(48_000.0),
            lows: CleanLows::new(48_000.0, DEFAULT_LOWS_HZ, CROSSFADE_SECONDS, false),
            dc: Biquad::default(),
            dc_coefficients: Coefficients::IDENTITY,
            tone: [Biquad::default(); 3],
            tone_coefficients: [Coefficients::IDENTITY; 3],
            until_tone_update: 0,
            latency: 0,
            tuner: Analyzer::new(48_000.0),
            tuner_listening: false,
        }
    }
}

impl NamPlayer {
    fn update_tone(&mut self, step: u32) {
        let sr = self.sample_rate;
        let p = &self.params;
        self.tone_coefficients = [
            Coefficients::bass(p.bass.smoothed.next_step(step), sr),
            Coefficients::middle(p.middle.smoothed.next_step(step), sr),
            Coefficients::treble(p.treble.smoothed.next_step(step), sr),
        ];
    }

    fn model_latency(&self) -> u32 {
        self.model.current.as_ref().map_or(0, |m| m.latency() as u32)
    }

    /// Reads the input for the tuner, before the model, and leaves the buffer as it is. Runs
    /// only while the editor shows the tuner (ADR 0014).
    fn listen_to_tuner(&mut self, buffer: &mut Buffer) {
        if !self.meters.tuner_shown.load(Ordering::Relaxed) {
            if self.tuner_listening {
                self.tuner.reset();
                self.tuner_listening = false;
                self.meters.tuner.store(0.0, Ordering::Relaxed);
            }
            return;
        }
        self.tuner_listening = true;
        let channels = buffer.channels().min(MAX_CHANNELS);
        if channels == 0 {
            return;
        }
        let samples = buffer.samples();
        let io = buffer.as_slice();
        for i in 0..samples {
            // The tuner hears the mono sum of the channels, as the model does.
            let mut v = 0.0;
            for channel in io.iter().take(channels) {
                v += channel[i];
            }
            self.tuner.push(v / channels as f32);
        }
        self.meters.tuner.store(self.tuner.freq().unwrap_or(0.0), Ordering::Relaxed);
    }
}

/// Tells the host that the latency changed while processing. CLAP only lets a plugin report that
/// from `activate`, so there it asks for a restart, and `activate` reports the new latency.
fn latency_changed<P: Plugin>(context: &impl ProcessContext<P>, samples: u32) {
    match context.plugin_api() {
        PluginApi::Clap => context.request_restart(),
        _ => context.set_latency_samples(samples),
    }
}

impl Plugin for NamPlayer {
    const NAME: &'static str = "Open NAM Player";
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
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
    ];

    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type Editor = editor::Editor;
    type SysExMessage = ();
    type BackgroundTask = Task;

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn task_executor(&mut self) -> TaskExecutor<Self> {
        let loader = self.loader.clone();
        Box::new(move |task| match task {
            Task::LoadModel => loader.run_model(),
            Task::LoadCab => loader.run_cab(),
        })
    }

    fn editor(&mut self, async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        editor::create(self.editor_state.clone(), self.params.clone(), self.loader.clone(), self.meters.clone(), async_executor)
    }

    fn activate(
        &mut self,
        audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.sample_rate = buffer_config.sample_rate;
        self.fade_len = ((CROSSFADE_SECONDS * self.sample_rate) as usize).max(1);
        let channels = audio_io_layout.main_output_channels.map_or(2, NonZeroU32::get) as usize;
        self.loader.sample_rate.store(self.sample_rate, Ordering::Relaxed);
        self.loader.bus_channels.store(channels, Ordering::Relaxed);
        // Not on the audio thread, so the tuner's buffers are made here too.
        self.tuner = Analyzer::new(self.sample_rate);
        // Not on the audio thread, so build the engines here and start with them: a session
        // that's opening (whose state was restored before this) plays from the first block.
        self.loader.build_model();
        self.loader.build_cab();
        self.model = Slot { current: self.loader.models.take(), ..Slot::default() };
        self.cab = Slot { current: self.loader.cabs.take(), ..Slot::default() };
        self.loader.collect();
        self.latency = self.model_latency();
        context.set_latency_samples(self.latency);
        self.gate = Gate::new(self.sample_rate);
        self.params.clean_lows_hz.smoothed.reset(self.params.clean_lows_hz.value());
        self.lows = CleanLows::new(self.sample_rate, self.params.clean_lows_hz.value(), CROSSFADE_SECONDS, self.params.clean_lows.value());
        self.dc_coefficients = Coefficients::high_pass(DC_BLOCK_HZ, self.sample_rate);
        self.cab_mix = if self.params.cab.value() { 1.0 } else { 0.0 };
        for p in [&self.params.bass, &self.params.middle, &self.params.treble] {
            p.smoothed.reset(p.value());
        }
        self.update_tone(1);
        true
    }

    fn reset(&mut self) {
        if let Some(m) = self.model.current.as_mut() {
            m.reset();
        }
        if let Some(c) = self.cab.current.as_mut() {
            c.reset();
        }
        self.model.clear_fade(&self.loader.models);
        self.cab.clear_fade(&self.loader.cabs);
        self.gate.reset();
        self.lows.reset(self.params.clean_lows.value());
        self.dc.reset();
        for f in &mut self.tone {
            f.reset();
        }
        self.until_tone_update = 0;
        self.tuner.reset();
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        // Non-finite input is silence, for the tuner, the model and the meters.
        for x in buffer.as_slice().iter_mut().flat_map(|channel| channel.iter_mut()).filter(|x| !x.is_finite()) {
            *x = 0.0;
        }
        // Before the model, so the tuner hears the input even when none is loaded yet.
        self.listen_to_tuner(buffer);
        if self.model.swap(&self.loader.models) {
            let latency = self.model_latency();
            if latency != self.latency {
                self.latency = latency;
                latency_changed(context, latency);
            }
        }
        self.cab.swap(&self.loader.cabs);
        let (Some(mut model), Some(mut cab)) = (self.model.current.take(), self.cab.current.take()) else {
            return ProcessStatus::Normal;
        };
        let normalize = self.params.normalize.value();
        let clean_lows = self.params.clean_lows.value();
        let cab_target = if self.params.cab.value() && !cab.is_empty() { 1.0 } else { 0.0 };
        let cab_step = 1.0 / self.fade_len as f32;
        let (mut input_peak, mut output_peak) = (0.0f32, 0.0f32);

        let channels = buffer.channels().min(MAX_CHANNELS);
        let samples = buffer.samples();
        let io = buffer.as_slice();
        // The model runs a chunk at a time, which is much faster than one sample at a time: the
        // input of a chunk first, then the model, then everything after it, sample by sample.
        let (mut xs, mut ys, mut olds) = ([0.0f32; CHUNK], [0.0f32; CHUNK], [0.0f32; CHUNK]);
        // What skips the model, delayed as each of the two models delays the rest.
        let (mut lows, mut old_lows) = ([0.0f32; CHUNK], [0.0f32; CHUNK]);
        let mut start = 0;
        while channels > 0 && start < samples {
            let n = (samples - start).min(CHUNK);
            for (t, (x, low)) in xs[..n].iter_mut().zip(&mut lows).enumerate() {
                let input_gain = self.params.input.smoothed.next();
                // The model is mono: it plays the channels' average.
                let mut v = 0.0;
                for channel in io.iter().take(channels) {
                    v += channel[start + t];
                }
                v = v / channels as f32 * input_gain;
                input_peak = input_peak.max(v.abs());
                let gated = v * self.gate.gain(v, self.params.gate.value());
                self.lows.advance(self.params.clean_lows_hz.smoothed.next(), clean_lows);
                [*low, *x] = self.lows.split(0, gated);
            }
            self.lows.flush();

            // The model, crossfading from the one it replaced.
            model.process_block(&xs[..n], &mut ys[..n]);
            let fading = self.model.fading.is_some();
            if let Some(old) = self.model.fading.as_mut() {
                old.process_block(&xs[..n], &mut olds[..n]);
                old_lows = lows;
                old.delay_block(&mut old_lows[..n]);
            }
            model.delay_block(&mut lows[..n]);

            for t in 0..n {
                let i = start + t;
                if self.until_tone_update == 0 {
                    self.update_tone(TONE_UPDATE as u32);
                    self.until_tone_update = TONE_UPDATE;
                }
                self.until_tone_update -= 1;
                let output_gain = self.params.output.smoothed.next();
                let level = |m: &ModelEngine| if normalize && !m.is_empty() { m.normalize_gain } else { 1.0 };
                // The clean lows take the model's level, so Normalize keeps their balance.
                let mut y = (ys[t] + lows[t]) * level(&model);
                if fading && self.model.fading.is_some() {
                    let share = self.model.fade(&self.loader.models, self.fade_len);
                    if let Some(old) = self.model.fading.as_ref() {
                        let o = (olds[t] + old_lows[t]) * level(old);
                        y = o + (y - o) * share;
                    }
                }
                y = self.dc.process(&self.dc_coefficients, y);
                for (f, c) in self.tone.iter_mut().zip(&self.tone_coefficients) {
                    y = f.process(c, y);
                }

                // The cabinet, crossfading from the one it replaced and following the Cab switch.
                let mut cabbed = [y; MAX_CHANNELS];
                let share = if self.cab.fading.is_some() { self.cab.fade(&self.loader.cabs, self.fade_len) } else { 1.0 };
                let stereo = cab.is_stereo() || self.cab.fading.as_ref().is_some_and(|o| o.is_stereo());
                for (c, out) in cabbed.iter_mut().enumerate().take(if stereo { channels } else { 1 }) {
                    let mut v = cab.process(c, y);
                    if let Some(old) = self.cab.fading.as_mut() {
                        let o = old.process(c, y);
                        v = o + (v - o) * share;
                    }
                    *out = v;
                }
                if !stereo {
                    cabbed[1] = cabbed[0];
                }
                self.cab_mix += (cab_target - self.cab_mix).clamp(-cab_step, cab_step);

                for (c, cabbed) in cabbed.iter().enumerate().take(channels) {
                    let v = (y + (cabbed - y) * self.cab_mix) * output_gain;
                    output_peak = output_peak.max(v.abs());
                    io[c][i] = v;
                }
            }
            start += n;
        }

        self.model.current = Some(model);
        self.cab.current = Some(cab);
        Meters::raise(&self.meters.input, input_peak);
        Meters::raise(&self.meters.output, output_peak);
        self.meters.gate.store(self.gate.openness(), Ordering::Relaxed);
        ProcessStatus::Normal
    }
}

impl ClapPlugin for NamPlayer {
    const CLAP_ID: &'static str = "com.hamelatoire.nam-player";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Plays Neural Amp Modeler captures of amps and pedals, with a cabinet IR loader");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::Distortion, ClapFeature::Mono, ClapFeature::Stereo];
}

impl Vst3Plugin for NamPlayer {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireNAMPl";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Distortion];
}

nice_export_clap!(NamPlayer);
nice_export_vst3!(NamPlayer);

#[cfg(test)]
conformance::conforms!(NamPlayer);

#[cfg(test)]
mod tests {
    use super::tone::{Biquad, Coefficients, Gate};
    use super::{NamPlayer, Task};
    use nam::engine::{block_for, CabEngine, Mailbox, ModelEngine};
    use nam::NamFile;
    use nice_plug::context::process::{SendEventError, Transport};
    use nice_plug::context::PluginApi;
    use nice_plug::prelude::*;
    use serde_json::json;
    use std::cell::Cell;

    /// Everything the audio thread does, under the allocator check: a WaveNet through the rate
    /// bridge, the gate, the tone stack, the cabinet, and swapping engines through the mailboxes.
    #[test]
    fn processing_never_allocates() {
        let file = NamFile::from_json(&json!({
            "version": "0.5.0", "architecture": "WaveNet", "sample_rate": 48000,
            "config": {
                "layers": [{
                    "input_size": 1, "condition_size": 1, "channels": 2, "head_size": 1,
                    "kernel_size": 3, "dilations": [1, 2, 4], "activation": "Tanh", "gated": true, "head_bias": false
                }],
                "head_scale": 0.1
            },
            "weights": vec![0.1f32; 2 + 3 * (4 * 2 * 3 + 4 + 4 + 2 * 2 + 2) + 2 + 1]
        }))
        .expect("a small WaveNet");
        let mut model = Box::new(ModelEngine::new(file.model.clone(), file.sample_rate, 44_100.0, None));
        let models = Mailbox::default();
        models.post(Box::new(ModelEngine::new(file.model, file.sample_rate, 44_100.0, None)));
        let cabs = Mailbox::default();
        let ir: Vec<f32> = (0..20_000).map(|i| (-(i as f32) / 2000.0).exp() * ((i * 7) % 13) as f32 / 13.0).collect();
        let mut cab = Box::new(CabEngine::new(&[ir.clone(), ir], 2, block_for(44_100.0)));
        cabs.post(Box::new(CabEngine::empty()));
        let mut gate = Gate::new(44_100.0);
        let mut biquad = Biquad::default();
        let c = Coefficients::bass(4.0, 44_100.0);
        let mut sum = 0.0;

        nice_assert_no_alloc::assert_no_alloc(|| {
            let (mut xs, mut ys) = ([0.0; 100], [0.0; 100]);
            for block in 0..100 {
                for (t, x) in xs.iter_mut().enumerate() {
                    let v = ((block * 100 + t) as f32 * 0.03).sin() * 0.3;
                    *x = v * gate.gain(v, -60.0);
                }
                model.process_block(&xs, &mut ys);
                for y in ys {
                    let y = biquad.process(&c, y);
                    sum += cab.process(0, y) + cab.process(1, y);
                }
            }
            let new = models.take().expect("posted");
            let old = std::mem::replace(&mut model, new);
            assert!(models.retire(old).is_ok());
            let new = cabs.take().expect("posted");
            let old = std::mem::replace(&mut cab, new);
            assert!(cabs.retire(old).is_ok());
            model.reset();
            sum += model.process(0.1);
        });
        assert!(sum.is_finite());
    }

    /// What the plugin asks of the host.
    struct Host {
        api: PluginApi,
        transport: Transport,
        latency: Cell<Option<u32>>,
        restarts: Cell<u32>,
    }

    impl ActivateContext<NamPlayer> for Host {
        fn plugin_api(&self) -> PluginApi {
            self.api
        }
        fn execute(&self, _task: Task) {}
        fn set_latency_samples(&self, samples: u32) {
            self.latency.set(Some(samples));
        }
        fn set_current_voice_capacity(&self, _capacity: u32) {}
    }

    impl ProcessContext<NamPlayer> for Host {
        fn plugin_api(&self) -> PluginApi {
            self.api
        }
        fn execute_background(&self, _task: Task) {}
        fn execute_gui(&self, _task: Task) {}
        fn transport(&self) -> &Transport {
            &self.transport
        }
        fn next_event(&mut self) -> Option<PluginNoteEvent<NamPlayer>> {
            None
        }
        fn try_send_event(&mut self, event: PluginNoteEvent<NamPlayer>) -> Result<(), (PluginNoteEvent<NamPlayer>, SendEventError)> {
            Err((event, SendEventError::NoOutputBuffer))
        }
        fn set_latency_samples(&self, samples: u32) {
            self.latency.set(Some(samples));
        }
        fn request_restart(&self) {
            self.restarts.set(self.restarts.get() + 1);
        }
        fn set_current_voice_capacity(&self, _capacity: u32) {}
    }

    /// Plays a constant 0.5 through the plugin for long enough to settle, and gives the last sample.
    fn play(plugin: &mut NamPlayer, host: &mut Host) -> f32 {
        let mut last = 0.0;
        for _ in 0..100 {
            let (mut left, mut right) = ([0.5f32; 64], [0.5f32; 64]);
            let mut buffer = Buffer::default();
            // SAFETY: both slices have 64 samples and outlive the buffer.
            unsafe { buffer.set_slices(64, |slices| slices.extend([&mut left[..], &mut right[..]])) };
            let mut aux = AuxiliaryBuffers { inputs: &mut [], outputs: &mut [] };
            nice_assert_no_alloc::assert_no_alloc(|| plugin.process(&mut buffer, &mut aux, host));
            last = left[63];
        }
        last
    }

    /// CLAP lets a plugin report a latency change only from `activate` (ADR 0004).
    #[test]
    fn a_model_that_changes_the_latency_while_playing_restarts_a_clap_host() {
        let path = std::env::temp_dir().join(format!("open-nam-player-latency-{}.nam", std::process::id()));
        let model = json!({
            "version": "0.5.0", "architecture": "Linear", "sample_rate": 48000,
            "config": {"receptive_field": 1, "bias": false}, "weights": [-1.0]
        });
        std::fs::write(&path, model.to_string()).expect("the temporary folder is writable");
        let layout = NamPlayer::AUDIO_IO_LAYOUTS[0];
        let config =
            BufferConfig { sample_rate: 44_100.0, min_buffer_size: None, max_buffer_size: 64, process_mode: ProcessMode::Realtime };

        for api in [PluginApi::Clap, PluginApi::Vst3, PluginApi::Standalone] {
            let mut host = Host { api, transport: Transport::new(44_100.0), latency: Cell::default(), restarts: Cell::default() };
            let mut plugin = NamPlayer::default();
            assert!(plugin.activate(&layout, &config, &mut host));
            assert_eq!(host.latency.take(), Some(0), "no model, no latency");
            play(&mut plugin, &mut host);
            assert_eq!((host.latency.get(), host.restarts.get()), (None, 0), "nothing changed");

            for (file, resampled) in [(path.to_string_lossy().into_owned(), true), (String::new(), false)] {
                // What the editor and the background thread do when a file is picked.
                *plugin.params.model_path.lock().unwrap() = file;
                plugin.loader.run_model();
                play(&mut plugin, &mut host);
                let latency = plugin.model_latency();
                assert_eq!(latency > 0, resampled);
                assert_eq!(plugin.model.current.as_ref().is_some_and(|m| !m.is_empty()), resampled, "it plays before any restart");
                if api == PluginApi::Clap {
                    assert_eq!((host.latency.get(), host.restarts.take()), (None, 1), "one restart, and no report from process");
                    plugin.deactivate();
                    assert!(plugin.activate(&layout, &config, &mut host));
                    plugin.reset();
                } else {
                    assert_eq!(host.restarts.get(), 0);
                }
                assert_eq!(host.latency.take(), Some(latency), "the new latency is reported");
                play(&mut plugin, &mut host);
                assert_eq!(plugin.model_latency(), latency, "it still plays");
                assert_eq!((host.latency.get(), host.restarts.get()), (None, 0), "and is reported once");
            }
        }
        let _ = std::fs::remove_file(&path);
    }

    fn set<P: Param>(param: &P, value: P::Plain) {
        // SAFETY: the parameter outlives the call, and nothing else reads it meanwhile.
        unsafe { param.as_ptr()._internal_set_normalized_value(param.preview_normalized(value)) };
    }

    fn linear(weights: &[f32], rate: u32, loudness: Option<f32>) -> Box<ModelEngine> {
        let file = NamFile::from_json(&json!({
            "version": "0.5.0", "architecture": "Linear", "sample_rate": rate,
            "config": {"receptive_field": weights.len(), "bias": false}, "weights": weights
        }))
        .expect("a Linear model");
        Box::new(ModelEngine::new(file.model, file.sample_rate, 48_000.0, loudness))
    }

    /// The plugin at 48 kHz playing `model`, with the clean lows on or off, and its host.
    fn playing(model: Box<ModelEngine>, clean_lows: bool) -> (NamPlayer, Host) {
        let mut host =
            Host { api: PluginApi::Vst3, transport: Transport::new(48_000.0), latency: Cell::default(), restarts: Cell::default() };
        let mut plugin = NamPlayer::default();
        set(&plugin.params.clean_lows, clean_lows);
        let config =
            BufferConfig { sample_rate: 48_000.0, min_buffer_size: None, max_buffer_size: 64, process_mode: ProcessMode::Realtime };
        // The host's wrapper starts the smoothers at the parameters' values.
        for (_, param, _) in plugin.params.param_map() {
            // SAFETY: the parameters outlive the call, and nothing else reads them meanwhile.
            unsafe { param._internal_update_smoother(48_000.0, true) };
        }
        assert!(plugin.activate(&NamPlayer::AUDIO_IO_LAYOUTS[1], &config, &mut host));
        plugin.model.current = Some(model);
        (plugin, host)
    }

    fn render(plugin: &mut NamPlayer, host: &mut Host, input: &[f32], block: usize) -> Vec<f32> {
        let mut out = input.to_vec();
        for chunk in out.chunks_mut(block) {
            let samples = chunk.len();
            let mut buffer = Buffer::default();
            // SAFETY: the slice has `samples` samples and outlives the buffer.
            unsafe { buffer.set_slices(samples, |slices| slices.extend([chunk])) };
            let mut aux = AuxiliaryBuffers { inputs: &mut [], outputs: &mut [] };
            nice_assert_no_alloc::assert_no_alloc(|| plugin.process(&mut buffer, &mut aux, host));
        }
        out
    }

    fn sine(hz: f32, samples: usize) -> Vec<f32> {
        (0..samples).map(|i| 0.3 * (std::f32::consts::TAU * hz * i as f32 / 48_000.0).sin()).collect()
    }

    /// The level of the second half of `output` against `input`'s, in dB.
    fn gain_db(output: &[f32], input: &[f32]) -> f32 {
        let power = |x: &[f32]| x[x.len() / 2..].iter().map(|v| v * v).sum::<f32>();
        10.0 * (power(output).max(1e-20) / power(input)).log10()
    }

    /// A session from before the clean lows sounds the same: the samples of the signal path as it
    /// was, written out here, bit for bit.
    #[test]
    fn with_the_clean_lows_off_the_sound_is_bit_for_bit_the_old_one() {
        let input: Vec<f32> = sine(70.0, 9_600).iter().zip(sine(1_900.0, 9_600)).map(|(a, b)| a + b).collect();
        for rate in [48_000, 44_100] {
            let (mut plugin, mut host) = playing(linear(&[0.7, -0.2], rate, Some(-12.0)), false);
            let out = render(&mut plugin, &mut host, &input, 64);

            let mut model = linear(&[0.7, -0.2], rate, Some(-12.0));
            let mut dc = Biquad::default();
            let dc_coefficients = Coefficients::high_pass(super::DC_BLOCK_HZ, 48_000.0);
            let mut tone = [Biquad::default(); 3];
            let flat = [Coefficients::bass(0.0, 48_000.0), Coefficients::middle(0.0, 48_000.0), Coefficients::treble(0.0, 48_000.0)];
            let mut gate = Gate::new(48_000.0);
            for (block, (x, y)) in input.chunks(64).zip(out.chunks(64)).enumerate() {
                let gated: Vec<f32> = x.iter().map(|&v| v * gate.gain(v, super::GATE_OFF_DB)).collect();
                let mut old = vec![0.0; x.len()];
                model.process_block(&gated, &mut old);
                for (t, (old, &new)) in old.iter().zip(y).enumerate() {
                    let mut v = dc.process(&dc_coefficients, old * model.normalize_gain);
                    for (f, c) in tone.iter_mut().zip(&flat) {
                        v = f.process(c, v);
                    }
                    assert_eq!(v.to_bits(), new.to_bits(), "{rate} Hz, block {block}, sample {t}: {v} became {new}");
                }
            }
        }
    }

    /// With a capture that changes nothing, the clean lows and the rest add back up to the input's
    /// level at every frequency. A delay or a phase between them would leave a dip near the
    /// crossover.
    #[test]
    fn the_clean_lows_line_up_with_the_model_with_and_without_resampling() {
        for rate in [48_000, 44_100, 96_000] {
            for hz in [50.0, 100.0, 150.0, 200.0, 300.0, 1_000.0, 5_000.0] {
                let (mut plugin, mut host) = playing(linear(&[1.0], rate, None), true);
                let input = sine(hz, 9_600);
                let db = gain_db(&render(&mut plugin, &mut host, &input, 64), &input);
                // 0.15 dB leaves room for the 10 Hz high-pass at 50 Hz.
                assert!(db.abs() < 0.15, "a {rate} Hz capture at {hz} Hz: {db} dB");
            }
        }
    }

    #[test]
    fn a_thin_capture_keeps_its_fundamental_and_its_own_top() {
        // A two-tap difference loses the lows, as a thin capture does.
        let play = |hz: f32, clean_lows: bool| {
            let (mut plugin, mut host) = playing(linear(&[1.0, -1.0], 48_000, None), clean_lows);
            let input = sine(hz, 48_000);
            gain_db(&render(&mut plugin, &mut host, &input, 64), &input)
        };
        assert!(play(41.2, false) < -40.0, "the capture alone loses a low E");
        assert!(play(41.2, true).abs() < 0.3, "a low E: {} dB", play(41.2, true));
        let (off, on) = (play(1_000.0, false), play(1_000.0, true));
        assert!((off - on).abs() < 0.2, "1 kHz went from {off} to {on} dB");
    }

    #[test]
    fn the_clean_lows_take_the_level_normalize_gives_the_model() {
        let input = sine(60.0, 48_000);
        for (normalize, expected) in [(true, -6.0), (false, 0.0)] {
            let (mut plugin, mut host) = playing(linear(&[0.0], 48_000, Some(-12.0)), true);
            set(&plugin.params.normalize, normalize);
            let db = gain_db(&render(&mut plugin, &mut host, &input, 64), &input);
            assert!((db - expected).abs() < 0.4, "Normalize {normalize}: {db} dB");
        }
    }

    /// The largest jump between two samples.
    fn step(x: &[f32]) -> f32 {
        x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max)
    }

    #[test]
    fn switching_the_clean_lows_does_not_click() {
        let input = sine(60.0, 24_000);
        let (mut plugin, mut host) = playing(linear(&[1.0], 48_000, None), false);
        let mut out = Vec::new();
        for (i, part) in input.chunks(4_800).enumerate() {
            set(&plugin.params.clean_lows, i % 2 == 1);
            out.extend(render(&mut plugin, &mut host, part, 64));
        }
        assert!(step(&out) < 2.0 * step(&input), "a step of {} against {}", step(&out), step(&input));
    }

    /// The clean lows of a resampled model come later than those of the model it replaces.
    #[test]
    fn a_new_model_under_the_clean_lows_fades_in_as_smoothly_as_without_them() {
        let input = sine(60.0, 9_600);
        // The swap at eight points of the wave, since how far it jumps depends on where it lands.
        let swap = |clean_lows: bool, at: usize| {
            let (mut plugin, mut host) = playing(linear(&[1.0], 48_000, None), clean_lows);
            let mut out = render(&mut plugin, &mut host, &input[..at], 64);
            plugin.loader.models.post(linear(&[1.0], 44_100, None));
            out.extend(render(&mut plugin, &mut host, &input[at..], 64));
            step(&out)
        };
        let worst = |clean_lows: bool| (0..8).map(|i| swap(clean_lows, 4_800 + 100 * i)).fold(0.0f32, f32::max);
        let (off, on) = (worst(false), worst(true));
        assert!(on < 1.3 * off, "a step of {on} with them against {off} without");
    }

    #[test]
    fn the_clean_lows_do_not_depend_on_the_block_size() {
        let input: Vec<f32> = sine(90.0, 9_600).iter().zip(sine(700.0, 9_600)).map(|(a, b)| a + b).collect();
        let run = |block: usize| {
            let (mut plugin, mut host) = playing(linear(&[0.8, 0.1], 44_100, None), true);
            render(&mut plugin, &mut host, &input, block)
        };
        let (a, b) = (run(64), run(37));
        let worst = a.iter().zip(&b).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
        assert!(worst < 1e-6, "{worst}");
    }

    #[test]
    fn a_session_from_before_the_clean_lows_opens_with_them_off() {
        let params = super::NamPlayerParams::default();
        assert!(!params.clean_lows.value());
        assert_eq!(params.clean_lows_hz.value(), super::DEFAULT_LOWS_HZ);
        let ids: Vec<String> = params.param_map().into_iter().map(|(id, _, _)| id).collect();
        assert_eq!(ids, ["input", "gate", "bass", "middle", "treble", "output", "normalize", "cab", "clean_lows", "clean_lows_hz"]);
    }
}
