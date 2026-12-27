---
status: proposed
---

# The websites move to the hub, and keep their addresses

Each plugin's website is served by the hub repository, `hamelatoire-plugins.github.io`, as a folder named after the plugin, once the plugin's release home has its own GitHub Pages turned off. The address stays `https://hamelatoire-plugins.github.io/<repo>/`. The source stays here, in `plugins/<repo>/site/`.

This replaces the part of [ADR 0011](0011-website-addresses-stay-and-the-bundle-moves-in.md) that serves the sites from the release homes, and is step 1 of the archive plan in [ADR 0013](0013-releasing-every-plugin-from-here.md). The hub's workflow is built and [step 1 of the trial](#step-1-a-throwaway-repository) is done; no plugin's site has moved.

**The move isn't needed to keep the addresses alive.** An archived repository goes on serving its site. It's needed to go on *editing* the sites, because an archived repository can't be pushed to. So if the trial fails, the sites can stay where they are.

## How GitHub Pages picks the site

GitHub documents the two kinds of address, `<owner>.github.io` for the hub and `<owner>.github.io/<repo>` for a project ([types of site](https://docs.github.com/en/pages/getting-started-with-github-pages/what-is-github-pages#types-of-github-pages-sites)). It doesn't say what happens when the hub also has a folder called `<repo>`. **Documented** below means GitHub's documentation says so, **observed** means seen on 26 December 2026, on public repositories or in the trial, and **inferred** means not confirmed.

| The project repository | What its address serves | How we know |
|---|---|---|
| Has Pages on | The project's site only. A file missing there is a 404, even if the hub has it. | Observed: `openzipkin/zipkin-helm` has no `index.html` but its hub's `zipkin-helm/` does, and the address is a 404 |
| Has Pages off, never deployed or unpublished | The hub's folder | Observed: 69 repositories, such as `makepad/makepad`, serve the hub's file. In the trial it took over within 9 seconds of Pages going off |
| Is archived with Pages on | The project's site, as it was | Observed: 14 of 15 archived repositories with Pages answer, one last pushed to in 2020, and `interlay/docs` does even though its hub has a `docs/`. The [GOV.UK manual](https://docs.publishing.service.gov.uk/manual/retiring-a-repo.html) says the same, and that the Pages settings become read-only. GitHub's [page on archiving](https://docs.github.com/en/repositories/archiving-a-github-repository/archiving-repositories) doesn't mention Pages |
| Is archived with Pages off | The hub's folder | Observed: `bati-itao/learning` and three others there |
| Is deleted | The hub's folder, if there is one | Documented: deleting the repository [deletes its site](https://docs.github.com/en/pages/getting-started-with-github-pages/deleting-a-github-pages-site). Inferred: the hub's folder then takes over; the trial didn't see it. Never done to a release home, because it would delete the releases too |

Two things follow:

- **The order is safe:** the hub's folder can be published first, where nobody sees it, and Pages turned off second.
- **Pages has to be turned off before the archive,** because the settings are read-only after it: in the trial GitHub answered "Repository is archived".

## How the hub serves them

The hub's Pages source is a GitHub Actions workflow in the hub, in place of its `main` branch. That workflow checks out the hub's `main` and this repository's `main`, puts each moved plugin's site in its folder with the code `scripts/publish_site.py` already has, checks the result and deploys it as one site.

- **A list in `scripts/publish_site.py`, `HUB_SITES`, names the moved plugins.** `pages.yml` here publishes the others to `gh-pages` as now, and for those on the list starts the hub's workflow.
- **It runs on a merge that changes a moved site, a push to the hub's `main`, or by hand,** one run at a time, always from both `main` branches as they are then.
- **It uses GitHub's runners,** free for public repositories, as publishing to `gh-pages` does.
- **The release App only starts the workflow.** It needs contents write access to the hub for that ([`repository_dispatch`](https://docs.github.com/en/rest/repos/repos#create-a-repository-dispatch-event)). The hub's ruleset still keeps it off `main`.

### One broken build must not take every site down

A failed build isn't the danger, because it deploys nothing. The danger is a deployment that succeeds with a site missing or broken. So:

1. **Checks before the deployment.** The workflow stops before it calls Pages if the hub's own page or any listed site has no `index.html`, if a folder clashes with one of the hub's files, if a site served now is missing from the new build, or if the total passes 800 MB.
2. **Pull requests build it too,** in both repositories, with the same checks and no deployment.
3. **Checks after it.** The workflow fetches every address and compares it with what it built. A difference fails the run.
4. **Undoing is a revert** of the pull request, which deploys the previous content again.

One bad site can then hold up the others' updates, but not take them down. What's left is the hub itself: if its repository is deleted, its Pages turned off or GitHub suspends it, every site goes. Today that takes down only the hub's page. Nothing in a workflow prevents it, so the hub's settings are left alone after the move.

Not confirmed: that the old deployment stays up when a new one fails inside Pages itself. GitHub's documentation describes only unpublishing as removing one.

## Limits

Measured on 26 December 2026, as `publish_site.py` assembles the sites:

| | Now | All 74, estimated | [GitHub's limit](https://docs.github.com/en/pages/getting-started-with-github-pages/github-pages-limits) |
|---|---|---|---|
| Sites | 37 here, 36 of them live | 74 | none given |
| Size | 26.9 MB, 242 files | 54 MB at the average of 0.73 MB; 414 MB if each were as big as the largest, Open Bass Pedalboard's 5.6 MB | 1 GB a site |
| Deployment time | about half a minute for one site | not measured; the trial and the first batch will show it | 10 minutes |
| Deployments | 322 since 29 November, the hub's included, at most 32 in an hour | one per merge, however many sites it changes | 10 builds an hour, soft; doesn't apply to a custom workflow |
| Traffic | not known: Pages has no figures | about 137,000 visits a month that load a whole average site | 100 GB a month, soft, now shared by every site |

None is close. The hourly limit is a reason for a workflow and not a branch: publishing the busiest hour one commit at a time would have passed it three times over.

## What depends on this: `latest.json` and the update check

**What installed plugins read.** The 36 released plugins with a window have the same update check, now the shared crate `update_notice` ([ADR 0017](0017-one-update-notice-for-every-plugin.md)); 13 of them had it before that, each as a copy. It is off until the user turns it on, then runs at most once a day:

1. It reads `https://github.com/hamelatoire-plugins/<repo>/releases/latest/download/latest.json`.
2. If that is a 404, it reads `https://api.github.com/repos/hamelatoire-plugins/<repo>/releases/latest`. 12 of the 37 released repositories have `latest.json` in their latest release. Open Guitar Tuner's doesn't, so its check would use this address.
3. It ignores any release whose URL doesn't start with `https://github.com/hamelatoire-plugins/<repo>/`.

**So release homes must stay.** The third rule means the old `latest.json` can't send an old copy to a release published here: the copy refuses it. The only way to move it is a last release in the release home that carries a new check. If the repository were deleted, both addresses would be a 404 and every old copy would silently stop hearing of updates.

**An archived release home still does this job.** Its releases become read-only but stay (documented), and `releases/latest/download/` still works (observed on `atom/atom`). A copy that wakes up years later is offered that last release, and moves on from there. The year's wait in ADR 0013 isn't for those copies, then. It keeps the option of one more release at the old address, if the last one turns out to be broken.

**Where `latest.json` goes.** `https://hamelatoire-plugins.github.io/<repo>/latest.json`, written into the plugin's folder by the hub's workflow from the releases published here. That needs this ADR's move first, and gets an ADR of its own. That one has to settle:

- **No REST fallback in the new check:** "the latest release" of this repository could be any plugin's.
- **The download buttons.** Every site's `download.js` asks the API for its release home's latest release. It changes to the `latest.json` beside it, which must then list the files. A site left in an archived release home needs this change before the archive, too.
- **The hub's release bot** skips archived repositories (`--no-archived` in its `sync_releases.py`), so it has to find releases another way.

## The trial

Two steps, each stopping at the first surprise. Every command that changes something is the owner's to run or approve.

### Step 1: a throwaway repository

Done on 26 December 2026 with a repository made for it, `pages-trial`, and a folder of the same name in the hub. The address was read about every 3 seconds.

| Change | What the address served | How long it took |
|---|---|---|
| The hub's Pages source changed from its branch to the workflow | The hub's page, the same as before, all the way through | The first deployment took 2 minutes |
| A folder added to the hub, no project yet | hub | 30 seconds from the merge |
| The project created, Pages turned on | a 404, then project | The 404 lasted 26 seconds, until the project's first deployment |
| Archived | project | No change in 75 seconds |
| Unarchived, Pages turned off | hub, with no 404 seen | Within 9 seconds |
| Archived again, Pages off | hub | No change |

- **Moving a site to the hub costs seconds at most. Moving one back can cost half a minute or more** of 404, until the project deploys.
- **Turning Pages on a second time wasn't timed to the end.** The hub's page stayed for the 67 seconds until Pages was turned off again, before that deployment had finished.
- **A build with the hub's `index.html` removed was stopped** by the check in its pull request, and nothing was deployed.
- **Deleting the project wasn't observed.** It was deleted at the end, but the folder left the hub at about the same time, and nobody read the address in between. It's a 404 now, as it should be with neither. No plugin's move deletes anything, so this doesn't hold up step 2.

### Step 2: Open Pitch to MIDI

It has the smallest site, four files and 37 KB, and on 27 December 2026 the live files matched the ones here. Like every plugin's site now, it's published from here to its release home's `gh-pages` branch, which Pages deploys (ADR 0007).

1. **Before.** Save what is served, in an empty folder:

   ```sh
   for f in index.html style.css download.js screenshots/plugin.png; do
     curl -sf "https://hamelatoire-plugins.github.io/open-pitch-to-midi/$f" | shasum -a 256
   done | tee before.txt
   ```

2. **Publish the hub's folder.** Add `open-pitch-to-midi` to `HUB_SITES` and merge. From then on `pages.yml` here starts the hub's workflow for it and no longer pushes to its `gh-pages`. Its address still serves the release home's site. Compare the files in the hub run's artifact with `before.txt`.
3. **Turn its Pages off.** In the release home's Pages settings, change the branch from `gh-pages` to `None` and save. Leave the `gh-pages` branch itself: the undo needs it.
4. **After.** Run the first command again into `after.txt` every minute until it equals `before.txt`, and note any gap. Then check:
   - `/open-pitch-to-midi`, with no slash at the end, still redirects;
   - the download button gets the release's files;
   - the hub's card still opens the site;
   - a visible change to the site, merged here, appears. Only this shows that the hub is serving it.
5. **Leave it a week** before moving another.

**To undo it:**

1. In the release home's Pages settings, choose "Deploy from a branch", `gh-pages`, `/ (root)`, and save. The project's site takes the address back once it deploys, whatever the hub holds, and the address may be a 404 until then (step 1). It's the site as it was before the move.
2. Take the plugin off `HUB_SITES` and merge.
3. Publish what has changed since, because taking it off the list doesn't:

   ```sh
   gh workflow run pages.yml -R hamelatoire-plugins/open-plugins -f plugin=open-pitch-to-midi
   ```

4. If it was the last one on the list, run the hub's Pages workflow by hand too, which removes its folder there.

None of this needs the self-hosted runner.

**The trial passes** if every file is the same, the gap is one the owner accepts, and the undo has been done once and worked. The others then follow in batches, with the same checks. Plugins that have no site yet need no trial: their release homes never turn Pages on.

## Questions for the owner

Only you can answer or do these:

1. **Is one point of failure acceptable?** The checks cover bad content, not the hub's settings or a suspended account.
2. **How long may an address be down while it switches?** Step 1 saw no gap going to the hub, and 26 seconds of 404 when a project's Pages was first turned on.
3. **Does the release App cover the hub?** It's installed on chosen repositories only, so the hub has to be one of them. That lets it write to the hub's branches other than `main`.
4. **Who turns Pages off in 37 repositories?** It needs admin or maintainer rights, which the App doesn't have and shouldn't get. By hand, or by a script you run as yourself.

## Considered Options

- **The hub, deployed by a workflow (recommended):** no address changes, the sites stay editable after the archive, and every site is checked together before it goes out. It makes one deployment out of 74.
- **The hub, with the sites committed to its branch:** each publish would touch only its own folder, and `publish_site.py` could nearly do it as it is. But the App would have to get past the ruleset on the hub's `main`, every screenshot would be stored in a second history, the hourly limit applies, and nothing checks the whole before it's live.
- **Leave the sites in the release homes and archive them:** nothing to build and no shared failure. But every edit would mean unarchiving, pushing and archiving again, with an App that has administration rights. It also relies on something GitHub doesn't document. It's the fallback if the trial fails.
- **Leave the sites there and never archive:** what ADR 0007 does now. It works, but gives up the goal of stage 6.
- **A custom domain for the organisation:** its sites could be hosted anywhere, but GitHub would redirect every address to the new domain, which ADR 0011 rules out, and it costs money every year.
- **This repository's Pages:** the addresses would become `/open-plugins/<repo>/` (ADR 0011).

## Consequences

- If this is accepted, ADR 0007, ADR 0011 and ADR 0013 are changed to match in the pull request that builds it, along with `AGENTS.md` and the `update-website` skill if their steps change.
- Until a plugin moves, its site is published as it is now. Both ways work side by side.
- A new plugin's site needs no setting in its release home, only a line in `HUB_SITES`.
- Each release home keeps its old site's files, so any one site can go back until its repository is archived, and after that by unarchiving it.
