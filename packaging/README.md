# Shared packaging scripts

These build the Audio Units, installers and Linux packages of every plugin with a `packaging.toml` ([ADR 0015](../docs/adr/0015-one-set-of-packaging-scripts.md)). A plugin without one has no packages, only its VST3 and CLAP.

Run them through `scripts/plugin_installers.py`, from the root, after bundling the plugin:

```sh
cargo xtask bundle-universal limiter --release    # on macOS; elsewhere: cargo xtask bundle limiter --release
scripts/plugin_installers.py macos --crates limiter --out target/installers
```

`windows`, or `linux --format deb` (or `rpm`, `arch`), builds the other platforms' packages on those platforms. The files go to `target/installers/<repo>/`.

- **What a script gets:** `scripts/plugin_packaging.py` passes the plugin's values as `PLUGIN_*` environment variables: each key of its `packaging.toml` in capitals, and its folder, target folder, repository, crate, bundle name and version.
- **`identities.json`** records every saved identity, and `scripts/identities.py` checks it. Never change one.

## Signing the Windows installers

CI signs the installers of a release with Azure Artifact Signing ([ADR 0025](../docs/adr/0025-signing-the-windows-installers.md)) once this is set up. Do the last step last: it turns signing on.

1. **In Azure,** with a paid subscription, register the resource provider `Microsoft.CodeSigning` and create an Artifact Signing account. Give yourself the role Artifact Signing Identity Verifier on it, complete an identity validation, then create a Public Trust certificate profile. [Microsoft's quickstart](https://learn.microsoft.com/en-us/azure/artifact-signing/quickstart) has each step.
2. **In Microsoft Entra ID,** register an app. Add a federated credential for GitHub Actions: this repository, entity type Environment, name `signing`. Give the app the role Artifact Signing Certificate Profile Signer on the signing account.
3. **In this repository's settings,** create the environment `signing` with the same deployment rules as `release`: the branch `main` and the tags `open-*/v*`. Add its secrets `AZURE_CLIENT_ID`, `AZURE_TENANT_ID` and `AZURE_SUBSCRIPTION_ID`.
4. **Add the repository variables** `AZURE_SIGNING_ENDPOINT` (the address for the account's region, such as `https://eus.codesigning.azure.net/`), `AZURE_SIGNING_PROFILE` (the certificate profile's name) and, last, `AZURE_SIGNING_ACCOUNT` (the account's name).

To turn signing off, delete `AZURE_SIGNING_ACCOUNT`.
