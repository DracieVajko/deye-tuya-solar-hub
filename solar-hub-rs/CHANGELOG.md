# Changelog — Deye & Tuya Solar Hub (standalone)

## [Unreleased]

- **Agent interface:** `solarhub agent doctor` (JSON problems with fix commands), `agent setup` (non-interactive, flags or answers file, keys only from env/file/prompt), `agent providers list|set|test`, `agent integrate` (+ `--remove`, `--skill`), `agent mcp`. The hub writes `agent.json` so agents find it.
- **MCP tools:** `capabilities`, `get_config`, `update_config`, `update_check`, `update_status`, `update_apply`, `temp_files`, `temp_clean`, `service_status`, `service_restart`. Changes need `confirm: true` and are logged to `agent-audit.log`.

## 1.0.14 — 2026-12-31

- **Security:** the hub now blocks DNS rebinding and requests from other websites (foreign host names get 421, writes and WebSocket from another site get 403). **If you open the hub by a DNS name without a token, set `hub.host` or `hub.api_token`**, otherwise the hub refuses the request. Opening it by localhost or an IP address keeps working.
- **Security:** the MCP endpoint no longer builds its hub address from the request, and updates are downloaded only over HTTPS.
- **Remove temporary files:** new button in Settings shows how much space the hub's temporary files take and removes them. Leftovers from failed updates are cleaned automatically.
- **Look:** one font and five text sizes on all pages; translations completed in 11 languages; long texts wrap on phones.

## 1.0.13 — 2026-12-31

- Installers: Windows setup (Start menu, uninstall entry, optional start at sign-in), macOS "Solar Hub.app" in a .dmg, Linux .deb with a per-user service. The existing archives stay for the built-in updater.
- Settings: Show/Hide button on every key field; e-mail, Tuya Access ID and Deye App ID are no longer masked. Saved secrets are still never sent to the page.
- Updater: signs the macOS app again after an update; restarts the per-user Linux service.

## 1.0.12 — 2026-12-28

- **Updates from the web page on newer Linux:** installing failed with "cannot extract release archive" where `tar` is new (for example Ubuntu 26.04). The hub now takes only the program out of the archive, and release archives have no subfolders any more, so 1.0.11 can install them too.

## 1.0.11 — 2026-12-28

- **PV system description:** new Settings section for panel power, tilt, direction, optimizers (yes / no / only some), shade, inverter power and battery capacity, in all 34 languages (`[pv_system]`, `PUT /api/v1/config/pv`).
- **PVGIS:** expected production per month and year from the European Commission's calculator, and a comparison with the measured production from complete days only. Off until turned on; only the panel data and the position rounded to about 1 km are sent.
- **AI advisor:** knows the described system, its expected production and findings, and gets sourced knowledge about physical, hardware and software optimization that matches the question. New MCP tools `get_pv_system` and `get_solar_knowledge`, new endpoints `/api/v1/pv/system` and `/api/v1/ai/knowledge`.
- **Updates from the web page on Linux and Raspberry Pi:** Settings → Software update now installs the new version without SSH. New installations have it on; an existing one needs `sudo solarhub update --enable-ui` once. The hub itself still cannot change its program: a small system service downloads the official release, checks it, and puts the previous version back when the new one does not start.
- **Updates — fixes:** the page reports the real result instead of success after a few seconds, the hub on macOS always starts again after an update, and a program that cannot run on the computer is never installed. The Linux archive contains the files its installer needs.
- **Windows installer:** adds *Solar Hub* to the Start menu, so the hub can be started again after Exit in the tray menu, and installs the icon the tray looks for.

## 1.0.10 — 2026-12-26

- **Web UI — translations:** the electricity grid is no longer called a mesh, grille or lattice in 18 languages (live view, totals, savings, frequency and the power-flow note).
- **Web UI — details:** the logger user field no longer shows an English "not set" in other languages, and labels in the power flow line up with their values.

## 1.0.9 — 2026-12-25

- **Web UI — browser translation blocked:** the page opts out of automatic browser translation, which could rewrite live values and units such as `W`.
- **Web UI — translations:** corrected energy terms (grid, import and export prices, power, current), broken `{placeholders}` and texts translated out of context. "Cloud" stays "Cloud" in every language. Buttons, confirmations and status messages that were always English now follow the selected language.
- **Web UI — phones:** vertical menu drawer and settings section picker on narrow screens.
- **Polling:** per-device polling intervals and parallel reads.
- **Windows startup:** startup entries show when Task Manager disabled them, and the launcher repairs itself.
- **Security — settings save no longer drops the API token:** saving any setting replaced a literal `hub.api_token` with `${SOLARHUB_API_TOKEN}` without storing its value, so the API accepted requests without a token. The same happened to literal AI, MQTT, Deye and Tuya credentials, which were lost.
- **Security — no secrets in `config.toml`:** `tuya_local.local_key`, `shelly.auth` and `http_json` headers were written in plain text on every settings save. Literal secrets now move to `.env`; existing `${VAR}` references stay as they are.
- **Several inverters keep their own address:** a settings save no longer replaces every `deye_modbus` host with `${DEYE_MODBUS_HOST}`, and the credentials form changes only the inverter it shows.
- **Regions** set in `config.toml` survive a settings save and can still be changed in the form.
- **`.env` values** may contain quotes, backslashes, `#` and `$`. Line breaks are rejected, because they could add another variable. A settings change that would produce an unreadable configuration is refused before any file is written.
- **Compatibility:** `${VAR}` inside a quoted string is now expanded after TOML parsing. A secret that was escaped by hand in `.env` for TOML (`pa\\ss`) must be entered in its real form.

