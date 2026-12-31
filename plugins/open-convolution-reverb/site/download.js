// Shows the downloads once there's a release, and points each link at its file.
//
// Reads this plugin's latest.json, which names its newest release and that release's files
// (ADR 0020). The page is written as unreleased, so it stays right until that file is there:
// - No file yet, offline or a bad answer: nothing changes.
// - A release: what's marked data-released is shown and data-unreleased is hidden. Each link
//   with data-asset-pattern, a file name with its version, gets its file, and is hidden when the
//   release has none, except data-fallback ones, which go to the release's page.
(async () => {
  const repo = "open-convolution-reverb";
  const releases = `https://github.com/hamelatoire-plugins/open-plugins/releases?q=${repo}`;

  let latest;
  try {
    const response = await fetch(`https://hamelatoire-plugins.github.io/open-plugins/${repo}/latest.json`);
    if (!response.ok) return;
    latest = await response.json();
  } catch {
    return;
  }
  if (!latest.version || !latest.url || !Array.isArray(latest.files)) return;

  for (const link of document.querySelectorAll("a[data-asset-pattern]")) {
    const pattern = new RegExp(link.dataset.assetPattern);
    const file = latest.files.find((f) => pattern.test(f.name));
    if (file) {
      link.href = file.url;
    } else if (link.hasAttribute("data-fallback")) {
      link.href = latest.url;
    } else {
      link.closest("li").hidden = true;
    }
  }
  // A system with no file has no card.
  for (const card of document.querySelectorAll(".platform")) {
    card.hidden = [...card.querySelectorAll("li")].every((li) => li.hidden);
  }

  const note = document.getElementById("release-note");
  note.textContent = `Latest: v${latest.version}. Older versions are on the `;
  const all = document.createElement("a");
  all.href = releases;
  all.textContent = "releases page";
  note.append(all, ".");

  for (const element of document.querySelectorAll("[data-released]")) element.hidden = false;
  for (const element of document.querySelectorAll("[data-unreleased]")) element.hidden = true;
})();
