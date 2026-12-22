# Deye integration — local first, cloud fallback

Everything Deye-specific: how to open the local interface on the inverter's
Wi-Fi logger, how to verify it, how the register map works, and what the Deye
Cloud (OpenAPI vs MCP) can and cannot do.

## 1. Finding the inverter on the LAN

The Deye hybrid inverters in this project expose a Wi-Fi data logger with a
small web UI. A scan of the home network on 2026-12-21 found it at:

```
http://192.168.1.50        (LAN, Wi-Fi stick web UI: "Device Configuration")
port 80   open
port 502  open (Modbus TCP — enabled in Network Settings on 2026-12-21)
port 8899 closed (Solarman V5 not enabled)
```

Find it on your own network with `solarhub scan --subnet <your>/24` or the
router's DHCP list (hostname often looks like `WiFi_Logger` / `Solarman`).

## 2. Enable local Modbus in the logger web UI

The logger's **Network Settings** page has two link columns (Link1 / Link2).
On the unit in this project the working setup (2026-12-21) was:

1. Connect the computer/phone to the same Wi-Fi as the inverter (or a network
   that routes to it; the PC here reaches it from `192.168.42.0/24` through the
   router too).
2. Open `http://192.168.1.50` and log in with the logger admin password
   (set on first start).
3. Open **Network Settings**. Left column (Link1) keeps the cloud link
   (`Deye MQTTS`, `logger-eu.deyecloud.com`). In the right column choose:
   - **Enable** (radio)
   - **Protocol**: `Modbus Tcp`
   - **Port**: `502`
4. Click **Confirm**. A "Request success" dialog appears and the logger
   **restarts automatically** — log in again afterwards.
5. Verify from the same network:

   ```bash
   solarhub scan --subnet 192.168.1.0/24 --ports 502,8899,80
   # or PowerShell:
   Test-NetConnection 192.168.1.50 -Port 502
   ```

If a firmware offers only **Solarman** on `8899`, use `deye_solarman` with the
logger serial from the status page. If the web UI offers no TCP option at all,
the remaining local path is the inverter's **RS485 port** (Modbus RTU, 8N1,
9600 baud, slave id 1) with a USB-RS485 adapter.

Then add the device with `solarhub setup` (menu 1 → Modbus TCP):

```toml
[[devices]]
id = "deye-main"
name = "Deye inverter"
kind = "deye_modbus"
host = "192.168.1.50"
port = 502
slave_id = 1
model = "SG05LP3"
```

If you only have Solarman V5 (`8899`):

```toml
[[devices]]
id = "deye-main"
name = "Deye inverter"
kind = "deye_solarman"
host = "192.168.1.50"
port = 8899
slave_id = 1
logger_serial = 0        # 0 = do not check the logger serial
model = "SG05LP3"
```

RS485 adapter:

```toml
[[devices]]
id = "deye-main"
name = "Deye inverter"
kind = "deye_serial"
port = "/dev/ttyUSB0"    # Windows: COM3
baudrate = 9600
slave_id = 1
model = "SG05LP3"
```

On the Pi, add the service user to the serial group: `sudo usermod -aG dialout solarhub`.

## 3. Verify the readings (verified live on 2026-12-21)

```bash
solarhub check
solarhub serve            # then open http://127.0.0.1:8787/
```

`deye-main` was read live from `192.168.1.50:502` (slave 1) with the hub and
returned physically consistent values:

| Metric | Live value | Register | Scale |
|--------|-----------|----------|-------|
| `pv1_power` / `pv2_power` | 75 W / 0 W | 0x02A0 / 0x02A1 | 1 W (signed) |
| `pv_power` | 75 W (sum) | derived | — |
| `pv1_voltage` / `pv1_current` | 375.2 V / 0.2 A | 0x02A4 / 0x02A5 | 0.1 |
| `pv2_voltage` | 7.6 V | 0x02A6 | 0.1 |
| `battery_soc` | 95 % | 0x024C | 1 % |
| `battery_voltage` | 53.62 V | 0x024B | 0.01 V |
| `battery_current` | -4.37 A | 0x024F | 0.01 A (negative = charge) |
| `battery_power` | -234 W | 0x024E | 1 W (negative = charge) |
| `battery_temperature` | 8.0 °C | 0x024A | 0.1 °C − 100 |
| `grid_voltage` | 232.0 V (L1) | 0x0256 | 0.1 V |
| `grid_frequency` | 50.0 Hz | 0x0261 | 0.01 Hz |
| `grid_power` | 476 W (import) | 0x0271 | 1 W (signed) |
| `load_power` | 227 W | 0x028D | 1 W (signed) |
| `energy_production_today` | 0.2 kWh | 0x0211 | 0.1 kWh |
| `energy_production_total` | 31.3 kWh | 0x0216–0x0217 | 0.1 kWh, low word first |
| `energy_consumption_today` / total | 0.7 / 586.1 kWh | 0x020E / 0x020F–0x0210 | 0.1 kWh |
| `energy_grid_import_today` / export | 1.4 / 0.0 kWh | 0x0208 / 0x0209 | 0.1 kWh |
| `inverter_temperature` | 25.8 °C | 0x021D | 0.1 °C − 100 |
| `inverter_work_mode` / `inverter_energy_pattern` / `solar_sell` | 2 / 1 / 0 | 0x008E / 0x008D / 0x0091 | enum / enum / bool |
| `grid_l1/l2/l3_power` | 271 / 271 / 266 W | 0x026E–0x0270 | 1 W signed |
| `grid_l2_voltage`, `grid_l3_voltage` | 231.6 V … | 0x0257 / 0x0258 | 0.1 V |
| `load_l1/l2/l3_power` | 46 / 15 / 58 W | 0x028A–0x028C | 1 W signed |
| `battery_max_charge_current`, `battery_max_discharge_current` (read) | 210 A each | 0x006C / 0x006D | 1 A |
| writable: max charge/discharge current | 210 A each | 0x006C / 0x006D | 0..350 A |
| writable: `work_mode` | 2 | 0x008E | 0..2 |

