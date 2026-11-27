#!/bin/sh
# Builds a release from a clean main branch and publishes it on GitHub.
#
#   scripts/release.sh            tag v<version from Cargo.toml>, test, build, write dist/
#   GITHUB_TOKEN=... scripts/release.sh --publish
#                                 additionally push the tag, create the release on GitHub
#                                 (notes from CHANGELOG.md) and upload the files
#
# The repository is taken from the remote "origin" (github.com/<owner>/<repo>).
# The token needs write access to the repository's contents (fine-grained: Contents read/write).
set -eu

cd "$(dirname "$0")/.."
repo=$(git remote get-url origin | sed -E 's#^(git@github\.com:|ssh://git@github\.com/|https://github\.com/)##; s#\.git$##')
case $repo in
    *:*|*@*|*/*/*|'') echo "origin is not a GitHub repository: $(git remote get-url origin)" >&2; exit 1 ;;
    */*) ;;
    *) echo "origin is not a GitHub repository: $(git remote get-url origin)" >&2; exit 1 ;;
esac
api=https://api.github.com/repos/$repo
uploads=https://uploads.github.com/repos/$repo

publish=false
[ "${1:-}" = "--publish" ] && publish=true

version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
tag=v$version

# Release notes: the section of CHANGELOG.md for this version.
notes=$(awk -v v="$version" '
    $0 == "## " v { on = 1; next }
    /^## / { on = 0 }
    on' CHANGELOG.md)
[ -n "$notes" ] || { echo "CHANGELOG.md has no section '## $version'" >&2; exit 1; }

[ "$(git branch --show-current)" = main ] || { echo "not on main" >&2; exit 1; }
[ -z "$(git status --porcelain)" ] || { echo "working tree not clean" >&2; exit 1; }

if git rev-parse -q --verify "refs/tags/$tag" >/dev/null; then
    [ "$(git rev-list -n 1 "$tag")" = "$(git rev-parse HEAD)" ] \
        || { echo "$tag exists and is not HEAD" >&2; exit 1; }
else
    git tag -a "$tag" -m "Pocketdeck $version"
fi

scripts/test.sh -q
scripts/build.sh pocketdeck

dist=dist/$tag
rm -rf "$dist"
mkdir -p "$dist"
cp out/pocketdeck.app "$dist/"
# GitHub does not accept release files ending in .app: ship it zipped.
zip_name=pocketdeck-$version.zip
(cd "$dist" && zip -q -X "$zip_name" pocketdeck.app && shasum -a 256 pocketdeck.app "$zip_name" > SHA256SUMS)
echo "built $dist:"
cat "$dist/SHA256SUMS"

$publish || { echo "not published (use --publish)"; exit 0; }
: "${GITHUB_TOKEN:?GITHUB_TOKEN is not set}"

git push origin "$tag"

body=$(printf '%s\n' "$notes" | jq -Rs .)
release_id=$(curl -sSf -X POST "$api/releases" \
    -H "Authorization: Bearer $GITHUB_TOKEN" -H "Accept: application/vnd.github+json" \
    -d "{\"tag_name\": \"$tag\", \"name\": \"Pocketdeck $version\", \"body\": $body}" \
    | jq -r .id) || true
case $release_id in
    ''|null) echo "creating the release failed" >&2; exit 1 ;;
esac

for f in "$zip_name" SHA256SUMS; do
    curl -sSf -X POST "$uploads/releases/$release_id/assets?name=$f" \
        -H "Authorization: Bearer $GITHUB_TOKEN" -H "Content-Type: application/octet-stream" \
        --data-binary "@$dist/$f" >/dev/null \
        || { echo "uploading $f failed" >&2; exit 1; }
    echo "uploaded $f"
done
echo "https://github.com/$repo/releases/tag/$tag"
