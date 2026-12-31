<p align="center"><img src="assets/icon-192.png" alt="Deye &amp; Tuya Solar Hub" width="96"></p>

<h1 align="center">Deye &amp; Tuya Solar Hub</h1>

<p align="center"><b>Local-first solar and smart-energy hub for Deye hybrid inverters and Tuya smart devices</b><br>
Rust hub + Web UI 2.0 + Cindy plugin &amp; agent pack — with REST/WebSocket, MCP, OpenAI-compatible API, safety gate, history and self-update.</p>

<p align="center">
  <a href="https://github.com/DracieVajko/deye-tuya-solar-hub/releases/latest"><img src="https://img.shields.io/github/v/release/DracieVajko/deye-tuya-solar-hub?label=release" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-0f766e" alt="MIT license"></a>
  <a href="https://github.com/DracieVajko/deye-tuya-solar-hub/actions/workflows/solarhub-release.yml"><img src="https://img.shields.io/github/actions/workflow/status/DracieVajko/deye-tuya-solar-hub/solarhub-release.yml?label=release%20build" alt="Release workflow"></a>
</p>

> **Why this name?** Deye hybrid inverters and Tuya smart devices are the two primary integrations today (Modbus TCP/RTU/Solarman/Deye Cloud + Tuya cloud/LAN). The connector interface is extensible, so Shelly, MQTT, HTTP/JSON meters, batteries or future APIs plug in without changing the core or project identity.

## What it does

- **Deye hybrid inverter** — local Modbus TCP, Modbus RTU, Solarman V5, Deye Cloud fallback; live PV, grid, load, battery SOC/power/voltage/temperature, energy counters; inverter settings and Time-of-Use schedule read/write with read-back.
- **Tuya smart devices** — cloud end-user API (`sk-` key, optional IoT platform app), device list, **all DP codes exposed as detailed controls** (switches, relay/countdown/status, EV charger current setpoints `Set16A`/`Set32A`/`Set40A`/`Set50A`/`set80a`, …), validated writes with read-back, hourly statistics; LAN discovery/control.
- **Extensible connectors** — Shelly, generic HTTP/JSON sensors and MQTT included; new families plug in through the `DeviceConnector` trait.
- **Local data + rules** — SQLite history (timestamp-deduplicated series), persistent automation policies, deterministic rule loop in the hub (AI is never in the real-time control loop).
- **Safe control** — read-only/dry-run by default; writes require control enabled, dry-run off, allowlist match, confirmation and rate limit; every command is audited. Grid protection, anti-islanding, firmware update, raw Modbus/register writes and custom control stay permanently blocked.
- **Web UI 2.0** — responsive light/dark dashboard in a single self-contained HTML file: Overview (metric cards, energy flow, battery ring, quick devices, charts), Devices (search, rooms, tags, hide/sort, DP/settings dialogs), History & production (smoothed charts, ranges, zoom, CSV, **multi-sheet Excel export**, **AI cost/usage analysis & schedule proposals**), energy prices & tariff settings (import/export, low-tariff window, grid fee, timezone, CO₂), Automation (policy builder + templates), AI advisor (chat/agent + confirmations), Activity (sources, events, logs, audit) and Settings (sticky section nav, AI model picker, safety, credentials, MQTT, update). **34 languages + RTL**, widget presets/drag &amp; drop, keyboard chart inspection, localized errors with copyable raw detail, WCAG 2.2 AA tested.
- **Cindy plugin &amp; agent pack** — plugin `solar-energy-hub` (19 tools incl. `get_ai_analysis`, Energy panel with charts/logs/AI optimization/Tuya DP controls and full settings page), universal `SKILL.md`, MCP/OpenAI/harness configs for Claude, Codex, OpenCode, Cursor, Windsurf, Hermes, Claw, ChatGPT and generic clients.
- **Every platform** — Windows (hidden tray background, no admin, custom icon), macOS, Linux, Raspberry Pi (ARM64; build from source for ARMv7 if needed), easy installers, release archives + `.sha256` for all five targets.
- **Standalone updater** — `solarhub update` / `--check` downloads the latest GitHub release asset for the current OS/arch, **requires a valid SHA-256 checksum**, replaces the binary and restarts systemd/LaunchAgent/tray automatically; the Web UI Settings → Software update and Windows tray expose the same update check.

