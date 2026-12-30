//! The plugin as a host sees it. The engine's own tests are in `looper/tests.rs`.

use super::*;
use nice_plug::context::process::{SendEventError, Transport};
use nice_plug::context::PluginApi;

const SR: f32 = 48_000.0;
/// One 4/4 bar at 120 BPM.
const BAR: usize = 96_000;
const BLOCK: usize = 480;

struct Context(Transport);

impl ActivateContext<OpenLooper> for Context {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Clap
    }
    fn execute(&self, _: ()) {}
    fn set_latency_samples(&self, _: u32) {}
    fn set_current_voice_capacity(&self, _: u32) {}
}

impl ProcessContext<OpenLooper> for Context {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Clap
    }
    fn execute_background(&self, _: ()) {}
    fn execute_gui(&self, _: ()) {}
    fn transport(&self) -> &Transport {
        &self.0
    }
    fn next_event(&mut self) -> Option<NoteEvent<()>> {
        None
    }
    fn try_send_event(&mut self, _: NoteEvent<()>) -> Result<(), (NoteEvent<()>, SendEventError)> {
        Ok(())
    }
    fn set_latency_samples(&self, _: u32) {}
    fn request_restart(&self) {}
    fn set_current_voice_capacity(&self, _: u32) {}
}

/// Sets a parameter as the host's automation does.
fn set<T: Param>(param: &T, value: T::Plain) {
    // SAFETY: the parameter outlives the call, and nothing else uses it.
    unsafe {
        param.as_ptr()._internal_set_normalized_value(param.preview_normalized(value));
        param.as_ptr()._internal_update_smoother(SR, true);
    }
}

fn activate(plugin: &mut OpenLooper, context: &mut Context, max_buffer_size: u32) {
    for (_, ptr, _) in plugin.params.param_map() {
        // SAFETY: the parameters outlive the call, and nothing else uses them.
        unsafe { ptr._internal_update_smoother(SR, true) };
    }
    let config = BufferConfig { sample_rate: SR, min_buffer_size: None, max_buffer_size, process_mode: ProcessMode::Realtime };
    assert!(plugin.activate(&OpenLooper::AUDIO_IO_LAYOUTS[0], &config, context));
    plugin.reset();
}

fn ready() -> (OpenLooper, Context) {
    let (mut plugin, mut context) = (OpenLooper::default(), Context(Transport::new(SR)));
    activate(&mut plugin, &mut context, BLOCK as u32);
    set(&plugin.params.length, LengthParam::One);
    (plugin, context)
}

/// Plays `samples` of `input` in both channels, allocating nothing in `process`, and returns the left output.
fn play(plugin: &mut OpenLooper, context: &mut Context, samples: usize, input: impl Fn(usize) -> f32) -> Vec<f32> {
    let mut out = Vec::new();
    for start in (0..samples).step_by(BLOCK) {
        let mut left: Vec<f32> = (start..start + BLOCK).map(&input).collect();
        let mut right = left.clone();
        let mut buffer = Buffer::default();
        // SAFETY: both channels are `BLOCK` long and outlive the buffer.
        unsafe {
            buffer.set_slices(BLOCK, |slices| {
                slices.clear();
                slices.extend([&mut left[..], &mut right[..]]);
            })
        };
        let mut aux = AuxiliaryBuffers { inputs: &mut [], outputs: &mut [] };
        nice_assert_no_alloc::assert_no_alloc(|| plugin.process(&mut buffer, &mut aux, context));
        out.extend(left);
    }
    out
}

fn click(i: usize) -> f32 {
    if i == 1_000 {
        1.0
    } else {
        0.0
    }
}

fn hits(out: &[f32]) -> Vec<usize> {
    (0..out.len()).filter(|&i| out[i] > 0.5).collect()
}

/// Records one bar with a click in it.
fn record(plugin: &mut OpenLooper, context: &mut Context) {
    set(&plugin.params.record, true);
    play(plugin, context, BAR, click);
    set(&plugin.params.record, false);
}