## 1.0.8 — 2026-12-24

- **Season mode (winter / summer / auto / off):** new `energy.season_mode` setting in the `[energy]` config (default `auto`, validated by `PUT /api/v1/config/energy` and returned by `GET /api/v1/config`). AI analysis (`/api/v1/ai/analysis`) and its text summary include the season mode and emit season-aware recommendations — **winter**: daytime heating/boiler priority, 40% evening battery reserve and a low-tariff grid-import hint when the period imported from the grid; **summer**: export surplus once the battery is above ~80% and run cooling from PV surplus when an air conditioner role exists.
- **Web UI:** Season mode selector in Settings → Energy prices & tariff, saved with the rest of the tariff, localized in all 34 languages.
- **Cindy plugin 1.0.8:** refreshed settings page (hero summary, section chips, icon cards), new **Energy prices, tariff & season mode** section, new **Schedule & live monitor** section (live tiles, connector health, automation/schedule activity with last-activity per policy, Deye six-slot TOU program reader).
- Rust tests: new `season_mode_switches_recommendations` analysis test.

## 1.0.7 — 2026-12-23

- **Web UI devices page refresh fix:** the 5-second background poll no longer rebuilds the device DOM when nothing changed. Open **Offline devices** section, open per-device **Tags & commands** (`<details>`), unsaved **room** and **custom type** drafts, focused input/caret and scroll position are preserved across refreshes; typing/saving no longer feels like the page reloads. Saving a role/room still refreshes only that device data.
- Paired Cindy plugin 1.0.7 (no plugin behavior changes; version unified).
- Tests: UI suite now 38 tests (x3 browsers = 114), including a periodic-refresh persistence check; Rust 96.

## 1.0.6 — 2026-12-23

- **Energy prices & tariff settings:** new `[energy]` config (currency, import/export price per kWh, low-tariff window + prices, grid fee/day, timezone offset, CO2 intensity), Settings UI panel and `PUT /api/v1/config/energy`.
- **Cost & savings analysis:** `/api/v1/ai/analysis?hours=` computes PV/load/grid/battery kWh, import cost, export revenue, net cost, savings, self-consumption/self-sufficiency, daily rows, hourly profile, peak PV/load hours, per-device usage/cost and deterministic schedule/rule recommendations; peak/utilization and tariff windows are timezone-aware.
- **AI context for optimization:** `/api/v1/ai/dataset?hours=` returns structured data (overview, prices, totals, daily, hourly profile, devices with telemetry/controls/settings snapshots, usage, rules, recommendations, analysis text); chat/agent/OpenAI endpoints include analysis summary + cached Deye/TOU/Tuya settings snapshots; agent accepts optimization/schedule requests, shows schedule proposals and proposes/executes rule templates with confirmation.
- **Excel (.xlsx) export:** `GET /api/v1/export/xlsx?hours=` downloads a multi-sheet workbook (Summary, Daily energy, Hourly profile, Device usage, Devices, Latest telemetry, History, Settings snapshot, AI recommendations, AI summary) using a dependency-free stored-XLSX writer; History page adds Analyze, Export Excel and "Propose schedule in Agent" actions.
- **Cached settings snapshots:** `device_settings_cache` persists the last Deye/TOU/Tuya DP snapshot when device settings are read, so exports/AI do not trigger extra cloud calls.
- **Expert skills for the agent:** built-in skill guides for Tuya energy devices, Deye hybrid inverter, solar system optimization (on-grid/off-grid/hybrid) and energy data analysis, exposed by `/api/v1/ai/skills` (also copied to `solar-agent-pack/skills/`).
- **Cindy plugin 1.0.6:** new `get_ai_analysis` tool and panel "AI optimization" section; docs/tool schema updated.
- Rust tests: 96 (44 connectors + 22 core + 30 hub), clippy clean; UI tests cover AI analysis, Excel download and energy prices.

## 1.0.5 — 2026-12-23

