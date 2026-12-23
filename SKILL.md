---
name: solar-energy-hub
description: Read and safely control a home energy system through the local Deye & Tuya Solar Hub - Deye hybrid inverter (PV, grid, load, battery SOC/power, settings, TOU) and Tuya smart devices, plus optional Shelly/MQTT/HTTP sources - device list, history, source health, AI advisor and validated commands when control is enabled. Use whenever the user asks about their solar production, inverter, battery state or an energy device.
---

# Deye & Tuya Solar Hub

The **Deye & Tuya Solar Hub** plugin (`energy`) talks to a local `solarhub` service, which reads a
Deye hybrid inverter, Tuya smart devices, Shelly and sensors over Modbus, cloud, HTTP or MQTT.
The connector layer is extensible to additional device families later.

## When to use

- "How much are we producing?", "what is the battery SOC?", "is the inverter online?".
- The user wants a device switched or a property changed.
- Something looks wrong - a source offline, no data.

## Tools

**Reading**

| Tool | Use it for |
|---|---|
| `energy_status` | Current energy state: PV, grid, load, battery SOC/power and which metrics are live. Start here. |
| `list_devices` | Devices the hub knows about, with capabilities. |
| `get_device` | One device's details and latest telemetry. |
| `get_energy_history` | Stored history for one canonical metric (`pv_power`, `battery_soc`, …). |
| `get_source_health` | Every connector in the hub and whether it is online. Use when data is missing. |
| `get_device_statistics` | Hourly statistics for a Tuya data point (max 24 h), or which points have them. |
| `get_device_settings` | Deye settings/TOU or Tuya DP values, ranges and writability. |
| `get_energy_report` | Aggregated history report (downsampled series, min/max/avg/latest stats, totals). |
| `get_recent_logs` | Recent hub logs, warnings/errors, events and command audit for troubleshooting. |
| `get_ai_skills` | Advisor/agent skill, rules and automation templates. |
| `scan_network` | Scan the local network for energy/IoT devices on common ports. |

**Acting**

| Tool | Use it for |
|---|---|
| `set_device_property` | Send a command through the hub. The hub enforces its allowlist, confirmation and rate limit. |
| `ask_energy_ai` | Ask the hub's own configured advisor about the current energy state. |
| `chat_energy_agent` | Chat/agent mode with the hub advisor; Agent actions require `confirm=true` and go through the safety gate. |

## Workflow

1. `energy_status` for the live picture.
2. `get_source_health` when a number is missing or stale.
3. For a change: `list_devices` → `get_device` → `set_device_property`.

## Cautions

- The hub may refuse a command (allowlist, rate limit, confirmation). Report the
  refusal; do not retry in a loop.
- Energy systems are physical infrastructure - change one property at a time and
  say what you changed.
- `scan_network` scans the LAN; keep it to when the user asks.
