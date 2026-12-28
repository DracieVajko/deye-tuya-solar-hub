#!/usr/bin/env bash
# Solar Hub easy installer for Linux, Raspberry Pi and macOS.
#
#   Linux / Raspberry Pi:  ./install.sh              (asks sudo, installs systemd service + auto-start)
#   macOS:                 ./install.sh              (installs ~/.local/bin + LaunchAgent auto-start)
#   Options: --binary PATH | --config PATH | --no-service | --no-start | --setup | --system
#
# It uses a local binary (--binary / SOLARHUB_BINARY), the built
# target/release/solarhub, builds from source with cargo, or downloads from
# SOLARHUB_DOWNLOAD_URL / GitHub releases when SOLARHUB_REPO is set.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN_ARG=""
CONFIG_ARG=""
MODE=""
NO_SERVICE=0
NO_START=0
RUN_SETUP=0

usage() {
  cat <<'USAGE'
Solar Hub installer (Linux / Raspberry Pi / macOS)

Usage: ./install.sh [options]

Options:
  --system              Force system-wide install (Linux/Raspberry Pi systemd)
  --user                Force per-user install (macOS uses this by default)
  --binary PATH         Use this solarhub binary
  --config PATH         Use/store config at PATH
  --no-service          Install the binary only (no service/auto-start)
  --no-start            Do not start the service now
  --setup               Run the interactive `solarhub setup` after install
  -h, --help            Show this help

Environment:
  SOLARHUB_BINARY       Same as --binary
  SOLARHUB_CONFIG       Same as --config
  SOLARHUB_DOWNLOAD_URL Direct URL to a solarhub binary/tarball
  SOLARHUB_REPO         GitHub owner/repo for release downloads (optional)
  SOLARHUB_VERSION      Release tag (default: latest)
USAGE
}

while [ $# -gt 0 ]; do
  case "$1" in
    --system) MODE="system"; shift ;;
    --user) MODE="user"; shift ;;
    --binary) BIN_ARG="${2:-}"; shift 2 ;;
    --config) CONFIG_ARG="${2:-}"; shift 2 ;;
    --no-service) NO_SERVICE=1; shift ;;
    --no-start) NO_START=1; shift ;;
    --setup) RUN_SETUP=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "Unknown option: $1" >&2; usage >&2; exit 2 ;;
  esac
done

OS="$(uname -s)"
ARCH="$(uname -m)"
case "$ARCH" in
  x86_64|amd64) ARCH="x86_64" ;;
  aarch64|arm64) ARCH="aarch64" ;;
  armv7l|armv7) ARCH="armv7" ;;
esac
[ -n "$BIN_ARG" ] || BIN_ARG="${SOLARHUB_BINARY:-}"
[ -n "$CONFIG_ARG" ] || CONFIG_ARG="${SOLARHUB_CONFIG:-}"

log() { printf '==> %s\n' "$*" >&2; }
fail() { printf 'error: %s\n' "$*" >&2; exit 1; }

find_binary() {
  if [ -n "$BIN_ARG" ]; then
    [ -f "$BIN_ARG" ] || fail "binary not found: $BIN_ARG"
    printf '%s\n' "$BIN_ARG"
    return 0
  fi
  if [ -x "$SCRIPT_DIR/solarhub" ]; then
    printf '%s\n' "$SCRIPT_DIR/solarhub"
    return 0
  fi
  if [ -x "$SCRIPT_DIR/target/release/solarhub" ]; then
    printf '%s\n' "$SCRIPT_DIR/target/release/solarhub"
    return 0
  fi
  if [ -n "${SOLARHUB_DOWNLOAD_URL:-}" ]; then
    dl="$(mktemp -d)"
    log "Downloading $SOLARHUB_DOWNLOAD_URL"
    curl -fsSL "$SOLARHUB_DOWNLOAD_URL" -o "$dl/solarhub.download"
    if tar -tf "$dl/solarhub.download" >/dev/null 2>&1; then
      tar -xf "$dl/solarhub.download" -C "$dl"
      found="$(find "$dl" -type f -name solarhub -perm -u+x | head -1 || true)"
      [ -n "$found" ] || found="$(find "$dl" -type f -name solarhub | head -1 || true)"
      [ -n "$found" ] || fail "archive did not contain a solarhub binary"
      chmod +x "$found"
      printf '%s\n' "$found"
      return 0
    fi
    chmod +x "$dl/solarhub.download"
    printf '%s\n' "$dl/solarhub.download"
    return 0
  fi
  if [ -n "${SOLARHUB_REPO:-}" ]; then
    osname="$(printf '%s' "$OS" | tr '[:upper:]' '[:lower:]')"
    [ "$osname" = "darwin" ] && osname="macos"
    version="${SOLARHUB_VERSION:-latest}"
    if [ "$version" = "latest" ]; then
      base="https://github.com/${SOLARHUB_REPO}/releases/latest/download"
    else
      base="https://github.com/${SOLARHUB_REPO}/releases/download/${version}"
    fi
    asset="solarhub-${osname}-${ARCH}.tar.gz"
    tmp="$(mktemp -d)"
    log "Downloading ${base}/${asset}"
    if curl -fsSL "${base}/${asset}" -o "$tmp/$asset"; then
      tar -xzf "$tmp/$asset" -C "$tmp"
      found="$(find "$tmp" -type f -name solarhub | head -1 || true)"
      [ -n "$found" ] || fail "release archive did not contain solarhub"
      chmod +x "$found"
      printf '%s\n' "$found"
      return 0
    fi
    fail "could not download ${base}/${asset}"
  fi
  if [ -f "$SCRIPT_DIR/Cargo.toml" ] && command -v cargo >/dev/null 2>&1; then
    log "Building release binary with cargo (first build can take a few minutes)..."
    (cd "$SCRIPT_DIR" && cargo build --release) >&2
    if [ -x "$SCRIPT_DIR/target/release/solarhub" ]; then
      printf '%s\n' "$SCRIPT_DIR/target/release/solarhub"
      return 0
    fi
  fi
  fail "no solarhub binary found. Run from the repo (with target/release/solarhub or cargo), pass --binary, or set SOLARHUB_DOWNLOAD_URL/SOLARHUB_REPO."
}