#[test]
fn processing_never_allocates_while_it_records_plays_overdubs_undoes_stops_and_clears() {
    // `play` makes the check.
    let (mut plugin, mut context) = ready();
    record(&mut plugin, &mut context);
    assert_eq!(hits(&play(&mut plugin, &mut context, 2 * BAR, |_| 0.0)), [1_000, BAR + 1_000]);
    set(&plugin.params.record, true);
    play(&mut plugin, &mut context, BAR, |i| if i == 3_000 { 1.0 } else { 0.0 });
    set(&plugin.params.record, false);
    assert_eq!(hits(&play(&mut plugin, &mut context, BAR, |_| 0.0)), [1_000, 3_000]);
    set(&plugin.params.play, false);
    assert_eq!(hits(&play(&mut plugin, &mut context, BAR, |_| 0.0)), [0usize; 0]);
    set(&plugin.params.play, true);
    assert_eq!(hits(&play(&mut plugin, &mut context, BAR, |_| 0.0)), [1_000, 3_000]);
    set(&plugin.params.undo, true);
    assert_eq!(hits(&play(&mut plugin, &mut context, BAR, |_| 0.0)), [1_000]);
    set(&plugin.params.redo, true);
    assert_eq!(hits(&play(&mut plugin, &mut context, BAR, |_| 0.0)), [1_000, 3_000]);
    set(&plugin.params.clear, true);
    assert_eq!(hits(&play(&mut plugin, &mut context, BAR, |_| 0.0)), [0usize; 0]);
}

#[test]
fn without_a_loop_the_input_passes_through_bit_for_bit() {
    let (mut plugin, mut context) = ready();
    set(&plugin.params.mix, 1.0);
    let noise = |i: usize| ((i * 7_919) % 1_000) as f32 / 1_000.0 - 0.5;
    assert!(play(&mut plugin, &mut context, 4_800, noise).iter().enumerate().all(|(i, x)| *x == noise(i)));
}

#[test]
fn the_loop_survives_a_new_block_size() {
    let (mut plugin, mut context) = ready();
    record(&mut plugin, &mut context);
    activate(&mut plugin, &mut context, 1_024);
    assert_eq!(hits(&play(&mut plugin, &mut context, BAR, |_| 0.0)), [1_000]);
}

/// The state a host saves: every parameter's normalised value by id. There are no other fields.
fn save(plugin: &OpenLooper) -> Vec<(String, f32)> {
    assert!(plugin.params.serialize_fields().is_empty());
    // SAFETY: the parameters outlive the call, and nothing else uses them.
    plugin.params.param_map().into_iter().map(|(id, ptr, _)| (id, unsafe { ptr.unmodulated_normalized_value() })).collect()
}

/// Loads it as nice-plug's CLAP and VST3 wrappers do: the parameters, then the other fields. Neither activates
/// or resets the plugin afterwards.
fn load(plugin: &OpenLooper, state: &[(String, f32)]) {
    for (id, ptr, _) in plugin.params.param_map() {
        if let Some((_, value)) = state.iter().find(|(saved, _)| *saved == id) {
            // SAFETY: the parameters outlive the call, and nothing else uses them.
            unsafe {
                ptr._internal_set_normalized_value(*value);
                ptr._internal_update_smoother(SR, true);
            }
        }
    }
    plugin.params().deserialize_fields(&Default::default());
}

/// Adds a click at 3,000 to the loop.
fn overdub(plugin: &mut OpenLooper, context: &mut Context) {
    set(&plugin.params.record, true);
    play(plugin, context, BAR, |i| if i == 3_000 { 1.0 } else { 0.0 });
    set(&plugin.params.record, false);
}

#[test]
fn a_session_saved_with_undo_on_opens_without_a_loop_and_undoes_nothing_until_its_pressed() {
    let (mut plugin, mut context) = ready();
    record(&mut plugin, &mut context);
    overdub(&mut plugin, &mut context);
    set(&plugin.params.undo, true);
    play(&mut plugin, &mut context, BAR, |_| 0.0);
    let saved = save(&plugin);

    // Hosts load the state before the plugin is activated, or after.
    for loaded_first in [true, false] {
        let (mut plugin, mut context) = (OpenLooper::default(), Context(Transport::new(SR)));
        if loaded_first {
            load(&plugin, &saved);
        }
        activate(&mut plugin, &mut context, BLOCK as u32);
        load(&plugin, &saved);
        assert!(plugin.params.undo.value());
        assert_eq!(hits(&play(&mut plugin, &mut context, BAR, |_| 0.0)), [0usize; 0]);
        record(&mut plugin, &mut context);
        overdub(&mut plugin, &mut context);
        assert_eq!(hits(&play(&mut plugin, &mut context, BAR, |_| 0.0)), [1_000, 3_000], "the saved switch undid a new overdub");
        set(&plugin.params.undo, false);
        play(&mut plugin, &mut context, BAR, |_| 0.0);
        set(&plugin.params.undo, true);
        assert_eq!(hits(&play(&mut plugin, &mut context, BAR, |_| 0.0)), [1_000]);
    }
}

/// The state of a session saved with Record on or off.
fn saved_with_record(on: bool) -> Vec<(String, f32)> {
    let (plugin, _) = ready();
    set(&plugin.params.record, on);
    save(&plugin)
}

