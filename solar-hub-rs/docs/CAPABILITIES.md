# Capabilities — what the hub can do with your keys today

Living matrix of vendor/API features, what is implemented and verified, and
what is deliberately left out. Updated 2026-12-21. Everything here is readable
from the hub REST API; agents reach it through MCP or the Cindy plugin.

## Deye inverter — local Modbus TCP (live: `192.168.1.50:502`, slave 1)

Key needed: none (LAN access + Modbus TCP enabled in the logger).
Status: **verified live**.

| Area | What works | Where |
|------|-----------|-------|
| Telemetry | PV1/PV2 power, voltage, current, PV total (derived); battery SOC, voltage, power, current, temperature; grid voltage L1–L3, frequency, total + per-phase power; load total + per-phase power; inverter temperature; 8 energy counters (today/total for PV, load, import, export, battery charge/discharge); work mode, energy pattern, solar sell; max charge/discharge current setting | `GET /api/v1/energy/overview`, `GET /api/v1/devices/deye-main/telemetry` |
| Writable settings | `battery_max_charge_current` (0x006C, 0..350 A), `battery_max_discharge_current` (0x006D, 0..350 A), `work_mode` (0x008E, 0..2). Function 16 (write multiple), then read-back; mismatch → `unknown`, never retried | `POST /api/v1/devices/deye-main/command` with `confirm: true`, allowlist, `control_enabled`/`dry_run=false` |
| Settings & schedule | Read 64 settings + 6-slot TOU schedule (`GET /devices/deye-main/settings`); change 60+ settings by key (work mode, energy pattern, solar sell, export/max PV limits, grid charge, battery current limits/voltages/SOC thresholds, TOU times/power/voltage/SOC/charge/mode/sell) via `set_device_setting` / `/command`; live test 210→209→210 A | dashboard Settings section, MCP/plugin `get_device_settings` / `set_device_setting`, `docs/DEYE_SETTINGS.md` |
| Raw exploration | Read any holding register range (read-only) | `solarhub modbus-read 192.168.1.50 --start 0x024a --count 8` |
| Safety | Dry-run by default, allowlist `device:command`, confirmation, rate limit, audit of every attempt; grid protection/firmware/raw writes permanently denied | `GET /api/v1/audit/commands` |

Tested: reading all telemetry; real write of the **same** value 210 A to
`battery_max_charge_current` returned `executed` with read-back 210 A. Function
6 is rejected by this logger (`illegal function`); function 16 works.

Not implemented for local Modbus: TOU schedule writing, arbitrary register
writes, firmware/grid settings (intentionally denied), BLE.

## Deye Cloud — OpenAPI (`deye_cloud`, or as fallback of `deye_hybrid`)

Keys needed: `DEYE_APP_ID`, `DEYE_APP_SECRET`, `DEYE_EMAIL`, `DEYE_PASSWORD`
(from `developer.deyecloud.com` → Application). Status: **verified live**
2026-12-21 (EU data center, station `Radix_plant`, inverter `2608133669`):
token OK, `/station/listWithDevice` (`deviceListItems`, inverter filtered),
`/device/latest` (up to 10 SNs per batch, 97 raw points → 37 mapped readings,
33 canonical metrics). Note: `/device/measurePoints` only lists point names on
this API; values come from `/device/latest`.

| Area | What works | Where |
|------|-----------|-------|
| Auth | Password SHA-256 lower-case, token cached 1 h, business-member `companyId` flow (`/account/info` or config `company_id`) | automatically |
| Reads | `/station/listWithDevice` + `/device/latest` batched by 10 SNs → canonical metrics; 60 s read cache, 1 h station/device cache, 429/5xx read retry with backoff; region `eu`/`us`(`am`)/`india` | every poll / fallback |
| Control orders | Allowlisted paths only: workMode, energyPattern, solarSell, power, battery parameter, TOU, TOU switch, gridPeakShaving, smartload. One POST, poll order status ~30 s; `executed`/`failed`/`unknown`, never retried. Guard against `2104004` concurrent command and `2101027` permission denied | `POST /command` with `safety.allow_cloud_control = true` |
| Safety | Separate `allow_cloud_control` gate on top of allowlist/confirm/rate limit/audit | – |

Not implemented: cloud station/device history endpoints, reading cloud config
(`config/system`, `config/battery`, `config/tou`), station alerts, profit
reports. Then Deye MCP server/skills (installed in `~/.codex`) can do these
interactively.

## Tuya — end-user `sk-` API key (default, current)

Key needed: `TUYA_API_KEY=<end-user key>` from tuya.ai / tuyasmart.com. Status:
**verified live** (14 devices, 23 readings at time of writing).

