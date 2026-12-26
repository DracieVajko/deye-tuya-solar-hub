# Audit, kvalita, testovanie a bezpečnostná správa — Deye & Tuya Solar Hub

> **Opakovaná kontrola 2026-12-26 (verzia 1.0.10):** Trivy 0 HIGH/CRITICAL; OSV-Scanner len `RUSTSEC-2026-0543` (`chrono` bez údržby, bez opravenej verzie);
> Semgrep 10 informatívnych nálezov (`temp_dir` v testoch, `current_exe` v aktualizácii), žiadny skutočný problém; Gitleaks v histórii 3 falošné poplachy
> (text v dokumente a verejná stránka Deye). Testované len na localhoste so simulovanými zariadeniami.

Dátum: 2026-12-22/23 · Vetva: `deye-tuya-solar-hub-clean` (sleduje `origin/main`) · HEAD auditu: `74189f7` + záverečný report commit · PUSH: **nie** (lokálne commity, bez pushu) · Aktívny pentest: **nie** (`ACTIVE_PENTEST=no`) · Jazyk: SK

## A. Executive summary

Projekt `D:/AI/Plugins/SolarAutomatizacia` (Rust hub `solar-hub-rs` + Cindy plugin/agent pack `solar-agent-pack` + Web UI + release workflow) prešiel baseline testami, hygienou, clippy/desloppify kontrolou, 3-browser UI testami a statickým bezpečnostným auditom.

- **Kritické/High zraniteľnosti v sledovanom kóde:** 0.
- **Opravené bezpečnostné/quality nálezy:** 4 (async lock scope, voliteľný update checksum, timing-safe porovnanie tokenu, CI supply-chain hardening) + 13 clippy nálezov + chýbajúce priame testy (`test health` 100 %).
- **Testy:** Rust **89/89**, Playwright **102/102** (34 testov × Chromium/Firefox/WebKit), plugin harness **11/11**, axe WCAG 2.2 AA **0 violations**.
- **Desloppify:** objective **92.8 → 94.3 %**, strict **23.2 → 23.2 %** (subjektívnych 20 dimenzií zostalo neohodnotených — váha 75 %; pozri D).
- **Zostatkové riziká:** `chrono` unmaintained advisory (bez fix verzie), lokálny `.env` a lokálna historická vetva `main` (`b4aaf2c`) obsahujú citlivé dáta mimo `origin/main` (needitované, nepushnuté), workflow pinning nebol runtime-testovaný kvôli `PUSH=no`, aktívny pentest/Docker/Nuclei/ZAP neboli dostupné alebo boli vypnuté.

## B. Scan coverage

| Nástroj / verzia | Rozsah | Výsledok |
|---|---|---|
| Gitleaks 8.30.1 (`dir`, `--redact`) | tracked snapshot (`git archive HEAD`), 2,41 MB | **0 findings** |
| Gitleaks 8.30.1 (`git`) | 49 commitov histórie všetkých lokálnych vetiev | **2 findings** — oba v lokálnom commite `b4aaf2c` (starý inicializačný commit vetvy `main`, súbor `Deye-Tuya-Energy-Hub/raw/deye/deye_home.html`); `origin/main` tento commit neobsahuje |
| Gitleaks na ignorované lokálne súbory | `.env`, `local-energy-hub/`, `archive/`, `Deye-Tuya-Energy-Hub/` | `.env` 2 generic-api-key (reálne tajomstvá, untracked); `local-energy-hub` 4 (venv/test false positives); `archive`/`Deye` 0 |
| Semgrep 1.189.0 (`p/rust`, `p/javascript`, `p/secrets`, `--metrics=off`) | workspace okrem build/vendor/ignored priečinkov | **7 INFO, 0 Medium/High/Critical**: 5× `current-exe` (self-path updater/integrácia/CLI — očakávané), 2× `temp-dir` (test fixture; `private_temp_dir` používa náhodný 0700 adresár) |
| Trivy 0.77.0 (`fs`, vuln+secret+misconfig, HIGH/CRITICAL) | workspace bez ignored `.env`/config/db/target | **0 HIGH/CRITICAL**; žiadne secrets/misconfig; 1 `Cargo.lock` (256 packages) bez CVE |
| OSV-Scanner 2.7.1 | `solar-hub-rs/Cargo.lock` | 1 advisory: `RUSTSEC-2026-0543` (`chrono 0.4.46`, unmaintained, 0 CVSS, bez fix verzie) |
| cargo-audit 0.23.0 | Cargo.lock (256 deps) | rovnaký 1 warning `RUSTSEC-2026-0543` (allowed warning; žiadne vulnerability) |
| Cargo clippy (rustup 1.100.1) | `--workspace --all-targets -- -D warnings` | **0 warnings / exit 0** (po opravách) |
| Cargo test | workspace | **89/89 passed** (44 connectors + 20 core + 25 hub) |
| Playwright 1.66.1 + axe | Web UI + plugin panel/settings, 3 browsery | **102/102 passed**; axe tagy `wcag2a,wcag2aa,wcag21a,wcag21aa,wcag22aa` 0 violations; overflow 375/390/640/768/1280/1920 + RTL; plugin 320/390 |
| Plugin harness | `test/plugin-harness.mjs` | **11/11 passed** |
| Dynamické lokálne overenie | `http://127.0.0.1:18787` iba localhost | bezpečnostné hlavičky prítomné (CSP, X-Content-Type-Options, X-Frame-Options DENY, Referrer-Policy, Permissions-Policy); žiadne deštruktívne skúšky |
| Aktívny pentest / ZAP / Nuclei / Docker | — | **nespustené**: `ACTIVE_PENTEST=no`, Docker chýba, `nuclei`/`zaproxy` nie sú nainštalované |
| `scripts/testing-suite-on-demand.sh` | — | v tomto prostredí sa nenašiel; použité natívne Playwright/Rust testy |

