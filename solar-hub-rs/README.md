<p align="center"><img src="crates/solar-hub/src/web/favicon.svg" alt="Deye &amp; Tuya Solar Hub" width="88"></p>

# Deye & Tuya Solar Hub (Rust)

Local-first energy hub in one static binary, built for **Deye hybrid inverters**
(Modbus TCP, Modbus RTU, Solarman V5, Deye Cloud) and **Tuya smart devices**
(cloud and LAN). **Shelly**, generic HTTP/JSON sensors and MQTT connectors are
included too; the connector interface is designed so other data sources can be
added later. Stores history in SQLite and exposes REST/WebSocket, a polished responsive **Web UI 2.0** (light/dark, 34 languages + RTL, metric cards, energy flow, battery ring, charts with hover/keyboard inspection, devices/rooms/tags, Tuya DP controls, automation builder, AI advisor chat/agent page, activity/logs, sticky settings navigation), an OpenAI-compatible `/v1` endpoint, an OpenAPI spec and an **MCP** server for AI agents.

Runs on Windows (hidden background + custom system tray icon, no console window), macOS, Linux and Raspberry Pi (ARM64). Read-only and dry-run by default; writes need an explicit allowlist, confirmation and are audited.

**UI gallery and walkthrough:** [`../docs/UI.md`](../docs/UI.md) · [screenshots](../docs/screenshots/) · [showcase video](../docs/media/showcase.mp4) · [OpenDesign concept](../design/solar-hub-ui.html)

```
devices ──► connectors ──► canonical metrics ──► SQLite
                                                   │
                              rules engine ◄───────┘
                                   │
              REST / WebSocket / MQTT / MCP ◄── agents & dashboards
```

## Workspace

| Crate | Contents |
|-------|----------|
| `solar-core` | canonical metrics, device model, TOML config, SQLite store, rule engine |
| `solar-connectors` | Deye (Modbus/RTU/Solarman/Cloud), Tuya (cloud/LAN), Shelly, HTTP JSON, MQTT, LAN discovery |
| `solar-hub` | `solarhub` binary: REST/WS API, scheduler, safety gate, MCP stdio server, CLI |

## Install (easy)

```powershell
# Windows (no admin): installs CLI, Startup auto-start, config and starts the hub
powershell -ExecutionPolicy Bypass -File .\install.ps1
```

```bash
# Linux / Raspberry Pi (systemd auto-start) and macOS (LaunchAgent)
./install.sh
```

See **`INSTALL.md`** for one-command harness setup (`solarhub integrate` for
Claude, Codex, OpenCode, Cursor, Windsurf, Cindy, Hermes, Claw/OpenClaw and
ChatGPT), service toggle (`solarhub service toggle`), self-update, OpenAI endpoint
(`http://127.0.0.1:8787/v1`) and OpenAPI spec (`/openapi.json`).

