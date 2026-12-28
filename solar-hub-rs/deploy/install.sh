#!/usr/bin/env bash
# Install Solar Hub as a systemd service (Linux / Raspberry Pi OS).
# Usage (as root):
#   sudo ./deploy/install.sh [path-to-solarhub-binary]
# Without an argument it uses target/release/solarhub from the repo root.
set -euo pipefail

if [ "$(id -u)" -ne 0 ]; then
  echo "Run as root: sudo $0 [binary]" >&2
  exit 1
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(dirname "$SCRIPT_DIR")"
BIN_SRC="${1:-$REPO_DIR/target/release/solarhub}"
SERVICE_NAME="solarhub"
SERVICE_USER="solarhub"
HOME_DIR="/home/$SERVICE_USER"
CONFIG_DIR="$HOME_DIR/.config/solarhub"
DATA_DIR="$HOME_DIR/.local/share/solarhub"

if [ ! -f "$BIN_SRC" ]; then
  echo "Binary not found: $BIN_SRC" >&2
  echo "Build it first: cargo build --release" >&2
  exit 1
fi

echo "Installing Solar Hub from $BIN_SRC"
if ! command -v curl >/dev/null 2>&1; then
  apt-get update -qq >/dev/null 2>&1 || true
  apt-get install -y -qq curl ca-certificates >/dev/null 2>&1 || true
fi

if ! id "$SERVICE_USER" >/dev/null 2>&1; then
  useradd --system --create-home --shell /usr/sbin/nologin "$SERVICE_USER"
fi
# Serial access for Deye RS485 adapters (ignored if the group is absent).
if getent group dialout >/dev/null 2>&1; then
  usermod -aG dialout "$SERVICE_USER" || true
fi

install -m 755 "$BIN_SRC" /usr/local/bin/solarhub
install -d -o "$SERVICE_USER" -g "$SERVICE_USER" "$CONFIG_DIR" "$DATA_DIR"

if [ ! -f "$CONFIG_DIR/config.toml" ]; then
  sudo -u "$SERVICE_USER" -H /usr/local/bin/solarhub --config "$CONFIG_DIR/config.toml" init >/dev/null || true
  echo "Created example config: $CONFIG_DIR/config.toml"
fi
# The CLI auto-discovers this config for the service; config.toml holds only
# ${ENV_VAR} references, while .env with the actual secrets stays mode 600.
chmod 755 "$HOME_DIR" "$HOME_DIR/.config" "$CONFIG_DIR" 2>/dev/null || true
chmod 644 "$CONFIG_DIR/config.toml" 2>/dev/null || true
if [ -f "$CONFIG_DIR/.env" ]; then chmod 600 "$CONFIG_DIR/.env"; fi

UNIT="$SCRIPT_DIR/systemd/solarhub.service"
[ -f "$UNIT" ] || UNIT="$SCRIPT_DIR/solarhub.service" # release archive
install -m 644 "$UNIT" "/etc/systemd/system/$SERVICE_NAME.service"
systemctl daemon-reload
systemctl enable --now "$SERVICE_NAME"
# Lets the web page install updates without a terminal.
/usr/local/bin/solarhub update --enable-ui || echo "Updates from the web page stay off."

echo
echo "Solar Hub installed and started as systemd service '$SERVICE_NAME' (auto-start at boot)."
echo "  Dashboard/API: http://127.0.0.1:8787/"
echo
echo "Everyday commands (no folder hunting needed):"
echo "  solarhub status                 # live PV/grid/load/battery summary"
echo "  solarhub service status         # autostart + running state"
echo "  solarhub service toggle         # turn autostart/off, or on"
echo "  solarhub service restart"
echo "  solarhub models                 # list models on the AI endpoint"
echo "  solarhub model <id>             # pick the AI model"
echo
echo "Next steps:"
echo "  1) Configure devices and credentials (writes config.toml + .env):"
echo "       sudo -u $SERVICE_USER -H /usr/local/bin/solarhub --config $CONFIG_DIR/config.toml setup"
echo "  2) Check connectors:"
echo "       sudo -u $SERVICE_USER -H /usr/local/bin/solarhub --config $CONFIG_DIR/config.toml check"
echo "  3) Follow logs:"
echo "       journalctl -u $SERVICE_NAME -f"
echo "  Config edits and .env changes are hot-reloaded when watch_config = true."
