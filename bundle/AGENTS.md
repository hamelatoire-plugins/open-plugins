# Open Plugins Bundle

One Windows installer, one macOS installer and Linux packages (.deb, .rpm and Arch) for every plugin in the hamelatoire-plugins family, built from each plugin's own GitHub release. `README.md` covers what the installer does and how to build it. `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. An ADR marked `proposed` isn't built on `main`.

## Commands

Run from `bundle/`.

```powershell
./installer/windows/build.ps1 -SkipInstaller      # download the releases, write build/plugins.iss (no Inno Setup needed)
./installer/windows/build.ps1 -Version 0.1.0      # also build build/installer/open-plugins-bundle-0.1.0-windows-setup.exe
```

```sh
./installer/macos/build.sh --skip-installer       # download the releases, write build/macos/distribution.xml (any OS with bash, curl, jq)
./installer/macos/build.sh --version 0.1.0        # on a Mac, also build build/macos/installer/open-plugins-bundle-0.1.0-macos.pkg
./installer/linux/build.sh --skip-packages        # download the Linux zips and stage build/linux/root (bash, curl, jq, unzip)
./installer/linux/build.sh --version 0.1.0 --format deb   # also build the .deb (dpkg-deb); --format rpm and arch need Fedora and Arch tools
./installer/linux/build.sh --arch aarch64 --skip-packages  # the same from the -linux-arm64 zips (ADR 0012)
```

Without `-Releases file.json` (`--releases` on macOS and Linux), a build looks up the newest releases itself with Python 3. CI looks them up once with `installer/find_releases.py` and gives every build that file. `python3 -m unittest discover -s installer` runs the scripts' tests.

## Where things are

- `plugins.json`: the plugins, in the order the installer lists them (ADR 0001).
- `installer/find_releases.py`: the newest release of every plugin, with its files and checksums, from the `latest.json` files open-plugins serves (ADR 0004).
- `installer/windows/build.ps1`: downloads each release zip, writes `build/plugins.iss`, `build/versions.txt` and `build/manifest.json`, then runs iscc.
- `installer/windows/bundle.iss`: the wizard, formats, `AppId` and checks; it `#include`s the generated `plugins.iss`.
- `installer/macos/build.sh`: downloads each macOS release zip, builds one component package per plugin and format, writes `build/macos/distribution.xml` (the choices), then runs productbuild (ADR 0009).
- `installer/linux/build.sh`: downloads each Linux zip, stages `usr/lib/vst3` and `usr/lib/clap`, and builds the `.deb`, `.rpm` and Arch packages (ADR 0010).
- `installer/find_new_plugins.py`: the released plugins missing from `plugins.json`. The daily run opens an issue for each (ADR 0011).
- `.github/workflows/bundle.yml` and `scripts/bundle_release.py`, both at the root of open-plugins: when the bundle is built and released, and as which version (ADRs 0003, 0004), a job for each platform, and the release with every installer.

## Rules for this repository

- **Every released plugin is in `plugins.json`** (ADR 0006).
- **Never change the `AppId`** in `bundle.iss` (ADR 0005).
- **Don't hand-edit `build/`:** it's generated and ignored.
- **The bundle reads plugin releases by contract**: `<repo>-plugins-windows.zip` with one `<Name>.vst3` folder and one `<Name>.clap` at the top (ADR 0007), `<repo>-plugins-macos-universal.zip` with one `.vst3`, one `.clap` and at most one `.component` bundle (ADR 0009), and `<repo>-plugins-linux.zip` with one `.vst3` folder and one `.clap` file at the top (ADR 0010), plus `<repo>-plugins-linux-arm64.zip` with the same layout for ARM64 (ADR 0012). If a plugin's release layout changes, change `build.ps1`, `build.sh` or `installer/linux/build.sh` to match.
- **Never change a macOS package identifier**, `com.hamelatoire.bundle.<repo>.<vst3|clap|au>` (ADR 0009), or the Linux package name `open-plugins-bundle` (ADR 0010).
- **The Linux payload is the plugins' bundles only:** `installer/linux/build.sh` stages the same names the zips hold, and refuses two plugins with one bundle name. The `.deb`, `.rpm` and Arch packages all install to `/usr/lib/vst3` and `/usr/lib/clap`, so they overlap the single-plugin Linux packages (ADR 0010).
- **Keep `build.sh` working with bash 3.2**, the one macOS ships: no associative arrays or `mapfile`.
- **Keep `manifest.json` on every release** (ADR 0004); the daily run compares against it.

## Pull requests

- The root `AGENTS.md` has the rules for pull requests and commits. No job in `bundle.yml` may share a name with one in `build.yml`, because the ruleset goes by name.
- A merged pull request that changes the bundle releases it only with a `release:patch`, `release:minor` or `release:major` label (ADR 0003). Leave the label to the user unless they name one.