| Area | What works | Where |
|------|-----------|-------|
| Inventory | All homes/rooms devices (falls back to `/end-user/devices/all`), online state, names, model | `GET /api/v1/devices` |
| Live state | Per device `/end-user/devices/{id}/detail` → canonical metrics (`switch`, `power`, `voltage`, `current`, `temperature`, `humidity`, `battery_soc`, `rssi`); scaled using the device model | `GET /api/v1/devices/{id}/telemetry`, `/energy/overview` |
| Capabilities & settings | Built from each device's `model` (`services[].properties[].typeSpec`): readable/writable, min/max, enum ranges, current values | `GET /api/v1/devices` → `capabilities`; `GET /api/v1/devices/{id}/settings` → `dps` |
| Control | `POST /end-user/devices/{id}/shadow/properties/issue` with validation: DP exists, writable, correct type, min/max, enum, `real × 10^scale` → raw. Read-back from detail | `POST /api/v1/devices/{id}/command`, e.g. `{"command":"switch_1","params":{"device_id":"…","code":"switch_1","value":true},"confirm":true}` — gated by hub safety (dry-run by default). Because Tuya is a cloud source, real writes also need `safety.allow_cloud_control = true` plus a matching allowlist entry (verified with a same-value write) |
| Hourly statistics | `/end-user/statistics/hour/config` (which DP codes have statistics) and `/hour/data` (max 24 h, `dev_id`, `dp_code`, `statistic_type`, `start_time`, `end_time`) | `POST /api/v1/devices/{id}/query` with `{"action":"statistics_config"}` or `{"action":"statistics","params":{"code":"add_ele","hours":24}}`; also MCP tool `get_device_statistics` and Cindy plugin tool |
| Rate limits | Client-side pacing (≥350 ms between calls), device list cached 5 min, reads cached 25 s, automatic retry on `1199 too frequent` with backoff | automatically |

Tuya device ids are the Tuya `device_id` values (32 chars), not the connector
id `tuya-cloud`. Rename/create-room/remove APIs are not exposed through the
hub yet; use the Tuya app or the tuya-home plugin.

## Tuya — IoT platform app (optional alternative)

Keys: `TUYA_ACCESS_ID` + `TUYA_ACCESS_SECRET`. **Optional** — Tuya's IoT
platform usually requires a paid Cloud plan; the `sk-` key is the default.
Status: implemented (request signing, `/v1.0/devices/{id}/status`,
`/commands`, `/specifications`), not exercised live with an IoT app.

## Other connectors

- **Tuya LAN** (`tuya_local`): protocol 3.3/3.4 AES-ECB + 3.4 session
  handshake, UDP discovery; 3.5 unsupported; LAN writes optional and unverified.
- **Shelly** (Gen1/Gen2 HTTP), **HTTP JSON** sensors (read-only),
  **MQTT publisher** with Home Assistant discovery, **simulated** devices.

## Optimisation / automation policies

Rules (conditions over merged metrics + action command/notify/set_rule_enabled,
debounce, cooldown, dry-run) can be listed, created/updated and deleted through
`/api/v1/rules` (persisted in SQLite, overlay config.toml rules) and via MCP /
Cindy tools `list_rules`, `save_rule`, `delete_rule`. See `docs/POLICIES.md`.
Dashboard shows policies and their state.

## Hub-level features

REST + WebSocket (`/api/v1/ws/telemetry`), MCP STDIO **and** HTTP endpoint
`POST /mcp`, dashboard, config/.env hot-reload watcher, optional AI advisor
(`[ai]`, any OpenAI-compatible local LLM or API), SQLite history
+ hourly aggregate helper, deterministic rules (conditions, debounce, cooldown,
dry-run), `/api/v1/scan` (private/loopback/Tailscale ranges only),
`/api/v1/tuya/discover`, setup wizard (`solarhub setup`), `modbus-read`
diagnostics, systemd/Windows service files.

## Known gaps / intentionally not done

- No internet exposure: bind stays `127.0.0.1`; cloud control off by default.
- Deye Cloud config/history/alert endpoints and Tuya push/WebSocket/self-send
  notifications are not integrated.
- No raw Modbus/register writes from API/MCP (safety deny list).
- Real-time control loops are out of scope: cloud data is delayed 1–5+ min.

## Tuya detailed controls (DP codes)

`GET /api/v1/devices` includes a `controls` array for each Tuya device with
every data point from the device model:

```json
{"code":"Set32A","kind":"Float","writable":true,"min":8,"max":32,
 "choices":[],"metric":null,"unit":null}
```

`GET /api/v1/devices/{id}/settings` returns the live `dps` list with current
values (`code`, `kind`, `value`, `raw`, `writable`, `min`, `max`, `choices`).
Write a DP through the normal audited command endpoint:

```bash
curl -s -X POST http://127.0.0.1:8787/api/v1/devices/<device_id>/command \
  -H 'Content-Type: application/json' \
  -d '{"command":"Set32A","params":{"value":16},"confirm":true,"requested_by":"manual"}'
```

