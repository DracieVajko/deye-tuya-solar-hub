# Changelog — Deye & Tuya Solar Hub (standalone)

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

