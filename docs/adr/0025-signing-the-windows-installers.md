---
status: accepted
---

# Signing the Windows installers with Azure

CI signs the Windows installers of a release, each plugin's and the bundle's, with Azure Artifact Signing. It's built, and off until the owner's Azure account exists and the repository variable `AZURE_SIGNING_ACCOUNT` is set. `packaging/README.md` has the setup.

- **Only releases are signed.** A pull request, a nightly run and installers to try stay unsigned.
- **A release whose signing fails isn't published.** With the variable set, `build.yml` and `bundle.yml` never fall back to an unsigned installer.
- **Signing is a job of its own,** between the build and the release, with `.github/actions/sign-windows`. Only that job can sign: Azure trusts the GitHub environment `signing`, which only `main` and release tags can use, and no build script or dependency runs in it.
- **No key is stored.** GitHub proves who it is to Azure with OIDC, and the certificate's key never leaves Azure.
- **Only the installers are signed,** not the VST3 and CLAP files in them or in the zips, nor Open Guitar Tuner's desktop app.

## Considered Options

- **SignPath Foundation:** free for open source, but an application has to be accepted, and Windows shows the foundation as the publisher.
- **A certificate from a certificate authority:** its key has to be on a token or in the authority's cloud, which is harder to use from CI.
- **Signing in the build job:** it could sign the plugins before Inno Setup packs them, but would let every build script and dependency of the build reach the signing account.

## Consequences

- It costs a monthly fee, and releases stop if the account lapses. Deleting the variable turns signing off.
- SmartScreen can still warn about a new installer until it has a reputation. The "isn't signed" wording in the READMEs and on the sites changes after the first signed release, not before.
