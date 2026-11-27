#!/bin/sh
# Tags a release; GitHub Actions (.github/workflows/release.yml) builds and publishes it.
#
#   scripts/release.sh      check, tag v<version from Cargo.toml> and push the tag
#
# Before: raise the version in Cargo.toml and write its section in CHANGELOG.md, commit, push.
set -eu

cd "$(dirname "$0")/.."

version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
tag=v$version

grep -qx "## $version" CHANGELOG.md || { echo "CHANGELOG.md has no section '## $version'" >&2; exit 1; }
[ "$(git branch --show-current)" = main ] || { echo "not on main" >&2; exit 1; }
[ -z "$(git status --porcelain)" ] || { echo "working tree not clean" >&2; exit 1; }
git fetch -q origin main
[ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" ] || { echo "main is not pushed" >&2; exit 1; }
if git rev-parse -q --verify "refs/tags/$tag" >/dev/null; then
    echo "$tag exists already" >&2
    exit 1
fi

git tag -a "$tag" -m "Pocketdeck $version"
git push origin "$tag"
repo=$(git remote get-url origin | sed -E 's#^(git@github\.com:|ssh://git@github\.com/|https://github\.com/)##; s#\.git$##')
echo "GitHub Actions builds the release: https://github.com/$repo/actions"
echo "then: https://github.com/$repo/releases/tag/$tag"
