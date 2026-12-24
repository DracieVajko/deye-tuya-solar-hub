# Integration research status

Agents append one row per researched target (see `docs/prompts/AGENT-INTEGRATION-EXPANSION-PROMPT.md`,
Prompt A). Keep entries factual; never paste secrets or private serial numbers here.

| target | kind | tier | recommendation | effort | confidence | doc |
|---|---|---|---|---|---|---|
| _example: Growatt_ | _inverter_ | _T0/T1_ | _generic Modbus profile + OpenAPI fallback_ | _M_ | _medium_ | _docs/integrations/research/growatt.md_ |

## Implemented connectors (baseline, for reference)

| transport kind | family | tier | status |
|---|---|---|---|
| `deye_modbus` / `deye_serial` / `deye_solarman` | Deye/Sunsynk local | T0 | implemented |
| `deye_cloud` | Deye Cloud | T1 | implemented |
| `deye_hybrid` | local-first with cloud fallback | T0→T1 | implemented |
| `tuya_cloud` / `tuya_local` | Tuya | T1 / T0 | implemented |
| `shelly` | Shelly Gen1/Gen2 HTTP | T0 | implemented |
| `http_json` | generic JSON endpoint | T0/T3 | implemented (single metric) |
| `simulated` | test/demo | – | implemented |
