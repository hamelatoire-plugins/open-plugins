use super::*;
use nice_plug::context::process::{SendEventError, Transport};
use nice_plug::context::PluginApi;
use std::cell::Cell;

const SR: f32 = 48_000.0;
/// The plugin's latency at `SR`.
const MAX: usize = 480;

/// What the plugin sees of the host.
struct Context {
    transport: Transport,
    latency: Cell<Option<u32>>,
}

impl ActivateContext<PhaseAlignment> for Context {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Clap
    }
    fn execute(&self, _: ()) {}
    fn set_latency_samples(&self, samples: u32) {
        self.latency.set(Some(samples));
    }
    fn set_current_voice_capacity(&self, _: u32) {}
}

impl ProcessContext<PhaseAlignment> for Context {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Clap
    }
    fn execute_background(&self, _: ()) {}
    fn execute_gui(&self, _: ()) {}
    fn transport(&self) -> &Transport {
        &self.transport
    }
    fn next_event(&mut self) -> Option<NoteEvent<()>> {
        None
    }
    fn try_send_event(&mut self, _: NoteEvent<()>) -> Result<(), (NoteEvent<()>, SendEventError)> {
        Ok(())
    }
    fn set_latency_samples(&self, _: u32) {
        panic!("the latency is only reported from activate");
    }
    fn request_restart(&self) {}
    fn set_current_voice_capacity(&self, _: u32) {}
}

struct Host {
    plugin: PhaseAlignment,
    context: Context,
    blocks: &'static [usize],
}

impl Host {
    /// A plugin not yet activated, so a session can be loaded into it first.
    fn new(blocks: &'static [usize]) -> Self {
        Self { plugin: PhaseAlignment::default(), context: Context { transport: Transport::new(SR), latency: Cell::new(None) }, blocks }
    }

    fn active(blocks: &'static [usize]) -> Self {
        let mut host = Self::new(blocks);
        host.activate();
        host
    }

    fn activate(&mut self) {
        let config = BufferConfig { sample_rate: SR, min_buffer_size: None, max_buffer_size: 512, process_mode: ProcessMode::Realtime };
        assert!(self.plugin.activate(&stereo(), &config, &mut self.context));
        self.plugin.reset();
    }

    /// Plays both channels in the host's block sizes, and returns what comes out.
    fn play(&mut self, a: &[f32], b: &[f32]) -> [Vec<f32>; 2] {
        let (mut a, mut b) = (a.to_vec(), b.to_vec());
        let mut at = 0;
        for &size in self.blocks.iter().cycle() {
            let end = (at + size).min(a.len());
            let mut buffer = Buffer::default();
            // SAFETY: both slices are `end - at` long and outlive the buffer.
            unsafe { buffer.set_slices(end - at, |slices| slices.extend([&mut a[at..end], &mut b[at..end]])) };
            let mut aux = AuxiliaryBuffers { inputs: &mut [], outputs: &mut [] };
            nice_assert_no_alloc::assert_no_alloc(|| self.plugin.process(&mut buffer, &mut aux, &mut self.context));
            at = end;
            if at == a.len() {
                return [a, b];
            }
        }
        unreachable!("the block sizes repeat for ever")
    }
}

/// Plays `samples` of both channels, a function of the sample, through a new plugin whose controls are set.
pub fn play_through(plugin: &mut PhaseAlignment, samples: usize, input: impl Fn(usize) -> [f32; 2]) {
    let mut host = Host::new(BLOCKS);
    std::mem::swap(&mut host.plugin, plugin);
    host.activate();
    let (a, b): (Vec<f32>, Vec<f32>) = (0..samples).map(|i| input(i).into()).unzip();
    if samples > 0 {
        host.play(&a, &b);
    }
    std::mem::swap(&mut host.plugin, plugin);
}

/// Sets a parameter as the host's automation does.
fn set<T: Param>(param: &T, value: T::Plain) {
    // SAFETY: the parameter outlives the call, and nothing else uses it.
    unsafe { param.as_ptr()._internal_set_normalized_value(param.preview_normalized(value)) };
}

fn noise(len: usize, mut seed: u32) -> Vec<f32> {
    (0..len)
        .map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((seed >> 8) as f32 / (1u32 << 23) as f32 - 1.0) * 0.5
        })
        .collect()
}

/// `x` arriving `by` samples late, times `gain`.
fn late(x: &[f32], by: usize, gain: f32) -> Vec<f32> {
    std::iter::repeat_n(0.0, by).chain(x.iter().map(|x| x * gain)).take(x.len()).collect()
}

fn largest_gap(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
}

const BLOCKS: &[usize] = &[512];

