# Agent prompts — expand Solar Hub to more brands & smart-device ecosystems

Copy the prompt you need into your coding agent (OpenCode, Claude Code, Codex, Cindy, …).
Replace `{{...}}` placeholders before sending. Read
[`docs/EXPERIMENTAL-INTEGRATIONS.md`](../EXPERIMENTAL-INTEGRATIONS.md) with the agent — the
prompts reference it.

**Slovensky (rýchly návod):**

- **Prompt 0** — hlavný prompt pre jedného/orchestrátora agenta: prejde katalóg v
  `docs/EXPERIMENTAL-INTEGRATIONS.md`, vyberie ciele a rozdelí prácu.
- **Prompt A (Research)** — pre každý brand/aplikáciu (napr. `TARGET=Growatt`, `TARGET=Tapo`)
  spraví len prieskum a napíše dossier `docs/integrations/research/<slug>.md` (aké API / LAN
  protokoly / bridge / grabber, auth, rate limity, riziká, odhad).
- **Prompt B (Implement)** — implementuje konektor podľa hotového research dokumentu.
- **Prompt C (Web grabber)** — keď nie je žiadne API: navrhne/implementuje experimental
  read-only grabber (HTTP replay alebo headless profil) s pravidlami v §5 dokumentácie.
- **Prompt D (Reviewer)** — skontroluje výsledok (bezpečnosť, tajomstvá, mapovanie metrík, testy).

**Vždy použi blok „Hard rules“ nižšie** — vlož ho na začiatok alebo koniec každého promptu.

---

## Hard rules (paste with every prompt)

```text
HARD RULES — obey even if not repeated:
1. Work only inside the project workspace. Never delete user files or unrelated changes.
2. Own-account / own-hardware only. Never bypass authentication, 2FA, captcha, anti-bot,
   paywalls, DRM or rate limits. If a vendor blocks automation, stop and report.
3. Never print, commit, log or place real secrets (passwords, API keys, tokens, cookies,
   local keys, serial numbers of private sites, LAN/Tailscale IPs, personal e-mails) in code,
   config examples, fixtures, docs, commits or chat output. Use env-var references
   (${VENDOR_TOKEN}) and redacted placeholders. Secrets belong in git-ignored .env only.
4. Read-only by default. Any write/control path requires explicit user approval and must use
   the hub safety gate (allowlist, dry-run, confirmation, rate limit, audit). Experimental
   grabber transports MUST NOT implement command().
5. Do not install new dependencies unless necessary; prefer existing crates/APIs already in
   the workspace (reqwest, serde_json, tokio, axum, chrono, ...). If a new dependency is
   truly required, justify it, check license and pin a compatible version.
6. Every change must keep `cargo test --workspace` and `cargo clippy --workspace --all-targets`
   green. Never delete or weaken tests to pass.
7. Do not invent vendor endpoints, register addresses or field names. Mark anything
   unverified as "unverified — needs live test" and cite where it came from.
8. Prefer the lowest-cost integration tier: T0 local protocol > T1 official cloud API >
   T2 local bridge (Home Assistant / MQTT / evcc) > T3 web grabber > T4 OCR.
9. Keep canonical metric units/signs: grid_power positive = import, negative = export;
   battery_power positive = discharge, negative = charge; power W, energy kWh, SOC %.
10. Report honestly: what was verified, what was not, what is blocked and why.
```

---

## Prompt 0 — Master expansion prompt (one agent or orchestrator)

