#!/bin/sh
# Runs the unit tests on the host (Linux, inside the build image).
set -eu

cd "$(dirname "$0")/.."
image=pocketdeck-build

docker build -q -t "$image" docker/ >/dev/null

docker run --rm \
    -v "$PWD":/src \
    -v pocketdeck-cargo:/usr/local/cargo/registry \
    -e CARGO_TARGET_DIR=/src/target/host \
    "$image" \
    cargo test --lib "$@"
