#!/bin/sh
# Regenerates the Tauri GUI icons for macOS and Windows from one SVG source.
# Requires ImageMagick (`magick`) and the Tauri CLI (`ui/node_modules/.bin/tauri`).
set -eu
root="$(cd "$(dirname "$0")/.." && pwd)"
gui="$root/crates/chipacabra-gui"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
magick -background none "$gui/icons/icon.svg" -resize 1024x1024 "$tmp/icon.png"
"$gui/ui/node_modules/.bin/tauri" icon "$tmp/icon.png" -o "$gui/icons"
rm -rf "$gui/icons/android" "$gui/icons/ios" "$gui/icons"/Square*.png \
  "$gui/icons/StoreLogo.png" "$gui/icons/64x64.png" "$gui/icons/icon.png"