**Vylúčené z Desloppify/Semgrep/Trivy:** `solar-hub-rs/target`, `.git`, `node_modules`, `local-energy-hub`, `archive`, `Deye-Tuya-Energy-Hub`, `solar-hub-rs/solarhub.db*`, `.venv`, `.desloppify`, `.claude` (build/vendor/ignored historické alebo lokálne dáta; žiadne z nich nie sú tracked v aktuálnom snapshot).

## C. Findings summary

| Severity | Initial | Fixed | Remaining |
|---|---|---|---|
| Critical | 0 | 0 | 0 |
| High | 0 | 0 | 0 |
| Medium | 2 | 2 | 0 |
| Low | 3 | 2 | 1 |
| Informational | 3 | 1 | 2 |

## D. Detailed findings

### SEC-2026-001 — Async lock guardy držané cez `.await` (Medium) — **FIXED**
- **Lokácia:** `solar-hub-rs/crates/solar-connectors/src/tuya/cloud.rs` (`bearer_request`), `solar-hub-rs/crates/solar-hub/src/engine.rs` (`refresh_devices`).
- **Problém:** `bearer_request` držal `tokio::sync::Mutex` guard počas `tokio::time::sleep` (deadlock/latency coupling pri súbežných čítaniach). `refresh_devices` držal `RwLock` write guardy (`devices`, `device_owner`) cez MQTT `await` publikovanie, čo blokovalo čítače a predlžovalo write lock.
- **Fix:** Tuya pacing najprv pod zámkom rezervuje časový slot (`Instant`) a spí mimo zámku; `refresh_devices` aktualizuje mapy pod zámkom, potom ich uvoľní a MQTT publikuje z naklonovaného zoznamu.
- **Verifikácia:** `cargo clippy -- -D warnings` 0; `cargo test --workspace` 89/89; desloppify `rust_async_locking` nález zmizol po rescane.

### SEC-2026-002 — Update bez povinného SHA-256 checksumu (Medium) — **FIXED**
- **Lokácia:** `solar-hub-rs/crates/solar-hub/src/update.rs`.
- **Problém:** pri chýbajúcom `.sha256` assete updater iba varoval a nainštaloval neoverený archív; integrita závisela od HTTPS.
- **Fix:** updater teraz chýbajúci checksum odmietne (`release has no ...sha256; refusing to install an unverified update`), rovnako odmietne neplatný/mismatch; pridaný test `checksum_verification_accepts_matching_and_rejects_mismatch`; `INSTALL.md` aktualizované.
- **Verifikácia:** Rust testy 89/89 (vrátane nového testu); `cargo clippy` 0.

### SEC-2026-003 — Nestabilné porovnanie bearer tokenu (Low) — **FIXED**
- **Lokácia:** `solar-hub-rs/crates/solar-hub/src/api.rs` (`auth` middleware).
- **Problém:** porovnanie `provided == expected` nie je timing-safe.
- **Fix:** pridaná `constant_time_eq` (dĺžka + XOR akumulátor) a test `bearer_compare_is_constant_time_equivalent`.
- **Verifikácia:** testy 89/89; clippy 0.

