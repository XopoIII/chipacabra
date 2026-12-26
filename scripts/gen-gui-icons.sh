#!/bin/sh
# Regenerates the pixel-art Chupacabra SVGs and platform-aligned Tauri GUI icons
# (Apple HIG 824/1024 squircle for macOS .icns; 896/1024 standard for Windows/Linux).
# Requires Cargo, ImageMagick (`magick`) and the Tauri CLI (`ui/node_modules/.bin/tauri`).
set -eu
root="$(cd "$(dirname "$0")/.." && pwd)"
gui="$root/crates/chipacabra-gui"
cargo run --quiet -p chipacabra-core --example gen_brand_assets
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

# Windows (.ico) and Linux (PNGs): 896/1024 safe area
magick -filter point -background none "$gui/icons/icon.svg" -resize 1024x1024 "$tmp/icon-standard.png"
"$gui/ui/node_modules/.bin/tauri" icon "$tmp/icon-standard.png" -o "$gui/icons"

# macOS (.icns): Apple HIG 824/1024 squircle with 100px outer margin
mkdir -p "$tmp/macos"
magick -filter point -background none "$gui/icons/icon-macos.svg" -resize 1024x1024 "$tmp/icon-macos.png"
"$gui/ui/node_modules/.bin/tauri" icon "$tmp/icon-macos.png" -o "$tmp/macos"
cp "$tmp/macos/icon.icns" "$gui/icons/icon.icns"

rm -rf "$gui/icons/android" "$gui/icons/ios" "$gui/icons"/Square*.png \
  "$gui/icons/StoreLogo.png" "$gui/icons/64x64.png"
