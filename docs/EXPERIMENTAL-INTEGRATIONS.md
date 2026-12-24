# Experimental integrations — multi-vendor devices & inverters

> **Status: experimental research & design documentation.** Nothing in this file is
> implemented yet (apart from the transports that already exist: `deye_modbus`,
> `deye_serial`, `deye_solarman`, `deye_cloud`, `deye_hybrid`, `tuya_cloud`,
> `tuya_local`, `shelly`, `http_json`, `simulated`). It is a shared map and rulebook
> for agents working on **new smart-device ecosystems** (alternatives to Tuya) and
> **as many inverter / ESS / meter brands as possible**, regardless of whether the
> vendor offers an official API.

Related:

- [`solar-hub-rs/docs/CONFIG_REFERENCE.md`](../solar-hub-rs/docs/CONFIG_REFERENCE.md) — config file reference
- [`solar-hub-rs/docs/CAPABILITIES.md`](../solar-hub-rs/docs/CAPABILITIES.md) — current Deye/Tuya capabilities
- [`solar-hub-rs/docs/POLICIES.md`](../solar-hub-rs/docs/POLICIES.md) — sign conventions and rule semantics
- [`docs/prompts/AGENT-INTEGRATION-EXPANSION-PROMPT.md`](prompts/AGENT-INTEGRATION-EXPANSION-PROMPT.md) — copy-paste prompts for agents

---

## 1. Why this exists

The hub currently speaks **Deye/Sunsynk** (Modbus TCP/RTU, Solarman V5, Deye Cloud) and
**Tuya** (cloud + LAN), plus **Shelly**, **generic HTTP JSON** and **simulated** devices.
Users live in mixed homes: a Growatt or Victron inverter next to Shelly relays, Tapo plugs,
eWeLink/Sonoff, Zigbee sensors, a P1 meter or a Home Assistant install.

The goal is to let the hub ingest **any** energy or smart-device source without one-off
spaghetti:

1. Prefer a **local, documented protocol** or official **cloud/open API**.
2. Otherwise go through a **local bridge** the user already runs (Home Assistant, MQTT,
   evcc, Node-RED, …).
3. Only as a last resort build an experimental **web grabber** that reads the vendor's
   own web/app interface with the user's own account — read-only, rate-limited, opt-in.

---

## 2. How a new integration plugs in

Everything the hub knows comes from a `DeviceConnector` (`solar-hub-rs/crates/solar-connectors/src/lib.rs`):

| Method | Purpose |
|---|---|
| `id()` / `name()` / `kind()` / `source()` | Identity and transport class (`local`, `cloud`, `mqtt`, `http`, `simulated`, `cache`) |
| `devices()` | Devices exposed by this connector (cloud accounts may expose many) |
| `read()` | Side-effect-free snapshot → `Vec<Measurement>` in canonical metrics |
| `command()` | Vendor-specific write; **all safety checks live in the hub** |
| `health()` | Online / degraded / offline + message + latency |
| `settings(device_id)` | Settings, schedule, writable data points as JSON (optional) |
| `query(device_id, action, params)` | Read-only vendor queries (statistics, schedules, …) |

Adding a transport means:

1. `TransportConfig` variant in `solar-hub-rs/crates/solar-core/src/config.rs` (`#[serde(tag = "kind", rename_all = "snake_case")]`).
2. Implementation in `solar-hub-rs/crates/solar-connectors/src/<vendor>/`.
3. Wiring in `registry.rs` (construction, capability detection, health).
4. Optional settings/UI hooks in the hub (`config_api.rs`, `api.rs`, Web UI, Cindy plugin).
5. Tests + sanitized fixtures + docs update.

### 2.1 Canonical metrics