#[test]
fn auto_lines_up_two_channels_whichever_is_late() {
    let source = noise(80_000, 1);
    for (by_a, by_b) in [(0, 100), (100, 0), (0, 0)] {
        let mut host = Host::active(BLOCKS);
        set(&host.plugin.params.auto, true);
        let [a, b] = host.play(&late(&source, by_a, 1.0), &late(&source, by_b, -1.0));
        let end = 60_000..;
        assert_eq!(largest_gap(&a[end.clone()], &b[end]), 0.0, "A {by_a} late and B {by_b} late");
        assert!(host.plugin.params.found.get().is_some_and(|f| f.invert));
        // The earlier of the two comes out at the latency the host was told, and the later one with it.
        assert_eq!(a[60_000..], late(&source, MAX, 1.0)[60_000..]);
    }
}

#[test]
fn until_it_finds_something_auto_leaves_the_channels_alone() {
    let (a, b) = (noise(120_000, 2), noise(120_000, 99_999));
    let mut host = Host::active(BLOCKS);
    set(&host.plugin.params.auto, true);
    set(&host.plugin.params.delay, 5.0);
    assert_eq!(host.play(&a, &b), [late(&a, MAX, 1.0), late(&b, MAX, 1.0)]);
    assert_eq!(host.plugin.params.found.get(), None);
}

#[test]
fn the_block_size_never_changes_the_search_or_the_sound() {
    let source = noise(80_000, 3);
    let mut heard = [BLOCKS, &[37, 100, 1, 64, 256]].map(|blocks| {
        let mut host = Host::active(blocks);
        set(&host.plugin.params.auto, true);
        set(&host.plugin.params.phase, -90.0);
        host.play(&source, &late(&source, 77, -0.5))
    });
    let mixed = heard[1].each_mut().map(std::mem::take);
    assert_eq!(heard[0], mixed);
}

#[test]
fn a_session_opens_with_what_auto_found_and_does_not_search_again() {
    let source = noise(60_000, 4);
    let mut first = Host::active(BLOCKS);
    set(&first.plugin.params.auto, true);
    first.play(&source, &late(&source, 50, -1.0));
    let saved = first.plugin.params.serialize_fields();
    let found = first.plugin.params.found.get();
    assert_eq!(found, Some(Found { delay_ms: -50.0 * 1000.0 / SR, invert: true }));

    // Once before the plugin starts, and once into a plugin that's playing.
    for playing in [false, true] {
        let mut second = Host::new(BLOCKS);
        if playing {
            second.activate();
            second.play(&source[..512], &source[..512]);
        }
        second.plugin.params.deserialize_fields(&saved);
        set(&second.plugin.params.auto, true);
        if !playing {
            second.activate();
        }
        // The next sound lines up differently, but the session's result stands from the start.
        let [a, b] = second.play(&source, &late(&source, 50, -1.0));
        assert_eq!(second.plugin.params.found.get(), found);
        assert_eq!(largest_gap(&a[2_000..], &b[2_000..]), 0.0, "playing: {playing}");
    }
}

#[test]
fn turning_auto_off_and_on_searches_again() {
    let source = noise(60_000, 5);
    let mut host = Host::active(BLOCKS);
    set(&host.plugin.params.auto, true);
    host.play(&source, &late(&source, 50, 1.0));
    set(&host.plugin.params.auto, false);
    host.play(&source[..512], &source[..512]);
    set(&host.plugin.params.auto, true);
    host.play(&source, &late(&source, 20, -1.0));
    assert_eq!(host.plugin.params.found.get(), Some(Found { delay_ms: -20.0 * 1000.0 / SR, invert: true }));
}

#[test]
fn the_controls_hold_b_back_and_flip_it() {
    let source = noise(4_000, 6);
    let mut host = Host::active(BLOCKS);
    set(&host.plugin.params.delay, 2.0);
    set(&host.plugin.params.invert, true);
    let [a, b] = host.play(&source, &source);
    assert_eq!(host.context.latency.get(), Some(MAX as u32));
    assert_eq!(a, late(&source, MAX - 96, 1.0));
    assert_eq!(b, late(&source, MAX, -1.0));
}

#[test]
fn a_change_fades_instead_of_clicking() {
    let note: Vec<f32> = (0..20_000).map(|i| 0.5 * (std::f32::consts::TAU * 50.0 * i as f32 / SR).sin()).collect();
    let mut host = Host::active(BLOCKS);
    let mut heard = host.play(&note[..10_240], &note[..10_240])[1].clone();
    set(&host.plugin.params.invert, true);
    set(&host.plugin.params.delay, 4.0);
    heard.extend_from_slice(&host.play(&note[10_240..], &note[10_240..])[1]);
    let jump = heard.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    // The note itself moves 0.0033 a sample, and the fade between its two ends 0.0021.
    assert!(jump < 0.006, "a jump of {jump}");
}

