# Cindy integration

Two ways to use Solar Hub in Cindy:

1. **Plugin (recommended)** — install the package in `../cindy/` (id
   `solar-energy-hub`, v0.5.0). It adds an Energy panel, a settings page
   (credentials, AI model picker, safety) and the agent tools
   `energy_status`, `list_devices`, `get_device`, `get_energy_history`,
   `get_source_health`, `get_device_settings`, `set_device_setting`,
   `list_rules`/`save_rule`/`delete_rule`, `ask_energy_ai`, `scan_network`.
2. **MCP** — add a local MCP server with command `solarhub`, args `mcp` in
   Cindy's settings if you prefer the MCP tool directory over a plugin.

The hub must be reachable from the computer running Cindy. Default:
`http://127.0.0.1:8787` (`solarhub mcp` auto-detects the local port/config).