Connectors translate vendor names to the hub's canonical metrics (`solar-core/src/metric.rs`):
`pv_power`, `pv1_power`, `pv2_power`, `pv_voltage`, `pv_current`, `battery_soc`,
`battery_power`, `battery_voltage`, `battery_current`, `battery_temperature`,
`battery_capacity`, `grid_power`, `grid_l1_power`/`l2`/`l3`, `grid_voltage`,
`grid_frequency`, `load_power`, `load_l1_power`/`l2`/`l3`, `ups_power`,
`inverter_temperature`, `inverter_work_mode`, `inverter_energy_pattern`,
`inverter_status`, `inverter_firmware`, `solar_sell`, `battery_max_charge_current`,
`battery_max_discharge_current`, `energy_production_today/total`,
`energy_consumption_today/total`, `energy_grid_import_today`, `energy_grid_export_today`,
`energy_battery_charge_today`, `energy_battery_discharge_today`, `switch`, `power`,
`voltage`, `current`, `temperature`, `humidity`, `rssi`, `online`, `other`.

**Sign & unit conventions (must be preserved by every connector):**

- `grid_power`: **positive = importing from the grid**, negative = exporting.
- `battery_power`: **positive = discharging**, negative = charging.
- Power in **W**, energy in **kWh** (daily counters reset at local midnight), voltage in V,
  current in A, SOC in %, temperature in °C.
- Keep manufacturer timestamps when known; otherwise `now`. Never invent readings — mark
  stale/unavailable instead.
- Vendor-specific values without a canonical mapping stay as `other` with `source_metric`
  preserved.

### 2.2 Safety gate

Writes (`command`, `set_device_setting`) always pass the hub safety gate: allowlist
(`device:command`), `control_enabled`, `dry_run`, `require_confirmation`, rate limit and
audit log. New connectors **must not bypass** it. Experimental transports start
**read-only** (commands return `Unsupported` / `NotImplemented`) until explicitly promoted.

---

## 3. Integration tiers (the ladder)

Pick the **lowest-numbered tier that works** — stop there.

| Tier | Approach | Examples | When to use |
|---|---|---|---|
| **T0** | **Local documented protocol** over LAN/serial: Modbus TCP/RTU, SunSpec, Solarman V5, vendor LAN protocol, local REST/RPC | Deye Modbus, Shelly RPC, Tuya LAN, Fronius Solar API (local), Victron Modbus TCP, P1/DSMR serial/TCP, Eastron SDM Modbus, Tasmota HTTP | Fast, no cloud, no account, best rate limits |
| **T1** | **Official cloud / open API** with user's own credentials or tokens | Tuya IoT / `sk-` key, Deye Cloud, Growatt OpenAPI, Solax Cloud, Huawei Northbound, Victron VRM API, Enphase API, SolarEdge monitoring API, Tibber, SmartThings | No local path or user has cloud-only hardware |
| **T2** | **Local bridge** already running by the user: Home Assistant REST/WebSocket, MQTT (Zigbee2MQTT, Tasmota, ESPHome, evcc, Node-RED), InfluxDB, ioBroker | HA template entities, `evcc` device API, MQTT topics for Growatt/Sofar/Fronius/Victron | Vendor has no public protocol but the community already solved it |
| **T3** | **Private web/API grabber** — replay the vendor's own web/app XHR calls or headless-browser automation with the user's own session | Vendor portal JSON endpoints, app APIs without docs | No T0–T2 path; read-only; see §5 |
| **T4** | **UI scraping / OCR / screenshot parsing** | Dashboard-only vendors with canvas or image charts | Absolute last resort; brittle, high maintenance; still read-only |

> **Rule:** a T3/T4 integration is opt-in, clearly labelled experimental in config and UI,
> and never becomes the default when a T0–T2 path exists.

---

## 4. Target catalogue

### 4.1 Smart-device ecosystems (alternatives / additions to Tuya)