#[test]
fn a_session_saved_with_record_on_records_nothing_until_its_pressed() {
    let saved = saved_with_record(true);
    for (when, before, after, reset) in [
        ("before activation", true, false, false),
        ("before activation, then a reset", true, false, true),
        ("after activation", false, true, false),
        ("after activation, then a reset", false, true, true),
        ("before and after activation", true, true, false),
    ] {
        let (mut plugin, mut context) = (OpenLooper::default(), Context(Transport::new(SR)));
        if before {
            load(&plugin, &saved);
        }
        activate(&mut plugin, &mut context, BLOCK as u32);
        if after {
            // The host may have played some audio by then.
            play(&mut plugin, &mut context, BLOCK, |_| 0.0);
            load(&plugin, &saved);
        }
        if reset {
            plugin.reset();
        }
        assert!(plugin.params.record.value());
        play(&mut plugin, &mut context, BAR, click);
        set(&plugin.params.record, false);
        assert_eq!(hits(&play(&mut plugin, &mut context, 2 * BAR, |_| 0.0)), [0usize; 0], "it recorded: loaded {when}");
        record(&mut plugin, &mut context);
        assert_eq!(hits(&play(&mut plugin, &mut context, BAR, |_| 0.0)), [1_000], "Record did nothing: loaded {when}");
    }
}

#[test]
fn loading_a_state_with_record_on_overdubs_nothing_into_a_playing_loop() {
    let (mut plugin, mut context) = ready();
    record(&mut plugin, &mut context);
    load(&plugin, &saved_with_record(true));
    play(&mut plugin, &mut context, BAR, |i| if i == 3_000 { 1.0 } else { 0.0 });
    assert_eq!(hits(&play(&mut plugin, &mut context, BAR, |_| 0.0)), [1_000]);
}

#[test]
fn record_pressed_right_after_a_state_is_loaded_with_it_off_records() {
    let saved = saved_with_record(false);
    let (mut plugin, mut context) = ready();
    load(&plugin, &saved);
    record(&mut plugin, &mut context);
    assert_eq!(hits(&play(&mut plugin, &mut context, BAR, |_| 0.0)), [1_000]);
}

#[test]
fn a_session_saved_before_undo_still_loads() {
    let (plugin, _) = ready();
    set(&plugin.params.feedback, 0.25);
    let mut saved = save(&plugin);
    saved.retain(|(id, _)| id != "undo" && id != "redo");
    let ids: Vec<_> = saved.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(ids, ["record", "play", "clear", "length", "bpm", "feedback", "mix", "gain"]);
    let opened = OpenLooper::default();
    load(&opened, &saved);
    assert_eq!((opened.params.undo.value(), opened.params.redo.value()), (false, false));
    assert_eq!(opened.params.feedback.value(), 0.25);
}

#[test]
fn the_undone_overdub_survives_a_new_block_size() {
    let (mut plugin, mut context) = ready();
    record(&mut plugin, &mut context);
    overdub(&mut plugin, &mut context);
    set(&plugin.params.undo, true);
    play(&mut plugin, &mut context, BAR, |_| 0.0);
    activate(&mut plugin, &mut context, 1_024);
    assert_eq!(hits(&play(&mut plugin, &mut context, BAR, |_| 0.0)), [1_000]);
    set(&plugin.params.redo, true);
    assert_eq!(hits(&play(&mut plugin, &mut context, BAR, |_| 0.0)), [1_000, 3_000]);
}

#[test]
fn the_tempo_parameter_is_used_only_when_the_host_gives_no_tempo() {
    let params = LooperParams::default();
    set(&params.bpm, 90.0);
    assert_eq!(params.controls(None, None).tempo_bpm, 90.0);
    assert_eq!(params.controls(Some(0.0), None).tempo_bpm, 90.0);
    assert_eq!(params.controls(Some(133.0), None).tempo_bpm, 133.0);
}

#[test]
fn a_bar_is_as_long_as_the_time_signature_says() {
    let bar = |signature| LooperParams::default().controls(None, signature).beats_per_bar;
    assert_eq!([bar(None), bar(Some((3, 4))), bar(Some((6, 8))), bar(Some((0, 0)))], [4.0, 3.0, 3.0, 4.0]);
}

#[test]
fn the_mix_is_input_only_at_one_end_and_loop_only_at_the_other() {
    for (mix, input_heard, loop_heard) in [(0.0, true, false), (0.5, true, true), (1.0, false, true)] {
        let (mut plugin, mut context) = ready();
        set(&plugin.params.mix, mix);
        record(&mut plugin, &mut context);
        let heard = hits(&play(&mut plugin, &mut context, BAR, |i| if i == 9_000 { 1.0 } else { 0.0 }));
        assert_eq!((heard.contains(&9_000), heard.contains(&1_000)), (input_heard, loop_heard), "mix {mix}");
    }
}
