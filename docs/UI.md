# UI, screenshots and showcase

This page documents every user-facing surface of **Deye & Tuya Solar Hub 1.0.4** and the other outputs the project exposes. All screenshots and the showcase animation are produced from the **simulated demo hub** or mocked plugin fixture — never from a real inverter, battery or home device.

## Showcase video

- Animated preview: [`media/showcase.gif`](media/showcase.gif) (22 s, 720 px wide)
- Full quality MP4: [`media/showcase.mp4`](media/showcase.mp4)
- Poster: [`media/showcase-poster.png`](media/showcase-poster.png)

The animation walks through the standalone Web UI v2: Overview → Devices → History → Automation → AI advisor → Activity → Settings → dark mode.

## Standalone Web UI

Served by the Rust hub at `http://127.0.0.1:8787/` (or the configured `hub.host:port`). Single self-contained HTML file with no external assets.

| Surface | What it gives you | Screenshot |
|---|---|---|
| **Overview** | Live KPI cards with colored icons, 2×2 energy-flow cards, battery ring + voltage/temperature/power, 24 h production/battery snapshot charts with hover/keyboard tooltips, quick devices panel. | [`overview-light.png`](screenshots/overview-light.png) · [`overview-dark.png`](screenshots/overview-dark.png) |
| **Devices** | Search/type/sort toolbar, summary strip (total/online/offline/rooms/hidden), device cards with online state, type tags, rooms, hide/restore, quick switch and full Tuya DP/settings dialog. | [`devices.png`](screenshots/devices.png) |
| **History & production** | 1 h–365 d ranges + custom hours, chart zoom, metric toggles, smoothed gradient charts, totals, CSV export, scrollable history log and system logs. | [`history.png`](screenshots/history.png) |
| **Automation** | Policy list + editor, editable templates (PV surplus, EV current, night plugs, etc.), role-based and single-device actions, dry-run/enable controls. | [`automation.png`](screenshots/automation.png) |
| **AI advisor** | Full-height chat card, Chat/Agent mode, auto-confirm option, suggestions, skills/rules drawer, action confirmation and execution through the safety gate. | [`advisor.png`](screenshots/advisor.png) |
| **Activity & logs** | Source health, recent events, system log ring buffer with level/search filters and command audit trail. | [`activity.png`](screenshots/activity.png) |
| **Settings** | Sticky section navigation, dashboard preferences, polling/network, credentials, AI advisor + model picker, MQTT/HA, safety, software update. | [`settings.png`](screenshots/settings.png) |
| **Mobile / responsive** | 320–1920 px, 2-column mobile metric cards, compact header, overlay sidebar menu, RTL, reduced-motion support. | [`overview-mobile.png`](screenshots/overview-mobile.png) |

Additional Web UI capabilities:

- **34 languages** with RTL support (Arabic, Hebrew, Persian, Urdu) and localized error codes with copyable raw detail.
- **Light/dark theme**, widget presets/customization (drag & drop, hide, reorder), device rooms/hiding/sorting persisted locally.
- **Safe controls**: dry-run/allowlist/confirmation/rate-limit states are visible in the UI; every write is audited.
- **Accessibility**: WCAG 2.2 AA axe scans (0 violations), keyboard focus states, live status region, reduced-motion handling.

## Cindy plugin UI

The plugin source lives in [`../solar-agent-pack/cindy`](../solar-agent-pack/cindy). Public manifest allows `http://127.0.0.1:8787` and `http://localhost:8787` only.

| Surface | What it gives you | Screenshot |
|---|---|---|
| **Energy panel** (`panel.html`) | Live PV/grid/load/battery cards, editable Deye settings/TOU, Tuya DP controls (on/off, enum, numeric setpoints such as EV current), history charts (6 h/24 h/7 d) with tooltip, Errors & logs panel with localized codes. | [`plugin-panel.png`](screenshots/plugin-panel.png) |
| **Settings** (`settings.html`) | Hub URL + connection test, polling/retention/log settings, MQTT/HA, device roles, automation policies, credentials, AI advisor + model picker, safety controls. | [`plugin-settings.png`](screenshots/plugin-settings.png) |

Plugin agent tools (18): live status/devices/history/report, source health, device settings/statistics, LAN scan, rules management, AI advisor (`ask_energy_ai`, `chat_energy_agent`, `get_ai_skills`), diagnostics (`get_recent_logs`), and confirmed device writes (`set_device_property`, `set_device_setting`). See [`../solar-agent-pack/README.md`](../solar-agent-pack/README.md).

## OpenDesign concept

The v2 design concept lives in [`../design/solar-hub-ui.html`](../design/solar-hub-ui.html) and is tracked as an interactive HTML manuscript in OpenDesign. It previews the layout, energy flow, devices, history, automation, advisor, activity, settings and mobile/theme behaviour before/alongside the production UI.

![OpenDesign concept v2](screenshots/design-concept.png)

## Other outputs

| Output | Where / how |
|---|---|
| **CLI** (`solarhub`) | `status`, `devices`, `check`, `setup`, `serve`, `mcp`, `scan`, `ask`, `models`, `model`, `service`, `integrate`, `update`, `version` — see [`../solar-hub-rs/INSTALL.md`](../solar-hub-rs/INSTALL.md). |
| **Windows tray** | Hidden background supervisor; tray menu Open dashboard, Start/Stop/Restart, Auto-start, Update from GitHub, Exit; custom `solarhub.ico` icon. |
| **REST + WebSocket** | `/api/v1/*` + `ws://…/api/v1/ws/telemetry`; discover in [`../solar-hub-rs/crates/solar-hub/openapi.json`](../solar-hub-rs/crates/solar-hub/openapi.json) or `/openapi.json`. |
| **OpenAI-compatible endpoint** | `GET /v1/models`, `POST /v1/chat/completions`, model `solar-energy-advisor`. |
| **MCP** | `solarhub mcp` (stdio) and `POST /mcp` (JSON-RPC HTTP). |
| **Harness configs** | [`../solar-agent-pack/mcp-configs/`](../solar-agent-pack/mcp-configs/) for Claude, Codex, OpenCode, Cursor, Windsurf, Hermes, Claw, ChatGPT, generic. |
| **Release artifacts** | Windows zip, Linux x86_64/aarch64, macOS x86_64/aarch64 tar.gz + `.sha256`; see [`RELEASING.md`](RELEASING.md). |
| **Self-update** | `solarhub update`, Web UI Settings → Software update, Windows tray → Update from GitHub; checksum required. |

## Regenerating screenshots and showcase

Requirements: demo hub running on `http://127.0.0.1:18787` with `solarhub-demo/config.toml` (simulated devices), Playwright + Chromium/Firefox/WebKit, FFmpeg.

1. Start the demo hub: `solarhub --config <demo-config.toml> serve`.
2. Capture PNGs with Playwright at 1440×950 (light/dark) and 390×844 (mobile) into `docs/screenshots/`.
3. Plugin screenshots come from the mocked Cindy bridge in [`../solar-agent-pack/test/ui/ui.spec.js`](../solar-agent-pack/test/ui/ui.spec.js).
4. Record the walkthrough with Playwright `recordVideo` at 1280×800, then convert:
   - MP4: `ffmpeg -i raw.webm -vf "fps=24,scale=1280:800,format=yuv420p" -c:v libx264 -preset slow -crf 27 -movflags +faststart -an showcase.mp4`
   - GIF: palettegen + paletteuse at `fps=8,scale=720` into `showcase.gif`.
5. Add/update images in this page and the root README Showcase section; keep real device data out of public media.
