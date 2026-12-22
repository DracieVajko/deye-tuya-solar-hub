<p align="center"><img src="assets/icon-192.png" alt="Deye &amp; Tuya Solar Hub" width="96"></p>

# Deye & Tuya Solar Hub

**Local-first solar and smart-energy hub for Deye hybrid inverters and Tuya smart devices** — with a Rust CLI/service, history, automation rules, safety gate, MCP server, OpenAI-compatible endpoint and a Cindy plugin/agent pack.

> **Why this name?** Deye hybrid inverters and Tuya smart devices are the two
> primary integrations today (Modbus/RTU/Solarman/Deye Cloud + Tuya cloud/LAN).
> The hub uses a connector interface, so other sources — Shelly, MQTT, HTTP/JSON
> meters, batteries or future APIs — can be added later without changing the
> core or the project identity.

## What it does

- **Deye hybrid inverter** — local Modbus TCP, Modbus RTU, Solarman V5, Deye Cloud fallback; live PV, grid, load, battery SOC/power/voltage/temperature, energy counters; inverter settings and Time-of-Use schedule read/write with read-back.
- **Tuya smart devices** — cloud end-user API (`sk-` key, optional IoT platform app), device list, **all DP codes exposed as detailed controls** (switches, relay/countdown/status, EV charger current setpoints `Set16A`/`Set32A`/`Set40A`/`Set50A`/`set80a`, …), manual on/off and value changes through the safety gate, hourly statistics; LAN discovery/control.
- **Extensible connectors** — Shelly, generic HTTP/JSON sensors and MQTT are included; new device families plug in through the `DeviceConnector` trait.
- **Local data + rules** — SQLite history, persistent automation policies (SQLite rules overlay), deterministic rule loop in the hub (AI is never in the real-time loop).
- **Safe control** — read-only/dry-run by default; writes require control enabled, dry-run off, allowlist match, confirmation and rate limit; every command is audited. Grid protection, anti-islanding, firmware update, raw Modbus/register writes and custom control stay permanently blocked.
- **Polished Web UI** — standalone responsive light/dark dashboard: overview, energy flow, device role management, manual switches/settings/TOU, automation/scheduling builder, full settings and activity/audit.
- **Many interfaces** — REST API, WebSocket, dashboard, CLI, MCP stdio + HTTP, OpenAI-compatible `/v1` endpoint, OpenAPI 3.1 spec, Cindy plugin, agent skill and harness configs.
- **Every platform** — Windows (hidden tray background, no admin), macOS, Linux, Raspberry Pi (ARM64/ARMv7) with service/auto-start toggle, easy installer and built-in **GitHub release updater** (`solarhub update`, Web UI Software update, tray menu).
- **Standalone updater** — `solarhub update` / `--check` downloads the latest GitHub release asset for the current OS/arch, verifies SHA-256 checksums, replaces the binary and restarts systemd/LaunchAgent/tray automatically; the Web UI and Windows tray expose the same update check.

## Install

| Platform | Command |
|---|---|
| **Windows** | `powershell -ExecutionPolicy Bypass -File .\install.ps1` (or `install.cmd`) |
| **Linux / Raspberry Pi** | `./install.sh` (asks sudo; installs systemd service + auto-start) |
| **macOS** | `./install.sh` (installs `~/.local/bin` + LaunchAgent) |

Full guide: [`solar-hub-rs/INSTALL.md`](solar-hub-rs/INSTALL.md)

After install (in any terminal, no folder hunting):

```bash
solarhub setup          # devices, Tuya/Deye credentials, AI model
solarhub status         # live PV / grid / load / battery summary
solarhub devices
solarhub ask "Mám teraz dobíjať batériu?"
solarhub service status|restart|enable|disable|toggle
solarhub models / solarhub model <id>
solarhub update [--check]  # update standalone app from GitHub releases
solarhub integrate list # Claude, Codex, OpenCode, Cursor, Windsurf, Cindy, Hermes, Claw, ChatGPT...
```

