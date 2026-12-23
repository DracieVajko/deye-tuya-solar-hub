# Setup guide — Deye & Tuya Solar Hub

A step-by-step guide for a new user (or a future maintainer) who wants to run
**Deye & Tuya Solar Hub** on a PC, Raspberry Pi or mini PC and connect it to a
Deye hybrid inverter, Tuya smart devices and AI agents. For the UI tour,
screenshots and showcase video see [`../../docs/UI.md`](../../docs/UI.md); for
the Cindy plugin see [`../../solar-agent-pack/README.md`](../../solar-agent-pack/README.md). Other sources (Shelly,
MQTT, HTTP/JSON, future connectors) can be added through the same config.

## 1. Get the binary

Build from source (Rust 1.88+):

```bash
cd solar-hub-rs
cargo build --release
# Windows: target\release\solarhub.exe
# Linux/Pi: target/release/solarhub
```

Raspberry Pi cross-compile and systemd service: see `deploy/raspberry-pi.md`
and `deploy/systemd/solarhub.service`. Windows service: `deploy/windows/`.

## 2. Run the interactive setup menu

```bash
solarhub setup
```

The wizard edits the config file and a `.env` file next to it. Credentials
(passwords, API keys, tokens) only go to `.env`; the TOML references them as
`${VARIABLE}`. The menu:

```
1) Deye inverter (local logger/Modbus + optional cloud fallback)
2) Tuya cloud (app API key, or IoT platform app)
3) MQTT output (Home Assistant)
4) Safety (control on/off, allowlist, cloud control)
5) Hub server (port, API token)
6) AI advisor (local LLM or API)
7) Show current configuration
8) Save and exit
0) Exit without saving
```

Config file location unless `--config PATH` or `SOLARHUB_CONFIG` is given:

- Windows: `%APPDATA%\solarhub\config.toml`
- Linux/macOS: `~/.config/solarhub/config.toml`

`.env` is read from the config file's folder first, then from the current
working directory. Real environment variables always take precedence.

### Deye inverter (menu 1)

- **Modbus TCP** – host is the Wi-Fi logger / router IP (a Deye logger found on
  our LAN was `192.168.1.50`), port `502`. Requires the local Modbus
  interface to be enabled in the logger web UI (see `DEYE.md`).
- **Solarman V5** – port `8899`, logger serial from the logger's status page.
- **Modbus RTU** – RS485/USB adapter, 9600 8N1, slave id (usually 1).
- **Deye Cloud fallback** – answer `y` and the wizard stores
  `DEYE_APP_SECRET` / `DEYE_PASSWORD` in `.env` and adds a
  `deye_hybrid` device: local first, cloud only when local fails.

### Tuya (menu 2)

- Option 1 (default, what this setup uses): **end-user API key** from the Tuya
  app/plugin (`sk-...`). It is saved as `TUYA_API_KEY`; the data centre is
  picked from the key prefix. The key is short-lived: if the hub reports
  `Tuya auth error 1010`, generate a new key and replace `TUYA_API_KEY`
  (restart the hub afterwards).
- Option 2 (optional): an IoT platform app (`access_id` + `access_secret`).
  Tuya's IoT platform usually requires a (paid) Cloud development plan, so it
  is only an alternative for people who already have one — not needed for the
  normal `sk-` key workflow.

### Safety (menu 4)

Read-only is the default. A write needs all of:

1. `control_enabled = true`
2. `dry_run = false`
3. an allowlist entry `device:command` (wildcards `*` allowed)
4. explicit `"confirm": true` from the caller (unless `require_confirmation = false`)
5. for cloud connectors: `allow_cloud_control = true`

Grid protection, anti-islanding, firmware updates and raw register writes are
permanently denied.

## 3. Verify

```bash
solarhub check
```

Checks the TOML syntax, opens the database and probes every connector (shows
`Online` / `Offline` with a reason). This is the first command to run when
something does not work.

Find devices on the LAN (private/loopback/Tailscale ranges only):

```bash
solarhub scan                      # auto-detects your /24
solarhub scan --subnet 192.168.1.0/24 --ports 502,8899,80
solarhub tuya-discover --seconds 5 # UDP 6666/6667 broadcasts
```

## 4. Run the hub (service, watcher, auto-start)

```bash
solarhub serve
```

For an always-on installation:

- **Linux / Raspberry Pi**: `sudo ./deploy/install.sh` installs the binary,
  creates the `solarhub` user, installs `deploy/systemd/solarhub.service` and
  enables it at boot (`systemctl enable --now solarhub`).