| Ecosystem | T0 local | T1 cloud / official API | T2 bridge | T3 grabber fallback | Notes |
|---|---|---|---|---|---|
| **Shelly** (Gen1–Gen4) | ✅ already `shelly` HTTP/RPC; Gen2+ WebSocket events | Shelly Cloud (OAuth) | HA, MQTT | – | Extend existing connector: Pro/3EM energy counters, Gen2 RPC methods |
| **eWeLink / SONOFF** | SONOFF DIY/LAN mode (Tasmota/ESPHome reflash), eWeLink local protocol (unofficial) | eWeLink open API (OAuth, rate-limited) | HA eWeLink, MQTT via Tasmota | eWeLink web/app API | Prefer reflashed Tasmota path |
| **TP-Link Tapo / Kasa** | Kasa legacy JSON (9999), Tapo KLAP/TPAP (port 80/443, unofficial) | Tapo cloud API (unofficial, 2FA issues) | HA `tapo`/`python-kasa`, MQTT | Tapo app API | KLAP is per-device key; handle token refresh & lockouts |
| **Meross** | Local MQTT over TLS (per-device key) / HTTP 80 | Meross cloud (unofficial login) | HA `meross_lan` | Meross cloud API | |
| **SwitchBot** | BLE (Bot, Plug, Curtain) + SwitchBot Hub | SwitchBot Open API v1.1 (HMAC token) | HA switchbot | – | BLE needs adapter/presence; hub API is clean |
| **Aqara / Xiaomi Mi Home** | Zigbee via hub, Aqara LAN (some), Matter | Mi Home cloud (region-specific) | Zigbee2MQTT, ZHA, HA, Matter | Mi Home app API | Prefer Zigbee2MQTT / Matter; energy plugs via `zigbee2mqtt/<device>` |
| **Zigbee / Z-Wave (generic)** | Zigbee coordinator, Z-Wave stick | – | **Zigbee2MQTT**, **ZHA**, **zwave-js-ui** via MQTT/WS | – | One bridge covers hundreds of brands — highest leverage |
| **ESPHome / Tasmota** | Native ESPHome API (protobuf), Tasmota HTTP + MQTT | – | MQTT | – | Both expose power/energy/SOC already; generic MQTT subscriber connector |
| **Matter / Thread** | Matter controller (CHIP SDK), Thread border router | – | HA Matter, Matter server | – | Strategic long-term; heavy dependency — keep as bridge first |
| **Philips Hue / Wiz / LIFX** | Hue bridge local API (https + link button), Wiz UDP, LIFX LAN | Hue cloud, LIFX cloud | HA | – | Mostly lighting; energy only on smart plugs |
| **Govee / Broadlink / Sensibo / Netatmo** | Some LAN protocols (Broadlink, Netatmo local) | Vendor clouds | HA integrations | Cloud web API | |
| **Samsung SmartThings** | Hub local edge (limited) | SmartThings REST API (PAT token) | HA SmartThings | – | Broad device coverage via one token |
| **Home Assistant (universal bridge)** | – | – | ✅ REST `/api/states`, WebSocket `subscribe_events` | – | **Best single move:** exposes any HA-integrated device as a source |
| **evcc (universal charger/vehicle bridge)** | – | – | ✅ local HTTP API (`/api/state`) | – | EV chargers, vehicles, PV, battery across brands |
| **Modbus energy meters** | Eastron SDM, PZEM, Shelly EM, Victron shunt | – | – | – | High accuracy for grid/load if inverter lacks sensors |
| **P1 meter (DSMR)** | HomeWizard P1, Youless, Tibber Pulse, SlimmeLezer (MQTT) | – | ✅ MQTT | – | Netherlands/BE grid telemetry |

### 4.2 Inverter / ESS / meter brands

