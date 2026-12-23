//! Open Polysynth: an eight-voice subtractive synth (VST3 and CLAP). See docs/adr/0001 for the design.

use nice_plug::midi::Key;
use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;

pub mod voice;

use voice::{Stage, Voice, VoiceSettings, Waveform};

/// How many notes can sound at once (ADR 0001, "Voices and polyphony").
pub const VOICES: usize = 8;

/// Allocates the voices, steals one when all are busy, and renders them. Nothing here
/// allocates, so `process` can call it.
pub struct Engine {
    voices: [Voice; VOICES],
    sample_rate: f32,
    next_age: u64,
}

impl Default for Engine {
    fn default() -> Self {
        Self { voices: [Voice::new(); VOICES], sample_rate: 44_100.0, next_age: 0 }
    }
}

impl Engine {
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
    }

    pub fn reset(&mut self) {
        self.voices = [Voice::new(); VOICES];
    }

    pub fn note_on(&mut self, note: u8, velocity: f32) {
        // A note that's already sounding (and not releasing) restarts its voice, so it never doubles.
        let index = self
            .voices
            .iter()
            .position(|v| v.is_active() && v.note == note && !v.is_releasing())
            .or_else(|| self.voices.iter().position(|v| !v.is_active()))
            .or_else(|| self.steal());
        let Some(index) = index else { return };
        self.next_age += 1;
        self.voices[index].start(note, velocity, self.sample_rate, self.next_age);
    }

    pub fn note_off(&mut self, note: u8) {
        for voice in self.voices.iter_mut().filter(|v| v.is_active() && v.note == note) {
            voice.release();
        }
    }

    /// The voice to take over: a releasing one first (the quietest), else the oldest.
    fn steal(&self) -> Option<usize> {
        let releasing = self
            .voices
            .iter()
            .enumerate()
            .filter(|(_, v)| v.is_releasing())
            .min_by(|a, b| a.1.level.total_cmp(&b.1.level))
            .map(|(i, _)| i);
        releasing.or_else(|| self.voices.iter().enumerate().min_by_key(|(_, v)| v.age).map(|(i, _)| i))
    }

    /// One mono sample of every voice, before the output level. The sum is divided by the voice
    /// count, so all eight voices at full level can't clip.
    pub fn render_sample(&mut self, settings: &VoiceSettings) -> f32 {
        let mut sum = 0.0;
        for voice in self.voices.iter_mut() {
            sum += voice.next_sample(settings, self.sample_rate);
        }
        sum / VOICES as f32
    }

    pub fn active_voices(&self) -> usize {
        self.voices.iter().filter(|v| v.stage != Stage::Idle).count()
    }
}

#[derive(Params)]
pub struct PolysynthParams {
    /// 0 sine, 1 saw, 2 square.
    #[id = "waveform"]
    pub waveform: IntParam,
    #[id = "attack"]
    pub attack: FloatParam,
    #[id = "decay"]
    pub decay: FloatParam,
    #[id = "sustain"]
    pub sustain: FloatParam,
    #[id = "release"]
    pub release: FloatParam,
    #[id = "cutoff"]
    pub cutoff: FloatParam,
    #[id = "resonance"]
    pub resonance: FloatParam,
    #[id = "volume"]
    pub volume: FloatParam,
}

fn seconds(name: &'static str, default: f32) -> FloatParam {
    FloatParam::new(
        name,
        default,
        FloatRange::Skewed { min: 0.001, max: 5.0, factor: FloatRange::skew_factor(-2.0) },
    )
    .with_unit(" s")
    .with_value_to_string(formatters::v2s_f32_rounded(3))
}

