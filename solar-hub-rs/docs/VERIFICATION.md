# Live verification log

Evidence of what was actually run and seen, on this machine / home network.
Re-run the relevant command after changing code.

## 2026-12-21 — live hardware and services

| Test | How | Result |
|------|-----|--------|
| Deye local Modbus read | `deye_modbus` at `192.168.1.50:502`, slave 1 | Online, 39 readings: PV 75–142 W, battery 95–98 % / 53.6 V / −22…−234 W, grid ~50 Hz / 230 V, load per phase, energy counters, temperatures |
| Deye local write (FC16) | Same-value write `battery_max_charge_current = 210 A` with control + allowlist + confirm | Modbus FC6 rejected (`illegal function`); FC16 write succeeded, read-back 210 → `executed`, audit entry, register 0x006C still 210 |
| Deye Cloud auth + read | Credentials from portal Application page in `.env` | Token valid; `/station/listWithDevice` → `deviceListItems` → inverter `2608133669`; `/device/latest` 97 points → 37 readings / 33 metrics; values agree with local Modbus |
| Deye hybrid fallback | `deye_hybrid` with local pointed at a closed port, cloud configured | Local read failed → fell back to cloud, 37 readings all with `device_id = deye-main` and `source = cloud`; local write path is never replaced by cloud |
| Tuya `sk-` key | New key in `TUYA_API_KEY` | Online, 14 devices, 23 readings; e.g. 222.9 W, 230.1 V, switch states |
| Tuya command gate | Hub safety: `control_enabled=true`, `dry_run=false`, allowlist, `allow_cloud_control=false` | Command rejected: "cloud control is disabled" (audit recorded) |
| Tuya real write | Same gate + `allow_cloud_control=true`, same-value `switch_1=false` on device `bfbdfdb6b5dacc48eaiyhy` | `executed`, read-back `switch_1 = 0.0`, state unchanged, audit entry |
| Tuya hourly statistics | `POST /api/v1/devices/{id}/query` → `statistics_config` / `statistics` | Config: 22 statistic-enabled entries; data call returns success (`result: []` for an offline device); query parameter names must be snake_case (`dev_id`, `dp_code`, `statistic_type`, `start_time`, `end_time`, `YYYYMMDDHH`) |
| Tuya model / capabilities | `/api/v1/devices` | `Menič` shows `switch` writable=true derived from model `services[].properties[].typeSpec` |
| Config watcher | Edit temp `config.toml` `pv_power` 1000 → 2000 | Overview changed within ~2 s, event `config_reloaded` |
| Watcher bad config | Append invalid TOML | Event `config_reload_error`; hub kept the previous working config (`pv_power` stayed 2000) |
| Watcher `.env` reload | Change `TEST_NAME=Alpha` → `Beta` in `.env` (config uses `${TEST_NAME}`) | Device name became `Beta`, event `config_reloaded` |
| AI advisor mock | Mock OpenAI-compatible server | Answer returned; request contained `pv_power` and the device id; `model` passed through |
| AI advisor live | LM Studio `http://127.0.0.1:1234/v1`, model `google/gemma-4-e4b`, real hub data | Answered question about export; with reasoning model fallback `reasoning_content` handled; max_tokens 900 |
| AI disabled | `[ai] enabled=false` → `/api/v1/ai/ask` | HTTP 400 with clear message; `/api/v1/ai/status` shows `enabled:false` |
| MCP HTTP | `POST /mcp` initialize / tools/list / tools/call | Works; 9 tools including `ask_energy_ai`, `get_device_statistics` |
| MCP HTTP auth | `hub.api_token = "secret123"` | 401 without token, 200 tools/list with `Authorization: Bearer secret123` |
| MCP tools/call `energy_status` | via `/mcp` | `isError: false`, overview JSON returned |
| Setup wizard AI | Piped `solarhub setup` menu 6 | Writes `[ai]` with `api_key = "${LLM_API_KEY}"` and `.env` entry |
| Script syntax | `bash -n deploy/install.sh`, PowerShell parser on `install-autostart.ps1`, XML parse of plist | All valid |
| Deye settings catalog | `GET /api/v1/devices/deye-main/settings` | 64 settings decoded: work_mode=zero_export_to_ct, energy_pattern=load_first, solar_sell=false, battery limits 210 A, grid charge 14 A / start 40 %, TOU enabled all days, 6 slots (15:00, 07:00, 09:00, 13:00, 17:00, 21:00; 10 kW; 49 V; 100 % SOC; grid charge) |
| Deye setting change (live) | `battery_max_charge_current` 210 → 209 A → back to 210 A through the audited API (`control_enabled=true`, allowlist `deye-main:*`, confirm=true) | Both `executed`, read-back 209/210, register 0x006C restored to 210; no lasting change |
| Tuya settings view | `GET /api/v1/devices/bfbdfdb6b5dacc48eaiyhy/settings` | 7 DPs with values/ranges/choices (switch_1, countdown_1, relay_status, switch_type, …) |
| Persistent policies (rules) | POST /api/v1/rules → enable/disable → restart → DELETE | Rule saved in SQLite, survived restart, deleted cleanly; MCP/plugin tools exposed |
| Plugin install/update | `ghost_forge_install` from `solar-agent-pack/cindy` | Installed `solar-energy-hub` v0.3.0 (local), 14 tools, panel schedule view; live call `get_device_settings` returned 64 settings + 6 TOU slots |
| Dashboard + plugin UI (updated) | Playwright + axe against demo hub | **12/12 passed** (dashboard settings/schedule + rules sections; plugin panel settings/TOU view; WCAG 2.2 AA axe 0 violations) |

## Automated tests

```bash
cargo test --workspace
# solar-connectors: 35 passed, solar-core: 16 passed, solar-hub: 10 passed (61 total)
```

The `cargo test` suite is hardware-free (simulated connectors, unit tests for
register decoding from live-captured raw values, safety gate, AI response
parsing, Tuya DP spec parsing, config round-trip).


## 2026-12-23 — UI v2, tests, security audit and Raspberry Pi live deploy

| Test | How | Result |
|---|---|---|
| Rust workspace tests | `cargo test --workspace` | 89/89 passed (44 connectors, 20 core, 25 hub) |
| Clippy | `cargo clippy --workspace --all-targets -- -D warnings` | 0 warnings |
| Playwright UI | 34 tests × Chromium/Firefox/WebKit | 102/102 passed; axe WCAG 2.2 AA 0 violations; overflow 375–1920 px + RTL |
| Plugin harness | `node solar-agent-pack/test/plugin-harness.mjs` | 11/11 passed |
| Release workflow | tag `solarhub-v1.0.4` (pinned Actions, isolated release job) | 5/5 build jobs + release job success; Windows, Linux x86_64/aarch64, macOS x86_64/aarch64 assets + `.sha256` |
| Live Raspberry Pi 5 | `scp` aarch64 binary, systemd restart, `curl healthz` | `solarhub 1.0.4` active; Web UI contains v2 marker; 15 devices |
| Security scans | Gitleaks tracked, Semgrep, Trivy, cargo-audit/OSV | tracked 0 secrets; 7 Semgrep INFO; Trivy 0 HIGH/CRITICAL; only `chrono` unmaintained advisory |
| Plugin review | `ghost_contribution_prepare` → `submit` → `status` | `solar-energy-hub 1.0.4` submitted_for_review (`pending`) |
| Showcase media | demo hub screenshots + Playwright 22 s recording + FFmpeg | `docs/media/showcase.gif` (4.6 MB), `.mp4` (698 KB), screenshots in `docs/screenshots/` |
