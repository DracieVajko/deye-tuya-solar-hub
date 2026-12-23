---
name: energy-data-analysis
description: Use Solar Hub's datasets, reports and Excel exports to analyze behavior, costs and device usage and to build evidence-based schedules.
---

# Energy Data Analysis

## Data sources
- `GET /api/v1/energy/report?hours=24&metrics=...`: downsampled series + stats (min/max/avg/latest) per metric.
- `GET /api/v1/ai/analysis?hours=72`: totals, daily rows, hourly average profile, device usage, prices, recommendations and rule suggestions.
- `GET /api/v1/ai/dataset?hours=168`: full structured dataset for LLM/RAG — overview, devices with telemetry/controls/settings snapshots, usage, rules, prices and analysis text.
- `GET /api/v1/export/xlsx?hours=168`: Excel workbook with sheets Summary, Daily energy, Hourly profile, Device usage, Devices, Latest telemetry, History, Settings snapshot, AI recommendations, AI summary.
- `GET /api/v1/ai/skills`: built-in skill guide + agent rules + templates.
- `GET /api/v1/ai/chat` (`mode`: `chat` advisory, `agent` plans/executes with confirmation) and plugin tools `chat_energy_agent`, `get_energy_report`, `get_ai_analysis`, `get_recent_logs`.

## Analysis checklist
1. Confirm period, timezone offset and price assumptions (import/export/low tariff/currency).
2. Check data quality: online devices, stale metrics, missing values, counter rollovers; ignore gaps > 6 h in integration.
3. Compute: PV, load, grid import/export, battery charge/discharge in kWh; import cost, export revenue, net cost, savings, self-consumption %, self-sufficiency %.
4. Compare daily rows and hourly profile; identify peak PV hours, peak load hours and surplus/deficit windows.
5. Break down device usage: latest power, energy counters, integrated period kWh and estimated cost.
6. Review cached inverter/Tuya settings and rules; propose changes with evidence and a test plan.
7. Export Excel for the user or save rule proposals; require confirmation before writes.

## Building schedules from data
- Choose target device(s) by role and availability; pick the best window (PV surplus for solar, low tariff for grid).
- Choose setpoints from device controls (min/max/choices) and surplus (EV amps = surplus W / 230, clamp).
- Express rules with canonical metrics; add `for_seconds` and `cooldown_seconds` to avoid flapping; dry-run first.
- After applying, re-check report/analysis over the next days and tune thresholds.
