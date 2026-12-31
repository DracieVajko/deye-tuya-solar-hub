# Changelog — Deye & Tuya Solar Hub (Cindy plugin)

## 1.0.14 — 2026-12-31 (unified with standalone hub 1.0.14)

- Version aligned with the hub. The hub blocks DNS rebinding and requests from other websites; if you open it by a DNS name without a token, set `hub.host` or `hub.api_token`. No plugin behavior changes.

## 1.0.13 — 2026-12-31 (unified with standalone hub 1.0.13)

- Version aligned with the hub (installers, Show/Hide on key fields). No plugin behavior changes.

## 1.0.12 — 2026-12-28 (unified with standalone hub 1.0.12)

- Version aligned with the hub, which can now install updates from its web page on newer Linux too. No plugin behavior changes.

## 1.0.11 — 2026-12-28 (unified with standalone hub 1.0.11)

- Version aligned with the hub. The hub adds a PV system description, the expected production from PVGIS and updates from its web page on Linux and Raspberry Pi. No plugin behavior changes.

## 1.0.10 — 2026-12-26 (unified with standalone hub 1.0.10)

- Version unified with hub 1.0.10, which corrects the word for the electricity grid in 18 languages. No plugin behavior changes.

## 1.0.9 — 2026-12-25 (unified with standalone hub 1.0.9)

- The panel and settings pages opt out of automatic browser translation, which could rewrite live values and units such as `W`.

## 1.0.8 — 2026-12-24 (unified with standalone hub 1.0.8)

- **Settings redesign** (OpenDesign-style): hero header with a live hub-state pill and summary stats (hub, devices online, enabled policies, season mode), sticky section chips, icon-titled cards, gradient primary buttons and visible focus rings.
- **Energy prices, tariff & season mode:** full tariff form (currency, import/export price, low-tariff window and prices, grid fee, timezone offset, CO₂ intensity) plus a segmented **Auto / Winter / Summer / Off** season mode control, saved through the new `energy` bridge section (`PUT /api/v1/config/energy`).
- **Schedule & live monitor:** live PV / grid / load / battery tiles, connector health from `/api/v1/sources/health`, automation & schedule activity from `/api/v1/events` (with last-activity shown on each policy) and the inverter's six-slot Deye Time-of-Use program (enabled state, days, time / power / SOC / charge / mode / sell). Auto-refreshes every 30 s while the page is open.
- Pairs with hub 1.0.8 season-aware recommendations. Public manifest remains localhost-only.

## 1.0.7 — 2026-12-23 (unified with standalone hub 1.0.7)

- Version unified with hub 1.0.7. No plugin behavior changes; the fix is in the standalone Web UI devices page (periodic refresh no longer closes offline/tags sections or wipes unsaved room/type drafts).
- Public manifest remains localhost-only.

## 1.0.6 — 2026-12-23 (unified with standalone hub 1.0.6)

- New **`get_ai_analysis`** tool: returns 1h–8760h cost/savings analysis, hourly usage profile, device energy breakdown and schedule/rule recommendations without writes.
- Panel **AI optimization** section: one-click analysis showing PV/load/import/export, net cost, savings and top recommendations with windows/templates.
- Paired with hub 1.0.6: energy prices/tariff settings, multi-sheet Excel export, AI dataset endpoint, cached device settings snapshots and four built-in expert skills (Tuya, Deye, solar optimization, data analysis) in `solar-agent-pack/skills/`.
- Public manifest remains localhost-only.

## 1.0.5 — 2026-12-23 (unified with standalone hub 1.0.5)

- Adds shared **device category icons** (`icons.js`): the plugin panel shows a category icon badge next to the device picker, covering all Tuya/Deye roles and custom emoji/glyph overrides set in the standalone UI or via `PUT /api/v1/devices/{id}/icon`.
- Pairs with hub 1.0.5 persistent per-device icon overrides (`Device.icon`, SQLite `device_icons`, icon picker in Web UI, localized in 34 languages).
- Public manifest remains localhost-only.

## 1.0.4 — 2026-12-23 (unified with standalone hub 1.0.4)

- Second UI polish pass matching the standalone Web UI: ambient panel/settings backgrounds, card gradients and shadows, accent section headings, focus rings and button hover polish.
- Paired with hub 1.0.4 UI polish v2 and security/quality audit fixes.

## 1.0.3 — 2026-12-22 (unified with standalone hub 1.0.3)

- Matching visual polish for panel and settings: refreshed borders/radii, typography, teal primary buttons and card styles aligned with the new standalone Web UI.
- Standalone hub implements the OpenDesign dashboard refresh (new topbar, card icons, battery ring, quick devices panel, dedicated AI advisor page, mobile menu).

## 1.0.2 — 2026-12-22 (unified with standalone hub 1.0.2)

- Added the solar + lightning brand icon as the plugin manifest icon (`assets/icon.png`, `ghost.json.icon`), plus visible header logos in panel and settings and matching favicon/theme color.
- README/asset branding uses the same icon.

## 1.0.1 — 2026-12-22 (unified with standalone hub 1.0.1)

- Added a solar + lightning favicon (inline SVG) and theme color to panel and settings pages, matching the standalone Web UI.