#[test]
fn a_broken_saved_result_is_kept_within_range() {
    let source = noise(2_000, 7);
    for delay_ms in [f32::MAX, f32::MIN, f32::NAN] {
        let mut host = Host::new(BLOCKS);
        host.plugin.params.found.put(Some(Found { delay_ms, invert: false }));
        set(&host.plugin.params.auto, true);
        host.activate();
        let [a, b] = host.play(&source, &source);
        assert!(a.iter().chain(&b).all(|x| x.is_finite()));
    }
}

/// Notes and harmonics of a bass, in Hz. They're whole, so one second holds whole cycles of each.
const TONES: [f32; 14] = [41.0, 49.0, 55.0, 65.0, 82.0, 98.0, 123.0, 165.0, 220.0, 294.0, 392.0, 587.0, 880.0, 1_320.0];

/// The level and the phase in radians of `frequency_hz` in the last second of `x`.
fn tone(x: &[f32], frequency_hz: f32) -> (f64, f64) {
    let last = &x[x.len() - SR as usize..];
    let step = std::f64::consts::TAU * f64::from(frequency_hz) / f64::from(SR);
    let (re, im) = last.iter().enumerate().fold((0.0, 0.0), |(re, im), (i, &x)| {
        let (sin, cos) = (step * i as f64).sin_cos();
        (re + f64::from(x) * sin, im + f64::from(x) * cos)
    });
    (re.hypot(im) * 2.0 / f64::from(SR), im.atan2(re))
}

/// Two seconds of `TONES`, each at the level and the phase `shape` gives it.
fn tones(shape: impl Fn(f64) -> (f64, f64)) -> Vec<f32> {
    let mut out = vec![0.0; 2 * SR as usize];
    for tone in TONES.map(f64::from) {
        let (level, phase) = shape(tone);
        let step = std::f64::consts::TAU * tone / f64::from(SR);
        out.iter_mut().enumerate().for_each(|(i, x)| *x += (0.05 * level * (step * i as f64 + phase).sin()) as f32);
    }
    out
}

/// An amp and its cabinet: a coupling capacitor at 30 Hz, a cabinet that falls away below 60 Hz and
/// a speaker that does above 4 kHz, heard 1.2 ms late. Its phase is ahead in the lows only.
fn amp(tone: f64) -> (f64, f64) {
    let (coupling, box_, cone, q) = (30.0 / tone, 60.0 / tone, tone / 4_000.0, 0.9);
    let level = 1.0 / (coupling.hypot(1.0) * (1.0 - box_ * box_).hypot(box_ / q) * cone.hypot(1.0));
    let phase = coupling.atan() + (box_ / q).atan2(1.0 - box_ * box_) - cone.atan() - std::f64::consts::TAU * tone * 0.0012;
    (level, phase)
}

/// The most any of `TONES` loses in dB when the channels are summed, against both in step, with `b`
/// played another `lag` samples late.
fn worst_loss(a: &[(f64, f64)], b: &[(f64, f64)], lag: f64, invert: bool) -> f64 {
    let losses = TONES.iter().zip(a.iter().zip(b)).map(|(&tone, (a, b))| {
        let turn = if invert { std::f64::consts::PI } else { 0.0 } - std::f64::consts::TAU * f64::from(tone) * lag / f64::from(SR);
        let (sin, cos) = (b.1 + turn - a.1).sin_cos();
        -20.0 * ((a.0 + b.0 * cos).hypot(b.0 * sin) / (a.0 + b.0)).log10()
    });
    losses.fold(0.0, f64::max)
}

#[test]
fn a_di_lines_up_with_an_amp_that_no_delay_can_match() {
    let (amp, di) = (tones(amp), tones(|_| (1.0, 0.0)));
    let spectra = |[a, b]: [Vec<f32>; 2]| [a, b].map(|x| TONES.map(|f| tone(&x, f)));

    let [a, b] = spectra(Host::active(BLOCKS).play(&amp, &di));
    let delays = (-(MAX as isize)..=MAX as isize).flat_map(|lag| [(lag as f64, false), (lag as f64, true)]);
    let alone = delays.map(|(lag, invert)| worst_loss(&a, &b, lag, invert)).fold(f64::INFINITY, f64::min);
    assert!(alone > 4.0, "the best delay and polarity lose only {alone} dB");

    let mut host = Host::active(BLOCKS);
    set(&host.plugin.params.delay, 1.19);
    set(&host.plugin.params.phase, 54.0);
    set(&host.plugin.params.phase_frequency, 166.0);
    let [a, b] = spectra(host.play(&amp, &di));
    let turned = worst_loss(&a, &b, 0.0, false);
    assert!(turned < 0.5, "with the phase turned it still loses {turned} dB");
}

