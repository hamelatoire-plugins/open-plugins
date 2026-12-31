//! A MIDI instrument for user-provided SoundFont 2 banks.

use crate::loader::{BankEngine, Loader};
use nice_plug::midi::{Channel, Key};
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

mod editor;
mod loader;
#[cfg(test)]
mod test_bank;

/// The plugin's saved path and preset selection, plus its output level.
#[derive(Params)]
pub struct SoundFontParams {
    /// The bank is a user file, so only its path is saved in the project.
    #[persist = "soundfont-path"]
    pub path: Mutex<String>,
    /// The selected bank and program packed as `(bank << 8) | program`.
    #[persist = "soundfont-preset"]
    pub preset: Arc<AtomicU32>,
    /// Output level after the SoundFont synthesizer.
    #[id = "volume"]
    pub volume: FloatParam,
    /// Reverb added to what the bank's zones send, from 0 to 1.
    #[id = "reverb"]
    pub reverb: FloatParam,
    /// Chorus added to what the bank's zones send, from 0 to 1.
    #[id = "chorus"]
    pub chorus: FloatParam,
}

/// The MIDI controllers the synth takes its reverb and chorus sends from.
const REVERB_CC: i32 = 0x5B;
const CHORUS_CC: i32 = 0x5D;
/// The synth's own sends, out of 127, which the defaults keep.
const DEFAULT_SENDS: [i32; 2] = [40, 0];
/// In `last_sends`, so the next block sends them again.
const NOT_SENT: [i32; 2] = [-1; 2];

