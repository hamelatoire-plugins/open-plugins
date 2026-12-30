---
status: accepted (built)
---

# Rust and nice-plug, pinned once for every plugin

Every plugin in the family is Rust with [nice-plug](https://codeberg.org/RustAudio/nice-plug) and an egui editor (Open Bass Pedalboard ADR 0001, Open Plugins Bundle ADR 0006). Today each of about 70 repositories pins the same nice-plug commit in its own `Cargo.toml`, and a bump is one pull request per repository. Here the workspace's root `Cargo.toml` pins nice-plug, nice-plug-egui and egui once under `[workspace.dependencies]`, and each plugin takes them with `nice-plug.workspace = true`. One `Cargo.lock` holds every plugin's dependency versions.

**Since December 2026 the pin is on a fork,** [hamelatoire-plugins/nice-plug](https://github.com/hamelatoire-plugins/nice-plug): nice-plug at `93940e8d43`, the commit pinned before, with three fixes. The first two are to the background worker that all instances of a plugin share.

- **An instance that closes with a task queued no longer stops the worker.** Before, the other instances' background tasks never ran again and the last instance to close panicked. A `clap-validator` crash on Open Convolution Reverb led to it. Three tests in the fork cover it.
- **A VST3 editor that opens or closes on Linux no longer crashes the worker.** This is nice-plug's [pull request 111](https://codeberg.org/RustAudio/nice-plug/pulls/111), for its [issue 110](https://codeberg.org/RustAudio/nice-plug/issues/110), not merged there.
- **A window that asks for every next frame keeps redrawing on macOS.** baseview 0.4.2 loses a redraw asked for while it draws, so the window stood still until something else woke it. Run on its own, Open Limiter drew one frame in six seconds, and 60 a second with the fix. The fault is in baseview, and nice-plug-egui works around it.

nice-plug is looking for a new maintainer and handles no pull requests until it has one. The fork is temporary: go back to nice-plug once it has a fix for all three. Issue 110 closing isn't enough, because the first fault is a different one and hasn't been reported there: nice-plug doesn't take AI-written contributions, and that fix is one. Anything else the fork takes on is recorded here.

## Considered Options

- **A pin per plugin, as now:** a plugin could stay behind on an old nice-plug, but no plugin has needed to, and keeping 70 pins in step is what this repository is for.
- **Stay on nice-plug and wait for its fixes:** no fork to look after, but no date for them, and about 11 plugins run background tasks.
- **Patch around it in each plugin:** the worker is inside nice-plug, out of a plugin's reach.

## Consequences

- A nice-plug bump is one pull request, which builds and tests every plugin ([ADR 0009](0009-ci-builds-only-what-a-change-affects.md)).
- A plugin that has to stay on an older nice-plug can't live in the workspace. Record it as an exception in that plugin's ADRs and keep it in its own repository.
- egui stays a direct dependency, on the version nice-plug-egui uses.
- While the pin is on the fork, a nice-plug update is merged into the fork first.