/// Ahead turns B and leaves A alone, and behind the other way round, at the same level.
#[test]
fn the_phase_turns_b_ahead_of_a_or_behind_it() {
    let source = tones(|_| (1.0, 0.0));
    for degrees in [-150.0, -45.0, 45.0, 150.0] {
        let mut host = Host::active(BLOCKS);
        set(&host.plugin.params.phase, degrees);
        set(&host.plugin.params.phase_frequency, 82.0);
        let frequency = f64::from(host.plugin.params.phase_frequency.value());
        let [a, b] = host.play(&source, &source);
        for f in TONES {
            let (a, b) = (tone(&a, f), tone(&b, f));
            let corner = frequency * f64::from(degrees / 2.0).to_radians().tan();
            let expected = 2.0 * (corner / f64::from(f)).atan();
            let error = (b.1 - a.1 - expected).sin().abs().to_degrees();
            assert!(error < 0.5 && (b.1 - a.1 - expected).cos() > 0.0, "{f} Hz is {error} degrees off, turned {degrees}");
            assert!((20.0 * (b.0 / a.0).log10()).abs() < 0.01, "{f} Hz changes level, turned {degrees}");
        }
        let untouched = if degrees > 0.0 { &a } else { &b };
        assert_eq!(untouched[4_000..], late(&source, MAX, 1.0)[4_000..]);
    }
}

#[test]
fn no_turn_is_bit_exact_whatever_the_frequency_even_after_one() {
    let source = noise(20_480, 8);
    let mut host = Host::active(BLOCKS);
    set(&host.plugin.params.phase_frequency, 700.0);
    let through = late(&source, MAX, 1.0);
    assert_eq!(host.play(&source, &source), [through.clone(), through.clone()]);

    for degrees in [120.0, -120.0] {
        set(&host.plugin.params.phase, degrees);
        host.play(&source, &source);
        set(&host.plugin.params.phase, 0.0);
        let heard = host.play(&source, &source);
        heard.iter().for_each(|x| assert_eq!(x[2_000..], through[2_000..]));
    }
}

#[test]
fn moving_the_phase_never_clicks() {
    let note: Vec<f32> = (0..96_000).map(|i| 0.5 * (std::f32::consts::TAU * 50.0 * i as f32 / SR).sin()).collect();
    let mut host = Host::active(BLOCKS);
    let mut heard = [Vec::new(), Vec::new()];
    for (i, block) in note.chunks(512).enumerate() {
        // From one end to the other, through 0, then in leaps, with the frequency moving too.
        let degrees = if i < 90 { 4.0 * i as f32 - 180.0 } else { [180.0, -90.0, 0.0, 30.0, -180.0][i / 4 % 5] };
        set(&host.plugin.params.phase, degrees);
        set(&host.plugin.params.phase_frequency, 20.0 + 5.0 * i as f32);
        for (heard, played) in heard.iter_mut().zip(host.play(block, block)) {
            heard.extend(played);
        }
    }
    // The delay lines start from silence, and the filters with them.
    for channel in heard {
        let jump = channel[MAX..].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        // The same limit as `a_change_fades_instead_of_clicking`.
        assert!(jump < 0.006, "a jump of {jump}");
    }
}

#[test]
fn auto_leaves_the_phase_to_its_control() {
    let source = noise(80_000, 9);
    let play = |degrees| {
        let mut host = Host::active(BLOCKS);
        set(&host.plugin.params.auto, true);
        set(&host.plugin.params.phase, degrees);
        let heard = host.play(&source, &late(&source, 50, -1.0));
        (host.plugin.params.found.get(), heard)
    };
    let ((found, [a, b]), (found_turned, [a_turned, b_turned])) = (play(0.0), play(90.0));
    assert_eq!(found, Some(Found { delay_ms: -50.0 * 1000.0 / SR, invert: true }));
    assert_eq!(found, found_turned);
    assert_eq!(a, a_turned);
    assert!(largest_gap(&b[60_000..], &b_turned[60_000..]) > 0.01);
}

#[test]
fn how_well_auto_matched_is_shown_until_a_session_brings_another_result() {
    let source = noise(150_000, 1);
    let mut host = Host::active(BLOCKS);
    set(&host.plugin.params.auto, true);
    host.play(&source, &late(&source, 100, -1.0));
    assert!(host.plugin.shared.matched().is_some_and(|x| x < -0.99));
    let (held_back_ms, inverted) = host.plugin.shared.in_use();
    assert!((held_back_ms + 100.0 * 1000.0 / SR).abs() < 1e-3 && inverted, "{held_back_ms} ms");
    let [before, after] = host.plugin.shared.together().map(Option::unwrap);
    assert!(before.correlation.abs() < 0.1 && after.correlation > 0.99, "{before:?} {after:?}");
    host.plugin.params.found.put(Some(Found { delay_ms: 2.0, invert: false }));
    host.play(&source[..512], &source[..512]);
    assert_eq!(host.plugin.shared.matched(), None);
}
