# Deye settings & Time-of-Use schedule

Everything the hub can read/change on the Deye three-phase LV hybrid
(`SUN-*K-SG05LP3-EU` family) over Modbus TCP/RTU, with meaning, ranges and
sources. Verified against live registers at `192.168.1.50:502` (slave 1) on
2026-12-21.

## How to see and change

```bash
# all settings + TOU schedule as JSON
curl http://127.0.0.1:8787/api/v1/devices/deye-main/settings

# change one setting (safety gate: control_enabled, allowlist, confirm=true, audit)
curl -X POST http://127.0.0.1:8787/api/v1/devices/deye-main/command \
  -H 'Content-Type: application/json' \
  -d '{"command":"work_mode","params":{"value":"zero_export_to_ct"},"confirm":true}'
```

- Dashboard: **Settings & schedule** section (pick device; settings grouped,
  TOU table). Cindy plugin panel shows the key settings + TOU slots.
- MCP tools: `get_device_settings`, `set_device_setting` (and existing
  `set_device_property` / `get_device_statistics`).
- Cindy plugin tools: `get_device_settings`, `set_device_setting`.
- Every change is validated (type, range, enum, HH:MM format), written with
  Modbus function 16 (read-modify-write for bitfields), read back and audited.
  A mismatch reports `unknown`, never retried.

## Value formats

| Kind | Examples |
|------|----------|
| Number | `210`, `"210"` (scaled internally, e.g. 54.0 V → raw 5400) |
| Bool | `true` / `false`, `"on"` / `"off"`, `1` / `0` |
| Enum | meaning string (`"zero_export_to_ct"`) or raw integer (`2`) |
| Time | `"15:00"` (24h) or `1500` / `"1500"` (HHMM) |

## Core settings

| Key | Address | Kind / range | Live 2026-12-21 | Meaning |
|-----|---------|--------------|-----------------|---------|
| `work_mode` | 0x008E | enum: `export_first`(0), `zero_export_to_load`(1), `zero_export_to_ct`(2) | `zero_export_to_ct` | Surplus PV: sell/export, zero export to loads, or zero export with CT |
| `energy_pattern` | 0x008D | enum: `battery_first`(0), `load_first`(1) | `load_first` | Dispatch priority battery vs load |
| `solar_sell` | 0x0091 | bool | false | Allow exporting surplus PV |
| `export_limit_power` | 0x008F | 0..30000 W | 50 W | Max export/sell power (firmware scale may be 1 or 0.1; verify) |
| `max_solar_power` | 0x0154 | 0..32000 W | 11000 W | Max PV power limiter |
| `asymmetric_phase_feeding` | 0x00ED | bool | true | Export asymmetry between phases |
| `grid_charge_enabled` | 0x0082 | bool | true | Grid charging permitted |
| `grid_charge_current` | 0x0080 | 0..185 A | 14 A | Max grid charge current |
| `grid_charge_start_soc` | 0x007F | 0..100 % | 40 % | SOC threshold to start grid charging |
| `battery_max_charge_current` | 0x006C | 0..350 A | 210 A | Battery charge current limit |
| `battery_max_discharge_current` | 0x006D | 0..350 A | 210 A | Battery discharge current limit |
| `battery_equalization_voltage` | 0x0063 | 41..60 V (0.01 V) | 56.40 V | Equalization voltage (lead-acid) |
| `battery_absorption_voltage` | 0x0064 | 41..60 V | 56.40 V | Absorption voltage |
| `battery_float_voltage` | 0x0065 | 41..60 V | 54.00 V | Float voltage |
| `battery_shutdown_soc` | 0x0073 | 0..100 % | 15 % | Shutdown SOC |
| `battery_restart_soc` | 0x0074 | 0..100 % | 75 % | Restart SOC |
| `battery_low_soc` | 0x0075 | 0..100 % | 50 % | Low SOC warning |
| `battery_shutdown_voltage` | 0x0076 | 41..60 V | 49.00 V | Shutdown voltage |
| `battery_restart_voltage` | 0x0077 | 41..60 V | 52.00 V | Restart voltage |
| `battery_low_voltage` | 0x0078 | 41..60 V | 50.00 V | Low voltage warning |

## Time of Use (0x0092–0x00B1)

- `tou_enabled` (0x0092 bit 0) — master switch.
- `tou_days_mask` (0x0092 bits 1..7) — weekday mask 0..127, bit 0 Monday …
  bit 6 Sunday; writing preserves the enable bit.
- Six slots (`N` = 1..6):

| Setting key | Address | Kind / range | Live slot values |
|-------------|---------|--------------|------------------|
| `tou_progN_time` | 0x0093+N (0x94..0x99) | HH:MM | 15:00, 07:00, 09:00, 13:00, 17:00, 21:00 |
| `tou_progN_power` | 0x0099+N (0x9A..0x9F) | 0..32000 W | 10000 W |
| `tou_progN_voltage` | 0x009F+N (0xA0..0xA5) | 41..60 V (0.01) | 49.00 V |
| `tou_progN_soc` | 0x00A5+N (0xA6..0xAB) | 0..100 % | 100 % |
| `tou_progN_charge` | 0x00AB+N (0xAC..0xB1) bits 0–1 | `disabled`(0), `grid`(1), `generator`(2), `both`(3) | grid |
| `tou_progN_mode` | same reg bits 2–4 | `none`(0), `general`(1), `backup`(2), `charge`(3) | none |
| `tou_progN_sell` | same reg bit 5 | bool | false |

Response `schedule.tou` contains `enabled`, `days_mask`, `days` and six
programs with `time`, `power_w`, `voltage_v`, `soc_percent`, `charge`, `mode`,
`sell`. Bitfield writes read-modify-write the register so unrelated flags
(mode/sell/charge) are preserved.

## Verified live setting change

`battery_max_charge_current` was changed `210 → 209 A` through the audited
API, confirmed by read-back, then restored `209 → 210 A` (both `executed`, raw
register 0x006C read back correctly; inverter behaviour unchanged). Function 6
is rejected by the logger; function 16 is used.

## Sources

- `kellerza/sunsynk` — `src/sunsynk/definitions/three_phase_common.py` and
  `three_phase_lv.py` (settings, TOU bitfields, battery limits).
- `davidrapan/ha-solarman` — `inverter_definitions/deye_p3.yaml` (Work Mode,
  Time of Use, battery/program registers, multi-firmware variants).
- Live Modbus registers read from the inverter on 2026-12-21.

Caveats: these are community maps. Some firmware versions change scales/steps
(e.g. export limit, max PV power, TOU voltage steps). Read the setting first
with `get_device_settings`, change one thing at a time, verify the read-back
and the inverter/app screen. Never touch grid-protection/anti-islanding/firmware
settings (the hub denies raw/unsupported writes).
