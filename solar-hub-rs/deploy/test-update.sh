#!/usr/bin/env bash
# Installs the hub as version 0.0.1 and updates it through the web API to the
# newest published release. Changes the system: only for throwaway CI machines.
set -euo pipefail
[ "${CI:-}" = true ] || { echo "only for CI machines" >&2; exit 1; }
cd "$(dirname "$0")/.."
hub=http://127.0.0.1:8787

say() { printf '\n== %s\n' "$*"; }
version() { curl -fsS -m 5 "$hub/api/v1/healthz" | sed -n 's/.*"version": *"\([^"]*\)".*/\1/p'; }
wait_for() { # seconds, command...
  local left=$1; shift
  until "$@"; do left=$((left - 1)); [ "$left" -gt 0 ] || return 1; sleep 1; done
}
answers() { [ "$(version 2>/dev/null)" = "$1" ]; }
state_is() { curl -fsS -m 5 "$hub/api/v1/update/status" 2>/dev/null | grep -q "\"state\":\"$1\""; }

say "Build version 0.0.1"
sed -i.bak '0,/^version = ".*"/s//version = "0.0.1"/' Cargo.toml 2>/dev/null || true
grep -q '^version = "0.0.1"' Cargo.toml || perl -0pi -e 's/^version = "[^"]*"/version = "0.0.1"/m' Cargo.toml
# The release description for the times when GitHub refuses anonymous questions.
if [ -s "${UPDATE_TEST_RELEASE:-}" ]; then
  SOLARHUB_TEST_RELEASE=$(cat "$UPDATE_TEST_RELEASE"); export SOLARHUB_TEST_RELEASE
fi
cargo build --release -p solar-hub
unset SOLARHUB_TEST_RELEASE
exe=target/release/solarhub; [ -f "$exe.exe" ] && exe="$exe.exe"

if [ "$(uname -s)" != Darwin ] && [ "$(uname -s)" != Linux ]; then installer=; else
  # Install from an archive packed the way releases are.
  packed="$(mktemp -d)"
  bash deploy/pack.sh "$exe" "$packed/release.tar.gz"
  tar -tzf "$packed/release.tar.gz" | grep / && { echo "the archive has subfolders"; exit 1; }
  tar -xzf "$packed/release.tar.gz" -C "$packed"
  installer="$packed/install.sh"
fi

case "$(uname -s)" in
  Linux)
    # GitHub's machines let everybody write here; the helper refuses that.
    sudo chmod 777 /usr/local/bin
    "$installer" --binary "$packed/solarhub"
    systemctl is-active --quiet solarhub-update.path && { echo "unsafe folder accepted"; exit 1; }
    sudo chmod 755 /usr/local/bin
    sudo /usr/local/bin/solarhub update --enable-ui ;;
  Darwin) "$installer" --binary "$packed/solarhub" ;;
  *)
    dir="$LOCALAPPDATA/solarhub-test"; mkdir -p "$dir"; cp "$exe" "$dir/solarhub.exe"
    # The tray normally starts the hub again; here a tiny script does.
    printf 'Set s = CreateObject("WScript.Shell")\r\ns.Run """%s\\solarhub.exe"" serve", 0, False\r\n' "$(cygpath -w "$dir")" > "$dir/solarhub-start.vbs"
    "$dir/solarhub.exe" init >/dev/null || true
    (cd "$dir" && wscript.exe solarhub-start.vbs) ;;
esac
wait_for 60 answers 0.0.1 || { echo "the hub did not start"; exit 1; }

say "Requests from another site are refused"
code=$(curl -s -o /dev/null -w '%{http_code}' -X POST -H 'Origin: https://evil.example' "$hub/api/v1/update/apply")
case "$code" in 400|403) ;; *) echo "expected 400 or 403, got $code"; exit 1;; esac

say "Check"
curl -fsS "$hub/api/v1/update/check" > check.json
cat check.json | cut -c1-400; echo
grep -q '"can_apply":true' check.json
grep -q '"update_available":true' check.json
latest=$(sed -n 's/.*"latest_version": *"\([^"]*\)".*/\1/p' check.json)
echo "newest release: $latest"

if [ "$(uname -s)" = Linux ]; then
  say "A version that does not start is rolled back"
  sudo mkdir -p /etc/systemd/system/solarhub.service.d
  printf '[Service]\nExecStartPre=/bin/sh -c "/usr/local/bin/solarhub --version | grep -q 0.0.1"\n' |
    sudo tee /etc/systemd/system/solarhub.service.d/zz-test.conf >/dev/null
  sudo systemctl daemon-reload
  curl -fsS -X POST "$hub/api/v1/update/apply"
  wait_for 240 state_is failed || { cat /run/solarhub-update/status.json; journalctl -u solarhub-update -n 40; exit 1; }
  curl -fsS "$hub/api/v1/update/status"
  wait_for 60 answers 0.0.1
  sudo rm /etc/systemd/system/solarhub.service.d/zz-test.conf
  sudo systemctl daemon-reload
fi

say "Update"
curl -fsS -X POST "$hub/api/v1/update/apply"
wait_for 240 answers "$latest" || {
  curl -s "$hub/api/v1/update/status" || true
  journalctl -u solarhub-update -u solarhub -n 60 2>/dev/null || true
  cat "${LOCALAPPDATA:-/nonexistent}/solarhub-test/update.log" 2>/dev/null || true
  exit 1
}
if [ "$(uname -s)" = Linux ]; then
  wait_for 60 grep -q '"done"' /run/solarhub-update/status.json
  cat /run/solarhub-update/status.json
  say "Restarting the hub does not start another update"
  before=$(stat -c %Y /run/solarhub-update/status.json)
  sudo systemctl restart solarhub; sleep 5
  [ "$before" = "$(stat -c %Y /run/solarhub-update/status.json)" ]
fi
say "Updated from 0.0.1 to $(version)"