## 1.0.0 — 2026-12-22 (unified with standalone hub 1.0.0)

- **Panel parity:** added 6 h / 24 h / 7 d history charts (PV + Battery SOC) with hover/touch tooltip and keyboard Arrow/Home/End inspection; added **Errors & logs** panel showing recent warnings/errors/events with localized code-prefixed messages.
- **Agent parity tools:** `get_energy_report` (series/stats/totals), `chat_energy_agent` (chat/agent mode with confirm + history + client errors), `get_ai_skills`, plus existing `get_recent_logs`.
- **Localized errors:** shared `errors.js` localizes known Tuya/Deye/safety/DP/AI/network errors with stable codes (`[TUYA-1199]`, `[SAFETY-CONFIRM]`, `[DP-RANGE]`, …); raw detail stays available via title / click-to-copy in settings status.
- Version unified with standalone hub at **1.0.0**; public manifest remains localhost-only.

## 0.8.3 — 2026-12-22

- Added **get_recent_logs** tool: agents can immediately read recent hub logs (level/search filters), warnings/errors, recent events and command audit entries for troubleshooting; returns structured data and a concise error summary.
- Pairs with hub 0.5.6 / unified 1.0.0: localized error codes, copyable raw error details, browser recent errors sent to the advisor and hub logs/events/audit included in the agent context.
- Public manifest remains localhost-only; remote hub origins are a local customization.

## 0.8.2 — 2026-12-22

- Security/privacy cleanup for public distribution: the default network allowlist contains only localhost (`http://127.0.0.1:8787`, `http://localhost:8787`). Remote/Tailscale hubs are a local customization — add your own origin to `network.hosts` in a local build, never publish private addresses.
- Hub URL remains stored in the host `/kv` store (`hub_url`).

## 0.8.1 — 2026-12-21

- Previous release; network allowlist customization for a remote hub is intentionally local-only and not included in the public package.

## 0.8.0 — 2026-12-21

- Detailed Tuya support: hub exposes all device control DPs with type, ranges, choices, writability and canonical metric mapping; EV chargers expose current setpoints (`Set16A`, `Set32A`, `Set40A`, `Set50A`, `set80a`) and switches/relays/countdown in `list_devices` controls and `get_device_settings`.
- Plugin panel now renders writable Tuya DPs with inline on/off buttons and value inputs (manual switching and current changes go through the hub safety gate).
- Added `panel-command` bridge and improved tool descriptions for Tuya DP codes.
- Tuya connector: failed model reads cached for 60s, global exponential cooldown on 1199 rate limit (30/60/120/300 s; fast poll failure instead of long retries) and cached health (no extra API call per poll), invalidates read cache after commands, `switch` generic fallback to writable switch DP, extra EV telemetry DP aliases (`phase_a_current/voltage`, `charge_current`, `add_ele`, ...).

## 0.7.0 — 2026-12-21

- Expanded Cindy plugin settings: polling/data retention/network + diagnostics, full credential set (Deye Cloud, local logger/Modbus, Tuya end-user/IoT/UID/region), AI system prompt, MQTT/Home Assistant, safety, device roles, and automation/scheduling policy editor (command, role-group command, notify, rule enable/disable).
- Added device role management for EV chargers, smart plugs, boilers, heat pumps, etc. Rules can target all devices of a role.
- Standalone hub Web UI completely redesigned: polished responsive light/dark UI with Overview, Devices (role management, manual switches/settings/TOU), Automation builder, full Settings and Activity/audit pages.
- New backend APIs: `/api/v1/meta`, `/api/v1/devices/{id}/role`, `/api/v1/config/hub`, `/api/v1/config/mqtt`, role-targeted rule action `command_role`.

## 0.6.0 — 2026-12-21

- Rebranded plugin to **Deye & Tuya Solar Hub** (id remains `solar-energy-hub` for compatibility).
- Clear scope: Deye hybrid inverters (Modbus/RTU/Solarman/Deye Cloud) and Tuya smart devices (cloud/LAN), extensible to more hub connectors.
- Settings page: Tuya `sk-` key and optional IoT app, Deye Cloud credentials, AI advisor base URL/model/reasoning effort/API key, **model picker** loaded from the configured OpenAI-compatible endpoint, safety controls, device/policy summary.
- Added hub **OpenAI-compatible endpoint** hint (`http://127.0.0.1:8787/v1`) and Model picker refresh.
- Improved `ask_energy_ai` timeout handling (58 s client timeout, 180 s hub AI timeout) and reasoning-effort support for small local models.
- Deye inverter online status now reflects connector health.
- Tool fixes: `energy_status`, `list_devices`, `get_source_health`, `list_rules` correctly pass MCP call ids.
- UI: responsive 320/390 px, RTL checks, WCAG 2.2 AA axe clean, updated plugin/dashboard titles.

## 0.5.1

- Rebranded to Deye & Tuya Solar Hub.

## 0.5.0

- Added model picker, OpenAI endpoint URL, unified credentials/AI/safety settings.

## 0.4.2

- Added reasoning effort setting and longer AI ask timeout.

## 0.4.1

- Fixed tool call ids that caused HUB_OFFLINE on zero-argument tools.

## 0.4.0

- Settings page with API keys, cloud credentials, AI advisor and safety controls.
