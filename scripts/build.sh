#!/bin/sh
# Builds the PocketBook apps in Docker and copies them to out/<name>.app.
# Usage: scripts/build.sh [bin ...]   (default: pocketdeck)
set -eu

cd "$(dirname "$0")/.."
image=pocketdeck-build
target=armv7-unknown-linux-gnueabi
glibc=2.23
# zig cc defaults to ARMv4T for arm-linux-gnueabi; ring's assembly needs ARMv7 (device: Cortex-A7 class).

docker build -q -t "$image" docker/ >/dev/null

bins=${*:-pocketdeck}
args=""
for b in $bins; do args="$args --bin $b"; done

docker run --rm \
    -v "$PWD":/src \
    -v pocketdeck-cargo:/usr/local/cargo/registry \
    -e CFLAGS_armv7_unknown_linux_gnueabi=-mcpu=cortex_a7 \
    "$image" \
    cargo zigbuild --release --features device --target "$target.$glibc" $args

mkdir -p out
for b in $bins; do
    cp "target/$target/release/$b" "out/$b.app"
    echo "out/$b.app"
done