/// An effect's amount, from 0 to 1. The synth glides to a new one, so it needs no smoother.
fn send_param(name: &str, default: i32) -> FloatParam {
    FloatParam::new(name, default as f32 / 127.0, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_unit("%")
        .with_value_to_string(formatters::v2s_f32_percentage(0))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

impl SoundFontParams {
    /// The reverb and chorus sends, as MIDI controller values.
    fn sends(&self) -> [i32; 2] {
        [&self.reverb, &self.chorus].map(|param| (param.value() * 127.0).round() as i32)
    }
}

impl Default for SoundFontParams {
    fn default() -> Self {
        Self {
            path: Mutex::new(String::new()),
            preset: Arc::new(AtomicU32::new(0)),
            volume: FloatParam::new(
                "Level",
                util::db_to_gain(-6.0),
                FloatRange::Skewed {
                    min: util::db_to_gain(-60.0),
                    max: util::db_to_gain(6.0),
                    factor: FloatRange::gain_skew_factor(-60.0, 6.0),
                },
            )
            .with_smoother(SmoothingStyle::Logarithmic(20.0))
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_gain_to_db(1))
            .with_string_to_value(formatters::s2v_f32_gain_to_db()),
            reverb: send_param("Reverb", DEFAULT_SENDS[0]),
            chorus: send_param("Chorus", DEFAULT_SENDS[1]),
        }
    }
}

/// A MIDI-controlled SoundFont instrument.
pub struct SoundFontPlayer {
    params: Arc<SoundFontParams>,
    loader: Arc<Loader>,
    editor_state: Arc<EguiEditorState>,
    engine: Option<Box<BankEngine>>,
    retired: Option<Box<BankEngine>>,
    last_preset: u32,
    last_sends: [i32; 2],
}

impl Default for SoundFontPlayer {
    fn default() -> Self {
        let params = Arc::new(SoundFontParams::default());
        Self {
            loader: Arc::new(Loader::new(params.clone())),
            params,
            editor_state: editor::default_state(),
            engine: None,
            retired: None,
            last_preset: u32::MAX,
            last_sends: NOT_SENT,
        }
    }
}

impl SoundFontPlayer {
    fn swap_engine(&mut self) {
        if let Some(old) = self.retired.take() {
            if let Err(old) = self.loader.mailbox.retire(old) {
                self.retired = Some(old);
            }
        }
        if self.retired.is_some() {
            return;
        }
        if let Some(new) = self.loader.mailbox.take() {
            if let Some(old) = self.engine.replace(new) {
                if let Err(old) = self.loader.mailbox.retire(old) {
                    self.retired = Some(old);
                }
            }
            self.last_preset = u32::MAX;
            self.last_sends = NOT_SENT;
        }
    }

    /// Sets the effects on every channel when a knob moves, so a controller on one channel holds
    /// until then.
    fn apply_sends(&mut self) {
        let sends = self.params.sends();
        if sends == self.last_sends {
            return;
        }
        let Some(synth) = self.engine.as_mut().and_then(|engine| engine.synth.as_mut()) else { return };
        for (index, cc) in [REVERB_CC, CHORUS_CC].into_iter().enumerate() {
            if sends[index] != self.last_sends[index] {
                for channel in 0..rustysynth::Synthesizer::CHANNEL_COUNT as i32 {
                    synth.process_midi_message(channel, 0xB0, cc, sends[index]);
                }
            }
        }
        self.last_sends = sends;
    }

    fn apply_preset(&mut self) {
        let selected = self.params.preset.load(Ordering::Relaxed);
        if selected == self.last_preset {
            return;
        }
        let bank = ((selected >> 8) & 0xffff) as u16;
        let program = (selected & 0xff) as u8;
        if let Some(engine) = self.engine.as_mut() {
            engine.select(bank, program);
            self.last_preset = selected;
        }
    }

    fn render(&mut self, buffer: &mut Buffer, from: usize, to: usize) {
        let Some(engine) = self.engine.as_mut() else {
            for channels in buffer.as_slice().iter_mut() {
                channels[from..to].fill(0.0);
            }
            return;
        };
        let channels = buffer.as_slice();
        if channels.len() < 2 {
            if let Some(left) = channels.first_mut() {
                left[from..to].fill(0.0);
            }
            return;
        }
        let (left, right) = channels.split_at_mut(1);
        let left = &mut left[0][from..to];
        let right = &mut right[0][from..to];
        if let Some(synth) = engine.synth.as_mut() {
            synth.render(left, right);
            for (l, r) in left.iter_mut().zip(right.iter_mut()) {
                let gain = self.params.volume.smoothed.next();
                *l *= gain;
                *r *= gain;
            }
        } else {
            left.fill(0.0);
            right.fill(0.0);
        }
    }
}

impl Plugin for SoundFontPlayer {
    const NAME: &'static str = "Open SoundFont Player";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "https://github.com/hamelatoire-plugins/open-plugins";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: None,
        main_output_channels: NonZeroU32::new(2),
        aux_input_ports: &[],
        aux_output_ports: &[],
        names: PortNames { layout: Some("Stereo"), main_input: None, main_output: Some("Main"), aux_inputs: &[], aux_outputs: &[] },
    }];

    const MIDI_INPUT: MidiConfig = MidiConfig::MidiCCs;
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
            Task::Load => loader.run(),
        })
    }

    fn editor(&mut self, executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        editor::create(self.editor_state.clone(), self.params.clone(), self.loader.clone(), executor)
    }

    fn activate(&mut self, _layout: &AudioIOLayout, config: &BufferConfig, context: &mut impl ActivateContext<Self>) -> bool {
        self.loader.sample_rate.store(config.sample_rate, Ordering::Relaxed);
        // `activate` runs away from the audio thread. Load a restored bank here so the first
        // block can play even when the host never opens the editor.
        self.engine = None;
        self.retired = None;
        self.loader.mailbox.collect();
        context.execute(Task::Load);
        self.engine = self.loader.mailbox.take();
        self.loader.mailbox.collect();
        self.last_preset = u32::MAX;
        self.last_sends = NOT_SENT;
        true
    }

    fn reset(&mut self) {
        if let Some(engine) = self.engine.as_mut() {
            engine.reset();
        }
        // The next block selects the instrument and sets the effects again.
        self.last_preset = u32::MAX;
        self.last_sends = NOT_SENT;
        self.params.volume.smoothed.reset(self.params.volume.value());
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        self.swap_engine();
        self.apply_preset();
        self.apply_sends();
        let block_len = buffer.samples();
        let mut from = 0;
        while let Some(event) = context.next_event() {
            let to = (event.timing() as usize).min(block_len);
            if to > from {
                self.render(buffer, from, to);
                from = to;
            }
            match event {
                NoteEvent::NoteOn { channel: Channel::Number(channel), key: Key::Number(note), velocity, .. } => {
                    let velocity = (velocity * 127.0).round() as i32;
                    let command = if velocity == 0 { 0x80 } else { 0x90 };
                    if let Some(synth) = self.engine.as_mut().and_then(|engine| engine.synth.as_mut()) {
                        synth.process_midi_message(channel as i32, command, note as i32, velocity);
                    }
                }
                NoteEvent::NoteOff { channel: Channel::Number(channel), key: Key::Number(note), .. }
                | NoteEvent::Choke { channel: Channel::Number(channel), key: Key::Number(note), .. } => {
                    if let Some(synth) = self.engine.as_mut().and_then(|engine| engine.synth.as_mut()) {
                        synth.process_midi_message(channel as i32, 0x80, note as i32, 0);
                    }
                }
                NoteEvent::MidiCC { channel, cc, value, .. } => {
                    if let Some(synth) = self.engine.as_mut().and_then(|engine| engine.synth.as_mut()) {
                        synth.process_midi_message(channel as i32, 0xB0, cc as i32, (value * 127.0).round() as i32);
                    }
                }
                NoteEvent::MidiProgramChange { channel, program, .. } => {
                    if let Some(synth) = self.engine.as_mut().and_then(|engine| engine.synth.as_mut()) {
                        synth.process_midi_message(channel as i32, 0xC0, program as i32, 0);
                    }
                }
                NoteEvent::MidiPitchBend { channel, value, .. } => {
                    let bend = (value.clamp(0.0, 1.0) * 16_383.0).round() as i32;
                    if let Some(synth) = self.engine.as_mut().and_then(|engine| engine.synth.as_mut()) {
                        synth.process_midi_message(channel as i32, 0xE0, bend & 0x7f, (bend >> 7) & 0x7f);
                    }
                }
                _ => {}
            }
        }
        if block_len > from {
            self.render(buffer, from, block_len);
        }
        ProcessStatus::KeepAlive
    }
}

