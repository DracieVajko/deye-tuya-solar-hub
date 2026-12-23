<p align="center"><img src="assets/icon.png" alt="Deye &amp; Tuya Solar Hub" width="88"></p>

# Deye & Tuya Solar Agent Pack

AI/agent vrstva k projektu **Deye & Tuya Solar Hub**. Je to tenký klient: **nikdy nekomunikuje s
zariadeniami priamo**. Volá REST API lokálneho hubu (`solar-hub-rs`), ktorý
vlastní normalizáciu, výber zdroja, bezpečnosť a audit. Deye hybridné meniče a
Tuya smart zariadenia sú primárne zdroje; architektúra je pripravená na ďalšie
zdroje (Shelly, MQTT, HTTP/JSON, budúce konektory).

## Obsah

```
solar-agent-pack/
├── SKILL.md                    # univerzálny skill pre agentné harnessy
├── cindy/                      # Cindy plugin (ghost.json + main.js + panel + settings)
│   ├── ghost.json
│   ├── main.js
│   ├── panel.html / panel.js
│   ├── settings.html / settings.js
│   └── intro/en.md
└── mcp-configs/                # hotové konfigurácie pre MCP klientov
    ├── claude-code.json
    ├── cursor.json
    ├── opencode.json
    ├── codex.toml
    ├── claude-desktop.json / windsurf.json / generic.json
    ├── hermes.md / openclaw.md / chatgpt.md
    └── cindy.md
```

## Dve cesty integrácie

### 1. Cindy plugin (odporúčané)

Plugin **Deye & Tuya Solar Hub** (id `solar-energy-hub`, aktuálna verzia **1.0.4**, changelog v `cindy/CHANGELOG.md`) pridá:

- **Panel „Energy“** v pravom bočnom paneli s live hodnotami (PV, grid, load,
  baterka), detailnými Tuya DP ovládacími prvkami (on/off, prúd EV nabíjačky, enum/číslo) a obnovovaním každých 15 s.
- **OpenAI-compatible endpoint hubu**: `http://127.0.0.1:8787/v1` (`GET /models`, `POST /chat/completions`, non-stream) — externé OpenAI klienty vedia využiť AI poradcu hubu.
- **Settings** stránku: adresa hubu (uložená v host `/kv`) a po pripojení na hub
  aj API kľúče a cloudové prihlasovanie (Tuya `sk-` kľúč, voliteľný Tuya IoT,
  Deye Cloud App ID/Secret/e-mail/heslo/región), AI poradca (URL, **model picker** načítaný z endpointu, kľúč, reasoning effort),
  bezpečnosť (control/dry-run/cloud/allowlist/rate limit) a prehľad zariadení
  a politík. Tajomstvá sa ukladajú na stroj s hubom do jeho git-ignored `.env`
  a `config.toml`, plugin ich nikdy neukladá k sebe a API ich späť nevracia.
- **Agentné nástroje**: `energy_status`, `list_devices`, `get_device`,
  `get_energy_history`, `get_source_health`, `get_device_statistics`,
  `get_device_settings`, `list_rules`, `save_rule`, `delete_rule`,
  `ask_energy_ai`, `scan_network`, `set_device_property`, `set_device_setting`
  (posledné dve s `approval: each-call`).

Pre všetky harnessy (Claude, Codex, OpenCode, Cursor, Windsurf, Hermes, Claw, ChatGPT) slúži `solarhub integrate list` / `solarhub integrate <name> [--write]`, OpenAI-compatible endpoint `http://127.0.0.1:8787/v1`, OpenAPI `http://127.0.0.1:8787/openapi.json` a MCP `solarhub mcp` / `POST /mcp`. Detaily v `solar-hub-rs/INSTALL.md` a `mcp-configs/README.md`.

Inštalácia: zabaliť `cindy/` ako `.cindy` balík (cez Cindy Forge alebo
`ghost_forge` nástroje) a nainštalovať v Cindy. Plugin sa pripája len na
`http://127.0.0.1:8787` alebo `http://localhost:8787`; ak je hub na inom
počítači, použi MCP alebo CLI (`solarhub setup`). Settings stránka mení
`config.toml` a `.env` na stroji s hubom cez lokálne API
(`GET /api/v1/config`, `PUT /api/v1/config/{ai,safety,credentials}`); hub
zmeny hneď načíta (hot-reload). Ak je na hube nastavený `SOLARHUB_API_TOKEN`,
použi na zmeny CLI alebo API s bearer tokenom — plugin cez nešifrované HTTP
token neposiela.

### 2. MCP server (iné harnessy)

Rust binárka `solarhub` obsahuje MCP STDIO server a hub vystavuje aj HTTP MCP
endpoint (`POST http://127.0.0.1:8787/mcp`, JSON-RPC `initialize`/`tools/list`/`tools/call`):

```bash
solarhub mcp --hub http://127.0.0.1:8787
```

Konfigurácie pre Claude Code, Cursor, OpenCode aj Codex sú v `mcp-configs/`.
Read tooly sú dostupné vždy; `set_device_property` sa objaví len s
`SOLARHUB_MCP_CONTROL_ENABLED=true` a aj potom prechádza bezpečnostnou vrstvou hubu.

## Dizajn: skript na matematiku, AI na rozhodovanie

- **Hub (Rust)** robí deterministickú prácu: polling, konverzie jednostiek,
  fallback zdrojov, vyhodnotenie pravidiel, hysteresis, read-back overenie,
  ukladanie histórie. Funguje bez AI.
- **Agent (Cindy/MCP)** robí rozhodnutia vyžadujúce úsudok: interpretácia,
  návrh pravidiel, diagnostika. AI nikdy nie je v real-time riadiacej slučke.

## Bezpečnosť

- Hub je defaultne read-only; každý zápis je najprv dry run.
- Allowlist `zariadenie:príkaz`, explicitné potvrdenie, rate limit, audit.
- Grid protection, anti-islanding, firmware a raw registre sú trvalo zakázané.
- Neistý výsledok zápisu sa nikdy automaticky nezopakuje.
- Do `/kv` sa neukladajú žiadne tajomstvá (tokeny, kľúče). Ak hub vyžaduje
  bearer token, prevádzkuj ho za HTTPS reverse proxy; plugin ho cez obyčajné
  HTTP nemôže bezpečne vložiť.

## Predpoklady

1. Hub beží na stroji dostupnom z počítača s Cindy:
   `solarhub serve` (default `127.0.0.1:8787`).
2. V konfigurácii hubu sú zariadenia (Deye inverter, Tuya, Shelly…).

Podrobnosti k hubu: `../solar-hub-rs/README.md`.

## Screenshots

- `screenshots/dashboard-1280.png` — Deye & Tuya Solar Hub dashboard
- `screenshots/plugin-panel-320.png` — Cindy Energy panel (320 px)
