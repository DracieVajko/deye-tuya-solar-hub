# Configuration reference

Solar Hub reads two files:

- `config.toml` — devices, rules, safety, hub, MQTT. Safe to share only when every
  secret is a `${NAME}` reference.
- `.env` — credentials and tokens. Never commit it. `${NAME}` inside
  `config.toml` is replaced from the environment at load time, so secrets can
  also come from the OS environment / service manager.

Resolution order for `.env`: the config file's folder first, then the current
working directory. Real environment variables always win. Missing variables
expand to an empty string (the connector then reports what is missing).

Default config path: `%APPDATA%\solarhub\config.toml` on Windows,
`~/.config/solarhub/config.toml` elsewhere. Override with `--config PATH` or
`SOLARHUB_CONFIG`. The database defaults to `solarhub.db` next to the config.

Most people never edit these files by hand: `solarhub setup` asks for the
values and writes both files (`solarhub init` only writes a commented example).

## `[hub]`

| Key | Default | Meaning |
|-----|---------|---------|
| `host` | `127.0.0.1` | Bind address. Keep loopback unless you use a reverse proxy. |
| `port` | `8787` | REST/WebSocket/dashboard port. |
| `api_token` | `""` | If set, every `/api/v1/*` call needs `Authorization: Bearer <token>`. `SOLARHUB_API_TOKEN` overrides. |
| `poll_interval_secs` | `15` | How often connectors are polled (minimum 5). |
| `log_level` | `info` | Log filter (`RUST_LOG` overrides). |
| `stale_after_secs` | `300` | Older readings are marked stale and dropped from rule evaluation. |
| `watch_config` | `true` | Watch `config.toml` and its `.env` and hot-reload connectors, rules, safety and AI settings (~2 s). Host/port/MQTT changes still need a restart. |

## `[network]`

| Key | Default | Meaning |
|-----|---------|---------|
| `subnet` | `""` | CIDR used by `/api/v1/scan`; empty = auto-detect local /24. Only private, loopback, link-local and Tailscale/CGNAT ranges are accepted. |
| `scan_ports` | `[502, 8899, 6668, 80, 443]` | Ports probed by the scan. |
| `scan_timeout_ms` | `400` | TCP connect timeout per port. |
| `tuya_discovery` | `true` | Listen for Tuya UDP broadcasts during a scan. |

## `[safety]`

| Key | Default | Meaning |
|-----|---------|---------|
| `control_enabled` | `false` | Master switch. `false` = every command is a dry run. |
| `dry_run` | `true` | Evaluate, audit, but never touch the device. |
| `allowlist` | `[]` | `device:command` patterns; `*` and `?` wildcards allowed (`bojler-1:switch`, `deye-*:battery_*`). |
| `max_commands_per_minute` | `10` | Global write rate limit. |
| `require_confirmation` | `true` | Caller must send `"confirm": true`. |
| `allow_cloud_control` | `false` | Separate gate for connectors whose source is `cloud` (delayed data). |

Always denied: `grid_protection`, `anti_islanding`, `firmware_update`,
`raw_modbus`, `custom_control`, `register_write`.

Every command, dry run or real, is written to the `commands` audit table and
returned by `GET /api/v1/audit/commands`. An `idempotency_key` makes a retry
return the previous outcome instead of executing twice. Failed or unconfirmed
writes are recorded as `unknown` and never retried automatically.

## `[storage]`

| Key | Default | Meaning |
|-----|---------|---------|
| `db_path` | next to config | SQLite file (WAL mode). |
| `retention_days` | `365` | Measurements/events/commands older than this are pruned daily. |

## `[ai]` (optional AI advisor)

Any OpenAI-compatible `/chat/completions` endpoint: LM Studio
(`http://127.0.0.1:1234/v1`), Ollama (`http://127.0.0.1:11434/v1`), llama.cpp
server (`http://127.0.0.1:8080/v1`) or a hosted API. The advisor is read-only:
it receives the current overview + device list and returns advice text; it
never executes commands.

