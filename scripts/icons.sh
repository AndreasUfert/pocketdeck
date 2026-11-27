#!/bin/sh
# Renders assets/icon.svg (line style, app list) and assets/logo.svg (project page) into the icons for the PocketBook app list:
# 8-bit grayscale BMP (normal and focused/inverted) and a PNG for the project page.
# Usage: scripts/icons.sh   (needs Docker; output in assets/icons/, committed)
set -eu

cd "$(dirname "$0")/.."
size=128
mkdir -p assets/icons
docker run --rm -v "$PWD/assets":/a debian:bookworm-slim sh -c "
    apt-get -qq update >/dev/null &&
    apt-get -qq install -y librsvg2-bin imagemagick >/dev/null 2>&1 &&
    rsvg-convert -w $size -h $size /a/icon.svg -o /tmp/logo.png &&
    rsvg-convert -w 512 -h 512 /a/logo.svg -o /a/icons/pocketdeck-512.png &&
    convert /tmp/logo.png -background white -flatten -colorspace Gray \
        +dither -type Palette -colors 256 -compress None BMP3:/a/icons/pocketdeck.bmp &&
    convert /tmp/logo.png -background white -flatten -colorspace Gray -negate \
        +dither -type Palette -colors 256 -compress None BMP3:/a/icons/pocketdeck_f.bmp &&
    convert /a/icons/pocketdeck.bmp -scale 400% /a/icons/preview-gray.png &&
    convert /a/icons/pocketdeck_f.bmp -scale 400% /a/icons/preview-gray_f.png
"
ls -la assets/icons