| Brand / family | T0 local | T1 cloud / official API | T2 bridge / community | Notes |
|---|---|---|---|---|
| **Deye / Sunsynk / Solarman-based** | ✅ Modbus TCP/RTU, ✅ Solarman V5 | ✅ Deye Cloud | HA, MQTT | Existing. Reusable Modbus register maps for other Solarman brands |
| **Growatt** | Modbus RTU/TCP (register maps), ShineWiFi/ShineLink dongle (TCP 5279 protocol) | Growatt OpenAPI (token) | HA `growatt_server` / `growatt_modbus`, evcc | Huge installed base; Modbus map well documented by community |
| **Solax / SolaX Power** | Modbus TCP (port 502, registers) | Solax Cloud API (token) | HA `solax_modbus`, evcc | |
| **GoodWe** | UDP 8899 local protocol (ET/EH/BT series), Modbus | SEMS Portal API | HA `goodwe` | UDP protocol is community-reverse-engineered |
| **Sofar Solar** | Modbus RTU/TCP | Solarman/Sofar cloud | HA `sofar`, evcc | |
| **LuxPower / EG4** | Modbus (dongle / RS485) | Lux cloud (unofficial) | HA `luxpower`, `eg4` | |
| **Solis / Ginlong** | Modbus RTU/TCP | Solis Cloud API | HA `solax_modbus` (Solis), evcc | |
| **FOXESS** | Modbus RTU (CAN/RS485) | FoxESS OpenAPI | HA `foxess_modbus`, evcc | |
| **Sungrow** | Modbus TCP (SH series) | iSolarCloud OpenAPI | HA `sungrow_sh` / `modbus`, evcc | |
| **Huawei FusionSolar** | Modbus TCP (Sun2000, port 502/6607) | Northbound API (OAuth) | HA `huawei_solar`, evcc | |
| **Fronius** | ✅ Solar API local (JSON) + SunSpec Modbus | Fronius Solar.web API | HA `fronius`, evcc | Local JSON is trivial → good first T0 connector |
| **SolarEdge** | Local TCP (port 502 SunSpec-like), inverters with SetApp | SolarEdge Monitoring Server API (API key) | HA `solaredge`, evcc | |
| **SMA** | Speedwire / SunSpec Modbus (SB, STP, Sunny Island) | Sunny Portal API | HA `sma`, evcc | |
| **Victron (MultiPlus, Cerbo GX, Venus OS)** | ✅ Modbus TCP (dbus register map), MQTT (Venus) | VRM API | HA `victron_cerbo`, evcc | **High priority:** huge community, clean docs |
| **Enphase** | Envoy local (`/production.json`, installer token) | Enphase Enlighten API v4 | HA `enphase_envoy` | |
| **Kostal** | Plenticore Modbus TCP | Kostal Solar Portal API | HA `kostal_plenticore` | |
| **AlphaESS** | Modbus (some models) | AlphaESS OpenAPI | HA `alphaess`, evcc | |
| **Sonnen / Tesla Powerwall / Sigenergy / Anker / EcoFlow / Bluetti** | Tesla gateway local API (password); others vendor LAN protocols | Vendor APIs (Tesla Fleet API, EcoFlow, Anker) | HA, evcc, community libs | Batteries: SOC/power mapping only; no writes |
| **Pylontech / Seplos / JK BMS / Daly BMS** | RS485/CAN serial or Bluetooth (JK/Daly) | – | esphome/HA, serial bridges | Battery-level telemetry (SOC, voltage, current, cell min/max) |
| **Energy meters** | Eastron SDM, PZEM, Carlo Gavazzi, Shelly EM, Victron shunt (Modbus) | – | Modbus/MQTT | Add `modbus_rtu`/`modbus_tcp` **generic register-map connector** first: it unlocks many brands at once |

### 4.3 Highest-leverage first targets (suggested order)

1. **Generic Modbus TCP/RTU connector** with a declarative register map (YAML/TOML profile) —
   unlocks Growatt, Solax, Sofar, Solis, Sungrow, Huawei, Kostal, meters and more.
2. **Home Assistant bridge** (REST + WebSocket) — instantly covers whatever the user already
   integrated (Tuya alternatives, Zigbee, Tapo, Aqara, Matter, …).
3. **MQTT subscriber connector** (topic map → canonical metrics) — covers Zigbee2MQTT,
   Tasmota, ESPHome, evcc, Victron MQTT, Tibber, Growatt/Sofar bridges.
4. **Generic HTTP grabber / JSON poller extensions** — login/token, pagination, unit scaling.
5. **evcc bridge** — EV chargers, PV, battery, grid across dozens of brands.
6. Vendor-specific T0/T1 connectors once the generic paths are in place: Fronius local,
   Victron Modbus, Shelly Gen2/Pro/3EM, Growatt, Solax, GoodWe, Huawei, SolarEdge.

---

## 5. Experimental web grabber design (T3, last resort)

Only for devices/accounts where **no T0–T2 path exists** and the user owns the account.

### 5.1 Modes