```text
You are a senior integration engineer working on Deye & Tuya Solar Hub
(workspace: D:/AI/Plugins/SolarAutomatizacia or {{WORKSPACE}}).

Goal: expand Solar Hub beyond Deye/Sunsynk and Tuya to cover (a) other smart-device
ecosystems similar to Tuya and (b) as many inverter / ESS / battery / energy-meter brands
as possible — using whatever path is realistic: direct local protocol, official cloud API,
local bridge (Home Assistant / MQTT / evcc), or — only as a last resort — an experimental
read-only web grabber with the user's own account.

Start by reading:
- docs/EXPERIMENTAL-INTEGRATIONS.md  (catalogue, tiers, grabber design, guardrails, DoD)
- docs/prompts/AGENT-INTEGRATION-EXPANSION-PROMPT.md  (hard rules + per-target prompts)
- solar-hub-rs/crates/solar-connectors/src/lib.rs  (DeviceConnector trait)
- solar-hub-rs/crates/solar-core/src/config.rs  (TransportConfig enum)
- solar-hub-rs/crates/solar-core/src/metric.rs  (canonical metrics)
- solar-hub-rs/docs/CONFIG_REFERENCE.md, CAPABILITIES.md, POLICIES.md

Tasks:
1. Inspect the catalogue and current implementation state; produce a short gap analysis
   (which targets already exist, which are cheap wins, which are hard).
2. Propose a batch of next targets ordered by leverage/effort. Prefer generic enablers
   (generic Modbus profile connector, Home Assistant bridge, MQTT subscriber connector,
   HTTP poller upgrade) over one-off brand hacks when they unlock more brands.
3. For every chosen target, run the Research flow (Prompt A) first, save the dossier under
   docs/integrations/research/<slug>.md, then implement only approved/low-risk ones with
   Prompt B (or Prompt C for grabbers).
4. Keep each target as a separate coherent commit with message
   "feat(connector): <vendor> <tier> integration". Do not mix unrelated refactors.
5. Update docs/EXPERIMENTAL-INTEGRATIONS.md status table (mark what is now implemented,
   link research docs) and CHANGELOG/config reference as needed. Do not bump the project
   version unless the user asks for a release.
6. Never wait for the user mid-run unless an action is destructive/irreversible or needs
   credentials you cannot obtain. Note decisions and blockers in
   docs/integrations/research/_status.md.

Output at the end (short, max 40 lines): targets researched, targets implemented (files,
tests, verification commands/results), targets blocked and why, recommended next 5.
```

---

## Prompt A — Research dossier (per target, read-only, fast)

```text
Target: {{TARGET}}            (e.g. Growatt, Solax, Victron, Fronius, GoodWe, Huawei,
                               SolarEdge, Enphase, SMA, Kostal, Sungrow, FOXESS, Sofař,
                               Solis, LuxPower/EG4, Tesla Powerwall, EcoFlow, Anker,
                               Shelly Gen2, eWeLink/SONOFF, TP-Link Tapo/Kasa, Meross,
                               SwitchBot, Aqara/Mi Home, Zigbee2MQTT, Tasmota/ESPHome,
                               Home Assistant, evcc, HomeWizard P1, Eastron SDM, ...)
Kind: {{DEVICE_OR_APP}}       (inverter / battery / smart device ecosystem / meter / bridge)
Workspace: {{WORKSPACE}}      (default D:/AI/Plugins/SolarAutomatizacia)

Read docs/EXPERIMENTAL-INTEGRATIONS.md and the Hard rules first. Do NOT change production
code in this mode — research and write one document only.

Research steps:
1. Identify the vendor/ecosystem, models/series relevant to home energy (PV, battery,
   grid, load, power/energy sensors, switches, plugs, EV chargers).
2. Look for, in order of preference:
   T0 local: Modbus TCP/RTU register maps / SunSpec, Solarman V5, vendor LAN protocols,
      local REST/JSON APIs, MQTT topics, serial/BLE protocols, P1/DSMR.
   T1 cloud: official open API docs (OAuth/API key/token), rate limits, data delay,
      endpoints for real-time power and daily energy, write endpoints if any.
   T2 bridge: Home Assistant core/custom integration, Zigbee2MQTT, evcc, ioBroker, openHAB,
      Node-RED, python/go community libraries — note how they authenticate and parse.
   T3 grabber: if nothing else exists, document the vendor web/app JSON endpoints (capture
      from XHR) or what the headless flow would need. Never include real tokens/cookies.
3. Use web search/fetch. Prefer primary docs + official repos; community repos are useful
   for register maps/protocol details — flag them as community-verified vs official.
4. Record concrete details: base URLs/paths, auth flow, request/response field names and
   units, sign conventions, register addresses & scaling, min poll interval, quirks
   (2FA, cloud delay, regional hosts, firmware differences, local key per device).
   If you cannot verify something without hardware, write "unverified — needs live test".

Write docs/integrations/research/<slug>.md with:
- Header: target, kind, date, tier recommendation, confidence (high/medium/low), effort (S/M/L)
- Capability matrix: what data can be read (pv_power, battery_soc, battery_power,
  grid_power, load_power, energy_*_today/total, switches, settings) and via which path
- T0/T1/T2/T3 option table (method, auth, endpoints/registers, rate limits, notes)
- Recommended implementation: transport kind name, config.toml example (redacted), mapping
  table vendor field/register → canonical metric → unit/scale/sign
- Safety: read-only? writes possible? risks & ToS notes
- Test plan: fixtures to capture (sanitized), unit tests, live smoke check
- Open questions / what needs the user's hardware to confirm
- Sources list with URLs

Then append one row per target to docs/integrations/research/_status.md:
| target | tier | recommendation | effort | confidence | doc |
Do not modify other files. Report the path and a 5-line summary.
```