Requirements: `safety.control_enabled = true`, `dry_run = false`,
`allow_cloud_control = true` for Tuya cloud devices, and an allowlist entry
such as `tuya-cloud:*` (connector alias) or the exact device id `<tuya_device_id>:*` (for example `bf2c6da296d3fd9960v9n6:Set*`). Example device classes:
EV charger current setpoints (`Set16A` 8–16 A, `Set32A` 8–32 A, `Set40A`
12–40 A, `Set50A` 12–50 A, `set80a` 24–80 A), boiler switches
(`switch`/`switch_1`), `relay_status`, `countdown_1`. The Web UI device
dialog and Cindy panel render writable DPs with on/off buttons and value
inputs; MCP/plugin tools `get_device_settings` and `set_device_setting` expose
the same codes.

Tuya cloud rate limits: the connector paces calls, caches device lists 5 min
and reads 25 s, caches failed model reads for 60 s and enters a global 20 s
cooldown on `1199 too frequent` so polls finish quickly. Avoid running two
hubs against the same Tuya account at the same time (for example Windows and
WSL); disable/stop the secondary hub or use a slower poll interval.

## Web UI 2.0, reports, logs and safety fixes

- Web UI adds **History & production** (`/api/v1/energy/report?hours=24&metrics=...`): downsample telemetry series, min/max/avg/latest stats, daily production/consumption/import/export totals, CSV export, history log table. Ranges 6 h / 24 h / 7 d / 30 d.
- **System logs** (`GET /api/v1/logs?limit=200&level=warn&q=...`) expose an in-memory ring of recent tracing events (1200 entries) in addition to persisted events and command audit; Activity page can filter/refresh them.
- **Configurable widgets**: overview cards/panels can be reordered, renamed, hidden, or added for any live metric (`localStorage` per browser) with reset to defaults.
- **Complete Tuya management UI**: quick switch toggle on device cards, full DP dialog with search + writable-only filter and min/max validation, manual overrides through the safety gate; automation templates (PV surplus boiler, EV 16 A / stop at low SOC, smart plugs off at night, notify) are editable before saving.
- **Custom device type tags**: `PUT /api/v1/devices/{id}/role` accepts any custom role slug (1–40 chars, `a-z0-9_-`); `/api/v1/meta` includes custom roles derived from devices, and role-based policies can target them.
- **Battery SOC guard**: overview ignores small Tuya device battery percentages; transient implausible jumps >15 percentage points in the home battery SOC are held at the previous value (quality `estimated`, event `battery_soc_guard`) unless they persist for 2 minutes. This prevents cloud glitches like 49% → 1% → 49%.
- **34-language UI switcher** with automatic browser-language detection, persistence, RTL (`ar`, `he`, `fa`, `ur`), and English fallback.

## Agent chat & fully customizable UI (0.5.0)

- `POST /api/v1/ai/chat` accepts `{messages:[{role,content}], mode:"chat"|"agent", confirm:bool}`:
  - **chat**: advisory multi-turn conversation only.
  - **agent**: deterministic planner plus model answer; plans and (after confirmation) executes device commands (`turn on/off`, EV current setpoints `Set16A/Set32A/Set40A/Set50A/set80a`), automation rule templates (`pv-surplus-boiler`, `boiler-off-no-surplus`, `ev-solar-16a`, `ev-stop-low-soc`, `smart-plugs-night-off`, `notify-surplus`) and Web UI actions (hide device, sort by room/online/name/type, reset layout).
  - Writes require `confirm=true` (UI shows **Confirm & run**); the safety gate (allowlist, cloud control flag, rate limit, audit) still applies. Works even if the LLM endpoint is offline for deterministic actions.
- `GET /api/v1/ai/skills` returns the built-in agent skill, rules, modes and templates; they are also injected into the AI system prompt for every chat/agent request. The Web UI shows a collapsible “Skills & rules” panel and follow-up suggestion chips.
- **Rooms**: `PUT /api/v1/devices/{id}/room` `{room}` stores manual room assignments (empty/null clears). Tuya cloud devices use `room_name`/`room_id` from the API when present; the connector fetches home rooms best-effort (`/v1.0/end-user/homes/{id}/rooms`) and caches them; manual rooms override connector rooms.
- **Fully customizable UI**:
  - drag & drop to reorder overview metric cards, history charts and device cards (plus accessible ↑/↓ buttons in custom device order and widget manager);
  - devices: sort by online first (default), room (grouped headings), name, type or custom order; offline devices grouped in a collapsible “Offline devices (N)” section; hide/restore devices (persisted in localStorage per browser); room field editable inline;
  - widgets manager: show/hide, rename, reorder, add any live metric widget, toggle panels, reset layout.