Sign conventions kept by the map: `grid_power` positive = importing;
`battery_power` positive = discharging, negative = charging. Rough balance
`pv_power + grid_power + battery_power ≈ load_power` holds within inverter
losses (at low load the losses can be tens of watts).

**Register map provenance.** The original map in this project was wrong for
this inverter (it decoded grid frequency as 0.6 Hz, battery voltage as 10 V,
etc.). The map was replaced with the three-phase LV addresses from the public
`kellerza/sunsynk` three-phase LV definitions and `davidrapan/ha-solarman`
`deye_p3.yaml` (community maps, not vendor docs) and checked against the live
registers above. Before enabling writes, still compare with the inverter
display/app on your own unit; `battery_max_charge_current`,
`battery_max_discharge_current` and `work_mode` are verified addresses but
changing them remains gated by the safety layer (read-back, allowlist, audit).

## 4. Deye Cloud (OpenAPI) — and why not Deye's MCP server

Deye offers two cloud entry points at `developer.deyecloud.com`:

| Option | What it is | Verdict for this project |
|--------|------------|--------------------------|
| **Deye Base OpenAPI** | REST API with app id/secret + account login, stations, devices, measure points, orders | **Used.** Our `deye_cloud` connector implements it. Raw data flows into the hub (history, rules, API, MCP). |
| **Deye Base MCP Server** | MCP endpoint that wraps the same DeyeCloud API for agents | **Not used as a dependency.** The hub already exposes MCP to agents. Calling Deye MCP directly from an agent would bypass the hub's allowlist, dry-run, confirmation, rate limit and audit. If you want to change inverter settings from an agent, do it through the hub's cloud orders below. |

Both use the same delayed cloud data (typically minutes, not seconds), so the
cloud is a monitoring/fallback source, never a real-time control loop. For
real-time reads use the local Modbus/Solarman path.

### Official DeyeCloud rules the connector follows

These come from Deye's own `deye-openapi-quickstart` and
`deye-monitoring-best-practices` skills (v261118d):

- Data centres: EU/Africa/APAC → `https://eu1-developer.deyecloud.com`,
  Americas → `https://us1-developer.deyecloud.com`, India →
  `https://india-developer.deyecloud.com`. Region config accepts `eu`, `us`
  (also `am`) and `india`.
- `POST /v1.0/account/token?appId=...` with `appSecret` in the body and the
  password as lowercase SHA-256. Tokens last 60 days; the hub refreshes its
  cached token hourly.
- Business-member accounts: personal token → `POST /v1.0/account/info` for
  `companyId` → token again with `companyId`. Set `company_id` in the config
  to skip the lookup.
- Quota: roughly **100,000 calls/month** and **60 QPM** (limits can change).
  Recommended polling is **1–2 minutes**; the connector caches cloud reads for
  60 s and the station/device list for 1 hour, so a 15 s hub poll does not
  multiply Deye calls. HTTP 429/5xx reads retry with backoff (1 s, 2 s).
- Commands: one per device at a time. A second order while one runs returns
  `2104004 command concurrent running`; the connector rejects it immediately
  and reports it. `2101027` means no write permission on that device. TOU
  writes need exactly 6 intervals and `HH:mm` times in 5-minute steps (reads
  return `HHmm`).

Cloud credentials (`.env`, generated by `solarhub setup` menu 1):

```env
DEYE_APP_ID=
DEYE_APP_SECRET=
DEYE_EMAIL=
DEYE_PASSWORD=
```

