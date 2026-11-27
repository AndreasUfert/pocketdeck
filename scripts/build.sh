#!/bin/sh
# Builds the PocketBook apps in Docker and copies them to out/<name>.app.
# Usage: scripts/build.sh [bin ...]   (default: pocketdeck)
set -eu

cd "$(dirname "$0")/.."
# Always build on linux/amd64 (emulated on ARM hosts): the output depends on the build host's
# architecture, and releases are built by GitHub Actions on amd64. Same platform, same bytes.
platform=linux/amd64
image=pocketdeck-build-amd64
target=armv7-unknown-linux-gnueabi
glibc=2.23
# zig cc defaults to ARMv4T for arm-linux-gnueabi; ring's assembly needs ARMv7 (device: Cortex-A7 class).

docker build -q --platform "$platform" -t "$image" docker/ >/dev/null

bins=${*:-pocketdeck}
args=""
for b in $bins; do args="$args --bin $b"; done

docker run --rm --platform "$platform" \
    -v "$PWD":/src \
    -v pocketdeck-cargo-amd64:/usr/local/cargo/registry \
    -e CARGO_TARGET_DIR=/src/target/amd64 \
    -e CFLAGS_armv7_unknown_linux_gnueabi=-mcpu=cortex_a7 \
    "$image" \
    cargo zigbuild --release --features device --target "$target.$glibc" $args

mkdir -p out
for b in $bins; do
    cp "target/amd64/$target/release/$b" "out/$b.app"
    echo "out/$b.app"
done