impl Default for PolysynthParams {
    fn default() -> Self {
        Self {
            waveform: IntParam::new("Waveform", 1, IntRange::Linear { min: 0, max: 2 }),
            attack: seconds("Attack", 0.01),
            decay: seconds("Decay", 0.3),
            sustain: FloatParam::new("Sustain", 0.7, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
            release: seconds("Release", 0.4),
            cutoff: FloatParam::new(
                "Cutoff",
                8_000.0,
                FloatRange::Skewed { min: 20.0, max: 20_000.0, factor: FloatRange::skew_factor(-2.0) },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),
            resonance: FloatParam::new("Resonance", 0.1, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
            volume: FloatParam::new(
                "Volume",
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
        }
    }
}

impl PolysynthParams {
    /// The settings the voices read for this block.
    pub fn voice_settings(&self) -> VoiceSettings {
        VoiceSettings {
            waveform: Waveform::from_index(self.waveform.value()),
            attack: self.attack.value(),
            decay: self.decay.value(),
            sustain: self.sustain.value(),
            release: self.release.value(),
            cutoff: self.cutoff.value(),
            resonance: self.resonance.value(),
        }
    }
}

pub struct Polysynth {
    params: Arc<PolysynthParams>,
    engine: Engine,
}

impl Default for Polysynth {
    fn default() -> Self {
        Self { params: Arc::new(PolysynthParams::default()), engine: Engine::default() }
    }
}

impl Plugin for Polysynth {
    const NAME: &'static str = "Open Polysynth";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "https://github.com/hamelatoire-plugins/open-polysynth";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: None,
        main_output_channels: NonZeroU32::new(2),
        aux_input_ports: &[],
        aux_output_ports: &[],
        names: PortNames {
            layout: Some("Stereo"),
            main_input: None,
            main_output: Some("Main"),
            aux_inputs: &[],
            aux_outputs: &[],
        },
    }];

    const MIDI_INPUT: MidiConfig = MidiConfig::Basic;
    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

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
        self.engine.set_sample_rate(buffer_config.sample_rate);
        true
    }

    fn reset(&mut self) {
        self.engine.reset();
        self.params.volume.smoothed.reset(self.params.volume.value());
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let block_len = buffer.samples();
        let settings = self.params.voice_settings();
        let mut from = 0;

        while let Some(event) = context.next_event() {
            let timing = (event.timing() as usize).min(block_len);
            if timing > from {
                self.render(buffer, from, timing, &settings);
                from = timing;
            }
            match event {
                NoteEvent::NoteOn { key: Key::Number(note), velocity, .. } => {
                    if velocity <= 0.0 {
                        self.engine.note_off(note);
                    } else {
                        self.engine.note_on(note, velocity);
                    }
                }
                NoteEvent::NoteOff { key: Key::Number(note), .. } => self.engine.note_off(note),
                _ => {}
            }
        }
        if block_len > from {
            self.render(buffer, from, block_len, &settings);
        }
        ProcessStatus::KeepAlive
    }
}

impl Polysynth {
    /// Renders samples `from..to` into every output channel, through the output level.
    fn render(&mut self, buffer: &mut Buffer, from: usize, to: usize, settings: &VoiceSettings) {
        for i in from..to {
            let sample = self.engine.render_sample(settings) * self.params.volume.smoothed.next();
            for channel in buffer.as_slice().iter_mut() {
                channel[i] = sample;
            }
        }
    }
}

impl ClapPlugin for Polysynth {
    const CLAP_ID: &'static str = "com.hamelatoire.polysynth";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A simple eight-voice polyphonic synth: sine, saw and square, an ADSR and a low-pass filter");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::Instrument, ClapFeature::Synthesizer, ClapFeature::Stereo];
}

impl Vst3Plugin for Polysynth {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoirePolyS";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Instrument, Vst3SubCategory::Synth];
}