**Verified live (2026-12-21):** with application credentials in `.env`, the hub
authenticated against the EU data center, listed the station (`/station/listWithDevice`,
devices are in `deviceListItems`, not `deviceList`; the connector keeps the
INVERTER entries) and read 97 measure points from `/device/latest` (batched up
to 10 SNs). 37 values map to 33 canonical metrics. `/device/measurePoints` only
returns the list of point names and is not used for values.

### Cloud fallback for a local inverter (`deye_hybrid`)

```toml
[[devices]]
id = "deye-main"
name = "Deye inverter"
kind = "deye_hybrid"

[devices.local]
kind = "deye_modbus"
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
device_sn = ""            # blank = first device on the account
```

Behaviour:

- Reads: local transport is tried first; cloud is used only if local fails or
  returns nothing.
- Overview priority: a fresh local value always beats a cloud value for the
  same metric, even if the cloud reading is newer. Stale values lose to fresh.
- Writes: only the local transport is used; the hub never replays a failed
  local write through the cloud (that would be an ambiguous write on another
  transport).

### Deye's official MCP server and skills bundle

Deye publishes an MCP server at `https://developer.deyecloud.com/openmcp/mcp`
(server `deye-open-mcp`, v1.4.2 at the time of writing) and a skills bundle
(`deye-open-mcp-skills-v261118d.zip`) with quickstart, monitoring best
practices, product/support knowledge and station scenario playbooks. On this
machine the bundle is installed in `C:\Users\<you>\.codex\skills\` and
the server is configured in `C:\Users\<you>\.codex\config.toml`:

```toml
[mcp_servers.deye_open]
url = "https://developer.deyecloud.com/openmcp/mcp"
```

The MCP tools require their own session and, for station data, credentials
passed to `get_access_token(app_id, app_secret, email, password, data_center)`
where `data_center` is the short key `eu` / `am` / `india`. They are useful for
ad-hoc agent queries (station snapshot, diagnose "not generating", alert
lists, product/support knowledge), but they are **not** wired into the hub:
the hub reads the same OpenAPI directly and is the only component allowed to
write. Keep the MCP server's own control tools out of automated loops; send
changes through the hub's cloud orders below so they are allowlisted,
confirmed, rate-limited and audited.

## 5. Cloud control (orders) through the hub

Cloud writes are **separate** from local writes: they require
`safety.allow_cloud_control = true` in addition to `control_enabled`,
`dry_run=false`, an allowlist entry `device:command` and `"confirm": true`.
They are asynchronous: the hub sends one order, polls the order status for
about 30 seconds, and records `executed` / `failed` / `unknown`. An
unconfirmed order is **never retried**.

Only these order paths can ever be sent:

| Command name(s) | Deye order path | Default field for `value` |
|-----------------|-----------------|---------------------------|
| `work_mode`, `set_inverter_work_mode` | `/order/sys/workMode/update` | `workMode` |
| `energy_pattern`, `set_inverter_energy_pattern` | `/order/sys/energyPattern/update` | `energyPattern` |
| `solar_sell`, `set_inverter_solar_sell` | `/order/sys/solarSell/control` | `solarSell` |
| `max_power`, `set_inverter_max_power` | `/order/sys/power/update` | `power` |
| `battery_parameter`, `set_battery_charge_current`, `set_battery_discharge_current` | `/order/battery/parameter/update` | (named fields) |
| `tou`, `set_inverter_tou` | `/order/sys/tou/update` | (named fields) |
| `tou_switch`, `set_inverter_tou_switch` | `/order/sys/tou/switch` | `touSwitch` |
| `peak_shaving`, `set_inverter_peak_shaving` | `/order/gridPeakShaving/control` | (named fields) |
| `smart_load`, `set_inverter_smart_load` | `/order/smartload/update` | (named fields) |

Request body example (API/MCP):

```json
{
  "command": "work_mode",
  "params": { "value": 1 },
  "confirm": true,
  "requested_by": "cindy"
}
```

The field names beyond the default are Deye API fields (camelCase). Verify the
exact payload shape in the DeyeCloud OpenAPI docs before enabling a command:
the hub checks the path and that values are scalars, but it cannot validate
Deye's own field semantics. Grid-protection, anti-islanding, firmware and raw
register commands are permanently denied regardless of settings.

## 6. Local register writes (allowlist only)

Writable registers in the map (three-phase LV): `battery_max_charge_current`
(0x006C, 0..350 A), `battery_max_discharge_current` (0x006D, 0..350 A),
`work_mode` (0x008E, 0..2). The logger rejects function 6 (`write_single`,
`illegal function`); the hub writes with **function 16 (`write_multiple`, one
register)** and falls back to function 6 only if the firmware needs it. A real
same-value write (210 A) was verified on 2026-12-21 and returned `executed`
with a matching read-back. The hub writes, reads back the register and reports
`executed` only if the read-back matches; a mismatch is reported as `unknown`
(never retried). Register the command in `safety.allowlist`, e.g.
`["deye-main:battery_max_charge_current"]`.