## Project structure

| Path | Component |
|---|---|
| [`solar-hub-rs/`](solar-hub-rs/) | Rust workspace: `solar-core`, `solar-connectors`, `solar-hub` (CLI, service, REST/WS API, MCP, OpenAI endpoint, embedded Web UI) |
| [`solar-agent-pack/`](solar-agent-pack/) | Cindy plugin source (`cindy/`), expert AI skills (`skills/` for Tuya, Deye, solar optimization, data analysis), universal `SKILL.md`, MCP/OpenAI/harness configs, tests and screenshots |
| [`assets/`](assets/) | Brand icon set (SVG, ICO, PNG 16–512) |
| [`design/`](design/) | OpenDesign interactive UI v2 concept and design notes |
| [`docs/`](docs/) | UI showcase, screenshots/video, release guide, audit test reports |
| [`.github/workflows/`](.github/workflows/) | Cross-platform release pipeline (Linux x86_64/aarch64, Windows, macOS x86_64/aarch64) |
| [`SKILL.md`](SKILL.md) | Universal agent skill (hub + plugin tools) |

## Install

Download the installer for your system from [GitHub Releases](https://github.com/DracieVajko/deye-tuya-solar-hub/releases/latest). Each file has a `.sha256` checksum next to it.

| Platform | Installer | What you get |
|---|---|---|
| **Windows 10/11** | `SolarHub-<version>-windows-x64-setup.exe` | Installs for your user only (no administrator). Start menu entry **Solar Hub** opens the dashboard, optional "Start Solar Hub when I sign in", tray icon, uninstall in Settings > Apps. Windows may show "Windows protected your PC" because the installer is not code-signed: choose **More info > Run anyway**. |
| **macOS 11+** | `SolarHub-<version>-macos-aarch64.dmg` (Apple Silicon) or `-macos-x86_64.dmg` (Intel) | Drag **Solar Hub** to Applications. Opening it starts the hub in the background and opens the dashboard. The app is not notarized: the first time, right-click it and choose **Open**. To start it at login, see the LaunchAgent in [`INSTALL.md`](solar-hub-rs/INSTALL.md) (`com.solarhub.plist` is inside the app under `Contents/Resources`). |
| **Debian / Ubuntu / Raspberry Pi OS** | `solarhub_<version>_amd64.deb` or `_arm64.deb` | `sudo apt install ./solarhub_<version>_arm64.deb`, then `systemctl --user enable --now solarhub` to start it now and at login. **Solar Hub** appears in the app menu. |
| **Other Linux / headless** | `solarhub-linux-x86_64.tar.gz` or `solarhub-linux-aarch64.tar.gz` | Unpack, then `./install.sh` (installs a systemd service with auto-start) |
| **Portable / scripted** | `solarhub-windows-x86_64.zip`, `solarhub-macos-*.tar.gz` | Windows: `install.cmd`; macOS: `./install.sh` |
| **From source** | | `cd solar-hub-rs && cargo build --release`, then `solar-hub-rs/install.ps1` / `install.sh` |

The dashboard is at <http://127.0.0.1:8787/>. Then run `solarhub setup` (or use the dashboard) to add your devices.

**Updates:** `solarhub update` or the update button in the dashboard. Installing a newer installer over the old one also works and keeps your settings.

**Uninstall:** Windows: Settings > Apps > Solar Hub (asks whether to delete your settings and history; the default keeps them). macOS: quit the hub (`pkill -f "Solar Hub.app"`) and delete the app. Debian: `systemctl --user disable --now solarhub; sudo apt remove solarhub`. Your settings stay in the config folder below.

Full guide: [`solar-hub-rs/INSTALL.md`](solar-hub-rs/INSTALL.md)

After install (any terminal, no folder hunting):

```bash
solarhub setup          # devices, Tuya/Deye credentials, AI model
solarhub status         # live PV / grid / load / battery summary
solarhub devices
solarhub ask "Mám teraz dobíjať batériu?"
solarhub service status|restart|enable|disable|toggle
solarhub models / solarhub model <id>
solarhub update [--check]  # update standalone app from GitHub releases (checksum required)
solarhub integrate list # Claude, Codex, OpenCode, Cursor, Windsurf, Cindy, Hermes, Claw, ChatGPT...
```

| OS | Binary | Config | Auto-start |
|---|---|---|---|
| Windows | `%LOCALAPPDATA%\solarhub\solarhub.exe` | `%APPDATA%\solarhub\config.toml` + `.env` | Hidden background + custom tray icon, Startup `SolarHub.vbs`; toggle with `solarhub service toggle` |
| Debian package | `/usr/bin/solarhub` | `~/.config/solarhub/config.toml` + `.env` | `systemctl --user enable --now solarhub` |
| macOS app | `/Applications/Solar Hub.app` | `~/.config/solarhub/config.toml` + `.env` | opening the app; optional LaunchAgent `com.solarhub` |
| Linux / Pi | `/usr/local/bin/solarhub` | `/home/solarhub/.config/solarhub/config.toml` + `.env` | systemd `solarhub` |
| macOS | `~/.local/bin/solarhub` | `~/.config/solarhub/config.toml` + `.env` | LaunchAgent `com.solarhub` |

### Cindy plugin install

The plugin source is in [`solar-agent-pack/cindy/`](solar-agent-pack/cindy/) (version **1.0.13**).

- **Cindy Forge:** install/update `solar-agent-pack/cindy/` with `ghost_forge_install` (or pack as `.cindy` with `ghost_forge_pack` and import).
- **Settings:** set the hub URL in the plugin Settings page (`http://127.0.0.1:8787` by default; the public manifest allows loopback only — for a remote Pi, use MCP/CLI or a local deploy copy with the remote URL declared in `network.hosts`).
- **Marketplace:** public review submission uses `ghost_contribution_prepare` then `ghost_contribution_submit`; see [`docs/RELEASING.md`](docs/RELEASING.md).

## Works with every harness

Agents: read [`AGENTS.md`](AGENTS.md). One entry point: `solarhub agent doctor | setup | providers | integrate | mcp` ([quick start](docs/agent-quickstart.md)).

| Harness | Integration |
|---|---|
| **Cindy** | Plugin `solar-energy-hub` (Energy panel, charts/logs, Tuya DP controls, settings, model picker, **18 tools**) in [`solar-agent-pack/cindy/`](solar-agent-pack/cindy/) |
| **Claude Code / Claude Desktop** | MCP stdio — `solarhub integrate claude-code --write`, `solarhub integrate claude-desktop --write` |
| **Codex CLI** | MCP stdio — `solarhub integrate codex --write` |
| **OpenCode** | MCP stdio — `solarhub integrate opencode --write` (`opencode mcp add`) |
| **Cursor / Windsurf** | MCP stdio — `solarhub integrate cursor --write` / `windsurf --write` |
| **Hermes / Claw / OpenClaw** | OpenAI-compatible endpoint + MCP — `solarhub integrate hermes` / `claw` |
| **ChatGPT** | OpenAPI Actions or remote MCP over an HTTPS tunnel — `solarhub integrate chatgpt` |
| **Any OpenAI client** | `http://127.0.0.1:8787/v1`, model `solar-energy-advisor` |
| **Any MCP client** | `solarhub mcp` (stdio, auto-detects hub) or `POST http://127.0.0.1:8787/mcp` |

OpenAPI spec: `http://127.0.0.1:8787/openapi.json`

## Documentation

- [`docs/UI.md`](docs/UI.md) — all UI surfaces, screenshots gallery and showcase video details
- [`docs/RELEASING.md`](docs/RELEASING.md) — versioning, release workflow, Pi deploy, plugin review submission
- [`docs/EXPERIMENTAL-INTEGRATIONS.md`](docs/EXPERIMENTAL-INTEGRATIONS.md) — experimental roadmap: other smart-device ecosystems, inverter/ESS/meter brands, bridges and the read-only web grabber design
- [`docs/prompts/AGENT-INTEGRATION-EXPANSION-PROMPT.md`](docs/prompts/AGENT-INTEGRATION-EXPANSION-PROMPT.md) — copy-paste prompts for agents (research, implement, grabber, review)
- [`docs/integrations/research/inverter-and-smart-home-map.md`](docs/integrations/research/inverter-and-smart-home-map.md) — research map (SK): 156 inverter/battery brands and 50 smart ecosystems, plus machine-readable CSV tables (`inverters.csv`, `smart-ecosystems.csv`, `inverters-unresolved.csv`)
- [`solar-hub-rs/INSTALL.md`](solar-hub-rs/INSTALL.md) — installers, service toggle, harness setup, self-update
- [`solar-hub-rs/README.md`](solar-hub-rs/README.md) — hub features, CLI, API, MCP, build
- [`solar-hub-rs/docs/SETUP_GUIDE.md`](solar-hub-rs/docs/SETUP_GUIDE.md) — first run and setup menu
- [`solar-hub-rs/docs/CAPABILITIES.md`](solar-hub-rs/docs/CAPABILITIES.md) — what Deye/Tuya can read/write
- [`solar-hub-rs/docs/DEYE_SETTINGS.md`](solar-hub-rs/docs/DEYE_SETTINGS.md) — Deye settings + TOU slots
- [`solar-hub-rs/docs/POLICIES.md`](solar-hub-rs/docs/POLICIES.md) — automation rules
- [`solar-hub-rs/docs/AI_ADVISOR.md`](solar-hub-rs/docs/AI_ADVISOR.md) — local/API models, model picker, OpenAI endpoint
- [`solar-agent-pack/README.md`](solar-agent-pack/README.md) — plugin, agent tools and harness client
- [`solar-agent-pack/mcp-configs/README.md`](solar-agent-pack/mcp-configs/README.md) — MCP/OpenAI snippets
- [`design/README.md`](design/README.md) — OpenDesign v2 concept
- [`UI_TEST_REPORT.md`](UI_TEST_REPORT.md) · [`SECURITY_AUDIT_REPORT.md`](SECURITY_AUDIT_REPORT.md) — test and security reports
- [`solar-hub-rs/CHANGELOG.md`](solar-hub-rs/CHANGELOG.md) · [`solar-agent-pack/cindy/CHANGELOG.md`](solar-agent-pack/cindy/CHANGELOG.md)

## Safety and secrets

- Credentials live only in `.env` next to `config.toml` (git-ignored); the hub API never returns secret values (only `*_set` flags). The Cindy plugin stores only the hub URL locally; settings edits go to the hub over loopback.
- Bind to `127.0.0.1` unless you set `SOLARHUB_API_TOKEN`; when exposing the hub to ChatGPT or a remote harness use an HTTPS tunnel and a strong token.
- The AI advisor is advisory only and never executes commands; deterministic policies run inside the hub's safety gate. Agent actions require confirmation and are audited.
- Updates require a matching SHA-256 checksum; release workflows pin GitHub Actions to immutable commit SHAs and isolate write permissions to the release job.

## Showcase

<p align="center">
  <img src="docs/media/showcase.gif" alt="Deye &amp; Tuya Solar Hub — Web UI walkthrough" width="860">
</p>

<p align="center">
  <a href="docs/media/showcase.mp4">▶ Watch the 22 s walkthrough (MP4)</a> ·
  <a href="docs/UI.md">UI documentation &amp; screenshots</a> ·
  <a href="design/solar-hub-ui.html">OpenDesign concept v2</a>
</p>

## License

MIT — see [`LICENSE`](LICENSE).
