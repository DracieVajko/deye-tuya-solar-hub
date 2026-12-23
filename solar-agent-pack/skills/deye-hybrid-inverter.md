---
name: deye-hybrid-inverter
description: Understand and optimize Deye hybrid inverter telemetry, work modes, battery limits, grid charge and Time-of-Use schedules.
---

# Deye Hybrid Inverter (Solar Hub)

## Live metrics
- PV: `pv_power` (sum), `pv1_power`, `pv2_power`, `pv_voltage`, `pv_current`.
- Grid: `grid_power` (positive = import, negative = export), `grid_l1_power`..`l3`, `grid_voltage`, `grid_frequency`.
- Load/UPS: `load_power`, `load_l1_power`..`l3`, `ups_power`.
- Battery: `battery_soc` (%), `battery_power` (positive = charging, negative = discharging), `battery_voltage`, `battery_current`, `battery_temperature`, `battery_capacity`.
- Energy counters (kWh): `energy_production_today/total`, `energy_consumption_today/total`, `energy_grid_import_today`, `energy_grid_export_today`, `energy_battery_charge_today`, `energy_battery_discharge_today`.
- Status/settings mirrored in telemetry: `inverter_work_mode`, `inverter_energy_pattern`, `inverter_status`, `inverter_firmware`, `solar_sell`, `battery_max_charge_current`, `battery_max_discharge_current`.

## Settings and TOU (read-back verified)
- Writable inverter settings include `work_mode` (e.g. zero export / load first / selling), `energy_pattern`, `solar_sell`, `grid_charge_enabled`, `grid_charge_current`, `battery_max_charge_current`, `battery_max_discharge_current`, `tou_enabled` and TOU slots `tou_prog1_time`, `tou_prog1_power`, `tou_prog1_voltage`, `tou_prog1_soc`, `tou_prog1_charge`, `tou_prog1_mode`, `tou_prog1_sell` (up to 6 slots).
- Settings snapshot is cached when read via `/api/v1/devices/{id}/settings`; AI dataset and Excel include the cached snapshot.
- Writes are always local Modbus FC16 with read-back; cloud writes are not used for Deye settings. Never attempt grid protection, anti-islanding, firmware update, raw Modbus/register write or custom control — permanently denied.

## System archetypes
- **On-grid hybrid:** prioritise self-consumption (zero export or load first), charge battery from PV, export only surplus; grid charge only in low tariff if TOU/cheap rate configured.
- **Off-grid / backup:** keep battery reserve (typically 20–40% minimum), prioritise UPS loads, charge from PV first; avoid heavy loads when SOC is low or PV forecast is poor.
- **Hybrid with TOU:** align charge slots with cheap tariff (e.g. 22:00–06:00), discharge/self-use slots with expensive evening hours, keep SOC limits safe (min ≥ 10–15%, max ≤ 95–100% per battery spec).

## Optimization workflow
1. Read live metrics and compare `pv_power` vs `load_power` + `grid_power` to detect surplus/deficit.
2. Read settings/TOU snapshot; check work mode, energy pattern, battery current limits and grid charge settings.
3. Use `/api/v1/ai/analysis` or `get_ai_analysis` for period totals, daily patterns, costs and recommendations.
4. Propose settings or TOU changes with explicit expected effect; never change protection or firmware registers.
5. Validate with read-back and monitor battery SOC/temperature after changes.
