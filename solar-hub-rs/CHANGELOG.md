# Changelog — Deye & Tuya Solar Hub (standalone)

## 1.0.1 — 2026-12-22 (unified with Cindy plugin 1.0.1)

- Added a solar + lightning SVG favicon served at `/favicon.svg` (public even when `hub.api_token` is set) and linked from the Web UI with a teal theme color.
- No functional changes; matches plugin favicon.

## 1.0.0 — 2026-12-22 (unified with Cindy plugin 1.0.0)

- Unified versioning with the Cindy plugin (`solar-agent-pack/cindy`), both now **1.0.0**.
- Standalone feature set covered by plugin 1.0.0: Web UI 2.0 (charts with hover/keyboard inspection, history & production, 6h/24h/7d ranges, 34-language UI/RTL, widget presets, drag & drop, device rooms/hiding/sorting, chat + agent mode with confirmations, Skills panel, localized code-prefixed errors with copyable raw details), `/api/v1/energy/report`, `/api/v1/logs`, `/api/v1/events`, `/api/v1/ai/chat`, `/api/v1/ai/skills`, `/api/v1/rules`, safety/credentials/settings APIs, Tuya DP controls, SOC guard, rate-limit hardening, OpenAI-compatible endpoint.
- History/report series now collapse duplicate rows sharing one timestamp (`AVG(value)` per timestamp) so charts/report points have unique timestamps even on older databases; added regression test.
- No breaking API changes vs 0.5.6; release binary reports `solarhub 1.0.0`.

