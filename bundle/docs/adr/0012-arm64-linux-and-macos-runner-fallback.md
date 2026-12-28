---
status: accepted (built)
---

# ARM64 Linux builds, and macOS on GitHub's runner when the Mac is offline

A family rule: it applies to every plugin repository and to the bundle.

## ARM64 Linux

The Linux builds were x86_64 only, so the plugins didn't load on ARM64 Linux machines: Raspberry Pi, Asahi Linux on Apple Silicon Macs, and ARM laptops. Each plugin's CI now also builds on GitHub's ARM runner.

- **The build:** every plugin's `build.yml` has a `linux-arm64` entry in the build matrix, on `ubuntu-22.04-arm`, beside `linux` on `ubuntu-22.04`. Its job is `Build linux-arm64`. It isn't a required check, so the ruleset doesn't change.
- **The release asset contract** ([ADR 0007](0007-release-assets-are-a-contract.md), [ADR 0010](0010-linux-packages.md)) gains `<repo>-plugins-linux-arm64.zip`, with the same layout as `<repo>-plugins-linux.zip`: one `<Name>.vst3` folder, with its `Contents/aarch64-linux/<Name>.so`, and one `<Name>.clap` file, at the top. The x86_64 zip keeps its name.
- **The plugins' packages:** `installer/linux/build.sh` takes `--arch x86_64|aarch64`. By default it reads the architecture from the `.clap`'s ELF header, and it refuses an `--arch` that doesn't match the bundles. The x86_64 file names don't change. The ARM64 ones are `<repo>-<version>-linux-arm64.deb`, `<repo>-<version>-linux-aarch64.rpm` and `<repo>-<version>-linux-aarch64.pkg.tar.zst`. Package names stay the same in both architectures, as the package managers expect.
- **The plugins' package jobs:** `packages-deb-arm64`, `packages-rpm-arm64` and `packages-arch-arm64`, beside the x86_64 jobs, which keep their names. The `.deb` and `.rpm` are built and installed on `ubuntu-22.04-arm`, the `.rpm` in the `fedora` container. Docker Hub has no ARM64 `archlinux` image, so the Arch package is built for `aarch64` in the x86_64 container, with `CARCH` set in a copy of `makepkg.conf` and the strip skipped (the plugins come stripped). It isn't installed there. The release waits for these jobs, as for the x86_64 ones.
- **The bundle:** `installer/linux/build.sh --arch aarch64` reads the `-linux-arm64` zips. A plugin whose latest release has none yet (a release from before this ADR) is left out of the ARM64 packages with a warning. The bundle's ARM64 package jobs have `continue-on-error`, so they don't hold a release back while the plugins catch up. The Release job attaches whichever ARM64 packages were built.
- Open Guitar Tuner's desktop app is `open-guitar-tuner-app-linux-arm64.tar.gz` on ARM64.

## macOS on GitHub's runner when the Mac is offline

Most repositories build macOS on the org's self-hosted Mac (labels `self-hosted, macos-native`). When that Mac is off, GitHub doesn't fall back to another runner: the job waits in the queue until it times out, and the release with it.

- The `Version` job asks GitHub whether a runner with the `macos-native` label is online (`GET /orgs/{org}/actions/runners`). If one is, the macOS build runs there. Otherwise it runs on GitHub's `macos-latest`, and the job log notes why.
- Listing the org's runners needs a token the workflow's own `GITHUB_TOKEN` can't have. It reads the **`RUNNER_STATUS_TOKEN`** secret: a fine-grained personal access token owned by the org, with the organization permission **Self-hosted runners: read** and nothing else, stored as an org secret available to every repository. Without it, and on pull requests from forks, which get no secrets, the build uses `macos-latest` and the run shows a warning.
- `runs-on` for the macOS build is `fromJSON(needs.version.outputs.macos_runner)`, which is either `["self-hosted","macos-native"]` or `"macos-latest"`. The matrix still names the Mac, and the job name doesn't change.
- The macOS steps already work on both. Where `sudo` needs no password (GitHub's runner), the installer checks also install the package. On the Mac they check it without installing.
- The repositories that already built on `macos-latest` are unchanged.

**The bundle no longer does this.** It always builds on `macos-latest`. It compiles nothing, so the Mac's kept build files don't help it, the runner is free for a public repository, and the checks can install the package there.

## Considered Options

- **Cross-compiling ARM64 on the x86_64 runner:** needs an ARM64 sysroot with ALSA, X11, GL and JACK for linking, and the tests couldn't run. GitHub's ARM runner is free for public repositories and builds natively.
- **One package with both architectures:** `.deb`, `.rpm` and Arch packages are per architecture.
- **Running the macOS build on both the Mac and `macos-latest`:** doubles the macOS minutes and needs a way to pick one result for the release.
- **A timeout on the self-hosted job, then a second job on `macos-latest`:** a queued job's timeout only starts once a runner picks it up, so it can't detect an offline Mac.

## Consequences

- An online but busy Mac still queues the build: "online" means it's connected, not idle.
- The `RUNNER_STATUS_TOKEN` expires like any fine-grained token. Once it does, every macOS build moves to `macos-latest` with a warning, until it's renewed.
- Each plugin release now carries `-plugins-linux-arm64.zip` and three ARM64 packages. The bundle builds its ARM64 packages from the plugins that have them.
