#!/bin/sh
# Builds and runs the host CLI in Docker (Linux, native arch of the Docker host).
# Usage: scripts/cli.sh <login|list|sync> [options]
# Server: export READECK_URL=https://readeck.example.org (or pass --base).
# State (token) lives in .state/, articles in out/articles/; both are git-ignored.
set -eu

cd "$(dirname "$0")/.."
image=pocketdeck-build

docker build -q -t "$image" docker/ >/dev/null

docker run --rm -it \
    -v "$PWD":/src \
    -v pocketdeck-cargo:/usr/local/cargo/registry \
    -e CARGO_TARGET_DIR=/src/target/host \
    -e READECK_URL \
    "$image" \
    sh -c 'cargo build -q --release --bin readeck-cli && exec target/host/release/readeck-cli "$@"' readeck-cli "$@"
