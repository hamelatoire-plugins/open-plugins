use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;

pub mod correlation;

use correlation::Correlation;

#[derive(Params)]
pub struct CorrelationParams {}

/// The audio thread writes the reading here; the editor will read it. Skeleton only: no editor yet.
pub struct CorrelationMeter {
    params: Arc<CorrelationParams>,
    correlation: Option<Correlation>,
    pub reading: AtomicF32,
}

impl Default for CorrelationMeter {
    fn default() -> Self {
        Self {
            params: Arc::new(CorrelationParams {}),
            correlation: None,
            reading: AtomicF32::new(0.0),
        }
    }
}

impl Plugin for CorrelationMeter {
    const NAME: &'static str = "Open Correlation Meter";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: NonZeroU32::new(2),
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];

    // No editor yet (PR 3); nice-plug's `()` editor means none.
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
        self.correlation = Some(Correlation::new(buffer_config.sample_rate as f64));
        true
    }

    fn reset(&mut self) {
        if let Some(c) = self.correlation.as_mut() {
            c.reset();
        }
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let Some(c) = self.correlation.as_mut() else {
            return ProcessStatus::Normal;
        };
        // Non-finite input is silence.
        for sample in buffer.as_slice().iter_mut().flat_map(|channel| channel.iter_mut()) {
            if !sample.is_finite() {
                *sample = 0.0;
            }
        }
        // Otherwise the audio passes through untouched; the meter only listens.
        for mut samples in buffer.iter_samples() {
            let mut it = samples.iter_mut();
            let l = it.next().map(|s| *s).unwrap_or(0.0);
            let r = it.next().map(|s| *s).unwrap_or(l);
            c.push(l, r);
        }
        self.reading.store(c.value(), std::sync::atomic::Ordering::Relaxed);
        ProcessStatus::Normal
    }
}

impl ClapPlugin for CorrelationMeter {
    const CLAP_ID: &'static str = "com.hamelatoire.correlation";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A stereo correlation and true-peak meter");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Analyzer,
        ClapFeature::Utility,
        ClapFeature::Stereo,
    ];
}

impl Vst3Plugin for CorrelationMeter {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireCorrl";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[
        Vst3SubCategory::Fx,
        Vst3SubCategory::Analyzer,
        Vst3SubCategory::Tools,
    ];
}

nice_export_clap!(CorrelationMeter);
nice_export_vst3!(CorrelationMeter);

#[cfg(test)]
conformance::conforms!(CorrelationMeter);