---

## Prompt B — Implement connector (after a dossier exists)

```text
Target: {{TARGET}}
Research dossier: docs/integrations/research/{{SLUG}}.md   (read it fully first)
Tier to implement: {{TIER}}   (T0 local / T1 cloud / T2 bridge)
Workspace: {{WORKSPACE}}      (default D:/AI/Plugins/SolarAutomatizacia)

Read docs/EXPERIMENTAL-INTEGRATIONS.md and the Hard rules first.

Deliverables:
1. Config: new variant(s) in TransportConfig (solar-hub-rs/crates/solar-core/src/config.rs)
   with sensible serde defaults, snake_case kind name, and a short doc comment.
   Secrets are strings filled from config/env (never hardcoded defaults).
2. Connector: new module solar-hub-rs/crates/solar-connectors/src/<vendor>/
   implementing DeviceConnector:
   - kind() short family name, source() Local or Cloud or Mqtt
   - devices(): stable device ids/names/kinds, capabilities, online state
   - read(): side-effect-free, returns canonical metrics with correct units & signs
     (grid_power + = import, battery_power + = discharge), skip missing fields.
   - health(): online/degraded/offline with clear message and latency.
   - settings()/query(): only if the dossier confirms read-only endpoints (TOU, stats).
   - command(): return ConnectorError::Unsupported("...") unless the user explicitly
     approved writes — if writes are approved they still go through the hub safety gate.
   - Timeouts, retry with backoff on transient errors, no tight loops, no token logging.
3. Registry wiring in solar-connectors/src/registry.rs (+ any hub config_api/api/UI hook
   needed for credentials, following existing Deye/Tuya patterns).
4. Tests:
   - sanitized fixture tests (no real secrets/PII) for parsing, scaling, sign, missing
     field, error/401 payload;
   - contract test for devices()/read()/health() using fixtures or a local mock server;
   - if the transport is Modbus, golden register tests.
5. Docs: update solar-hub-rs/docs/CONFIG_REFERENCE.md (new kind + example), add a mapping
   table to docs/integrations/<slug>.md or the research doc, update
   docs/EXPERIMENTAL-INTEGRATIONS.md status table.
6. Verify: `cd solar-hub-rs && cargo test --workspace && cargo clippy --workspace --all-targets`
   (fix all warnings you introduced). If UI/settings changed, run the relevant plugin/UI
   tests. Do not bump versions unless asked.

Constraints: no new crates without justification; no secrets in repo; read-only default;
keep diffs scoped to the target; one coherent commit "feat(connector): <vendor> <tier>".

Report: files changed, tier, metrics supported, tests run + results, what remains
unverified without real hardware, follow-up work.
```

---

## Prompt C — Experimental web grabber (no API available)