| Key | Default | Meaning |
|-----|---------|---------|
| `enabled` | `false` | Enable `/api/v1/ai/ask`, CLI `solarhub ask`, MCP/plugin `ask_energy_ai`. |
| `base_url` | `http://127.0.0.1:1234/v1` | Base URL including `/v1`. |
| `model` | `local-model` | Model id as shown by the server's `/v1/models`. |
| `api_key` | `${LLM_API_KEY}` | Bearer token for hosted APIs; empty for local models. |
| `timeout_secs` | `60` | Request timeout (5–300). |
| `max_tokens` | `600` | Answer token budget (reasoning models may need more). |
| `system_prompt` | read-only energy advisor text | Override the system prompt. |

## `[mqtt]` (optional)

```toml
[mqtt]
host = "127.0.0.1"
port = 1883
client_id = "solarhub"
username = ""
password = "${MQTT_PASSWORD}"
topic_prefix = "solarhub"
home_assistant_discovery = true
```

Publishes `<prefix>/<device>/<metric>/state`, `<prefix>/<device>/attributes`
and Home Assistant discovery configs. Output only; commands never come in over
MQTT. Run it against a broker on localhost/LAN.

## `[[devices]]`

Common fields: `id` (unique, used in API/allowlist), `name`, `kind`, then the
fields for that kind. `solarhub init` / `setup` writes commented examples.

### Deye

| kind | Fields | Notes |
|------|--------|-------|
| `deye_modbus` | `host`, `port` (502), `slave_id`, `model` | Modbus TCP; allowlisted register writes with read-back. |
| `deye_solarman` | `host`, `port` (8899), `slave_id`, `model`, `logger_serial` | Solarman V5 framing; read-only. |
| `deye_serial` | `port`, `baudrate` (9600), `slave_id`, `model` | Modbus RTU over RS485/USB; allowlisted writes. |
| `deye_cloud` | `app_id`, `app_secret`, `email`, `password`, `region` (`eu`/`us`/`india`), `device_sn`, optional `company_id` | DeyeCloud OpenAPI; delayed reads cached 60 s, device list cached 1 h; allowlisted cloud orders (one at a time). |
| `deye_hybrid` | `[devices.local]`, optional `[devices.cloud]` | One logical id/name; local first, cloud fallback. Writes only via the local transport. |

`model` selects the register map; `SG05LP3` (SUN-10K-SG05LP3-EU) is the
implemented map. Region: `eu`, `us`, `india`.

### Tuya

| kind | Fields | Notes |
|------|--------|-------|
| `tuya_cloud` | `api_key` OR `access_id` + `access_secret` (+ `uid`, `region`, `base_url`) | Default: `sk-...` end-user key (short-lived, re-issue when auth fails); data centre comes from the key prefix. Optional alternative: `access_id`/`access_secret` from a Tuya IoT platform app (may require a paid plan; long-lived, signed requests). Writes validate the DP against the device specification. After changing `.env`, restart `solarhub serve`. |
| `tuya_local` | `host`, `port` (6668), `device_id`, `local_key` (16 chars), `version` (`3.3`/`3.4`; 3.5 unsupported), `metric_map` | LAN protocol. |

### Others

| kind | Fields | Notes |
|------|--------|-------|
| `shelly` | `host`, optional `auth` (`user:pass`) | Gen1 `/status` + `/relay/0`, Gen2 `/rpc/Shelly.GetStatus` + `Switch.Set`. |
| `http_json` | `url`, `json_path`, `metric`, `headers`, `timeout_secs` | Reads one number from a JSON endpoint; read-only. |
| `simulated` | `online`, `metrics` (`{ pv_power = 3200 }`) | Deterministic fake device for tests and demos. |

## Rules

