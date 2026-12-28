# Shared packaging scripts

These build the Audio Units, installers and Linux packages of every plugin with a `packaging.toml` ([ADR 0015](../docs/adr/0015-one-set-of-packaging-scripts.md)). The other plugins still use the scripts in their own folder.

Run them through `scripts/plugin_installers.py`, from the root, after bundling the plugin:

```sh
cargo xtask bundle-universal limiter --release    # on macOS; elsewhere: cargo xtask bundle limiter --release
scripts/plugin_installers.py macos --crates limiter --out target/installers
```

`windows`, or `linux --format deb` (or `rpm`, `arch`), builds the other platforms' packages on those platforms. The files go to `target/installers/<repo>/`.

- **What a script gets:** `scripts/plugin_packaging.py` passes the plugin's values as `PLUGIN_*` environment variables: each key of its `packaging.toml` in capitals, and its folder, target folder, repository, crate, bundle name and version.
- **`identities.json`** records every saved identity, and `scripts/identities.py` checks it. Never change one.
- **`compare-packages.yml`** builds a plugin's packages with the old and new scripts and fails on a difference (ADR 0015).
