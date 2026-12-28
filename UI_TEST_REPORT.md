# UI Test Report — Deye & Tuya Solar Hub 1.0.7 / Cindy plugin 1.0.7

> **Update 2026-12-28, hub 1.0.11 / plugin 1.0.11** (demo hub with simulated devices, dry run): Playwright 40 tests in
> Chromium, Firefox and WebKit = 120 runs passed, axe WCAG 2.2 AA included; plugin harness 12/12; Rust 131/131 (46 + 25 + 60).
>
> **Update 2026-12-26, hub 1.0.10 / plugin 1.0.10** (demo hub with simulated devices, dry run): Playwright 40 tests in
> Chromium, Firefox and WebKit = 120 runs, axe WCAG 2.2 AA included; plugin harness 12/12; Rust 123/123 (46 + 25 + 52); clippy without warnings.
> One test expected the English text "Saved room"; since 1.0.9 the message is translated, so the test now checks the exact new text.
> The sections below describe the 1.0.7 run.

Date: 2026-12-22 (audit update 2026-12-23)
Snapshot tested: 1.0.7 devices refresh persistence fix (hub 1.0.7 / plugin 1.0.7), 2026-12-23
Scope: standalone Web UI (`solar-hub-rs/crates/solar-hub/src/web/index.html`), Cindy plugin panel/settings (`solar-agent-pack/cindy`), live Raspberry Pi hub read-only smoke.

## Tools and environment

- Playwright 1.66.1 (Chromium, Firefox, WebKit installed locally)
- `@axe-core/playwright` — WCAG 2.2 AA tags (`wcag2a`, `wcag2aa`, `wcag21a`, `wcag21aa`, `wcag22aa`)
- Rust `cargo test --workspace` (96 tests: 44 connectors + 22 core + 30 hub)
- Cindy plugin harness `solar-agent-pack/test/plugin-harness.mjs` (11 checks)
- Cindy plugin pack preflight `ghost_forge_pack --intent check` (1.0.0)
- Targets: demo hub `http://127.0.0.1:18787`; live Pi `http://<pi-tailnet>:8787` read-only smoke (address intentionally not recorded in this public-facing report).

## Results

| Suite | Result |
|---|---|
| Playwright UI suite — Chromium | **38/38 passed** |
| Playwright UI suite — Firefox | **38/38 passed** |
| Playwright UI suite — WebKit | **38/38 passed** |
| Axe WCAG 2.2 AA — dashboard, history, activity, widget dialog, plugin panel, plugin settings | **0 violations** |
| Rust workspace tests | **96/96 passed** (44 connectors + 22 core + 30 hub) |
| Plugin harness | **12/12 passed** |
| Plugin preflight | version `1.0.6`, manifest checks passed locally (ghost_forge_install used in earlier release step) |
| Live Pi read-only smoke | version `1.0.3`, status ok, 15 devices, 0 horizontal overflow at 390/768/1440 px, axe 0 violations, 4 history chart cards, 12 range options, zoom 1× → 2× |
| Keyboard pass (live UI) | Tab traversal reaches nav links, language select, Refresh with visible `solid 2px` outline |
| Load smoke (live Pi) | first `.card` rendered in 1367 ms |

### Covered behaviour

- Overview cards, energy flow, system summary, configurable widgets, drag/drop ordering
- Devices refresh persistence: offline section, open tags/details, unsaved room/custom-type drafts, focus and scroll survive the 5 s poll
- AI optimization analysis panel, Excel workbook download, energy prices & tariff settings, Agent schedule proposals with rule confirmation
- Devices tab: 3-column grid, labeled toolbar, room edit, custom type tags, sorting, hide/restore, collapsible offline section, quick switch, full filterable Tuya DP dialog, per-device category icon picker with built-in SVG icons plus custom emoji/glyph and reset
- Automation: policy CRUD, templates, custom roles
- History: charts, totals, 1 h–365 d range + custom hours, zoom 1×–16×, scrollable log, CSV button
- Activity: sources, events, system logs with level filter
- Advisor: chat bubbles/suggestions/clear, Agent mode confirmation and action execution, skills panel
- Settings: language switch, credentials/AI/MQTT/safety forms, model picker, update panel
- UI language switching (Slovak, Arabic RTL, English) and dark/light theme
- Responsive overflow: 375 / 390 / 640 / 768 / 1280 / 1920 px and RTL; plugin panel/settings 320 / 390 px
- 1.0.3: OpenDesign-inspired Web UI refresh applied to the real hub dashboard (new topbar/subtitle, card icons, battery ring, quick devices panel, dedicated AI advisor page, mobile menu, updated palette) with plugin visual polish; **102/102 Playwright runs (34 tests × Chromium/Firefox/WebKit)** including axe/overflow.
- 1.0.4 (OpenDesign follow-up v2): ambient gradients, colored metric icons, smoothed gradient charts, device summary strip, sticky settings section nav, full-height advisor composer, compact mobile header, refined cards/toolbars/tables and plugin polish; 102/102 across 3 browsers.
- Cross-browser fix (audit): WebKit/Safari "Load failed" network errors are now localized as `[NETWORK] Cannot reach the hub`; regression covered by the unreachable-API test in all 3 browsers.
- 1.0.0 parity: plugin panel now mirrors hub history charts (6 h / 24 h / 7 d, hover + keyboard tooltip) and Errors & logs with localized `[CODE]` messages; plugin tools `get_energy_report`, `chat_energy_agent`, `get_ai_skills` mirror `/api/v1/energy/report`, `/api/v1/ai/chat`, `/api/v1/ai/skills`.

## Visual checks

Evidence screenshots were generated from the demo hub (simulated data only): `solar-agent-pack/screenshots/dashboard-1280.png`, `solar-agent-pack/screenshots/plugin-panel-320.png`. Screenshots containing local LAN examples were removed in 0.5.5. Live UI screenshots were inspected during the pass; the earlier Devices tab collapse bug and the oversized/empty Offline panel were fixed and confirmed.

## Gaps / not tested

- Lighthouse CI not available in this environment (not installed); no performance score recorded beyond the load smoke above.
- Manual screen-reader passes (NVDA/VoiceOver/TalkBack) and physical 200% browser zoom were not performed; responsive width checks including 640 px and 375 px cover the reflow equivalent. Manual mobile/device smoke was not repeated in this audit.
- Native mobile apps (Android/iOS/desktop packaging) do not exist in this project; only web + Cindy plugin pages apply.
- Real mobile hardware/browser cloud (BrowserStack) was not used; automated mobile viewports and Firefox/WebKit were used instead.
- Live Pi Agent command execution was not triggered during smoke (read-only checks only) to avoid controlling real devices; Agent execution is covered against the demo hub (`dry_run` safety).
