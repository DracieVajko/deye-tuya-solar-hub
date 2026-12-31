#!/usr/bin/env bash
# Builds "Solar Hub.app" and a .dmg around it (run on macOS):
#   build-app.sh <solarhub binary> <version> <out.dmg>
# The .icns is made from assets/icon-*.png with iconutil. Signing is ad-hoc
# (no Apple Developer ID), so the first start needs right-click > Open.
set -euo pipefail
bin="$1"; version="$2"; dmg="$3"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
assets="$here/../../../assets"
work="$(mktemp -d)"
app="$work/Solar Hub.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"

iconset="$work/SolarHub.iconset"
mkdir -p "$iconset"
for s in 16 32 128 256 512; do
  sips -z "$s" "$s" "$assets/icon-512.png" --out "$iconset/icon_${s}x${s}.png" >/dev/null
  d=$((s * 2))
  sips -z "$d" "$d" "$assets/icon-512.png" --out "$iconset/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/SolarHub.icns"

sed "s/@VERSION@/$version/g" "$here/Info.plist" > "$app/Contents/Info.plist"
cp "$bin" "$app/Contents/MacOS/solarhub"
strip "$app/Contents/MacOS/solarhub" || true
cp "$here/solarhub-launcher" "$app/Contents/MacOS/solarhub-launcher"
cp "$here/com.solarhub.plist" "$app/Contents/Resources/com.solarhub.plist"
chmod +x "$app/Contents/MacOS/solarhub" "$app/Contents/MacOS/solarhub-launcher"
plutil -lint "$app/Contents/Info.plist"
codesign --force --deep --sign - "$app"
codesign --verify --deep --strict "$app"

stage="$work/dmg"
mkdir -p "$stage"
cp -R "$app" "$stage/"
ln -s /Applications "$stage/Applications"
hdiutil create -volname "Solar Hub" -srcfolder "$stage" -ov -format UDZO "$dmg"
rm -rf "$work"