```text
Target: {{TARGET}}            (vendor portal / app, e.g. some inverter cloud portal or
                               smart-device app with no documented API and no bridge)
Workspace: {{WORKSPACE}}      (default D:/AI/Plugins/SolarAutomatizacia)
Mode: {{http | headless | profile-only}}   (default: http replay if possible)

Read docs/EXPERIMENTAL-INTEGRATIONS.md §5 (grabber design, guardrails) and the Hard rules.

Rules specific to grabbers:
- Own account only, read-only, opt-in. Never bypass 2FA/captcha/anti-bot or vendor
  protections. If blocked, stop and report the blocker; do not try to circumvent.
- Never put real credentials, cookies, tokens or private IDs in code/fixtures/docs.
  Config references env vars (${VENDOR_USER}, ${VENDOR_PASS}); tokens cached outside the repo
  with restrictive permissions and never logged.
- Respect vendor rate limits: default poll >= 300 s, honour Retry-After, exponential backoff
  with jitter, fail fast on 401/403 and set health "session expired — re-login needed".
- The transport MUST NOT implement command() (return Unsupported).
- Keep the grabber in solar-connectors/src/grabber/ (feature/module isolated from existing
  connectors); extraction rules live in versioned vendor profile files, not hardcoded Rust.

Tasks:
1. Write docs/integrations/research/{{SLUG}}.md describing login flow, the XHR/JSON
   endpoints (or headless steps + selectors), field names, units, staleness and ToS risk.
2. Implement the `web_grabber` experimental transport per §5.2 draft config (adapt names
   if a better design is found and document it). If `headless` is requested and the runtime
   is unsuitable for Raspberry Pi ORM, implement `http`/`cookies_file` first and document
   headless as optional.
3. Sanitized fixtures + unit tests for the extraction profile: happy path, missing field,
   unit scaling, sign inversion, stale timestamp, 401/expired session, rate-limit (429).
4. Health + error messages must be actionable and never leak tokens/cookies.
5. Update CONFIG_REFERENCE.md and EXPERIMENTAL-INTEGRATIONS.md status. Do not bump version.

Verify: cargo test --workspace; cargo clippy --workspace --all-targets.
Report: profile format, supported metrics, how the user obtains a session, guardrails
implemented, tests, known breakage risks.
```

---

## Prompt D — Reviewer / verifier (after A/B/C)

```text
Review the changes made for target {{TARGET}} in workspace {{WORKSPACE}} against
docs/EXPERIMENTAL-INTEGRATIONS.md and the Hard rules. Be skeptical; verify with commands,
not by trusting the description.

Checklist:
1. Secrets: scan the diff, fixtures, docs and log strings for passwords, API keys, tokens,
   cookies, local keys, real site/device serials, LAN/Tailscale IPs, personal e-mails.
2. Safety: read-only default; command() unsupported for experimental/grabber transports;
   writes (if any) go through the hub safety gate; no auth bypass, no captcha/anti-bot
   circumvention; rate limits and backoff respected; 401/429 handled.
3. Data correctness: canonical units and sign conventions (grid + = import, battery + =
   discharge), missing fields skipped (not 0), timestamps/staleness handled, `other`
   fallback preserves source_metric.
4. Robustness: timeouts, no panics/unwrap on network/JSON, balanced error messages that
   don't leak secrets, health state clear.
5. Code quality: follows existing crate structure (TransportConfig, registry, module
   layout), no unnecessary dependencies, scoped diff, docs/config reference updated.
6. Tests: sanitized fixtures, meaningful assertions, contract tests; run
   `cargo test --workspace` and `cargo clippy --workspace --all-targets` and report actual
   results. Never accept deleted/weakened tests.

Output: severity-ordered findings (Critical / High / Medium / Low) with file:line and a
concrete fix; then a short verdict: ship / ship with fixes / needs rework.
```

---

## Example usage

```text
# Research 8 targets in parallel (one agent each, same Prompt A with different TARGET):
TARGET=Growatt   KIND=inverter
TARGET=Victron   KIND=inverter_or_battery
TARGET=Fronius   KIND=inverter
TARGET=Solax     KIND=inverter
TARGET=Tapo      KIND=smart_device_ecosystem
TARGET=eWeLink   KIND=smart_device_ecosystem
TARGET=SwitchBot KIND=smart_device_ecosystem
TARGET=HomeAssistant KIND=bridge

# Then implement the best ones from docs/integrations/research/_status.md with Prompt B/C.
```
