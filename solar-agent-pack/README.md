<p align="center"><img src="assets/icon.png" alt="Deye &amp; Tuya Solar Hub" width="88"></p>

# Deye & Tuya Solar Agent Pack

AI/agent vrstva k projektu **Deye & Tuya Solar Hub** (verzia **1.0.10**). Je to tenký klient: **nikdy nekomunikuje so zariadeniami priamo**. Volá REST API lokálneho hubu (`solar-hub-rs`), ktorý vlastní normalizáciu, výber zdroja, bezpečnosť a audit. Deye hybridné meniče a Tuya smart zariadenia sú primárne zdroje; architektúra je pripravená na ďalšie zdroje (Shelly, MQTT, HTTP/JSON, budúce konektory).

## Obsah

```
solar-agent-pack/
├── README.md / SKILL.md        # dokumentácia a univerzálny agent skill
├── assets/                     # branding pre dokumentáciu
├── screenshots/                # ukážky pluginu a dashboardu
├── cindy/                      # Cindy plugin (ghost.json + main.js + panel + settings)
│   ├── ghost.json              # manifest: 19 toolov, icon assets/icon.png, localhost-only network hosts
│   ├── main.js                 # bridge na hub REST API (panel, settings, tooly)
│   ├── panel.html / panel.js   # Energy panel: karty, grafy, logy/chyby, Tuya DP controls
│   ├── settings.html / settings.js
│   ├── errors.js               # lokalizované [CODE] chyby + copy detail
│   ├── assets/                 # ikona pluginu (PNG/SVG)
│   ├── intro/en.md
│   └── CHANGELOG.md
├── mcp-configs/                # konfigurácie pre MCP/OpenAI klientov
│   ├── claude-code.json / claude-desktop.json
│   ├── cursor.json / opencode.json / codex.toml / windsurf.json / generic.json
│   ├── hermes.md / openclaw.md / chatgpt.md / cindy.md
│   └── README.md
└── test/                       # plugin-harness.mjs + Playwright UI testy
```

## Dve cesty integrácie

### 1. Cindy plugin (odporúčané)

Plugin **Deye & Tuya Solar Hub** (vrátane `get_ai_analysis` pre optimalizáciu nákladov/plánu a `solar-agent-pack/skills/` s odbornými skillemi pre Tuya, Deye menič, solárnu optimalizáciu a analýzu dát) (id `solar-energy-hub`, aktuálna verzia **1.0.10**, changelog v `cindy/CHANGELOG.md`) pridá:

- **UI v2 panel „Energy“** v pravom bočnom paneli: live karty (PV, grid, load, batéria), detailné Tuya DP ovládacie prvky (on/off, EV prúd, enum/číslo), Deye nastavenia/TOU, **grafy histórie 6 h / 24 h / 7 d** s tooltipom, **Errors & logs** panel s lokalizovanými kódmi a obnovovaním každých 15 s.
- **Settings stránku** (prepracované UI s hero prehľadom a sekciami): adresa hubu (uložená v host `/kv`) a po pripojení na hub API kľúče a cloudové prihlasovanie (Tuya `sk-` kľúč, voliteľný Tuya IoT, Deye Cloud App ID/Secret/e-mail/heslo/región), AI poradca (URL, **model picker**, kľúč, reasoning effort), bezpečnosť (control/dry-run/cloud/allowlist/rate limit), polling/MQTT/roles/policies, **Energy prices/tariff & season mode** (Auto / Zima / Leto / Vypnuté) a **Schedule & live monitor** (live karty, zdravie konektorov, aktivita pravidiel/schedule a Deye TOU program) a aktualizácia. Tajomstvá sa ukladajú na stroj s hubom do git-ignored `.env` a `config.toml`, plugin ich nikdy neukladá k sebe a API ich späť nevracia.
- **18 agentných nástrojov**: `energy_status`, `list_devices`, `get_device`, `get_energy_history`, `get_source_health`, `get_device_statistics`, `scan_network`, `set_device_property`, `ask_energy_ai`, `get_device_settings`, `set_device_setting`, `list_rules`, `save_rule`, `delete_rule`, `get_recent_logs`, `get_energy_report`, `chat_energy_agent`, `get_ai_skills` (posledné štyri sú nové v 1.0.x; zápisy vyžadujú `confirm=true` a prechádzajú safety gate hubu).