| Mode | How | Pros | Cons |
|---|---|---|---|
| **A. HTTP replay** | Capture the portal/app XHR request (method, URL, headers, JSON body) with the user's own session/token; replay via `reqwest`; refresh token/cookie when expired | Lightweight, fast, runs on a Raspberry Pi | Breaks when vendor changes endpoints/auth |
| **B. Headless browser** | Drive a real browser session (Chromium/Playwright-style engine) with the user's login, intercept network responses, evaluate a small extraction script | Handles JS-heavy dashboards, 2FA cookies, CSRF | Heavy (hundreds of MB), needs display-less Chromium on ARM, slower |
| **C. Bridge to the user's browser** | Optional: import cookies/`storageState` or use a bookmarklet/extension export into a local session file | Uses the user's own login without storing passwords | Manual refresh when session expires |
| **D. Screenshot/OCR** | Read values from rendered widget text/images | Works on canvas-only charts | Very brittle; avoid unless nothing else works |

### 5.2 Draft config shape (experimental, not implemented)

```toml
[[devices]]
id = "vendor-portal"
name = "Vendor Portal Account"
kind = "web_grabber"          # experimental transport — must be read-only

[devices.grabber]
mode = "http"                 # http | headless | cookies_file
base_url = "https://portal.vendor.example"
login = { path = "/api/auth/login", method = "POST", json = { user = "${VENDOR_USER}", pass = "${VENDOR_PASS}" } }
session = { token_path = "data.token", refresh_path = "/api/auth/refresh", cookie_jar = true }
poll_interval_secs = 300      # never below vendor-friendly limits
respect_retry_after = true
user_agent = "SolarHub/1.0 (+local use)"
read_only = true              # writes via grabber are forbidden by default
timeout_secs = 20

[[devices.grabber.endpoints]]
id = "site_summary"
path = "/api/sites/{{site_id}}/summary"
method = "GET"
extract = [
  { metric = "pv_power", json_path = "$.data.realTime.pvPower", scale = 1.0, unit = "W" },
  { metric = "grid_power", json_path = "$.data.realTime.gridPower", scale = 1.0, sign = "invert_if_export" },
  { metric = "battery_soc", json_path = "$.data.realTime.soc", scale = 1.0, unit = "%" },
  { metric = "load_power", json_path = "$.data.realTime.loadPower", scale = 1.0, unit = "W" },
  { metric = "energy_production_today", json_path = "$.data.daily.production", scale = 1.0, unit = "kWh" }
]
```

For `headless` mode the config carries a `steps` list (navigate → fill selectors from env →
click → wait for response matching a URL glob → save response JSON/HTML) and the same
`extract` block. Selectors and extraction logic live in a **versioned profile file** per
vendor so breakages can be fixed without touching Rust code.

### 5.3 Guardrails (non-negotiable)

- **Own account only.** The user supplies their own credentials/2FA session; the hub never
  shares, uploads or synchronises them. Secrets live in the git-ignored `.env`, referenced by
  `${ENV_NAME}`, never in `config.toml`, logs, fixtures or the repo.
- **No auth bypass.** Never defeat 2FA, captcha, anti-bot, DRM, paywalls or rate limits; if
  the vendor blocks automation, stop and report — fall back to another tier.
- **Respect terms & rate limits.** Choose generous poll intervals (≥ 5 min typical, allow
  `Retry-After`), exponential backoff, honour `robots`/ToS where applicable. Document vendor
  ToS risk in the research note.
- **Read-only by default.** Grabber transports may not implement `command()`; any write path
  is a separate, explicitly allowed future feature with the full safety gate.
- **Opt-in & labelled.** Experimental transports are disabled unless explicitly configured;
  UI/API marks their source as `experimental` / `web_grabber`; health messages say when the
  vendor changed their API.
- **No credential leakage in errors.** Wrap errors so tokens/cookies never hit logs, events
  or API responses.
- **Account-lockout protection.** Cache sessions, fail fast on 401/403 with a clear
  "session expired — re-login needed" health state; never retry credentials in a tight loop.
- **Isolation.** Grabber code stays in its own module (`solar-connectors/src/grabber/`),
  feature-gated; browsers run locally, never upload scraped data anywhere.

### 5.4 Normalization rules

