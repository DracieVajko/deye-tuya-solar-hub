# Install Deye & Tuya Solar Hub (Windows, macOS, Linux, Raspberry Pi)

One local Rust binary for **Deye hybrid inverters and Tuya smart devices** + service + CLI + MCP/OpenAI server. After install,
`solarhub` works from any terminal — no folder hunting, no `--config` or `--hub`.

## Install from release asset or source

Release archives (Windows zip, Linux/macOS tar.gz, all with `.sha256`): [latest release](https://github.com/DracieVajko/deye-tuya-solar-hub/releases/latest). The zip/tar includes the installer script next to the binary; run it from the extracted folder. From a git checkout use `solar-hub-rs/`.

Web UI screenshots, plugin UI and the showcase video are documented in [`../docs/UI.md`](../docs/UI.md). The Cindy plugin is installed from [`../solar-agent-pack/cindy/`](../solar-agent-pack/cindy/) via Cindy Forge (`ghost_forge_install` / `.cindy` package); see [`../solar-agent-pack/README.md`](../solar-agent-pack/README.md).

## Windows

```powershell
cd solar-hub-rs
powershell -ExecutionPolicy Bypass -File .\install.ps1
```

or double-click `install.cmd`, or add `-Setup` to run the interactive wizard.

The installer (no Administrator needed):

- installs `%LOCALAPPDATA%\solarhub\solarhub.exe`
- copies/seeds `%APPDATA%\solarhub\config.toml` and `.env` (keeps existing)
- creates `solarhub` wrapper in `%LOCALAPPDATA%\Microsoft\WindowsApps`
- adds the install folder to user `PATH` and sets `SOLARHUB_CONFIG`
- installs a hidden **system tray supervisor** (`solarhub-tray.ps1`) — no command
  prompt/console window opens; the hub runs hidden in the background and restarts
  itself if it exits unexpectedly
- tray icon menu: **Open dashboard**, **Start hub**, **Stop hub**, **Restart hub**,
  **Auto-start at login**, **Exit (stop hub)**; double-click opens the dashboard
- enables auto-start at logon via `Startup\SolarHub.vbs` (hidden, no cmd window)
- starts the hub hidden in background and waits for `http://127.0.0.1:8787/api/v1/healthz`

The tray helper is only a supervisor around `solarhub.exe serve`; all CLI
commands (`solarhub status`, `solarhub service ...`, `solarhub integrate ...`)
work as before. `solarhub service status` reports both the hub process and the
tray supervisor; `solarhub service disable`/`toggle` stop/start both.

`status` also inspects the Startup entry itself: it shows the entry path and
launcher/tray helper state, and reports `disabled in Windows` when the entry is
switched off in **Task Manager > Startup apps** (Windows stores that switch in
`StartupApproved\StartupFolder`). `solarhub service enable` repairs missing
launcher scripts and clears that switch; re-running `install.ps1` does the same.
It also warns about a leftover legacy `SolarHub.cmd` entry or a duplicate
`SolarHub` scheduled task.

Everyday commands in any new terminal:

```powershell
solarhub setup          # devices, Tuya/Deye keys, AI model
solarhub status
solarhub service status|start|stop|restart|enable|disable|toggle
solarhub integrate list
```

`-NoStart`, `-NoAutostart`, `-NoPath`, `-Config PATH`, `-Binary PATH` are available.

## Linux (Ubuntu/Debian/Fedora/Arch...) and Raspberry Pi

```bash
cd solar-hub-rs
./install.sh            # automatically re-runs with sudo for the systemd service
# or: sudo ./install.sh --setup
```

- binary: `/usr/local/bin/solarhub` (on `PATH` for every user)
- service: systemd `solarhub`, **enabled** (starts automatically at boot)
- config: `/home/solarhub/.config/solarhub/config.toml`; secrets `.env` mode 600
- CLI auto-detects the readable config and the local hub port (8787 or 8788)
- installs from `target/release/solarhub`, builds with `cargo` if needed, or
  downloads from `SOLARHUB_DOWNLOAD_URL` / `SOLARHUB_REPO` if set

Raspberry Pi (ARM64; ARMv7 builds from source):

```bash
# on the Pi (or copy a cross-compiled binary / release archive first)
./install.sh
sudo -u solarhub -H /usr/local/bin/solarhub --config /home/solarhub/.config/solarhub/config.toml setup
```

Everyday commands:

```bash
solarhub status
solarhub devices
solarhub ask "Mám teraz dobíjať batériu?"
solarhub service status
solarhub service toggle       # auto-start off+stop <-> on+start
solarhub service restart
solarhub models               # list AI models on the configured endpoint
solarhub model <model-id>
solarhub integrate list
```

## macOS

```bash
cd solar-hub-rs
./install.sh
```

- binary: `~/.local/bin/solarhub` (installer adds it to shell profiles)
- LaunchAgent: `~/Library/LaunchAgents/com.solarhub.plist`, auto-starts at login
- config: `~/.config/solarhub/config.toml`
- logs: `~/Library/Logs/solarhub.out.log` and `solarhub.err.log`
- control with `solarhub service status|restart|toggle` (launchctl)

## Updating from GitHub

Standalone installs can update themselves from GitHub releases
(`DracieVajko/deye-tuya-solar-hub`, tag `solarhub-v*`):

```bash
solarhub update --check     # show current vs latest release
solarhub update             # confirm -> download, SHA-256 verify, install, restart
solarhub update --yes       # non-interactive (used by tray/UI)
solarhub update --force     # reinstall current latest release
```

- Windows: the tray menu has **Update from GitHub**; the Web UI Settings →
  Software update also has a Check / Install button. The updater stages the new
  `.exe`, waits for the CLI to exit, stops the tray/hub, replaces the binary and
  restarts the tray hidden.
- Linux / Raspberry Pi: **Settings → Software update** in the Web UI installs the
  update. New installations have it on. An older one needs this once:

  ```bash
  sudo solarhub update --enable-ui
  ```

  The hub user cannot change its own program. It only writes a request file; the
  root service `solarhub-update` then installs the newest official release and
  puts the previous version back when the new one does not start. Anyone who may
  open the Web UI can start an update, so set `api_token` on a shared network.
  Turn it off with `sudo systemctl disable --now solarhub-update.path`.
- macOS: replaces `~/.local/bin/solarhub` and restarts the LaunchAgent.
- Release assets are `solarhub-<os>-<arch>.tar.gz` / `.zip` plus `.sha256`
  checksum files (built by `.github/workflows/solarhub-release.yml` for Linux x86_64/aarch64, Windows x86_64, macOS x86_64/aarch64); the
  updater refuses a missing or mismatched checksum. The workflow pins all GitHub Actions to commit SHAs and keeps `contents: write` only on the isolated release job.

## Build / download options

```bash
# local build first
cargo build --release

# direct download of a binary or .tar.gz
SOLARHUB_DOWNLOAD_URL=https://.../solarhub-linux-aarch64.tar.gz ./install.sh

# GitHub releases (assets: solarhub-<os>-<arch>.tar.gz)
SOLARHUB_REPO=owner/repo ./install.sh
SOLARHUB_REPO=owner/repo SOLARHUB_VERSION=v0.1.0 ./install.sh
```

A GitHub Actions workflow (`.github/workflows/solarhub-release.yml`) builds
release archives for Linux x86_64, Linux aarch64 (Raspberry Pi), Windows x86_64,
macOS x86_64 and macOS arm64.

## Works with every AI harness

After install, the hub exposes three integration surfaces:

| Surface | Address / command |
|---|---|
| **MCP stdio** | `solarhub mcp` (auto-detects local hub/config) |
| **MCP HTTP** (JSON-RPC) | `POST http://127.0.0.1:8787/mcp` |
| **OpenAI-compatible API** | `http://127.0.0.1:8787/v1` (`/models`, `/chat/completions`, non-streaming) |
| **OpenAPI 3.1 spec** | `http://127.0.0.1:8787/openapi.json` |

WSL users: hub port is 8788; `solarhub` auto-detects it and `solarhub mcp`
uses it automatically.

| Harness | Recommended | One command |
|---|---|---|
| **Claude Code** | MCP stdio | `solarhub integrate claude-code --write` |
| **Claude Desktop** | MCP stdio | `solarhub integrate claude-desktop --write` |
| **Codex CLI** | MCP stdio | `solarhub integrate codex --write` |
| **OpenCode** | MCP stdio (`opencode mcp add`) | `solarhub integrate opencode --write` |
| **Cursor** | MCP stdio | `solarhub integrate cursor --write` |
| **Windsurf** | MCP stdio | `solarhub integrate windsurf --write` |
| **Cindy** | plugin `solar-energy-hub` (Energy panel with charts/logs/DP controls + settings + 18 tools) | install `solar-agent-pack/cindy` via Cindy Forge |
| **Hermes** | OpenAI endpoint + MCP | `solarhub integrate hermes` |
| **Claw / OpenClaw** | OpenAI endpoint + MCP | `solarhub integrate claw` |
| **ChatGPT (web/desktop)** | OpenAPI Actions or remote MCP over HTTPS tunnel | `solarhub integrate chatgpt` |
| **Any other OpenAI client** | base URL + model `solar-energy-advisor` | `solarhub integrate generic` |

`solarhub integrate <name>` prints copy-paste config; `--write` merges it into
the detected local config with a timestamped backup (it uses the absolute
binary path on Windows so GUI apps don't need your `PATH`). `solarhub integrate
list` shows all targets and paths.

ChatGPT cannot reach loopback; expose the hub over HTTPS first
(`cloudflared tunnel --url http://127.0.0.1:8787` or Tailscale Funnel) and
import `https://<tunnel>/openapi.json` (or add `https://<tunnel>/mcp` as a
remote MCP connector). Set `SOLARHUB_API_TOKEN` before exposing anything
publicly; don't expose command endpoints without a token.

## Config and service paths

| OS | Binary | Config | Service / auto-start |
|---|---|---|---|
| Windows | `%LOCALAPPDATA%\solarhub\solarhub.exe` | `%APPDATA%\solarhub\config.toml` + `.env` | Hidden tray supervisor + Startup `SolarHub.vbs` |
| Linux / Pi | `/usr/local/bin/solarhub` | `/home/solarhub/.config/solarhub/config.toml` + `.env` | systemd `solarhub` |
| macOS | `~/.local/bin/solarhub` | `~/.config/solarhub/config.toml` + `.env` | LaunchAgent `com.solarhub` |

Secrets live only in the git-ignored `.env`; the Cindy plugin settings page and
`solarhub` CLI edit the same config on the hub machine.