Pre všetky harnessy (Claude, Codex, OpenCode, Cursor, Windsurf, Hermes, Claw, ChatGPT) slúži `solarhub integrate list` / `solarhub integrate <name> [--write]`, OpenAI-compatible endpoint `http://127.0.0.1:8787/v1`, OpenAPI `http://127.0.0.1:8787/openapi.json` a MCP `solarhub mcp` / `POST /mcp`. Detaily v `../solar-hub-rs/INSTALL.md` a `mcp-configs/README.md`.

**Inštalácia pluginu:**

1. Nainštaluj/aktualizuj lokálny hub (`../solar-hub-rs/INSTALL.md`) a over `http://127.0.0.1:8787/api/v1/healthz`.
2. V Cindy nainštaluj `cindy/` cez Forge (`ghost_forge_install({ dir: ".../solar-agent-pack/cindy" })`) alebo `.cindy` balík z `ghost_forge_pack`.
3. V Settings pluginu nastav Hub URL (`http://127.0.0.1:8787`). Verejný manifest povoľuje len `127.0.0.1` / `localhost`; pre hub na inom počítači (napr. Raspberry Pi cez Tailscale) použi MCP/CLI alebo lokálnu deploy kópiu s pridaným hostom v `network.hosts` (nikdy ho necommituj ani neposielaj do marketplace review).
4. Pri `SOLARHUB_API_TOKEN` použi CLI/API s bearer tokenom; plugin cez nešifrované HTTP token neposiela.

**Publikovanie na marketplace:** `ghost_contribution_prepare({ ghost_id: "solar-energy-hub", namespace: "local" })` → `ghost_contribution_submit({ prepared_id })` → `ghost_contribution_status({ local_id })`; postup a pravidlá sú v [`../docs/RELEASING.md`](../docs/RELEASING.md). Verzia odoslaná do review sa už nesmie znovu použiť.

### 2. MCP server (iné harnessy)

Rust binárka `solarhub` obsahuje MCP STDIO server a hub vystavuje aj HTTP MCP endpoint (`POST http://127.0.0.1:8787/mcp`, JSON-RPC `initialize`/`tools/list`/`tools/call`):

```bash
solarhub mcp --hub http://127.0.0.1:8787
```

Konfigurácie pre Claude Code, Cursor, OpenCode aj Codex sú v `mcp-configs/`. Read tooly sú dostupné vždy; `set_device_property` sa objaví len s `SOLARHUB_MCP_CONTROL_ENABLED=true` a aj potom prechádza bezpečnostnou vrstvou hubu.

## Dizajn: skript na matematiku, AI na rozhodovanie

- **Hub (Rust)** robí deterministickú prácu: polling, konverzie jednotiek, fallback zdrojov, vyhodnotenie pravidiel, hysteresis, read-back overenie, ukladanie histórie. Funguje bez AI.
- **Agent (Cindy/MCP)** robí rozhodnutia vyžadujúce úsudok: interpretácia, návrh pravidiel, diagnostika. AI nikdy nie je v real-time riadiacej slučke.

## Bezpečnosť

- Hub je defaultne read-only; každý zápis je najprv dry run.
- Allowlist `zariadenie:príkaz`, explicitné potvrdenie, rate limit, audit.
- Grid protection, anti-islanding, firmware a raw registre sú trvalo zakázané.
- Neistý výsledok zápisu sa nikdy automaticky nezopakuje.
- Plugin manifest `network.hosts` je v public source localhost-only; tajomstvá sa neukladajú do `/kv`.
- Lokalizované chyby používajú stabilné kódy (`[TUYA-1199]`, `[SAFETY-CONFIRM]`, `[DP-RANGE]`, …) so schopnosťou skopírovať originálny raw detail.

## Predpoklady

1. Hub beží na stroji dostupnom z počítača s Cindy: `solarhub serve` (default `127.0.0.1:8787`).
2. V konfigurácii hubu sú zariadenia (Deye inverter, Tuya, Shelly…).

Podrobnosti k hubu: `../solar-hub-rs/README.md`. UI a screenshoty: [`../docs/UI.md`](../docs/UI.md).

## Screenshots

- [`screenshots/dashboard-1280.png`](screenshots/dashboard-1280.png) — Web UI v2 dashboard (demo dáta)
- [`screenshots/plugin-panel-320.png`](screenshots/plugin-panel-320.png) — Cindy Energy panel (320 px)
- [`../docs/screenshots/`](../docs/screenshots/) — kompletná galéria (Overview light/dark, Devices, History, Automation, Advisor, Activity, Settings, mobile, plugin settings, OpenDesign koncept)
- [`../docs/media/showcase.gif`](../docs/media/showcase.gif) / [`showcase.mp4`](../docs/media/showcase.mp4) — 22 s walkthrough