Release downloads (GitHub Actions builds Linux x86_64/aarch64, Windows x86_64 and macOS x86_64/aarch64 + `.sha256`): [latest release](https://github.com/DracieVajko/deye-tuya-solar-hub/releases/latest).

## Build

```bash
cargo build --release
# binary: target/release/solarhub (solarhub.exe on Windows)
```

Raspberry Pi (on the Pi itself):

```bash
sudo apt install -y build-essential pkg-config
cargo build --release
```

Cross-compile from a PC to a 64-bit Pi:

```bash
rustup target add aarch64-unknown-linux-gnu
cargo install cross --locked
cross build --release --target aarch64-unknown-linux-gnu
# copy target/aarch64-unknown-linux-gnu/release/solarhub to the Pi
```

## Quick start

```bash
solarhub setup             # interactive menu: devices, credentials, safety
solarhub check             # validate config, DB and connector reachability
solarhub scan              # discover devices on the LAN
solarhub modbus-read HOST --start 0x024a --count 8   # raw register inspection
solarhub serve             # REST + WS on http://127.0.0.1:8787
```

`solarhub setup` writes `config.toml` and a `.env` file for credentials
(`solarhub init` only writes a commented example). The hub loads `.env` from
the config folder automatically.

Guides:

- `docs/CAPABILITIES.md` — what the Deye/Tuya keys can do, verified live vs optional
- `docs/DEYE_SETTINGS.md` — every readable/writable Deye setting and TOU schedule slot
- `docs/POLICIES.md` — optimisation/automation policies (rules) and Tuya/Deye examples
- `docs/AI_ADVISOR.md` — connecting a local LLM (LM Studio/Ollama) or hosted API
- `docs/VERIFICATION.md` — live verification log (what was really tested and seen)
- `docs/SETUP_GUIDE.md` — first run, the setup menu, service/auto-start, watcher, troubleshooting
- `docs/CONFIG_REFERENCE.md` — every config option and `.env` variable
- `docs/DEYE.md` — inverter logger address, enabling Modbus/Solarman, register
  map, Deye Cloud OpenAPI vs MCP, cloud orders and their safety gates
- `INSTALL.md` — easy install on Windows/macOS/Linux/Raspberry Pi + harness configs
- `deploy/install.sh` (Linux/Pi systemd), `deploy/windows/install-autostart.ps1`
  (boot task), `deploy/macos/com.solarhub.plist` (LaunchAgent)
- `../docs/UI.md` — all UI surfaces, screenshots and showcase video
- `../docs/RELEASING.md` — release workflow, Pi deploy and plugin review
- `../design/README.md` — OpenDesign UI v2 concept
- `../SECURITY_AUDIT_REPORT.md`, `../UI_TEST_REPORT.md` — test/audit results
- `../solar-agent-pack/README.md` — Cindy plugin, 18 agent tools and harness configs

Run it in the background on a Pi:

```bash
sudo cp deploy/systemd/solarhub.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now solarhub
```

## Configuration

TOML, with `${ENV_VAR}` expansion for secrets. Default location:

- Windows: `%APPDATA%\solarhub\config.toml`
- Linux/macOS: `~/.config/solarhub/config.toml`
- override: `--config PATH` or `SOLARHUB_CONFIG`

See `config/example.toml` for every option and `solarhub init` for the
commented template. Minimal example:

```toml
[hub]
host = "127.0.0.1"     # keep localhost unless you put a reverse proxy in front
port = 8787
poll_interval_secs = 15

[safety]
control_enabled = false   # false = every command is a dry run
dry_run = true
allowlist = ["bojler-1:switch"]
require_confirmation = true

[[devices]]
id = "deye-main"
name = "Deye inverter"
kind = "deye_modbus"
host = "192.168.1.50"
slave_id = 1
model = "SG05LP3"

[[devices]]
id = "bojler-1"
name = "Boiler"
kind = "tuya_local"
host = "192.168.1.21"
device_id = "bf..."
local_key = "${BOJLER_LOCAL_KEY}"
version = "3.3"

[[devices]]
id = "tuya-account"
name = "Tuya account"
kind = "tuya_cloud"
access_id = "${TUYA_ACCESS_ID}"
access_secret = "${TUYA_ACCESS_SECRET}"
region = "eu"
```

### Supported device kinds

| kind | Transport | Writes |
|------|-----------|--------|
| `deye_modbus` | Modbus TCP :502 | allowlisted registers only |
| `deye_serial` | Modbus RTU (RS485/USB) | allowlisted registers only |
| `deye_solarman` | Solarman V5 :8899 | read-only |
| `deye_cloud` | Deye Cloud OpenAPI | read-only (delayed data) |
| `deye_hybrid` | local transport first, cloud fallback | allowlisted local registers only |
| `tuya_cloud` | Tuya OpenAPI | DP commands, validated against the device spec |
| `tuya_local` | Tuya LAN :6668 (3.3 / 3.4) | DP commands; 3.5 unsupported |
| `shelly` | Shelly Gen1 / Gen2+ HTTP | relay switch |
| `http_json` | any JSON endpoint | read-only |
| `simulated` | deterministic fake | accepted (for tests) |

A hybrid keeps one logical device id while trying local first and falling back
to the cloud:

```toml
[[devices]]
id = "deye-main"
name = "Deye inverter"
kind = "deye_hybrid"

[devices.local]
kind = "deye_modbus"      # or deye_solarman / deye_serial
host = "192.168.1.50"
port = 502
slave_id = 1
model = "SG05LP3"

[devices.cloud]
kind = "deye_cloud"
app_id = "${DEYE_APP_ID}"
app_secret = "${DEYE_APP_SECRET}"
email = "${DEYE_EMAIL}"
password = "${DEYE_PASSWORD}"
region = "eu"
```

Fresh local values always win over cloud values for the same metric; the cloud
is used only when the local transport fails or returns nothing. Cloud writes
are also possible for an allowlisted set of Deye orders, but they need
`safety.allow_cloud_control = true` on top of the normal gates (see
`docs/DEYE.md`).

## Cloud options

- **Deye**: use the **Deye Base OpenAPI** (`kind = "deye_cloud"`, app id/secret
  from developer.deyecloud.com). The Deye MCP server is not needed here: this
  hub already exposes MCP, and calling Deye's MCP directly would bypass the
  hub's allowlist, audit and dry-run.
- **Tuya**: either an end-user API key (`sk-...`, the key from the Tuya app) as
  `api_key`, or an IoT platform app with `access_id`/`access_secret`. The
  `sk-` key selects the data centre from its prefix.

## REST API

All under `http://127.0.0.1:8787`:

```
GET  /api/v1/healthz
GET  /api/v1/meta
GET  /api/v1/config                  # sanitized config; PUT /config/{hub,mqtt,ai,safety,credentials}
GET  /api/v1/devices
GET  /api/v1/devices/{id}
GET  /api/v1/devices/{id}/telemetry
POST /api/v1/devices/{id}/command
POST /api/v1/devices/{id}/query      # vendor read queries (Tuya hourly statistics)
GET  /api/v1/devices/{id}/settings   # Deye settings + TOU schedule / Tuya DPs
PUT  /api/v1/devices/{id}/role|room
GET  /api/v1/rules                   # automation policies (also POST/DELETE)
POST /api/v1/rules/{id}/enable
GET  /api/v1/energy/overview
GET  /api/v1/energy/history?metric=pv_power&hours=24
GET  /api/v1/energy/report?hours=24&metrics=pv_power,battery_soc
GET  /api/v1/sources/health
GET  /api/v1/logs?limit=100&level=warn&q=tuya
GET  /api/v1/events
GET  /api/v1/audit/commands
POST /api/v1/scan
GET  /api/v1/tuya/discover
GET  /api/v1/update/check            # POST /api/v1/update/apply, GET /api/v1/update/status
GET  /api/v1/ai/status|models|skills # POST /api/v1/ai/ask|chat
GET  /v1/models                      # OpenAI-compatible POST /v1/chat/completions
POST /mcp                            # JSON-RPC MCP HTTP
GET  /openapi.json
WS   /api/v1/ws/telemetry
```

Security headers (CSP, nosniff, X-Frame-Options DENY, Referrer-Policy, Permissions-Policy) are applied to every response; requests are authenticated with a constant-time bearer-token check when `hub.api_token` is set. Public dashboard assets (`/`, `/favicon.svg`, `/favicon.ico`, icons, manifest, OpenAPI) stay readable.

Set `hub.api_token` (or `SOLARHUB_API_TOKEN`) to require
`Authorization: Bearer <token>`. The API binds to localhost by default.

## MCP server

```bash
solarhub mcp --hub http://127.0.0.1:8787
```

Read tools: `energy_status`, `list_devices`, `get_device`, `get_live_energy`,
`get_energy_history`, `get_device_statistics`, `get_device_settings`,
`get_source_health`, `scan_network`, `list_rules`.
`set_device_property` / `set_device_setting` appear only with
`SOLARHUB_MCP_CONTROL_ENABLED=true` and still go through the hub's allowlist,
confirmation and audit. The Cindy plugin adds `get_energy_report`,
`get_recent_logs`, `chat_energy_agent`, `get_ai_skills`, `ask_energy_ai`,
`save_rule` and `delete_rule`.

Harness configs live in the sibling `solar-agent-pack/mcp-configs/`.

## Rules

```toml
[[rules]]
id = "surplus-to-boiler"
name = "PV surplus to boiler"
enabled = true
dry_run = true            # keep true for at least a week
when = "grid_power < -1500 AND battery_soc > 70"
for_seconds = 60          # condition must hold this long
cooldown_seconds = 300
[rules.action]
type = "command"
device = "bojler-1"
command = "switch"
value = true
```

Conditions are a tiny safe grammar (`metric op number`, `AND`/`OR`,
parentheses); no code is evaluated. Actions: `command`, `notify`,
`set_rule_enabled`.

## Safety model

- Read-only by default; `control_enabled=false` means every write is a dry run.
- Binds to `127.0.0.1` by default. If you bind to a LAN address, set an API
  token first: without one, anyone on the network can read devices and send
  commands (the hub warns loudly at startup).
- Per-device/per-command allowlist, explicit confirmation, rate limit.
- Grid-protection, anti-islanding, firmware and raw-register commands are
  denied permanently.
- Every command is audited with its outcome; ambiguous writes are recorded as
  `unknown` and never retried automatically.
- Deye register addresses are community-sourced and unverified; compare with
  the inverter display before enabling any write.
- Tuya LAN writes vary by firmware; keep them disabled unless you can verify
  the result on the device.

## Tests

```bash
cargo test --workspace          # 89 tests: connectors, core, hub
cargo clippy --workspace --all-targets -- -D warnings
```

UI + plugin suite: `solar-agent-pack/test/ui` (34 Playwright tests × Chromium/Firefox/WebKit = 102 runs, axe WCAG 2.2 AA, responsive overflow) and `solar-agent-pack/test/plugin-harness.mjs` (11 checks). See [`../UI_TEST_REPORT.md`](../UI_TEST_REPORT.md) and [`../SECURITY_AUDIT_REPORT.md`](../SECURITY_AUDIT_REPORT.md).
