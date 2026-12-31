# Bezpečnostný audit — 2026-12-31 (verzia 1.0.13)

Vetva `chore/maintenance-2026-12-31` z `origin/main` (`37ed53f`). Len statická analýza a
dynamické overenie proti vlastnej kópii hubu na `127.0.0.1:18799` (dočasný dátový priečinok,
bez zariadení a bez prihlasovacích údajov). Živý hub na 8787 sa nevolal. Žiadna aktívna exploatácia.
Staršia správa z 2026-12-22/26 je v `../SECURITY_AUDIT_REPORT.md`.

## Nástroje

| Nástroj | Výsledok |
|---|---|
| Gitleaks (`dir` + história `origin/main`, `--redact`) | 1 nález `generic-api-key` v `docs/prompts/AGENT-INTEGRATION-EXPANSION-PROMPT.md:18`: slovenský text, falošný poplach |
| Semgrep `p/security-audit` + `p/rust` | 12 INFO (7× `current-exe`, 5× `temp-dir`), bez skutočného problému |
| OSV-Scanner | 1: `RUSTSEC-2026-0543` (`chrono` bez údržby, bez opravenej verzie) |
| cargo-audit | nespustený: advisory DB sa nedala stiahnuť z GitHubu (sieť) |
| Manuálne review | API auth/CSRF/CORS/Host, ovládanie zariadení, MCP, updater, CI oprávnenia |

## Nálezy

| ID | Závažnosť | Miesto | Problém | Stav |
|---|---|---|---|---|
| S1 | High | `api.rs` (všetky endpointy) | Bez `hub.api_token` (predvolené) nekontroloval hub hlavičku Host. Cudzia stránka mohla cez **DNS rebinding** čítať dáta a ovládať zariadenia, meniť konfiguráciu aj spustiť aktualizáciu (kontrola `same_origin` pri rebindingu prejde). | **Opravené**: `browser_guard` bez tokenu prijme len Host = IP adresa, `localhost` alebo `hub.host`, inak 421. Overené: `Host: evil.example` → 421 |
| S2 | Medium | `api.rs` `pvgis_refresh`, WebSocket | Cross-site POST bez tela (formulár) a cross-site WebSocket (únos telemetrie) neboli blokované, keď chýba token. | **Opravené**: zápisy a WebSocket s cudzím `Origin` → 403. Overené: POST/WS z `https://evil.example` → 403, rovnaký origin → 200/101 |
| S3 | Medium | `api.rs` `mcp_http` | Adresu hubu pre MCP nástroje skladal z hlavičky Host požiadavky. Podvrhnutý Host mohol poslať API token hubu na iný server (SSRF/únik tokenu). | **Opravené**: adresa sa berie z konfigurácie (`loopback_base`) |
| S4 | Low | `update.rs` `download_bytes` | curl/reqwest mohli pri presmerovaní prejsť na HTTP. | **Opravené**: `--proto =https --proto-redir =https`, `https_only(true)` a odmietnutie URL bez `https://` |
| S5 | Medium | `update.rs` | Aktualizácia sa overuje len SHA-256 súborom z toho istého GitHub releasu: chráni pred poškodením, nie pred kompromitovaným releasom/účtom. Chýba podpis (napr. minisign/ed25519 s verejným kľúčom v binárke). | **Otvorené** — rozhodnutie používateľa (správa podpisového kľúča) |
| S6 | Info | `Cargo.lock` | `chrono` RUSTSEC-2026-0543 (unmaintained) | Otvorené, bez opravenej verzie |
| S7 | Info | CORS | Žiadna CORS vrstva → prehliadač cudzím originom JSON odpovede nesprístupní; JSON POST vyžaduje preflight. | OK |

Overené ako v poriadku: bearer token sa porovnáva v konštantnom čase; hub odmietne štart na
ne-loopback adrese bez tokenu; MCP ovládacie nástroje vyžadujú `SOLARHUB_MCP_CONTROL_ENABLED`,
`confirm` a bezpečnostný allowlist; archív aktualizácie sa kontroluje na `..`/absolútne cesty;
CI workflowy majú minimálne `permissions`.

Poznámka: pri prázdnom tokene sa hub teraz musí otvárať cez IP adresu, `localhost` alebo
názov uvedený v `hub.host`. Pri použití iného DNS mena (napr. `solarhub.lan`) treba nastaviť
`hub.host` alebo `hub.api_token`.

Regresné testy: `api::tests::{rebinding_hosts_are_refused_and_direct_hosts_pass,
cross_site_origin_is_detected, mcp_base_ignores_request_host}`, `update::tests::refuses_plain_http_downloads`.