nice_export_clap!(Polysynth);
nice_export_vst3!(Polysynth);

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn settings() -> VoiceSettings {
        VoiceSettings {
            waveform: Waveform::Saw,
            attack: 0.001,
            decay: 0.1,
            sustain: 0.8,
            release: 0.05,
            cutoff: 20_000.0,
            resonance: 0.0,
        }
    }

    fn engine() -> Engine {
        let mut e = Engine::default();
        e.set_sample_rate(SR);
        e
    }

    #[test]
    fn silent_with_no_notes() {
        let mut e = engine();
        for _ in 0..1000 {
            assert_eq!(e.render_sample(&settings()), 0.0);
        }
    }

    #[test]
    fn a_note_sounds_then_returns_to_silence_after_release() {
        let mut e = engine();
        let s = settings();
        e.note_on(60, 1.0);
        let mut peak = 0.0f32;
        for _ in 0..(SR as usize / 4) {
            peak = peak.max(e.render_sample(&s).abs());
        }
        assert!(peak > 0.1, "the note should be audible, peak {peak}");
        e.note_off(60);
        for _ in 0..(SR as usize) {
            e.render_sample(&s);
        }
        assert_eq!(e.active_voices(), 0, "released voices should go idle");
        assert_eq!(e.render_sample(&s), 0.0);
    }

    #[test]
    fn output_stays_bounded_with_every_voice_busy_and_resonance_high() {
        let mut e = engine();
        let s = VoiceSettings { resonance: 0.98, ..settings() };
        for note in 40..(40 + VOICES as u8 + 6) {
            e.note_on(note, 1.0);
        }
        for _ in 0..(SR as usize / 2) {
            let x = e.render_sample(&s);
            assert!(x.is_finite());
            assert!(x.abs() <= 1.0, "the sum of the voices should stay in full scale: {x}");
        }
    }

    #[test]
    fn the_ninth_note_steals_the_oldest_voice_instead_of_being_dropped() {
        let mut e = engine();
        for note in 40..(40 + VOICES as u8) {
            e.note_on(note, 1.0);
        }
        assert_eq!(e.active_voices(), VOICES);
        e.note_on(100, 1.0);
        assert_eq!(e.active_voices(), VOICES);
        assert!(e.voices.iter().any(|v| v.is_active() && v.note == 100));
        assert!(!e.voices.iter().any(|v| v.is_active() && v.note == 40));
    }

    #[test]
    fn a_repeated_note_restarts_its_voice_rather_than_doubling() {
        let mut e = engine();
        e.note_on(60, 1.0);
        e.note_on(60, 1.0);
        assert_eq!(e.active_voices(), 1);
    }

    #[test]
    fn a_sine_sounds_at_the_note_pitch() {
        // A4 is 440 Hz. The count runs over samples 4800 to the end of the second (0.9 s), so
        // about 440 * 0.9 = 396 upward zero crossings.
        let mut v = Voice::new();
        let s = VoiceSettings { waveform: Waveform::Sine, sustain: 1.0, ..settings() };
        v.start(69, 1.0, SR, 1);
        let mut last = 0.0f32;
        let mut crossings = 0;
        for i in 0..(SR as usize) {
            let x = v.next_sample(&s, SR);
            if i > 4800 && last < 0.0 && x >= 0.0 {
                crossings += 1;
            }
            last = x;
        }
        let expected = (440.0 * (SR as f64 - 4800.0) / SR as f64).round() as i32;
        assert!((crossings - expected).abs() <= 3, "A4 should cross upward about {expected} times in that window, got {crossings}");
    }

    #[test]
    fn a_low_cutoff_takes_the_top_off_a_saw() {
        // The second difference emphasises high frequencies, so its energy relative to the
        // signal's energy measures how much top is left. A 1 kHz saw has many harmonics.
        let top_share = |cutoff: f32| {
            let mut v = Voice::new();
            let s = VoiceSettings { cutoff, sustain: 1.0, attack: 0.001, ..settings() };
            v.start(84, 1.0, SR, 1);
            let (mut signal, mut top, mut x1, mut x2) = (0.0f64, 0.0f64, 0.0f32, 0.0f32);
            for n in 0..(SR as usize / 2) {
                let x = v.next_sample(&s, SR);
                if n > 2400 {
                    signal += (x * x) as f64;
                    let d = (x - 2.0 * x1 + x2) as f64;
                    top += d * d;
                }
                x2 = x1;
                x1 = x;
            }
            top / signal
        };
        assert!(top_share(300.0) < top_share(20_000.0) * 0.2);
    }

    /// clap-validator's `param-conversions`, over more values.
    #[test]
    fn every_parameter_text_round_trips() {
        let params = PolysynthParams::default();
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