BIN_SRC="$(find_binary)"
log "Using binary: $BIN_SRC"

if [ "$OS" = "Darwin" ]; then
  INSTALL_DIR="$HOME/.local/bin"
  mkdir -p "$INSTALL_DIR"
  install -m 755 "$BIN_SRC" "$INSTALL_DIR/solarhub"
  BIN="$INSTALL_DIR/solarhub"
  CONFIG="${CONFIG_ARG:-$HOME/.config/solarhub/config.toml}"
  mkdir -p "$(dirname "$CONFIG")"
  if [ ! -f "$CONFIG" ]; then
    "$BIN" --config "$CONFIG" init >/dev/null
    echo "Created example config: $CONFIG"
  fi
  path_added=0
  for rc in "$HOME/.zshrc" "$HOME/.bash_profile" "$HOME/.profile"; do
    if [ -f "$rc" ] && ! grep -q '\.local/bin' "$rc" 2>/dev/null; then
      printf '\nexport PATH="$HOME/.local/bin:$PATH"\n' >> "$rc"
      path_added=1
    fi
  done
  if [ "$path_added" -eq 0 ] && ! grep -qs '\.local/bin' "$HOME/.zshrc" "$HOME/.zprofile" "$HOME/.bash_profile" "$HOME/.profile" 2>/dev/null; then
    printf '\nexport PATH="$HOME/.local/bin:$PATH"\n' >> "$HOME/.zprofile"
  fi
  if [ "$NO_SERVICE" -eq 0 ]; then
    PLIST="$HOME/Library/LaunchAgents/com.solarhub.plist"
    LOG_DIR="$HOME/Library/Logs"
    mkdir -p "$(dirname "$PLIST")" "$LOG_DIR"
    {
      echo '<?xml version="1.0" encoding="UTF-8"?>'
      echo '<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">'
      echo '<plist version="1.0">'
      echo '<dict>'
      echo '  <key>Label</key><string>com.solarhub</string>'
      echo '  <key>ProgramArguments</key>'
      echo '  <array>'
      echo "    <string>$BIN</string>"
      echo '    <string>--config</string>'
      echo "    <string>$CONFIG</string>"
      echo '    <string>serve</string>'
      echo '  </array>'
      echo '  <key>EnvironmentVariables</key>'
      echo '  <dict>'
      echo "    <key>SOLARHUB_CONFIG</key><string>$CONFIG</string>"
      echo '    <key>RUST_LOG</key><string>info</string>'
      echo '  </dict>'
      echo '  <key>RunAtLoad</key><true/>'
      echo '  <key>KeepAlive</key><true/>'
      echo "  <key>StandardOutPath</key><string>$LOG_DIR/solarhub.out.log</string>"
      echo "  <key>StandardErrorPath</key><string>$LOG_DIR/solarhub.err.log</string>"
      echo '</dict>'
      echo '</plist>'
    } > "$PLIST"
    launchctl bootout "gui/$(id -u)/com.solarhub" >/dev/null 2>&1 || true
    if [ "$NO_START" -eq 0 ]; then
      launchctl bootstrap "gui/$(id -u)" "$PLIST" >/dev/null 2>&1 || launchctl load -w "$PLIST" >/dev/null 2>&1 || true
      echo "LaunchAgent installed: $PLIST (auto-starts at login)"
    fi
  fi
  if [ "$RUN_SETUP" -eq 1 ]; then "$BIN" --config "$CONFIG" setup; fi
  cat <<TEXT

