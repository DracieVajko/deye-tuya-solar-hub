#!/usr/bin/env bash
# Builds a .deb: build-deb.sh <solarhub binary> <version> <amd64|arm64> <out.deb>
# Contents: /usr/bin/solarhub, a per-user systemd unit (systemctl --user enable
# --now solarhub), the system unit as an example, a menu entry and icons.
set -euo pipefail
bin="$1"; version="$2"; arch="$3"; out="$4"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
assets="$here/../../../assets"
root="$(mktemp -d)"
install -Dm755 "$bin" "$root/usr/bin/solarhub"
strip "$root/usr/bin/solarhub" || true
install -Dm755 "$here/solarhub-open" "$root/usr/share/solarhub/solarhub-open"
install -Dm644 "$here/solarhub-user.service" "$root/usr/lib/systemd/user/solarhub.service"
install -Dm644 "$here/../systemd/solarhub.service" "$root/usr/share/doc/solarhub/examples/solarhub.service"
install -Dm644 "$here/solar-hub.desktop" "$root/usr/share/applications/solar-hub.desktop"
for s in 16 32 48 64 192 256 512; do
  install -Dm644 "$assets/icon-$s.png" "$root/usr/share/icons/hicolor/${s}x${s}/apps/solarhub.png"
done
install -Dm644 "$assets/icon.svg" "$root/usr/share/icons/hicolor/scalable/apps/solarhub.svg"
install -Dm644 "$here/../../../LICENSE" "$root/usr/share/doc/solarhub/copyright"
mkdir -p "$root/DEBIAN"
size=$(du -sk "$root/usr" | cut -f1)
cat > "$root/DEBIAN/control" <<CTRL
Package: solarhub
Version: $version
Section: utils
Priority: optional
Architecture: $arch
Maintainer: DracieVajko <noreply@github.com>
Installed-Size: $size
Recommends: xdg-utils, curl
Homepage: https://github.com/DracieVajko/deye-tuya-solar-hub
Description: Solar Hub - local energy hub
 Reads Deye inverters and Tuya devices on the LAN and serves a web
 dashboard at http://127.0.0.1:8787/. Start it per user with
 "systemctl --user enable --now solarhub".
CTRL
cat > "$root/DEBIAN/postinst" <<'POST'
#!/bin/sh
set -e
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database -q /usr/share/applications || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q -f /usr/share/icons/hicolor || true
exit 0
POST
chmod 755 "$root/DEBIAN/postinst"
dpkg-deb --root-owner-group --build "$root" "$out"
dpkg-deb --info "$out" >/dev/null
rm -rf "$root"