### SEC-2026-004 — Nepinované GitHub Actions + široké `contents: write` (Low supply-chain) — **FIXED**
- **Lokácia:** `.github/workflows/solarhub-release.yml`.
- **Problém:** akcie použité cez mutable tagy (`@v4`, `@stable`, `@v2`), workflow mal `contents: write` pre všetky build joby a každý job zverejňoval release zvlášť (race/Supply-chain riziko).
- **Fix:** všetky akcie pinované na konkrétne SHA (`checkout@11d5960a…`, `upload-artifact@ea165f8d…`, `download-artifact@d3f86a10…`, `rust-toolchain@e3de266d…`, `action-gh-release@3bb12739…`), top-level `permissions: contents: read`; build joby `actions: write` + `contents: read`; samostatný `release` job s `contents: write` + `actions: read`, ktorý sťahuje artifacty a publikuje raz. YAML syntakticky overený (`build`, `release`).
- **Poznámka:** keďže `PUSH=no`, finálna podoba workflow nebola po úprave spustená na GitHube; predchádzajúca oprava (Package env/hash + macOS cross-target + ico) bola overená behom **51192582154 — 5/5 jobov success**.

### SEC-2026-005 — Lokálne tajomstvá v ignorovaných súboroch a lokálnej histórii (Low, **REMAINING / report only**)
- **Lokácia:** `solar-hub-rs/.env` (untracked, gitignored; 2× generic-api-key), lokálna vetva `main` (`b4aaf2c`) obsahuje starý `Deye-Tuya-Energy-Hub/raw/deye/deye_home.html` s 1 secret-like hodnotou; `archive/...` kópia.
- **Stav:** aktuálny tracked snapshot a `origin/main` sú čisté (Gitleaks 0). Podľa pravidiel sa hodnoty neuvádzajú, nerotujú sa a história sa neprepisuje. Odporúčanie: ak bol starý lokálny `main` alebo `.env` niekedy zdieľaný, rotovať príslušné kľúče; lokálnu vetvu `main` nemažte bez potvrdenia.
- **Verifikácia:** `git branch -r --contains b4aaf2c` → prázdne; Gitleaks tracked 0.

### Informational (accepted / documented)
- **INFO-1 Semgrep `current-exe` ×5:** `api.rs`, `integrate.rs`, `update.rs` — ide o self-path aktuálneho binárneho súboru na update/integráciu/CLI, nie o vstup od útočníka; ponechané.
- **INFO-2 Semgrep `temp-dir` ×2:** `config.rs:801` je testovací fixture; `update.rs:196` používa `private_temp_dir` s náhodným názvom a `0700` na Unixe (mitigované).
- **INFO-3 `RUSTSEC-2026-0543` / OSV `chrono` 0.4.46 unmaintained:** žiadne CVE, bez dostupnej fix verzie; odporúčané sledovať náhradu/migráciu, nie blind upgrade.
- **INFO-4** Historické `Deye-Tuya-Energy-Hub/`, `archive/`, `local-energy-hub/` sú lokálne ignorované, netracked; ponechané (pravidlo nezasahovať do užívateľských/untracked dát).

## E. Changes implemented

- **Bezpečnosť:** async lock scope fix (`tuya/cloud.rs`, `engine.rs`), fail-closed update checksum (`update.rs`), constant-time auth (`api.rs`), CI workflow pinning + least-privilege/split release.
- **Kvalita / clippy:** `deye/cloud.rs` type aliases, `deye/settings.rs` `with_capacity` + allow s odôvodnením, `registry.rs` odstránený nepoužívaný rekurzívny parameter, `tuya/cloud.rs` collapsible if, `agent.rs` `sort_by_key` + zjednodušené vetvy, `integrate.rs` return/format cleanup, `main.rs` collapsible if, `mcp.rs` borrow, `setup.rs` zjednodušený `Ok(...?)`, `safety.rs` test inicializácia.
- **Testy:** pridané testy do `solar-connectors/src/lib.rs`, `solar-hub/src/main.rs`, `api.rs`, `update.rs`; Playwright config rozšírený na **Chromium/Firefox/WebKit**, overflow test pridaný 375 px; WebKit `Load failed` lokalizácia opravená v `web/index.html`.
- **Dokumentácia/hygiena:** `.editorconfig`, `.gitignore` (`test-artifacts/`, `*.tmp`, `*.temp`), odstránený odkaz na neexistujúci `docs/NETWORK_NOTES.md`, presná cesta `deploy/windows/install-service.ps1`, nový `docs/notes/audit-2026-12-22.md`, aktualizovaný `UI_TEST_REPORT.md`.
- **Žiadne sledované súbory neboli zmazané/renamované**; žiadne užívateľské/untracked súbory neboli odstránené. `.desloppify/` je gitignored lokálny state; `.claude/` vytvorený `update-skill` bol odstránený z projektu.

