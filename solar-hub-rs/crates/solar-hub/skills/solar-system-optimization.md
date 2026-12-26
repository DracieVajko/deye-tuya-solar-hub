---
name: solar-system-optimization
description: Optimize on-grid, off-grid and hybrid solar systems using PV surplus, battery SOC, tariffs, device usage and automated schedules.
---

# Solar System Optimization

## Goals
1. Maximize self-consumption of PV and minimize grid import cost.
2. Keep battery reserve healthy (avoid deep discharge; respect temperature and charge current limits).
3. Shift flexible loads (EV, boiler, heat pump, pool pump, appliances) to PV surplus or low-tariff windows.
4. Only export surplus after battery and flexible loads are served (unless export price is high).
5. Preserve safety margins: never change grid protection, anti-islanding or firmware.

## Signals to inspect
- PV vs load balance over 24 h, 7 d and 30 d: `pv_power`, `load_power`, `grid_power`, `battery_power`, `battery_soc`.
- Daily energy counters and cost/savings: `/api/v1/energy/report`, `/api/v1/ai/analysis`.
- Prices: import, export, low-tariff window, grid fee, timezone offset (Settings → Energy prices).
- Device roles and usage: boiler, ev_charger, smart_plug, pool_pump, heat_pump, water_heater.
- Inverter mode/TOU and cached settings snapshot.
- Described PV system, PVGIS expected production and sourced topics: `/api/v1/pv/system`, `/api/v1/ai/knowledge` (MCP `get_pv_system`, `get_solar_knowledge`).
- Weather is not known. PVGIS is a long-term average, not a forecast; use actual history and note uncertainty.

## Scheduling heuristics
- On-grid hybrid: use PV surplus first for boiler/EV; keep battery SOC > 20–30%; use low tariff for grid charging only when needed; export surplus when feed-in price is worthwhile.
- Off-grid: treat battery SOC as primary constraint; avoid EV/high-load when SOC < 30–40% or PV is low; prefer daytime heavy loads; keep reserve for evening.
- EV: amps ≈ surplus W / 230, clamped to 6–32 A and device limits; stop below 25% SOC; use cheap tariff at night if no surplus.
- Boiler/water heater: heat in the best solar window (typically 10:00–16:00) and switch off when grid import is high and SOC low.
- Smart plugs: off when PV < 50 W and SOC < 40%; allow scheduled exceptions.
- Rule templates: `pv-surplus-boiler`, `boiler-off-no-surplus`, `ev-solar-16a`, `ev-stop-low-soc`, `smart-plugs-night-off`, `notify-surplus`.
- Rules use canonical metrics and conditions like `grid_power < -1500 AND battery_soc > 85`. Always test with dry run first when unsure.

## Safety
- Explain before/after, state expected savings/risk, and require explicit confirmation for writes.
- Prefer small incremental changes (e.g. EV current 16 A → 10 A, not suddenly 6 A or off) and monitor for 10–15 minutes.
- For grid/off-grid switching or TOU edits, state the impact on backup reserve and peak tariff.
