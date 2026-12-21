# Open Correlation Meter

A stereo correlation and true-peak meter plugin (VST3 and CLAP) in Rust, built with nice-plug and egui. `README.md` covers the features and how to build it. `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. An ADR marked `proposed` isn't built on `main`.

## Rules the code depends on

- **Real-time safe `process`:** allocate in `activate`, never in `process`, never lock on the audio thread. `assert_process_allocs` fails debug builds that allocate.
- **Audio passes through untouched:** the meter only listens.
- **Saved identities are permanent:** `CLAP_ID` and `VST3_CLASS_ID` in users' projects, and any parameter `#[id]`s added later. Renaming one breaks saved sessions.
- **Correlation never returns NaN:** silence reads 0.
- **GPL-3.0-or-later:** a new dependency needs a GPL-compatible licence.

## Pull requests

- `main` only accepts pull requests.
- Commit with the GitHub noreply address. The repository is public: no personal email, local paths or credentials in commits.
- Stage files by exact path.
- A merged pull request publishes a release only with a `release:patch`, `release:minor` or `release:major` label. Leave the label to the user unless they name one.