- **Windows**: `deploy/windows/install-autostart.ps1 -Binary <path> -Config <path>`
  registers a Task Scheduler job that starts at boot; `deploy/windows/install-service.ps1`
  uses NSSM if you prefer a real service.
- **macOS**: copy `deploy/macos/com.solarhub.plist` to
  `~/Library/LaunchAgents/` (edit the path) and `launchctl load -w`.

**Config watcher.** With `hub.watch_config = true` (default) the running hub
watches `config.toml` and the `.env` next to it. Editing devices, rules,
safety, AI settings or credentials (e.g. a new Tuya `sk-` key) is applied
within ~2 seconds without restarting; the event `config_reloaded` appears in
`/api/v1/events`. Invalid edits are rejected with `config_reload_error` and
the previous working config stays active. Changing the listen host/port or
MQTT still needs a restart.

- Dashboard: <http://127.0.0.1:8787/>
- REST API: `http://127.0.0.1:8787/api/v1/...`
- WebSocket: `ws://127.0.0.1:8787/api/v1/ws/telemetry`
- MCP (stdio): `solarhub mcp --hub http://127.0.0.1:8787`

The hub binds to `127.0.0.1` by default. If you bind to a LAN address, set an
API token first (menu 5 → `SOLARHUB_API_TOKEN`); the hub refuses nothing but
prints a loud warning without one.

## 4b. Optional AI advisor (local LLM or API)

Menu 6 configures any OpenAI-compatible `/chat/completions` endpoint:

```toml
[ai]
enabled = true
base_url = "http://127.0.0.1:1234/v1"   # LM Studio; Ollama: http://127.0.0.1:11434/v1
model = "local-model"
api_key = "${LLM_API_KEY}"               # empty for local models
timeout_secs = 60
```

The advisor gets the live energy overview + device list as context and is
explicitly read-only (never triggers commands). Use it via:

```bash
curl -X POST http://127.0.0.1:8787/api/v1/ai/ask -H 'Content-Type: application/json' \
  -d '{"question":"Should I run the boiler now?"}'
solarhub ask "Should I run the boiler now?"
```

Also available as MCP tool `ask_energy_ai` and Cindy plugin tool
`ask_energy_ai`. `GET /api/v1/ai/status` shows whether it is enabled (no key).
Verified live against LM Studio at `127.0.0.1:1234` (see `docs/AI_ADVISOR.md`).

## 5. Connect an AI agent

- **Cindy**: install the plugin from `solar-agent-pack/cindy/`. Its settings
  page only needs the hub URL (`http://127.0.0.1:8787` default). All
  credentials/devices live in the hub, configured with `solarhub setup` on the
  hub computer.
- **Other harnesses** (Claude Code, Codex, OpenCode, Cursor): copy the matching
  stdio file from `solar-agent-pack/mcp-configs/`. Clients that support MCP
  over HTTP can instead use `http://127.0.0.1:8787/mcp` (JSON-RPC POST,
  `initialize` / `tools/list` / `tools/call`); when the hub has an API token,
  send `Authorization: Bearer <token>`.

## 6. Troubleshooting

| Symptom | Likely cause / fix |
|---------|--------------------|
| `deye_modbus: Offline ... actively refused` | Host reachable, port 502 closed: enable Modbus TCP in the logger UI or use the right kind/port. |
| `timeout` on Modbus | Different subnet/VLAN, wrong IP, or slave id. Check with `solarhub scan`. |
| `auth error 1010/1004/1108` (Tuya) | The `sk-...` end-user key is wrong/expired (these keys are short-lived and can be re-issued at tuya.ai / tuyasmart.com), or it is for another region. Update `TUYA_API_KEY` in `.env` and restart the hub, or switch to a Tuya IoT platform app (`access_id` + `access_secret`), which does not use the short-lived `sk-` key. |
| `access_id/access_secret are not configured` | Config has no `${TUYA_API_KEY}` loaded: `.env` not next to the config and not in the working directory, or the key line is empty. |
| Values marked stale | The source has not reported within `hub.stale_after_secs`; check `solarhub check` / `/api/v1/sources/health`. |
| Plugin shows `HUB_OFFLINE` | `solarhub serve` is not running on the hub machine, or the plugin URL differs from the hub port. |
| No devices after adding | Run `solarhub devices` (probes each connector and lists what it exposes) and `solarhub check` for the reason. |

## 7. Updating

Replace the binary, keep `config.toml`, `.env` and `solarhub.db`, run
`solarhub check`, restart the service. Database schema migrations run
automatically at startup.