- **Per-device icons & custom icons:** every device category (inverter, battery, meter, sensor, EV charger, smart plug, switch, boiler, heat pump, pool pump, irrigation, lighting, AC, appliances, washing machine, dishwasher, refrigerator, dehumidifier, camera, gateway, thermostat, curtain, fan, lock, TV, speaker, vacuum, leak/motion/smoke/door sensors, other) now has a distinct inline SVG icon. Icons are inferred from device role/name/kind, with 35 built-in choices plus any short custom emoji/glyph (max 8 chars).
- **Persistent per-device override:** `Device.icon` + `PUT /api/v1/devices/{id}/icon`; stored in SQLite `device_icons` so icons survive rediscovery and are returned by REST/MCP. `/api/v1/meta` roles include default `icon` keys.
- **Web UI:** icon avatar button on every device card opens the icon picker dialog (keyboard accessible, auto-focused grid, custom emoji input, reset to automatic); quick-device panel and custom glyphs use the same icon set. Localized picker strings in all 34 languages.
- Matching Cindy plugin 1.0.5: plugin panel shows the selected device's icon badge (including custom glyphs) using shared `icons.js`; plugin APIs already expose `icon`.
- Rust tests: 91 (44 connectors + 21 core + 26 hub), clippy clean; UI test for built-in/custom/reset icon flow.

## 1.0.4 — 2026-12-23

- **UI polish v2** (OpenDesign follow-up): ambient radial background, colored metric icon tiles, gradient/smoothed charts, device summary strip, sticky settings section nav, full-height advisor chat composer, compact mobile topbar, refined cards/toolbars/tables.
- **Bugfix:** WebKit/Safari `Load failed` is localized as `[NETWORK] Cannot reach the hub`.
- **Security/quality from audit:** required update SHA-256 checksum, constant-time bearer token comparison, async lock scope fixes, CI actions pinned and release job isolated, clippy clean, 3-browser Playwright coverage (102 tests), 89 Rust tests.

## 1.0.3 — 2026-12-22 (unified with Cindy plugin 1.0.3)

- **Full UI refresh** applying the OpenDesign concept to the real Web UI:
  - New teal design tokens, light/dark palettes, 18 px cards, typography scale and topbar showing the active page title + subtitle.
  - Branded login-free dashboard with sidebar order Overview · Devices · History · Automation · AI advisor · Activity · Settings.
  - Metric cards with icons, 2×2 energy flow cards with icons, battery ring + voltage/temperature/power summary in the System panel, and a new Quick devices panel with device dialog shortcuts.
  - Dedicated **AI advisor** page (chat/agent, suggestions, skills) moved out of the Overview.
  - Mobile navigation button + sidebar scrim; fixed connection status pill being overwritten by language re-application.
  - All existing features retained: 34 languages + RTL, history charts/zoom, widget presets, device rooms/roles/DP controls, automation policies, localized errors, command audit, settings, self-update.
- **Cindy plugin:** matching palette, radii and button polish for panel and settings; favicon/logo unchanged.

## 1.0.2 — 2026-12-22 (unified with Cindy plugin 1.0.2)

- Brand icon now used everywhere: `/favicon.svg`, `/favicon.ico`, PNG icons 16–512 px (`/icons/*`), `apple-touch-icon.png`, `manifest.webmanifest` (installable PWA icons), sidebar brand mark, README logos, and Windows tray icon via `solarhub.ico`.
- Plugin gets the same icon as `ghost.json.icon` (`assets/icon.png`), panel/settings favicon and visible header logo.

## 1.0.1 — 2026-12-22 (unified with Cindy plugin 1.0.1)

- Added a solar + lightning SVG favicon served at `/favicon.svg` (public even when `hub.api_token` is set) and linked from the Web UI with a teal theme color.
- No functional changes; matches plugin favicon.

## 1.0.0 — 2026-12-22 (unified with Cindy plugin 1.0.0)

- Unified versioning with the Cindy plugin (`solar-agent-pack/cindy`), both now **1.0.0**.
- Standalone feature set covered by plugin 1.0.0: Web UI 2.0 (charts with hover/keyboard inspection, history & production, 6h/24h/7d ranges, 34-language UI/RTL, widget presets, drag & drop, device rooms/hiding/sorting, chat + agent mode with confirmations, Skills panel, localized code-prefixed errors with copyable raw details), `/api/v1/energy/report`, `/api/v1/logs`, `/api/v1/events`, `/api/v1/ai/chat`, `/api/v1/ai/skills`, `/api/v1/rules`, safety/credentials/settings APIs, Tuya DP controls, SOC guard, rate-limit hardening, OpenAI-compatible endpoint.
- History/report series now collapse duplicate rows sharing one timestamp (`AVG(value)` per timestamp) so charts/report points have unique timestamps even on older databases; added regression test.
- No breaking API changes vs 0.5.6; release binary reports `solarhub 1.0.0`.

