#!/usr/bin/env bash
set -euo pipefail

version=$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["package"]["version"])')
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Expected a stable X.Y.Z version"; exit 1; }
tag="v$version"
asset=ssh-switch-windows-x64.exe

# A release can be retried after a partial failure, but never overwrite a published version.
if gh release view "$tag" --json tagName >/dev/null 2>&1; then
  actual_sha=$(gh api "repos/$GH_REPO/git/ref/tags/$tag" --jq '.object.sha')
  if [[ "$actual_sha" != "$GITHUB_SHA" ]]; then
    echo "$tag already belongs to another commit. Bump Cargo.toml version for a new release."
    exit 1
  fi
else
  gh release create "$tag" "dist/$asset" dist/SHA256SUMS.txt --target "$GITHUB_SHA" --generate-notes --title "SSH Switch $tag"
fi

# Derive the manifest from the actual published binary, not from a local rebuild.
mkdir -p published
gh release download "$tag" --dir published --pattern "$asset" --pattern SHA256SUMS.txt
python3 scripts/scoop-manifest.py "$version" "$GH_REPO" published

# The manifest is a generated file, committed to main only after the release exists.
# A fast-forward push prevents overwriting newer user commits. GitHub's workflow
# token does not trigger another push workflow; bucket-only changes are also ignored.
git fetch origin main
if git show origin/main:bucket/ssh-switch.json > /tmp/existing-manifest.json 2>/dev/null && cmp -s /tmp/existing-manifest.json bucket/ssh-switch.json; then
  echo "Scoop manifest already published."
  exit 0
fi
git config user.name "github-actions[bot]"
git config user.email "41898282+github-actions[bot]@users.noreply.github.com"
git add bucket/ssh-switch.json
git commit -m "chore(scoop): publish $tag"
git push origin HEAD:main
