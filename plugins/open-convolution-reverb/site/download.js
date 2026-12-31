// Points each download link at its file in the newest release.
//
// Reads this plugin's latest.json, which names that release and its files (ADR 0020):
// - Links with data-asset-pattern, a pattern for the file's name, get the file's address. Links to
//   files the release doesn't have are hidden, except data-fallback ones, which go to the
//   release's page.
// - No file, offline or a bad answer: the links are left as they are.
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
})();
