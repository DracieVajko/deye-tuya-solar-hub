# Policies and optimisation settings

The hub uses **rules** as persistent automation/optimisation policies. They are
evaluated deterministically in the hub loop (no AI in the real-time path) and
can command Tuya devices or change Deye settings. A rule is stored in SQLite
when saved through the API/agent tools, overlays a `config.toml` rule with the
same id, and survives restarts/hot reloads.

## API

```bash
# list policies (config.toml rules + saved rules)
curl http://127.0.0.1:8787/api/v1/rules

# create or update a policy
curl -X POST http://127.0.0.1:8787/api/v1/rules -H 'Content-Type: application/json' -d '{
  "id":"pv-surplus-boiler",
  "name":"Use PV surplus for the boiler",
  "enabled":true,
  "dry_run":true,
  "when":"grid_power < -1200 AND battery_soc > 70",
  "for_seconds":120,
  "cooldown_seconds":300,
  "action":{"type":"command","device":"<tuya-device-id>","command":"switch_1","value":true}
}'

# enable / disable
curl -X POST http://127.0.0.1:8787/api/v1/rules/pv-surplus-boiler/enable \
  -H 'Content-Type: application/json' -d '{"enabled":false}'

# delete
curl -X DELETE http://127.0.0.1:8787/api/v1/rules/pv-surplus-boiler
```

Agent tools: MCP `list_rules` / `save_rule` / `delete_rule`; Cindy plugin
`list_rules` / `save_rule` / `delete_rule`. Dashboard shows all policies and
their state under **Automation policies**.

## Rule fields

| Field | Meaning |
|-------|---------|
| `id`, `name` | stable id and human name |
| `enabled` | whether the loop evaluates it |
| `dry_run` | log `rule_dry_run` events instead of executing the action |
| `when` | safe condition grammar: `metric op number`, `AND`/`OR`, parentheses; metrics from the merged energy overview (`grid_power`, `battery_soc`, `pv_power`, `load_power`, `inverter_work_mode`, …) |
| `for_seconds` | condition must hold this long (debounce) |
| `cooldown_seconds` | minimum wait between two firings |
| `action` | `command` `{device, command, value}`, `notify` `{message}` or `set_rule_enabled` `{rule, enabled}` |

Sign conventions: `grid_power` positive = import, negative = export;
`battery_power` positive = discharge, negative = charge.

## Example policies

**Run a Tuya boiler on PV surplus** (device id from `GET /api/v1/devices`, e.g.
`Bojler 33` `<tuya-id>`):

```json
{
  "id":"pv-surplus-boiler","name":"PV surplus -> boiler","enabled":true,"dry_run":true,
  "when":"grid_power < -1200 AND battery_soc > 70","for_seconds":120,"cooldown_seconds":300,
  "action":{"type":"command","device":"<bojler-33-id>","command":"switch_1","value":true}
}
```

**Stop the boiler when surplus disappears:**

```json
{
  "id":"pv-surplus-boiler-off","name":"No surplus -> boiler off","enabled":true,"dry_run":true,
  "when":"grid_power > 200 OR battery_soc < 55","for_seconds":300,"cooldown_seconds":300,
  "action":{"type":"command","device":"<bojler-33-id>","command":"switch_1","value":false}
}
```

**Protect the battery / reduce limit in the evening** (inverter setting):

```json
{
  "id":"night-charge-limit","name":"Evening battery limit","enabled":true,"dry_run":true,
  "when":"battery_soc > 95","for_seconds":600,"cooldown_seconds":3600,
  "action":{"type":"command","device":"deye-main","command":"grid_charge_enabled","value":false}
}
```

(A rule command to `deye-main:<setting>` still goes through the hub safety
allowlist, rate limit and audit.)

**Notify when the battery is low:**

```json
{
  "id":"low-battery-alert","name":"Low battery warning","enabled":true,"dry_run":false,
  "when":"battery_soc < 20","for_seconds":60,"cooldown_seconds":1800,
  "action":{"type":"notify","message":"Battery below 20%"}
}
```

## Safety

- Policies start with `dry_run: true` by default in the examples — check
  `/api/v1/events` for `rule_dry_run` before switching to real execution.
- Device commands from rules are still subject to `safety.control_enabled`,
  `safety.allowlist`, `safety.allow_cloud_control` (for cloud connectors) and
  the command rate limit; every attempt is audited.
- Tuya real control currently needs `safety.allow_cloud_control = true` plus an
  allowlist entry for `device_id:command`; keep it off until you have verified
  the device and rule dry-runs.

## Tuya device settings / optimisation inputs

`GET /api/v1/devices/{id}/settings` for a Tuya device returns its DP codes,
current values, writable flag, scale, min/max and enum choices (from the
device model). Use those codes in rule actions:
`{"type":"command","device":"<id>","command":"<dp-code>","value":...}` (the
Tuya connector reads `params.code`/`params.value`; a command name matching the
DP code is also accepted).

Deye settings that are useful as policy inputs/actions: `work_mode`,
`energy_pattern`, `battery_max_charge_current`,
`battery_max_discharge_current`, `grid_charge_enabled`,
`grid_charge_start_soc`, and the `tou_progN_*` schedule settings — see
`docs/DEYE_SETTINGS.md`.
