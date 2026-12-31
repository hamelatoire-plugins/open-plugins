---
status: accepted
---

# Releases are published here, and one address per plugin says which is newest

This is the design of the two release items in stage 6 of the [roadmap](../roadmap.md), steps 2 and 3 of the archive plan in [ADR 0013](0013-releasing-every-plugin-from-here.md). Step 1 of the [order of work](#order-of-work) is built. The files have been served since 28 December 2026. Step 2, the new check, is out: Open De-Esser v0.7.2 has it, since 29 December 2026. Step 3 is out: Open De-Esser v0.8.0 is the first release published here too, since 30 December 2026. Step 7 is built too: a plugin listed as `here` skips the release home, and Open Rotary Speaker's first release will be the first. Step 5 is built, in [the bundle](https://github.com/hamelatoire-plugins/open-plugins-bundle/pull/31) and, for the hub's cards, `scripts/hub_cards.py` here. Step 4, the sites, is done: every released plugin's `download.js` reads its `latest.json`. Step 6 has begun: the five plugins that were still to be released with the new check were listed as `both`, for their next release and immutable releases are on in this repository, since 30 December 2026. Step 8 is done for every plugin but Open Bass Pedalboard: 35 are listed as `archived`.

- **Releases:** each plugin's releases are published in this repository, tagged `<repo>/vX.Y.Z`, with the same asset names as now.
- **The newest one:** `https://hamelatoire-plugins.github.io/open-plugins/<repo>/latest.json` says which release is a plugin's newest. This repository's own GitHub Pages serves it.
- **The readers:** the update check, the sites' download buttons, the bundle and the check of the hub's cards all read that file. None asks GitHub for a "latest release" any more.
- **The changeover:** a plugin that is already released is published in both places until its release home is archived. So old copies keep getting updates, and each step can be undone.

**Observed** below means tried on 27 December 2026 with read-only requests.

## Where `latest.json` lives

**At an address that doesn't depend on [ADR 0016](0016-serving-the-websites-from-the-hub.md).** ADR 0013 and ADR 0016 suggested the hub's `/<repo>/latest.json`. But a release home with its own Pages on hides the hub's folder of that name, so that address would work only for plugins whose site has moved.

| ADR 0016 is | The update files | The sites |
|---|---|---|
| Accepted | No change | Served by the hub, reading the same file |
| Turned down | No change | They stay in the release homes and read the same file. Each needs its new `download.js` and links before its home is archived, because it can't be edited after that |

- **This repository is never archived**, and its workflow can publish its own Pages with no App and no second repository. Its Pages has been on since 28 December 2026.
- **The two websites can't break each other.** A bad build of the hub leaves update checks working.
- **The hub is a spare.** If this repository's Pages ever has to go, a folder named `open-plugins` in the hub can serve the same addresses, by the rule ADR 0016 observed.
- **Every plugin's site can read it.** They share one origin, `hamelatoire-plugins.github.io`, and Pages also sends `access-control-allow-origin: *` (observed).

[ADR 0011](0011-website-addresses-stay-and-the-bundle-moves-in.md) keeps websites off `/open-plugins/<repo>/`. That stands: this is a data file, not a site.

The file, shortened to one of its files:

```json
{
  "version": "0.8.0",
  "tag": "open-de-esser/v0.8.0",
  "url": "https://github.com/hamelatoire-plugins/open-plugins/releases/tag/open-de-esser/v0.8.0",
  "published": "2027-01-20T10:00:00Z",
  "files": [
    {
      "name": "open-de-esser-plugins-windows.zip",
      "url": "https://github.com/hamelatoire-plugins/open-plugins/releases/download/open-de-esser/v0.8.0/open-de-esser-plugins-windows.zip",
      "size": 12345678,
      "sha256": "…"
    }
  ]
}
```

`https://hamelatoire-plugins.github.io/open-plugins/releases.json` lists every released plugin and its version, for the bots that look for new ones.

## How the newest release is found

GitHub has one "latest release" per repository, whichever project it belongs to. In `kubernetes-sigs/kustomize`, a repository with the same tag scheme and six projects, `releases/latest` answers with one of them (observed). So:

- **A script works it out.** `scripts/update_files.py` lists this repository's releases, leaves out drafts and pre-releases, and takes the highest version whose tag is exactly `<repo>/vX.Y.Z`. The same method found the newest of all six projects among kustomize's 288 releases in 2 seconds.
- **It always starts from the releases themselves,** never from the last file. So running it again repairs anything.
- **A list in the script says where each plugin is released:** `home`, `both`, `here` or `archived`. For `home`, which is every plugin at the start, the file is made from the release home's newest release and points there. So every released plugin has a file from the first day. In `both`, the file points here when both places have the newest version, and to the release home until the first release here. A version withdrawn in either place is left out. `archived` reads both places as `both` does, and publishes only here: a release home that is archived still answers, but takes no release. So a plugin needs no release before its home is archived, and its file points there until its next one.
- **`updates.yml` publishes the files.** It runs after `build.yml`'s release jobs, when someone edits a release by hand, once a day, and by hand. `build.yml` has to start it with `workflow_dispatch`, because GitHub [starts no workflow](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/trigger-a-workflow) for a release that a workflow's own token made. A release edited by hand starts it on the release's tag, where Pages doesn't deploy, so that run only starts another on `main`.
- **It checks before it deploys.** It stops, and leaves the old files up, if a lookup fails, if a plugin that has a file now would lose it, or if a version would go down when the newer release isn't marked as withdrawn. A run by hand can name plugins that may do so (`allow`). Afterwards it checks what is served, as `hub_site.py` does.
- **Plugin releases are never marked "Latest"** on GitHub (`--latest=false`). That mark is kept for the bundle, whose releases move here too ([ADR 0011](0011-website-addresses-stay-and-the-bundle-moves-in.md)). What GitHub shows when no release has the mark wasn't tried, and nothing reads it.

Tags with a slash work in release pages and download addresses (observed on kustomize).

## The update check

One change in `crates/update-notice`, which every plugin with a notice uses ([ADR 0017](0017-one-update-notice-for-every-plugin.md)):

- **It reads the new address only.** The fallback to GitHub's API goes: here it would answer with any plugin's release, and it allows 60 requests an hour for each internet address.
- **It accepts two page addresses, compared whole.** They are built from the plugin's name and the version in the file:
  - `https://github.com/hamelatoire-plugins/open-plugins/releases/tag/<repo>/v<version>`
  - `https://github.com/hamelatoire-plugins/<repo>/releases/tag/v<version>`

  Any other address means no notice. The second one lets us send copies back to the release home by changing the file alone.
- **Why whole:** the old check looks only at how the address starts. `https://github.com/hamelatoire-plugins/open-gate/../../atom/atom` passes it, and opened another project's page (observed).
- **It refuses anything but HTTPS,** redirects included (`https_only` in ureq 3.6, off by default).
- **It still never downloads or installs anything.** It opens the release page. What it sends doesn't change, so its note stays true: GitHub serves Pages and [logs the visitor's IP address](https://docs.github.com/en/pages/getting-started-with-github-pages/what-is-github-pages#data-collection).
- **`update.json` keeps its place and its shape.** Old and new copies share it. An old copy that finds `found` without its `tag` or `url` can't read the file, and falls back to the check being off. So both stay, with `tag` as `vX.Y.Z`, which is also what "Skip this version" compares. An address read from the file gets the same check.
- **A missing or bad file, no network and a server that doesn't answer** are all quiet: no notice, or the last one found. The request has 5 seconds in a thread of its own, and the window never waits for it.

**No plugin is released with the new check while this repository's Pages is off.** Its file would be a 404, so a copy with the new check would hear of no release, and nothing would tell the user. Such copies start working by themselves once the file is there. Pages went on, serving all 36 files, on 28 December 2026.

## Copies that only know the old address

**Only 12 of the 36 released plugins have ever shipped an update check** (checked in the source at each newest tag): Open Auto Filter, Open Auto Pitch, Open Bass Pedalboard, Open Bitcrusher, Open Channel Strip, Open Chorus, Open Compressor, Open De-Esser, Open Delay, Open Flanger, Open Gate and Open IR Loader. The other 24 have it here but haven't been released with it.

- **For those 24, the order matters.** If the new check is merged before their next release, no copy of them ever learns the old address.
- **For the 12,** `both` keeps the release home's newest release the real one. An old copy is offered it, and the copy it installs has the new check.
- **After the archive** the old address still answers with the last release there. `atom/atom` is archived and its `releases/latest/download/` still works (observed). An old copy is offered that one, then hears of newer ones.
- **Copies with no check** are told nothing, as now.

## Publishing in both places

The release job keeps its steps and gains one. It checks both places before it uploads anything, publishes in the release home, pushes the tag here, then publishes here on that tag. `updates.yml` runs last, so the file never names a release that isn't up.

Each step can be run again. `publish_release.py` already skips a release that is complete and built from the same commit, and that rule covers the new step too. The release home's own `latest.json` isn't uploaded here, because it names the release home.

Old releases stay in the release homes. They aren't copied.

## Limits

| | Measured | GitHub's limit |
|---|---|---|
| Files in a release | 13 at most, 341 in the newest release of all 36 | [1,000](https://docs.github.com/en/repositories/releasing-projects-on-github/about-releases#storage-and-bandwidth-quotas) |
| Size of a file | the largest is the bundle's macOS installer, 790 MB with 36 plugins | under 2 GiB |
| Total size, downloads | 12.6 GB in 201 plugin releases since 28 November; the newest of each make 3.8 GB | none |
| Releases in a repository | 201 in a month. Listing takes one request per 100 | none found in the documentation |
| API, for the workflow's token | about one request per plugin, plus the listing | [1,000 an hour](https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api) for each repository |
| Creating content | about 500 uploads and releases if all 36 are released at once, twice that in `both` | [about 500 an hour, 80 a minute](https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api#about-secondary-rate-limits). It doesn't say whether uploads count |
| Pages traffic | not measured. The files are 3 KB on average and 4 KB at most, so 100 GB is at least 25 million checks | [100 GB a month, soft](https://docs.github.com/en/pages/getting-started-with-github-pages/github-pages-limits) |

- **The one to watch is releasing everything at once** with `release:all-affected`. The jobs run one at a time and one took 36 seconds, so 36 take over 20 minutes. If GitHub refuses some, they can be run again. Batches of 15 or so avoid it.
- **The bundle's macOS installer** would be about 1.6 GB with all 74 plugins, if they are the same size. That is under the limit, but not by much.
- **Pages keeps a file for 10 minutes** (`max-age=600`, observed), so a release or a withdrawal can take that long to show.

## Checksums and signing

- **Checksums, yes.** GitHub gives a SHA-256 for every file in a release (observed, `digest` in the API). It goes into `latest.json`, and the bundle checks each download against it. This catches a damaged or swapped file. It doesn't protect against someone who controls the repository, who could change both.
- **[Immutable releases](https://docs.github.com/en/code-security/concepts/supply-chain-security/immutable-releases), yes, after the first plugin.** With that setting on, a published release's files and tag can't be changed, and GitHub signs a record of them that anyone can check. The notes and the pre-release mark can still be edited, which is all a withdrawal needs. It suits what we do already: `publish_release.py` never overwrites, and `gh` uploads to a draft first. It covers only releases made after it's turned on.
- **No signature on `latest.json`.** It comes over HTTPS and nothing is installed from it. With whole addresses, the worst a forged file can do is hide a version or announce one that doesn't exist. A key of our own would have to be kept safe for as long as any copy is installed.
- **Signing the installers** for Windows and macOS is a separate matter, and doesn't change.

## Withdrawing a bad release

1. **Mark it as a pre-release here.** `updates.yml` runs by itself, and the file goes back to the version before:

   ```sh
   gh release edit open-gate/v0.8.0 -R hamelatoire-plugins/open-plugins --prerelease
   ```

2. **Do the same in the release home,** while the plugin is in `both`, and mark the version before it as latest. GitHub picks the latest by the date of the commit, and every release home release made from here has the same frozen `main` behind it:

   ```sh
   gh release edit v0.8.0 -R hamelatoire-plugins/open-gate --prerelease
   gh release edit v0.7.1 -R hamelatoire-plugins/open-gate --latest
   ```

3. **Release a fixed, higher version.** Copies that already installed the bad one hear only of higher versions.

- **An archived release home can't be changed.** A version that is only there can't be withdrawn: release a fixed one. A version published here can be, and the file goes back to the one before, wherever it is.
- **The notice goes away** at each copy's next daily check.
- **The bundle goes back too,** at its next daily run, because its list of versions changed.
- **Never delete the release or its tag.** `release_plan.py` counts up from the newest tag, so keeping it means the number is never used again.
- **Files that must not be downloaded at all,** such as ones with malware, are the exception: delete the release and keep the tag. `updates.yml` then stops, as it should for a release that vanished, until it's run by hand with the plugin named.

## The bundle, the hub and the sites

- **The bundle** reads each plugin's `latest.json` for the version, the download address and the checksum, in its workflow and its three build scripts. Its `manifest.json` keeps versions as `vX.Y.Z`. Otherwise the daily run would see every plugin as changed and release for nothing.
- **A failed lookup must stop the bundle.** Today its workflow reads any error as "no release yet", so a network fault can drop a plugin from the bundle.
- **`find_new_plugins.py` and `hub_cards.py`** read `releases.json`. Today both list the organisation's repositories without the archived ones, so an archived plugin would vanish from their view.
- **Each site's `download.js`** reads `latest.json` in place of the API, which also ended its 60 requests an hour. The 36 sites with a `download.js` also have fixed links to the release home in `index.html`, for when the script can't run. In `both` they stay right. Before the archive they change to the site's own patch notes page (ADR 0021), which links to every release, wherever it is, and needs no script. The plan was this repository's releases filtered by plugin (`releases?q=<repo>`), but GitHub's search answered with the bundle's releases for some plugins (observed on 30 December 2026). The sites' and the hub's links to the source and the licence already go to the plugin's folder here.

## Order of work

Each step is one small pull request, or one for each batch of plugins.

| | Step | Check | To undo it |
|---|---|---|---|
| 1, done | `update_files.py`, its tests and `updates.yml`, with every plugin at `home`. The owner turns on this repository's Pages, source "GitHub Actions". | Every file matches its release home's latest release. Nothing reads them yet. | Turn Pages off |
| 2, done | The new check in `crates/update-notice`. **Open De-Esser is released with it first,** and no other plugin until it's checked. | A build stamped with an older version shows the notice and opens the right page. An installed v0.7.1 is offered the release. | Revert, and release Open De-Esser again. Copies that have the new check keep working, because the file stays |
| 3, released, one check left | The release job can publish here too (`publish_release.py here`). Open De-Esser goes to `both`, for its next release. | Both releases have the same files. The notice opens the page here. Running the job again changes nothing. A trial withdrawal, and back. | Set it back to `home`. The file points to the release home again |
| 4, done | Open De-Esser's site reads the file, then the others in batches. | Every download button, with and without JavaScript. All 36 sites gave the same links as with the old script, on 29 December 2026 | Revert |
| 5, built | The bundle (`installer/find_releases.py`) and the hub's cards (`scripts/hub_cards.py`, ADR 0016) read the files. | Before the switch, the new way gives the same `manifest.json` as the old. It did, for all 35 plugins, on 29 December 2026 | Revert |
| 6, done | Turn on immutable releases: done, on 30 December 2026. The other released plugins go to `both`, in batches. The first batch was Open Bass Pedalboard, Open Key Detector, Open Limiter, Open Lo-fi and Open Step Sequencer. The others went straight to `archived`, in step 8. | The next release of each. The first batch's came out in both places on 30 December 2026, complete and immutable here | Set them back to `home` |
| 7, built, no release yet | New plugins are released `here` only. | The first one, end to end, including the bundle | Create its release home and set it to `both` |
| 8, done but for one | Release homes are archived, one first, and their plugins set to `archived`. Their links and README point here before that. | The old address still answers | Unarchive it and set it back to `both` |

Step 2 is worth doing soon, before more of the 24 plugins are released with the old check. Steps 4 and 5 can swap. Step 8 needs the plugin's site settled first, by ADR 0016 or by its last edit in the release home.

### After the first release in both places

The checks of step 3, for Open De-Esser. Set `v` to the version released, such as `v=0.8.0`. On 30 December 2026 v0.8.0 passed them all but 4, which is still to do. For 7, the served file named v0.7.2 within a minute of the withdrawal, and v0.8.0 again within a minute of the restore. GitHub had no Mac for the bundle with v0.7.2, so none came out, and the next run found nothing to release.

1. **Both releases have the same files.** This prints nothing:

   ```sh
   files() { gh release view "$1" -R "hamelatoire-plugins/$2" --json assets --jq '.assets[] | select(.name != "latest.json") | "\(.name) \(.digest)"' | sort; }
   diff <(files "v$v" open-de-esser) <(files "open-de-esser/v$v" open-plugins)
   ```

2. **The file names this version, and its `url` is here:** `curl -s https://hamelatoire-plugins.github.io/open-plugins/open-de-esser/latest.json`. It can take 10 minutes.
3. **"Latest" is still the bundle** in `gh release list -R hamelatoire-plugins/open-plugins`.
4. **An installed v0.7.2 offers the release and opens the page here.** An installed v0.7.1, with the old check, offers it and opens the release home's page.
5. **The site's download buttons** give this repository's files, and the next bundle has this version.
6. **Running the release job again changes nothing:** it says there is nothing to publish, twice.
7. **A trial withdrawal, and back.** Follow [Withdrawing a bad release](#withdrawing-a-bad-release) in both places: the file goes back to v0.7.2. Then undo it with `--prerelease=false` in both places and `--latest` in the release home. `updates.yml` starts the bundle each time, so the trial can release a bundle with the old version and another with the new one. Do it when that's acceptable.

## What the owner settled

On 27 December 2026:

1. **The address** is `hamelatoire-plugins.github.io/open-plugins/<repo>/latest.json`. It's in every copy for good.
2. **Released plugins are published in both places until their release home is archived.** For the 12 plugins with the old check, that was a year after their first release with the new one, until the owner dropped the wait on 30 December 2026 ([ADR 0013](0013-releasing-every-plugin-from-here.md)). The other 24 have no old check to wait for, so theirs can go as soon as their site, downloads and the bundle no longer need it. This replaces ADR 0013's "last release" followed by a year's wait.
3. **New plugins skip the release home,** once the bundle reads the new address (step 5). 38 plugins have never been released, and six have no repository. Those six repositories, in roadmap stage 0, aren't needed if ADR 0016 is accepted. If it's turned down, a new plugin still needs a repository for its site.
4. **Immutable releases are turned on** at step 6. A mistake in a release's files then always means a new version.
5. **Open De-Esser goes first, and other releases wait until it's checked.** It has the old check, so it tries both paths, and it was the first released from here. A fix that can't wait still goes out.

## Considered Options

For the address:

- **This repository's Pages (chosen).**
- **The hub's `/<repo>/latest.json`,** as ADR 0013 and ADR 0016 suggested: the tidiest address, but it works only after a plugin's site has moved, and ties update checks to the hub's build.
- **Another folder in the hub,** such as `/updates/<repo>/latest.json`: also free of ADR 0016, but releases would need a second repository's workflow, and a bad hub build would hold them up.
- **One list of every plugin on every release,** read from `releases/latest/download/`: no Pages, but it depends on GitHub's "Latest" mark, and a withdrawal has to change a published file, which immutable releases forbid.
- **One permanent release that holds a file per plugin:** the same trouble with immutable releases, and a gap each time a file is replaced.
- **A file on a branch, from `raw.githubusercontent.com`:** simple, but it's meant for reading source, and every update would be a commit.
- **GitHub's API, filtered by tag:** always right, but every copy would fetch a long list, within 60 requests an hour.
- **A domain of our own:** free of GitHub, but if a payment is missed someone else can take over the address that every copy reads.

For the changeover:

- **Both places until the archive (chosen).** It costs a second upload for each release.
- **One last release in the release home, then only here:** less to upload, but an old copy is sent to an old version first, and going back needs another release.
- **Move every plugin at once:** done sooner, but it's 36 update notices for a change nobody can hear, which ADR 0013 rules out.

## Consequences

- The pull requests that build this change ADRs 0007, 0008, 0013, 0016 and 0017 to match, along with `AGENTS.md`, the glossary, `docs/new-plugin.md` and the `update-website` skill. The bundle's ADRs 0004, 0007 and 0011 change too.
- This repository's releases page lists every plugin's releases together, and anyone watching them hears of all of them. The sites link to one plugin's.
- Update checks depend on this repository's Pages staying on. If it goes off, copies show nothing new until it's back. Nothing else breaks.
- The addresses in the new check can't change again without doing all this once more.
- The release App is needed only while a plugin is in `both`. Publishing here uses the workflow's own token.
