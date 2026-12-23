---
name: solar-energy-hub
description: Read and safely control a local energy system (Deye hybrid inverter, Tuya smart devices, plus Shelly/MQTT/HTTP sensors) through the Deye & Tuya Solar Hub. Use for energy status, device discovery, telemetry history, settings/TOU, source diagnostics, LAN scanning, AI advisor questions and explicitly confirmed control commands. Extensible to more data sources via hub connectors.
---

# Deye & Tuya Solar Hub

**Deye & Tuya Solar Hub** is a local service (REST + WebSocket + MCP +
OpenAI-compatible `/v1`) that talks to Deye hybrid inverters and Tuya smart
devices (with optional Shelly/MQTT/HTTP sources, and an extensible connector
layer for future data sources) and normalizes readings into canonical metrics
(`pv_power`, `grid_power`, `battery_soc`, `load_power`, …). The hub does the
deterministic work and the safety checks; the agent supplies judgement and
explains results.

## When to use

- The user asks about solar production, battery state, grid import/export,
  self-consumption or home load.
- The user wants to know which devices are online or why a reading is missing.
- The user wants history for a metric or a quick diagnosis of a stale source.
- The user asks to find devices on the LAN (inverter, logger, Tuya, Shelly).
- The user explicitly asks to switch or configure a device.

## Tools

Read-only:

- `energy_status` – merged live state + stale metrics.
- `list_devices` – devices, capabilities, online state.
- `get_device` – one device with its latest telemetry.
- `get_live_energy` – telemetry for one device or the merged overview.
- `get_energy_history` – stored points for one metric.
- `get_source_health` – per-connector health.
- `get_device_statistics` – Tuya hourly statistics (max 24 h) or list of statistic-enabled DP codes.
- `get_device_settings` – Deye settings + Time-of-Use schedule; Tuya DP codes, values, ranges and writability.
- `list_rules` / `save_rule` / `delete_rule` – persistent optimisation / automation policies.
- `ask_energy_ai` – ask the hub's configured AI advisor (local LLM/API); advisory text only.
- `chat_energy_agent` – chat/agent mode conversation with the hub advisor; Agent mode can plan/execute actions only with `confirm=true` through the safety gate, and receives recent logs/events/audit as context.
- `get_energy_report` – downsampled history series + min/max/avg/latest stats and energy totals.
- `get_recent_logs` – recent hub logs, warnings/errors, events and command audit for diagnostics.
- `get_ai_skills` – advisor/agent built-in skill, rules and automation templates.
- `scan_network` – TCP sweep + Tuya UDP discovery on the user's LAN.

Control (only when the hub exposes it):

- `set_device_property` – command a device. Still subject to the hub's
  allowlist, confirmation and rate limit; may return a dry run.
- `set_device_setting` – change one Deye setting by key (work mode, battery
  limit, grid charge, TOU slot, …) or Tuya DP code; read the current value
  with `get_device_settings` first and confirm the read-back.

## Rules

1. **Never invent readings.** If the tool has no value, say it is unavailable.
2. **Respect freshness.** Mention stale data before drawing conclusions.
3. **Don't act in the real-time loop.** Deterministic rules in the hub handle
   automation; you propose, explain and diagnose.
4. **Never expose credentials** (API keys, local keys, tokens, passwords).
5. **Control needs consent.** Explain what will change, get the user's explicit
   yes, then call the tool with `confirm=true`. Report the actual outcome,
   including dry runs and uncertain results.
6. **Never touch grid protection, anti-islanding, firmware or raw registers.**
7. **Sign conventions:** `grid_power` positive = importing, negative =
   exporting. `battery_power` positive = discharging.

## Getting the hub

The hub runs on a PC, Raspberry Pi or mini PC:

```bash
solarhub init      # write a config template
solarhub check     # validate config and connectors
solarhub serve     # http://127.0.0.1:8787
```

MCP clients start the agent side with `solarhub mcp --hub <url>` (stdio) or use
the hub's HTTP MCP endpoint at `http://127.0.0.1:8787/mcp`.
If the hub is not reachable, say so and give the exact command to start it;
do not guess device values.