```toml
[[rules]]
id = "surplus-to-boiler"
name = "PV surplus to boiler"
enabled = true
dry_run = true
when = "grid_power < -1500 AND battery_soc > 70"
for_seconds = 60
cooldown_seconds = 300
[rules.action]
type = "command"          # or "notify" { message } / "set_rule_enabled" { rule, enabled }
device = "bojler-1"
command = "switch"
value = true
```

`when` is a tiny grammar: `metric op number`, `AND` / `OR`, parentheses; ops
`> >= < <= == !=`. No code is evaluated. Rules see the priority-merged view
(fresh local over cloud, stale values excluded) and run in the deterministic
loop, independent of any AI.

## `.env` variables written by `solarhub setup`

| Variable | Used by |
|----------|---------|
| `DEYE_APP_ID`, `DEYE_APP_SECRET`, `DEYE_EMAIL`, `DEYE_PASSWORD` | Deye Cloud |
| `DEYE_LOGGER_URL`, `DEYE_LOGGER_USER`, `DEYE_LOGGER_PASSWORD` | local setup notes / browser automation (not read by the hub itself) |
| `DEYE_MODBUS_HOST`, `DEYE_MODBUS_PORT`, `DEYE_SOLARMAN_PORT` | documented defaults for your own config |
| `TUYA_API_KEY` | Tuya end-user API key (`sk-...`) |
| `TUYA_ACCESS_ID`, `TUYA_ACCESS_SECRET`, `TUYA_UID` | Tuya IoT platform app |
| `MQTT_PASSWORD` | MQTT broker |
| `SOLARHUB_API_TOKEN` | hub API bearer token |
| `LLM_API_KEY` | AI advisor API key (empty for LM Studio/Ollama) |

## MCP / agent side

The MCP server is a thin proxy (`solarhub mcp --hub URL [--token T]`).
Read tools are always exposed; `set_device_property` appears only when the MCP
process has `SOLARHUB_MCP_CONTROL_ENABLED=true`, and even then the hub's
safety layer (`control_enabled`, `dry_run`, allowlist, confirmation, cloud
flag, rate limit, audit) applies. Never run the MCP server with a token in a
place where untrusted agents can read the process environment.

## Settings API (used by the Cindy plugin settings page)

- `GET /api/v1/config` — sanitized view: hub info, `safety`, `ai` (never the
  key, only `api_key_set`), credential `*_set` flags, regions, device list and
  policy count.
- `PUT /api/v1/config/ai` — `{enabled, base_url, model, api_key?, timeout_secs?, max_tokens?}`;
  a non-empty `api_key` is written to `.env` as `LLM_API_KEY`, `-` clears it.
- `PUT /api/v1/config/safety` — `{control_enabled?, dry_run?, allow_cloud_control?,
  require_confirmation?, allowlist?, max_commands_per_minute?}`.
- `PUT /api/v1/config/credentials` — any of `tuya_api_key`, `tuya_access_id`,
  `tuya_access_secret`, `deye_app_id`, `deye_app_secret`, `deye_email`,
  `deye_password`, `deye_region`, `tuya_region`; values go to `.env` (git-ignored,
  `-` clears), blanks keep the current value.

Updates rewrite `config.toml` and hot-reload the hub. Existing `${NAME}`
references are kept. A secret typed directly into `config.toml` moves to `.env`:
to the usual variable when it is free, otherwise to
`SOLARHUB_SECRET_<DEVICE>_<FIELD>`. Hosts and regions are not rewritten. The
credentials form edits the first Deye/Tuya account and the first Deye LAN
connection; other devices keep their own values. Endpoints obey the normal API bearer-token
middleware when `SOLARHUB_API_TOKEN` is set; on localhost the plugin relies on
the hub binding to `127.0.0.1`.

## Settings API additions (Web UI + plugin 0.7.0)

