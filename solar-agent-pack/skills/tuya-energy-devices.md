---
name: tuya-energy-devices
description: Read and safely control Tuya / Smart Life devices through Solar Hub — power, energy counters, DPs, EV chargers, boilers and smart plugs.
---

# Tuya Energy Devices (Solar Hub)

## What to collect
- Power and electrical: `cur_power`/`power` (W), `cur_voltage` (V), `cur_current` (A), `cur_freq` (Hz), `cur_phase_a`/`b`/`c`.
- Energy counters: `add_ele`, `meter_ele`, `total_ele` map to `energy_consumption_total` (kWh, some devices report Wh — verify unit and scale in the DP spec).
- State and schedule: `switch` / `switch_1`, `work_state`, `charge_current` / `Set16A` / `Set32A` / `Set40A` / `Set50A` / `set80a` (EV charger current limits), `mode`, `temp_set`, `temp_current`.
- Device metadata: `role` (boiler, ev_charger, smart_plug, water_heater, heat_pump, ...), `room`, `icon`, `controls` (writable DPs with min/max/choices) and cached `settings.dps`.

## Safety and limits
- All writes go through the hub safety gate: allowlist (`tuya-cloud:*` or `device:command`), `confirm=true`, rate limit and audit. `allow_cloud_control` must be enabled for Tuya writes.
- Tuya cloud error `1199` means rate limit/quota; back off (30–300 s or longer) and never retry in a tight loop. `1010/1106` usually means invalid token or unsupported end-user key scope.
- Validate DP type/range before writing (Bool, Integer, Enum/string, Float with min/max). Read-only DPs must not be written.
- Long-running loads (boilers, EV chargers) should be scheduled around PV surplus and battery SOC, not switched rapidly; use rule `for_seconds` and `cooldown_seconds`.

## Recommended workflow
1. `list_devices` / `energy_status` to confirm online state, role, controls and latest readings.
2. `get_device` or `get_device_settings` for the exact DP codes, units and ranges.
3. Query history (`get_energy_history` or `get_energy_report`) for device power/energy over hours or days.
4. Use `get_ai_analysis` for tariff-aware schedule recommendations.
5. Propose concrete changes with expected savings; execute only after explicit confirmation.

## Optimization heuristics
- Prioritize EV charging when PV surplus > 1.4 kW, or during the low-tariff window; cap current at `floor(surplus_w / 230)` A clamped to device limits (6–32 A typical).
- Heat water (boiler) in the sunniest hours and keep a minimum battery SOC (typically 20–30%).
- Turn standby smart plugs off when PV is near zero and battery is below 40%.
- Prefer energy counters over integrating noisy power readings when available.