## F. Remaining risks

1. **Lokálne tajomstvá mimo tracked/remote:** `.env` a historická lokálna vetva `main` (`b4aaf2c`) — needitované, nepushnuté; ak boli zdieľané, rotovať kľúče. (Bez zverejnenia hodnôt.)
2. **`chrono` RUSTSEC-2026-0543** — unmaintained advisory bez fix verzie; sledovať.
3. **Workflow po pinningu/splite** nebol runtime-testovaný kvôli `PUSH=no`; pred pushom odporúčam `workflow_dispatch` skúšku.
4. **API token na Pi:** hub na Pi je bez `hub.api_token` (Tailscale boundary); voliteľne nastaviť token/SEC-2026-006 z predošlého auditu.
5. **Aktívny pentest** (Strix/Shannon/XBOW/PentestGPT) a ZAP/Nuclei neboli spustené (`ACTIVE_PENTEST=no`, chýbajúce nástroje/Docker).
6. **Subjektívne hodnotenie Desloppify** (20 dimenzií) nebolo dokončené; strict score preto zostáva nízke (23.2).
7. **Manual screen-reader / fyzický 200% zoom / reálne macOS zariadenie** neboli manuálne testované; automatizované 3-browser + width/axe testy prešli.

## G. Verification

- `cd solar-hub-rs && cargo test --workspace` → **89 passed** (44 connectors + 20 core + 25 hub; 0 failed).
- `PATH="$HOME/.cargo/bin:$PATH" cargo clippy --workspace --all-targets -- -D warnings` → **exit 0, 0 warnings**.
- `cargo fmt --all -- --check` → **exit 1, 249 diffov** (existujúci štýl; hromadný reformát sa zámerne neaplikoval — cosmetic/rozsiahly diff; uvedené ako pre-existing).
- `HUB_URL=http://127.0.0.1:18787 PLUGIN_DIR=... npx playwright test` → **102 passed** (Chromium 34, Firefox 34, WebKit 34; 3.0 min).
- `node solar-agent-pack/test/plugin-harness.mjs` → **11/11 PASS**.
- Gitleaks tracked snapshot → **0 leaks**; Gitleaks git history → 2 v lokálnom `b4aaf2c` (mimo `origin/main`).
- Semgrep (`p/rust`, `p/javascript`, `p/secrets`) → **7 INFO, 0 actionable**.
- Trivy fs HIGH/CRITICAL → **0**; cargo-audit/OSV → len chrono unmaintained.
- Lokálne HTTP hlavičky na `127.0.0.1:18787` → CSP + všetky hardening hlavičky prítomné.
- Desloppify (baseline → post-fix): objective **92.8 → 94.3 %**; strict **23.2 → 23.2 %** (20 subjective dimenzií unassessed; 109 open issues prevažne future-proofing/structural/string_error/boilerplate; `rust_async_locking` a `test_coverage` vyriešené). Desloppify reported `tool_failed_unparsed_output` pre cargo clippy/check/rustdoc v jeho subprocesse, hoci natívny cargo clippy/test prešli.

## H. Recommendations

1. Pred `git push` spustiť workflow_dispatch na overenie pinned/split release workflow.
2. Zvážiť rotáciu kľúčov, ak sa lokálny `.env` alebo starý lokálny `main` (`b4aaf2c`) dostali mimo dôveryhodný počítač; lokálnu vetvu nemažte bez potvrdenia.
3. Sledovať `chrono` advisory a naplánovať migráciu, keď bude dostupná náhrada.
4. Voliteľne nastaviť `hub.api_token` na Pi a v Cindine/UI.
5. Ak je potrebný vyšší Desloppify strict score, dokončiť `desloppify review --prepare` subjektívne dimenzie (20 packetov) a importovať ich; bez toho strict zostáva 23.2.
6. Pred ďalším release zvážiť manuálny screen-reader a 200% zoom pass; automatizované gate sú zelené.
