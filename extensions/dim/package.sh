#!/usr/bin/env sh
# Build dist/chrome, dist/firefox and zip each with the right manifest.
set -eu
cd "$(dirname "$0")"
rm -rf dist
for t in chrome firefox; do
  d=dist/$t
  mkdir -p "$d"
  cp -r content.js icons "$d/"
  if [ "$t" = firefox ]; then cp manifest.firefox.json "$d/manifest.json"; else cp manifest.json "$d/manifest.json"; fi
  (cd "$d" && zip -qr "../d2fl-dim-$t.zip" .)
done
echo "Built dist/d2fl-dim-chrome.zip and dist/d2fl-dim-firefox.zip"