- `GET /api/v1/meta` — device role catalog, canonical metric hints and command suggestions.
- `PUT /api/v1/devices/{id}/role` — `{ "role": "smart_plug" }` or `null`; persisted in SQLite (`device_roles`) and reflected in device lists/rules.
- `PUT /api/v1/config/hub` — polling/data/network: `poll_interval_secs` (5–3600), `stale_after_secs`, `retention_days`, `log_level`, `watch_config`, `subnet`, `scan_ports`, `scan_timeout_ms`, `tuya_discovery`.
- `PUT /api/v1/config/mqtt` — `{enabled, host, port, client_id, username, password?, topic_prefix, home_assistant_discovery}`; password goes to `.env` as `MQTT_PASSWORD` (use `-` to clear). MQTT connects on hub start/restart.
- `PUT /api/v1/config/credentials` — extended with Deye local Modbus host/port, Solarman port, logger URL/user/password, Tuya UID/region (plus previous cloud keys).
- Rule action `{"type":"command_role","role":"smart_plug","command":"switch_1","value":false}` — runs the command for every device marked with that role, still through the safety gate.

## `[pv_system]` — panels, optimizers and expected production

Filled in on the page under Settings → Solar panels & expected production (`PUT /api/v1/config/pv`). Every value may be left out; the AI advisor then asks for it instead of guessing.

```toml
[pv_system]
latitude = 48.72          # rounded to 2 decimals (about 1 km) when saved from the page
longitude = 19.15
optimizers = "no"         # unknown | yes | no | partial
shading = "light"         # unknown | none | light | strong
inverter_kw = 10.0
battery_kwh = 10.0
loss_percent = 14.0       # cables, inverter, dirt and mismatch together
pvgis_enabled = false     # true: ask PVGIS for the expected production

[[pv_system.arrays]]      # one block for panels with the same tilt and direction
name = "South roof"
peak_kwp = 5.0
tilt = 35.0
azimuth = 0.0             # 0 south, -90 east, 90 west
mounting = "free"         # free = air behind the panels, building = built into the roof
mppt = 1                  # inverter input; 0 = not known
```

- `GET /api/v1/pv/system` returns the description, the expected production, the comparison with the measurements and findings. It never contains the position, because agents that read it may run in a cloud.
- **PVGIS** is a free service of the European Commission's Joint Research Centre. With `pvgis_enabled = true` the hub sends it the rounded position and the panel data over HTTPS, and nothing else. The answer is kept in `pvgis-cache.json` next to `config.toml` and refreshed after 30 days, when the description changes or with `POST /api/v1/pv/pvgis/refresh`. During an outage the last answer stays in use and the hub tries again every 6 hours.
- The comparison covers the last 31 days and counts only days with a measurement in every hour from 7 to 19. A percentage appears after 14 such days. PVGIS gives a long-term average, so a cloudy or snowy month is well below 100 % without any fault.

## `[energy]` — electricity prices, tariff and cost model

Used by `/api/v1/ai/analysis`, `/api/v1/ai/dataset`, `/api/v1/export/xlsx`, the AI advisor context and the Settings → Energy prices panel (`PUT /api/v1/config/energy`).

```toml
[energy]
currency = "EUR"
import_price_per_kwh = 0.20
export_price_per_kwh = 0.08
low_tariff_enabled = true
low_tariff_import_price_per_kwh = 0.12
low_tariff_export_price_per_kwh = 0.05
low_tariff_start = "22:00"
low_tariff_end = "06:00"
grid_fee_per_day = 0.0
timezone_offset_minutes = 60
co2_kg_per_kwh = 0.15
```

- `low_tariff_start`/`low_tariff_end` are local times (applied with `timezone_offset_minutes` from UTC); windows may cross midnight.
- Prices are per kWh; `net_cost = import_cost - export_revenue + grid_fee_per_day * days`.
- `savings_vs_grid` compares actual grid cost with buying all consumed load at the average import price; `self_consumption_rate` and `self_sufficiency_rate` are percentages.
- Energy values are integrated from `pv_power`, `load_power`, `grid_power`, `battery_power` history (positive grid = import, negative = export; positive battery = charge); gaps > 6 h are skipped.