| OS | Binary | Config | Auto-start |
|---|---|---|---|
| Windows | `%LOCALAPPDATA%\solarhub\solarhub.exe` | `%APPDATA%\solarhub\config.toml` + `.env` | Hidden background + tray icon, Startup `SolarHub.vbs`; toggle with `solarhub service toggle` |
| Linux / Pi | `/usr/local/bin/solarhub` | `/home/solarhub/.config/solarhub/config.toml` + `.env` | systemd `solarhub` |
| macOS | `~/.local/bin/solarhub` | `~/.config/solarhub/config.toml` + `.env` | LaunchAgent `com.solarhub` |

## Works with every harness

| Harness | Integration |
|---|---|
| **Cindy** | Plugin `solar-energy-hub` (Energy panel, settings, model picker, 14 tools) in `solar-agent-pack/cindy/` |
| **Claude Code / Claude Desktop** | MCP stdio — `solarhub integrate claude-code --write`, `solarhub integrate claude-desktop --write` |
| **Codex CLI** | MCP stdio — `solarhub integrate codex --write` |
| **OpenCode** | MCP stdio — `solarhub integrate opencode --write` (`opencode mcp add`) |
| **Cursor / Windsurf** | MCP stdio — `solarhub integrate cursor --write` / `windsurf --write` |
| **Hermes / Claw / OpenClaw** | OpenAI-compatible endpoint + MCP — `solarhub integrate hermes` / `claw` |
| **ChatGPT** | OpenAPI Actions or remote MCP over an HTTPS tunnel — `solarhub integrate chatgpt` |
| **Any OpenAI client** | `http://127.0.0.1:8787/v1` (WSL/hub port `:8788/v1`), model `solar-energy-advisor` |
| **Any MCP client** | `solarhub mcp` (stdio, auto-detects hub) or `POST http://127.0.0.1:8787/mcp` |

OpenAPI spec: `http://127.0.0.1:8787/openapi.json`

## Repository layout

```
solar-hub-rs/          Rust workspace: solar-core, solar-connectors, solar-hub (CLI + service + web + MCP)
solar-agent-pack/      Cindy plugin, SKILL.md, MCP/OpenAI/harness configs
SKILL.md               Universal agent skill
.github/workflows/     Cross-platform release builds
```

## Documentation

- [`solar-hub-rs/INSTALL.md`](solar-hub-rs/INSTALL.md) — installers, service toggle, harness setup
- [`solar-hub-rs/README.md`](solar-hub-rs/README.md) — hub features, CLI, API, build
- [`solar-hub-rs/docs/SETUP_GUIDE.md`](solar-hub-rs/docs/SETUP_GUIDE.md) — first run and setup menu
- [`solar-hub-rs/docs/CAPABILITIES.md`](solar-hub-rs/docs/CAPABILITIES.md) — what Deye/Tuya can read/write
- [`solar-hub-rs/docs/DEYE_SETTINGS.md`](solar-hub-rs/docs/DEYE_SETTINGS.md) — Deye settings + TOU slots
- [`solar-hub-rs/docs/POLICIES.md`](solar-hub-rs/docs/POLICIES.md) — automation rules
- [`solar-hub-rs/docs/AI_ADVISOR.md`](solar-hub-rs/docs/AI_ADVISOR.md) — local/API models, model picker, OpenAI endpoint
- [`solar-agent-pack/README.md`](solar-agent-pack/README.md) — plugin and harness client
- [`solar-agent-pack/mcp-configs/README.md`](solar-agent-pack/mcp-configs/README.md) — MCP/OpenAI snippets

## Safety and secrets

- Credentials live only in `.env` next to `config.toml` (git-ignored); the hub API never returns secret values (only `*_set` flags). The Cindy plugin stores only the hub URL locally; settings edits go to the hub over loopback.
- Bind to `127.0.0.1` unless you set `SOLARHUB_API_TOKEN`; when exposing the hub to ChatGPT or a remote harness use an HTTPS tunnel and a strong token.
- The AI advisor is advisory only and never executes commands; deterministic policies run inside the hub's safety gate.

## License

MIT — see [`LICENSE`](LICENSE).
