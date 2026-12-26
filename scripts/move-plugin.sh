#!/usr/bin/env bash
# Moves one plugin repository into plugins/<repo>/ with its history (ADR 0006, steps 2 to 4).
#
#   scripts/move-plugin.sh open-tilt-eq
#
# Run it on a fresh branch from main, in a clean checkout. It makes two commits:
#   1. a merge of the plugin's history, rewritten under plugins/<repo>/ with its tags renamed
#      <repo>/vX.Y.Z, so `git log -- plugins/<repo>` shows every commit it had;
#   2. the workspace wiring: what the workspace holds once is deleted, the bundle name moves to
#      the root bundler.toml, and the plugin's Cargo.toml takes the workspace's pins.
# It changes no code. Merge the pull request by hand with a merge commit, never a squash and never
# with auto-merge: gh pr merge <n> --merge --author-email "$(git config user.email)" (ADR 0006).
# Needs git-filter-repo (brew install git-filter-repo). Set TRAILER to add a trailer line, such as
# a Co-Authored-By, to both commits.
set -euo pipefail

repo=${1:?usage: scripts/move-plugin.sh <repo>}
org=hamelatoire-plugins
email=$(git config user.email)
root=$(git rev-parse --show-toplevel)
dest="plugins/$repo"
cd "$root"

[[ -z $(git status --porcelain) ]] || { echo "The checkout isn't clean." >&2; exit 1; }
[[ ! -e $dest ]] || { echo "$dest already exists." >&2; exit 1; }
command -v git-filter-repo >/dev/null || { echo "git-filter-repo is missing: brew install git-filter-repo" >&2; exit 1; }

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
echo "Cloning $org/$repo"
git clone --quiet --no-local "https://github.com/$org/$repo.git" "$work/$repo"
branch=$(git -C "$work/$repo" symbolic-ref --short HEAD)
original=$(git -C "$work/$repo" rev-parse --short "$branch")
# Every author and committer address that isn't a GitHub noreply address becomes the
# address this checkout commits with, so no other personal or machine address comes in with it.
git -C "$work/$repo" filter-repo --quiet --force \
  --to-subdirectory-filter "$dest" --tag-rename "":"$repo/" \
  --email-callback 'return email if email.endswith(b"@users.noreply.github.com") else b"'"$email"'"'


# 1. The history.
git fetch --quiet --no-tags "$work/$repo" "+refs/heads/$branch:refs/move/$repo"
git fetch --quiet "$work/$repo" "+refs/tags/*:refs/tags/*"
git merge --quiet --allow-unrelated-histories --no-edit -m "Move $repo in with its history

From https://github.com/$org/$repo, branch $branch, at $original.
Its files move under $dest/ and its tags become $repo/vX.Y.Z (ADR 0006).${TRAILER:+

$TRAILER}" "refs/move/$repo"
git update-ref -d "refs/move/$repo"

# 2. The wiring.
for f in xtask .github .cargo Cargo.lock bundler.toml .claude/skills/update-website; do
  [[ -e $dest/$f ]] && git rm -r --quiet "$dest/$f"
done
# A plugin with no bundler.toml bundles under its crate name, which package.py also expects.
if git cat-file -e HEAD:"$dest/bundler.toml" 2>/dev/null; then
  git show HEAD:"$dest/bundler.toml" >> bundler.toml
  bundle="moves its
bundle name to the root bundler.toml, and points its nice-plug pins at the workspace's."
else
  echo "$repo has no bundler.toml: it bundles under its crate name." >&2
  bundle="and points
its nice-plug pins at the workspace's. It has no bundler.toml, so it bundles under its crate name."
fi
python3 "$root/scripts/wire_manifest.py" "$dest/Cargo.toml"
git add bundler.toml "$dest/Cargo.toml"
git commit --quiet -m "Wire $repo into the workspace

Deletes what the workspace holds once (xtask, workflows, .cargo, Cargo.lock,
the update-website skill), $bundle${TRAILER:+

$TRAILER}"
echo "Moved $repo. Now: cargo test -p <crate> --lib, cargo xtask bundle -p <crate> --release,"
echo "and check the bundle names against the plugin's last release."
if [[ -n $(git tag --list "$repo/v*") ]]; then
  # Safe to push: GitHub reads a tag's workflows from the tagged commit, and the plugin's old
  # commits have none at the root, so these tags release nothing (ADR 0008).
  echo "After the merge, push its tags, which the next release bumps from: git push origin 'refs/tags/$repo/*'"
fi