/// Work requested by the editor.
#[derive(Clone, Copy, Debug)]
pub enum Task {
    /// Read the selected bank and build a new synth.
    Load,
}

impl ClapPlugin for SoundFontPlayer {
    const CLAP_ID: &'static str = "com.hamelatoire.soundfont-player";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("A MIDI instrument for user-provided SoundFont 2 banks");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::Instrument, ClapFeature::Sampler];
}

impl Vst3Plugin for SoundFontPlayer {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireSf2__";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Instrument, Vst3SubCategory::Sampler];
}

nice_export_clap!(SoundFontPlayer);
nice_export_vst3!(SoundFontPlayer);

#[cfg(test)]
conformance::conforms!(SoundFontPlayer);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_effects_start_at_the_synths_own_sends() {
        assert_eq!(SoundFontParams::default().sends(), DEFAULT_SENDS);
    }

    /// The plugin with the test bank loaded and `preset` selected. `name` is the file's own, as the
    /// tests run at the same time.
    fn with_the_test_bank(name: &str, preset: u32) -> SoundFontPlayer {
        let path = std::env::temp_dir().join(format!("soundfont-player-{name}-{}.sf2", std::process::id()));
        std::fs::write(&path, test_bank::bytes()).unwrap();
        let mut plugin = SoundFontPlayer::default();
        *plugin.params.path.lock().unwrap() = path.to_str().unwrap().to_owned();
        plugin.params.preset.store(preset, Ordering::Relaxed);
        plugin.loader.run();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(plugin.loader.status.lock().unwrap().error, None);
        plugin.swap_engine();
        plugin
    }

    /// A note from the first sample, rendered `block` samples at a time.
    fn play(plugin: &mut SoundFontPlayer, left: &mut [f32], right: &mut [f32], block: usize) {
        plugin.swap_engine();
        plugin.apply_preset();
        plugin.apply_sends();
        let synth = plugin.engine.as_mut().unwrap().synth.as_mut().unwrap();
        synth.process_midi_message(0, 0x90, 69, 100);
        for (left, right) in left.chunks_mut(block).zip(right.chunks_mut(block)) {
            synth.render(left, right);
        }
    }

    fn note(plugin: &mut SoundFontPlayer, block: usize) -> Vec<f32> {
        let (mut left, mut right) = (vec![0.0; 9_600], vec![0.0; 9_600]);
        play(plugin, &mut left, &mut right, block);
        left
    }

    #[test]
    fn a_reset_keeps_the_selected_instrument() {
        let mut plugin = with_the_test_bank("reset", 5);
        let before = note(&mut plugin, 512);
        assert!(before.iter().any(|x| x.abs() > 0.01), "the bank is silent");
        Plugin::reset(&mut plugin);
        assert_eq!(note(&mut plugin, 512), before);
        assert_ne!(note(&mut with_the_test_bank("other", 0), 512), before, "both instruments sound the same");
    }

    #[test]
    fn a_bank_sounds_the_same_at_any_block_size() {
        let whole = note(&mut with_the_test_bank("whole", 5), 512);
        for block in [1, 37, 64, 4_096] {
            assert_eq!(note(&mut with_the_test_bank(&format!("block-{block}"), 5), block), whole, "{block} samples at a time");
        }
    }

    #[test]
    fn playing_a_bank_never_allocates() {
        let mut plugin = with_the_test_bank("allocations", 5);
        let (mut left, mut right) = (vec![0.0; 9_600], vec![0.0; 9_600]);
        nice_assert_no_alloc::assert_no_alloc(|| {
            play(&mut plugin, &mut left, &mut right, 512);
            Plugin::reset(&mut plugin);
            play(&mut plugin, &mut left, &mut right, 512);
        });
    }
}
