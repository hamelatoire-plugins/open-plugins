// Points each download link at its file in the newest release.
//
// Reads this plugin's latest.json, which names that release and its files (ADR 0020):
// - Links with data-asset, a file name, or data-asset-pattern, for a name that carries the
//   version, get the file's address. Links to files the release doesn't have are hidden, except
//   data-fallback ones, which go to the release's page.
// - No file, offline or a bad answer: the links are left as they are.
(async () => {
  const repo = "open-multiband-compressor";
  const releases = `https://github.com/hamelatoire-plugins/${repo}/releases`;

  let latest;
  try {
    const response = await fetch(`https://hamelatoire-plugins.github.io/open-plugins/${repo}/latest.json`);
    if (!response.ok) return;
    latest = await response.json();
  } catch {
    return;
  }
  if (!latest.version || !latest.url || !Array.isArray(latest.files)) return;

  for (const link of document.querySelectorAll("a[data-asset], a[data-asset-pattern]")) {
    const { asset, assetPattern } = link.dataset;
    const pattern = asset ? null : new RegExp(assetPattern);
    const file = latest.files.find((f) => (asset ? f.name === asset : pattern.test(f.name)));
    if (file) {
      link.href = file.url;
    } else if (link.hasAttribute("data-fallback")) {
      link.href = latest.url;
    } else {
      link.closest("li").hidden = true;
    }
  }

  // The ARM64 Linux card (open-plugins-bundle ADR 0012) stays hidden until the latest release
  // has one of its files. Then the four platform cards sit two by two.
  const arm64 = document.getElementById("linux-arm64");
  if (arm64 && [...arm64.querySelectorAll("li")].some((li) => !li.hidden)) {
    arm64.hidden = false;
    arm64.closest(".grid").classList.add("two");
  }

  const note = document.getElementById("release-note");
  note.textContent = `Latest: v${latest.version}. Older versions are on the `;
  const all = document.createElement("a");
  all.href = releases;
  all.textContent = "releases page";
  note.append(all, ".");
})();
