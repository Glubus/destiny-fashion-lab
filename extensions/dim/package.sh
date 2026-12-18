#!/usr/bin/env sh
# Build dist/chrome, dist/firefox and dist/safari, each with the right manifest,
# and zip each. Safari needs a macOS step on top of this: see README.md.
set -eu
cd "$(dirname "$0")"
rm -rf dist
for t in chrome firefox safari; do
  d=dist/$t
  mkdir -p "$d"
  cp -r content.js main.js background.js icons "$d/"
  if [ "$t" = firefox ]; then cp manifest.firefox.json "$d/manifest.json"; else cp manifest.json "$d/manifest.json"; fi
  (cd "$d" && zip -qr "../d2fl-dim-$t.zip" .)
done
# An .xpi is the Firefox zip under its own name.
cp dist/d2fl-dim-firefox.zip dist/d2fl-dim-firefox.xpi
echo "Built dist/d2fl-dim-{chrome,firefox,safari}.zip and dist/d2fl-dim-firefox.xpi"
