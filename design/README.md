# OpenDesign concept — Deye & Tuya Solar Hub UI v2

Interactive design manuscript explored through OpenDesign before/alongside the production Web UI.

- **File:** [`solar-hub-ui.html`](solar-hub-ui.html) — self-contained HTML/CSS/JS prototype, no external assets or network calls.
- **Live production UI:** [`../solar-hub-rs/crates/solar-hub/src/web/index.html`](../solar-hub-rs/crates/solar-hub/src/web/index.html) (single-file Web UI served by the Rust hub; 34 languages, real APIs, safety gate, widget persistence).
- **Screenshot:** [`../docs/screenshots/design-concept.png`](../docs/screenshots/design-concept.png)
- **UI documentation:** [`../docs/UI.md`](../docs/UI.md)

## What the v2 pass covers

- Ambient radial background, refined card/toolbar/table surfaces and hover states.
- Colored metric tiles, 2×2 energy-flow cards, battery ring summary and quick devices panel.
- Smoothed SVG charts with gradient area fills and hover/keyboard tooltips.
- Dedicated AI advisor page with composer, suggestions and skills.
- History controls, totals strip, scrollable log, device summary, automation editor, activity/log views.
- Sticky Settings section navigation, compact mobile header, 2-column mobile metric cards.
- Light/dark theme and reduced-motion support.

## Viewing

Open `solar-hub-ui.html` directly in a browser, or use the OpenDesign preview card in Cindy. The production app is the source of truth for real data, localization, API integration and accessibility tests.