- Map portal units to canonical units and **sign conventions** (§2.1) in the profile, never
  in rules. Support `scale`, `offset`, `unit`, `sign` (`invert`, `invert_if_export`).
- Portal timestamps (`updated_at`) → measurement `ts` if present; otherwise `now`. Values
  older than the poll interval × 3 are stale.
- Missing fields produce no measurement (never `0`). Unknown metric names → `other`.
- Daily/monthly totals go to `energy_*_today` (kWh); cumulative registers to
  `energy_*_total`.

### 5.5 Testing without the real account

- Record **sanitized fixtures** (redacted JSON/HTML, no tokens, no personal data) into
  `solar-hub-rs/crates/solar-connectors/tests/fixtures/<vendor>/`.
- Unit-test the extraction profile against fixtures (happy path, missing field, unit
  scaling, sign, stale timestamp, error payload, 401).
- Contract tests: `devices()`, `read()`, `health()`, `command()` returns `Unsupported`.
- Optional live smoke test behind an env flag (`SOLARHUB_LIVE_<VENDOR>=1`) — never in CI.
- Add a simulated device scenario for demos/UI tests.

---

## 6. Definition of done for a new integration

- [ ] Research note `docs/integrations/research/<vendor>.md` with tier, auth, endpoints/registers,
      rate limits, sample payloads (sanitized), risks, effort.
- [ ] `TransportConfig` variant + `Connector` implementation + registry wiring.
- [ ] Health state + clear error messages (expired session, rate-limited, offline).
- [ ] Canonical metric mapping documented (table: vendor field → canonical metric → unit/sign).
- [ ] Settings/read-only safety reviewed: no writes unless explicitly promoted + allowlisted.
- [ ] Sanitized fixtures + unit/contract tests; `cargo test --workspace` green; clippy clean.
- [ ] `CONFIG_REFERENCE.md` (and `CAPABILITIES.md` if writes exist) updated.
- [ ] No secrets in repo, logs, fixtures or error strings.
- [ ] If web grabber: profile versioned, `read_only = true`, ToS/rate-limit note in the research doc.

## 7. Risks & unknowns register

| Risk | Mitigation |
|---|---|
| Cloud API changes break parsing | Profile-driven extractors; fixtures; health flag; versioned parsers |
| Vendor ToS forbids scraping | Prefer T0–T2; document risk; opt-in; user's own account; stop if blocked |
| Account lockout / 2FA | Cache sessions, fail fast, no credential retry loops, support cookie import |
| Rate limits | Generous poll interval, `Retry-After`, jittered backoff, shared limiter per vendor |
| Cloud dependency on Pi | Local-first order; cache last-good values with stale marker |
| Security of stored sessions | `.env` secrets, file permissions `600`, never log tokens, no external upload |
| Brand-specific register maps wrong | Community-verified maps + live smoke test on real hardware; `other` fallback |
| Browser engine on ARM Pi | Keep headless optional & heavy; favour HTTP replay / bridge / cookie import |

## 8. Suggested roadmap

1. **Generic Modbus connector** (`modbus_tcp` / `modbus_rtu` + profile files) — biggest brand coverage per effort.
2. **Home Assistant bridge** (REST + WebSocket) — instant coverage of Tuya alternatives (Tapo, eWeLink, Aqara, Zigbee, Matter…).
3. **MQTT subscriber connector** (topic → canonical map) — Zigbee2MQTT, Tasmota, ESPHome, evcc, Victron, bridges.
4. **Generic HTTP poller upgrade**: auth flows, pagination, JSONPath-ish extract, scaling/sign, multi-endpoint per device.
5. **Web grabber framework** (`http` then optional `headless` profile runner) with the guardrails in §5.
6. **Vendor T0/T1 connectors**: Fronius local, Victron Modbus, Shelly Gen2+/Pro/3EM, Growatt, Solax, GoodWe, Huawei, SolarEdge, Enphase, Kostal; smart devices: Tapo/Kasa, eWeLink/SONOFF, SwitchBot, Meross, Hue/HomeWizard.
7. **Matter/Thread** evaluation when a stable controller library fits the binary footprint.
