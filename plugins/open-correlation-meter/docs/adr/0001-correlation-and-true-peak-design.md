---
status: proposed
---

# A stereo correlation and true-peak meter

Status: proposed. Not built on `main` until the skeleton's first pull request merges and the rest of the plan below lands.

## Context

Mixing a bass needs two readings the loudness meter doesn't give: how alike the left and right channels are (a stereo bass that collapses to mono on a club PA, or cancels out in a mono sum), and how high the peaks go between samples (true peak, to BS.1770-4 / ITU-R BS.1770 oversampling). [Open Loudness Meter](https://github.com/hamelatoire-plugins/open-loudness-meter) already measures true peak; this plugin is the narrower tool for a bass channel strip or a sub-mix.

## Decisions

1. **Correlation is a normalised cross-correlation of L and R, smoothed by a 300 ms one-pole.** +1 is mono, 0 unrelated, -1 phase-cancelled. Silence reads 0 (not NaN). Implemented in `src/correlation.rs`, allocation-free, with tests for +1, -1, silence, one silent channel, unrelated channels and reset.
2. **True peak uses the 4x oversampling of BS.1770-4 Annex 2**, the same method as the loudness meter. Copy the code from [open-loudness-meter's `src/meter.rs`](https://github.com/hamelatoire-plugins/open-loudness-meter/blob/main/src/meter.rs) (GPL-3.0-or-later, same author), so a fix goes in both. Hold the peak with a decay the editor can read, and keep a max-since-reset.
3. **Stereo in, stereo out, audio passed through untouched.** Mono input reads correlation +1 by definition; the true-peak bar shows the one channel.
4. **Real-time safe `process`:** allocate everything in `activate`, never lock on the audio thread, publish readings through atomics (as the loudness meter does). `assert_process_allocs` stays on.
5. **Stack:** nice-plug and nice-plug-egui, pinned to the same revision as the loudness meter, as in [open-loudness-meter ADR 0012](https://github.com/hamelatoire-plugins/open-loudness-meter/blob/main/docs/adr/0012-nice-plug-instead-of-nih-plug.md). GPL-3.0-or-later ([ADR 0002](0002-gpl-licence.md)), public repository ([ADR 0005](0005-public-repository.md)).
6. **Saved identities are chosen once and kept:** `CLAP_ID` `com.hamelatoire.correlation`, VST3 class id `HamelatoireCorrl`. The AU codes and installer `AppId`s come in the packaging PR, then are permanent.

## Plan

1. **PR 1 (this one): skeleton.** Builds; correlation tested; plugin passes audio through and publishes the correlation reading to an atomic. No editor, no true peak, no CI workflow, no installers.
2. **PR 2: true peak.** Port the oversampled true-peak detector with its tests (a full-scale sine reads 0 dBTP at its inter-sample peak; a known fixture against a reference value).
3. **PR 3: editor.** A correlation bar from -1 to +1 with a centre line, and true-peak bars with a hold and a clip warning above -1 dBTP. Check at 900 x 600 in the standalone, and in a host.
4. **PR 4: packaging and CI.** Copy `build.yml`, the installers and the AU/AAX wrappers from the loudness meter; add the ruleset check names; release labels.
5. **Listen on a real bass** before a release: tests check the numbers, not how the bar feels.

## Consequences

- The skeleton has no editor, so it can't be judged by eye yet; the tests check the numbers only.
- True peak is a copy of the loudness meter's code, so the two repositories must stay in step until one is factored out into a shared crate (not planned now).
