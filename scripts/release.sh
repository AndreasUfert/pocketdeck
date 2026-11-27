#!/bin/sh
# Builds a release from a clean main branch and publishes it on Codeberg.
#
#   scripts/release.sh            tag v<version from Cargo.toml>, test, build, write dist/
#   CODEBERG_TOKEN=... scripts/release.sh --publish
#                                 additionally push the tag, create the release on Codeberg
#                                 (notes from CHANGELOG.md) and upload the files
#
# The token needs the scope write:repository.
set -eu

cd "$(dirname "$0")/.."
repo=AndreasUfert/pocketdeck
api=https://codeberg.org/api/v1/repos/$repo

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
(cd "$dist" && shasum -a 256 pocketdeck.app > SHA256SUMS)
echo "built $dist:"
cat "$dist/SHA256SUMS"

$publish || { echo "not published (use --publish)"; exit 0; }
: "${CODEBERG_TOKEN:?CODEBERG_TOKEN is not set}"

git push origin "$tag"

body=$(printf '%s\n' "$notes" | jq -Rs .)
release_id=$(curl -sSf -X POST "$api/releases" \
    -H "Authorization: token $CODEBERG_TOKEN" -H "Content-Type: application/json" \
    -d "{\"tag_name\": \"$tag\", \"name\": \"Pocketdeck $version\", \"body\": $body}" \
    | jq -r .id) || true
case $release_id in
    ''|null) echo "creating the release failed (are releases enabled for the repository?)" >&2; exit 1 ;;
esac

for f in pocketdeck.app SHA256SUMS; do
    curl -sSf -X POST "$api/releases/$release_id/assets?name=$f" \
        -H "Authorization: token $CODEBERG_TOKEN" \
        -F "attachment=@$dist/$f" >/dev/null
    echo "uploaded $f"
done
echo "https://codeberg.org/$repo/releases/tag/$tag"