Solar Hub installed on macOS.
  binary : $BIN
  config : $CONFIG
  logs   : ~/Library/Logs/solarhub.*.log
  open a new terminal, then:
    solarhub setup          # devices, Tuya/Deye keys, AI model
    solarhub status
    solarhub service status|restart|toggle
    solarhub integrate list # Claude, Codex, OpenCode, ChatGPT, ...
  dashboard: http://127.0.0.1:8787/
TEXT
  exit 0
fi

if [ "$OS" != "Linux" ]; then
  fail "unsupported OS: $OS (on Windows use install.ps1)"
fi

# ---- Linux / Raspberry Pi: systemd system install ----
if [ "$MODE" = "user" ]; then
  fail "--user is not supported on Linux because auto-start uses the systemd system service; run with sudo or let the installer call sudo."
fi
if [ "$(id -u)" -ne 0 ]; then
  if command -v sudo >/dev/null 2>&1; then
    log "Installing system-wide with sudo (systemd service auto-starts at boot)..."
    ARGS=(--system --binary "$BIN_SRC")
    [ -n "$CONFIG_ARG" ] && ARGS+=(--config "$CONFIG_ARG")
    [ "$NO_START" -eq 1 ] && ARGS+=(--no-start)
    [ "$NO_SERVICE" -eq 1 ] && ARGS+=(--no-service)
    [ "$RUN_SETUP" -eq 1 ] && ARGS+=(--setup)
    exec sudo -E bash "$0" "${ARGS[@]}"
  fi
  fail "root/sudo is required on Linux (systemd service install). Re-run with sudo."
fi

CONFIG_DIR="/home/solarhub/.config/solarhub"
CONFIG_FILE="$CONFIG_DIR/config.toml"

if [ "$NO_SERVICE" -eq 0 ]; then
  if [ -d /run/systemd/system ] || [ -d /etc/systemd/system ]; then
    # Release archives have it next to this file, the repository in deploy/.
    SERVICE_INSTALLER="$SCRIPT_DIR/install-service.sh"
    [ -f "$SERVICE_INSTALLER" ] || SERVICE_INSTALLER="$SCRIPT_DIR/deploy/install.sh"
    bash "$SERVICE_INSTALLER" "$BIN_SRC"
  else
    log "systemd not detected; installing the binary only"
    install -m 755 "$BIN_SRC" /usr/local/bin/solarhub
    mkdir -p "$CONFIG_DIR"
    if [ ! -f "$CONFIG_FILE" ]; then
      /usr/local/bin/solarhub --config "$CONFIG_FILE" init >/dev/null
    fi
  fi
else
  install -m 755 "$BIN_SRC" /usr/local/bin/solarhub
  mkdir -p "$CONFIG_DIR"
  if [ ! -f "$CONFIG_FILE" ]; then
    /usr/local/bin/solarhub --config "$CONFIG_FILE" init >/dev/null
  fi
fi

if [ -n "$CONFIG_ARG" ] && [ "$CONFIG_ARG" != "$CONFIG_FILE" ]; then
  [ -f "$CONFIG_ARG" ] || fail "config not found: $CONFIG_ARG"
  mkdir -p "$CONFIG_DIR"
  install -m 644 "$CONFIG_ARG" "$CONFIG_FILE"
  if [ -f "$(dirname "$CONFIG_ARG")/.env" ]; then
    install -m 600 "$(dirname "$CONFIG_ARG")/.env" "$CONFIG_DIR/.env"
  fi
fi

if id solarhub >/dev/null 2>&1; then
  chown solarhub:solarhub "$CONFIG_DIR/config.toml" 2>/dev/null || true
  [ -f "$CONFIG_DIR/.env" ] && chown solarhub:solarhub "$CONFIG_DIR/.env" || true
  chmod 755 /home/solarhub /home/solarhub/.config "$CONFIG_DIR" 2>/dev/null || true
  chmod 644 "$CONFIG_FILE" 2>/dev/null || true
  [ -f "$CONFIG_DIR/.env" ] && chmod 600 "$CONFIG_DIR/.env" || true
fi

if [ "$NO_START" -eq 0 ] && [ "$NO_SERVICE" -eq 0 ] && [ -d /run/systemd/system ]; then
  systemctl restart solarhub || true
fi
if [ "$RUN_SETUP" -eq 1 ]; then
  sudo -u solarhub -H /usr/local/bin/solarhub --config "$CONFIG_FILE" setup
fi

cat <<TEXT

Solar Hub installed (Linux / Raspberry Pi).
  binary : /usr/local/bin/solarhub
  config : $CONFIG_FILE
  service: systemd 'solarhub' (auto-start at boot)
  dashboard: http://127.0.0.1:8787/

Everyday commands (no folder hunting):
  solarhub status
  solarhub devices
  solarhub ask "Mám dobíjať batériu?"
  solarhub service status|restart|toggle
  solarhub models / solarhub model <id>
  solarhub integrate list   # Claude, Codex, OpenCode, Cindy, Hermes, Claw, ChatGPT

First time setup:
  sudo -u solarhub -H /usr/local/bin/solarhub --config $CONFIG_FILE setup
TEXT
