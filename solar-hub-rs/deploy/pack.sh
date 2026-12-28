#!/usr/bin/env bash
# Packs a release archive for Linux or macOS: pack.sh <binary> <archive.tar.gz>
# Everything lies in one folder. The updater of version 1.0.11 unpacks the whole
# archive and newer versions of tar cannot create subfolders inside its service.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
dist="$(mktemp -d)"
cp "$1" "$dist/solarhub"
strip "$dist/solarhub" || true
cp "$here/../install.sh" "$dist/install.sh"
cp "$here/install.sh" "$dist/install-service.sh"
cp "$here/systemd/solarhub.service" "$dist/solarhub.service"
chmod +x "$dist/solarhub" "$dist/install.sh" "$dist/install-service.sh"
tar -czf "$2" -C "$dist" solarhub install.sh install-service.sh solarhub.service
rm -r "$dist"
