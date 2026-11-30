# Open Plugins Bundle

One Windows installer and one macOS installer for every plugin in the hamelatoire-plugins family, built from each plugin's own GitHub release. It is also where the family's shared rules live: read `docs/adr/0006` to `0009` before creating or changing a plugin repository. `README.md` covers what the installer does and how to build it. `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. An ADR marked `proposed` isn't built on `main`.

## Commands

```powershell
./installer/windows/build.ps1 -SkipInstaller      # download the releases, write build/plugins.iss (no Inno Setup needed)
./installer/windows/build.ps1 -Version 0.1.0      # also build build/installer/open-plugins-bundle-0.1.0-windows-setup.exe
```

```sh
./installer/macos/build.sh --skip-installer       # download the releases, write build/macos/distribution.xml (any OS with bash, curl, jq)
./installer/macos/build.sh --version 0.1.0        # on a Mac, also build build/macos/installer/open-plugins-bundle-0.1.0-macos.pkg
```

Set `GH_TOKEN` (for example `$env:GH_TOKEN = gh auth token`) to avoid GitHub's anonymous rate limit. `-Manifest file.json` (`--manifest` on macOS) pins exact tags, as CI does.

## Where things are

- `plugins.json`: the plugins, in the order the installer lists them (ADR 0001).
- `installer/windows/build.ps1`: downloads each release zip, writes `build/plugins.iss`, `build/versions.txt` and `build/manifest.json`, then runs iscc.
- `installer/windows/bundle.iss`: the wizard, formats, `AppId` and checks; it `#include`s the generated `plugins.iss`.
- `installer/macos/build.sh`: downloads each macOS release zip, builds one component package per plugin and format, writes `build/macos/distribution.xml` (the choices), then runs productbuild (ADR 0009).
- `.github/workflows/build.yml`: the manifest, the label and daily release logic (ADRs 0003, 0004), the `Build windows` and `Build macos` jobs, and the release with both installers.

## Rules for this repository

- **Never change the `AppId`** in `bundle.iss` (ADR 0005).
- **Don't hand-edit `build/`:** it's generated and ignored.
- **The bundle reads plugin releases by contract**: `<repo>-plugins-windows.zip` with one `<Name>.vst3` folder and one `<Name>.clap` at the top (ADR 0007), and `<repo>-plugins-macos-universal.zip` with one `.vst3`, one `.clap` and at most one `.component` bundle (ADR 0009). If a plugin's release layout changes, change `build.ps1` or `build.sh` to match.
- **Never change a macOS package identifier**, `com.hamelatoire.bundle.<repo>.<vst3|clap|au>` (ADR 0009).
- **Keep `build.sh` working with bash 3.2**, the one macOS ships: no associative arrays or `mapfile`.
- **Keep `manifest.json` on every release** (ADR 0004); the daily run compares against it.

## Rules for the plugin family

When creating a plugin, or changing one in a way that affects the others:

1. Follow ADR 0006 (stack, layout, ADR set, GitHub settings, website card). Start from the newest sibling.
2. Pick fresh identities and add a row to the table in ADR 0008 in the same change: CLAP ID, VST3 class ID, AU subtype under `Hmlt`, and a new installer `AppId`. Never reuse or change an existing one.
3. Keep the release asset names and zip layouts from ADR 0007 (Windows) and ADR 0009 (macOS).
4. Add the plugin to `plugins.json` here through a pull request. It joins the bundle with its first release; the daily run picks it up.
5. A rule changed in one plugin repository should be changed in all of them and here, or recorded as an exception in that plugin's ADRs.

## Pull requests

- `main` only accepts pull requests, and the "Protect main" ruleset requires the check `Build windows` by name. Renaming the job in `build.yml` means updating the ruleset. Auto-merge is on.
- A merged pull request publishes a release only with a `release:patch`, `release:minor` or `release:major` label (ADR 0003). Leave the label to the user unless they name one.
- Commit with the GitHub noreply address. The repository is public, so personal email addresses, local paths and credentials stay out of commits.
- Stage files by exact path.
