---
status: accepted (built)
---

# Linux packages for Debian, Fedora and Arch

Linux users had to copy the bundles from the zip into `~/.vst3` and `~/.clap` by hand. Each release now also has a `.deb`, an `.rpm` and an Arch package, for x86_64 and ARM64, like the rest of the family's. The repository's `packaging/linux/build.sh` builds them (root ADR 0015).

- **They install system-wide,** to `/usr/lib/vst3/OpenWaveEditor.vst3` and `/usr/lib/clap/OpenWaveEditor.clap`, where hosts look by default. That needs root. The zip stays for people without it.
- **The package is named `open-wave-editor`** in every format (`linux_package` in `packaging.toml`). Package managers upgrade and remove it by that name, so it never changes.
- **CI installs and removes each package** on its own distribution, except the ARM64 Arch one, which is only built: Docker Hub has no ARM64 Arch image.

## Consequences

- Someone who also copied the plugin to `~/.vst3` or `~/.clap` has two copies, and hosts may list both.
- The packages aren't signed, and no package repository carries them, so updating means downloading the next one.
