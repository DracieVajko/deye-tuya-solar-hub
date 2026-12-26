# Releasing, versioning and publishing

Single project repository: `DracieVajko/deye-tuya-solar-hub`. Active development branch is the clean snapshot branch (`deye-tuya-solar-hub-clean`, pushed to `main`).

## Versioning

- Standalone hub (`solar-hub-rs/Cargo.toml`, workspace version) and Cindy plugin (`solar-agent-pack/cindy/ghost.json`) share one version: currently **1.0.10**.
- Bump both in the same change; update `solar-hub-rs/CHANGELOG.md`, `solar-agent-pack/cindy/CHANGELOG.md`, plugin `ghost.json.releaseNotes` (one language, plain text, complete change list for marketplace updates) and README references.
- Never reuse a version that was submitted to the public plugin marketplace.

## Pre-release checks

```bash
cd solar-hub-rs
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings

cd ..
# Playwright UI suite needs a demo hub on 127.0.0.1:18787
HUB_URL=http://127.0.0.1:18787 PLUGIN_DIR="$PWD/solar-agent-pack/cindy" \
  npx playwright test --config solar-agent-pack/test/ui/playwright.config.js
node solar-agent-pack/test/plugin-harness.mjs
```

Security checks: Gitleaks (tracked files + history), Semgrep, Trivy (`HIGH,CRITICAL`), cargo-audit/OSV-Scanner, and review of `SECURITY_AUDIT_REPORT.md`.

## Standalone release (GitHub)

1. Commit and push the verified change to `main`.
2. Create and push the release tag:
   ```bash
   VERSION=X.Y.Z   # same value as in solar-hub-rs/Cargo.toml and ghost.json
   git tag -a "solarhub-v$VERSION" -m "Deye & Tuya Solar Hub $VERSION"
   git push origin "solarhub-v$VERSION"
   ```
3. `.github/workflows/solarhub-release.yml` builds five targets with pinned Actions:
   `linux-x86_64`, `linux-aarch64` (Raspberry Pi), `windows-x86_64`, `macos-x86_64`, `macos-aarch64`.
   Build jobs have read-only repo permissions; a separate `release` job receives `contents: write` and publishes the archives plus `.sha256` files once.
4. Verify the release and assets with `gh release view "solarhub-v$VERSION" --repo DracieVajko/deye-tuya-solar-hub`.
5. `solarhub update` on installs verifies the required SHA-256 checksum before replacing the binary and restarting the service/tray.

## Live Raspberry Pi deployment

```bash
# build aarch64 target (CI matrix or local cross-compile)
scp solarhub <user>@<pi-host>:/tmp/solarhub-new
ssh <user>@<pi-host> "sudo install -m 755 /tmp/solarhub-new /usr/local/bin/solarhub && sudo systemctl restart solarhub"
# initial poll can take ~30–50 s on the Pi before the listener is announced
curl -s http://<pi-host>:8787/api/v1/healthz
```

Verify the embedded Web UI version/marker and that the service is `active (running)`.

## Cindy plugin release

```bash
# author source -> validate/install to the local Cindy instance
ghost_forge_pack --intent check   # or via Cindy Forge tools
ghost_forge_install({ dir: "D:/AI/Plugins/SolarAutomatizacia/solar-agent-pack/cindy" })
```

Public marketplace review uses the explicit publishing tools:

1. `ghost_contribution_prepare({ ghost_id: "solar-energy-hub", namespace: "local" })`
   — pins the exact installed package, checks blockers and `releaseNotes`.
2. `ghost_contribution_submit({ prepared_id })` — uploads and submits for review.
3. `ghost_contribution_status({ local_id })` — wait for completion; then `ghost_my_plugins` for the review result.
4. Do not reuse a submitted version; bump and re-install for any change.

Local development deployments that need a non-localhost hub URL (e.g. a Raspberry Pi over Tailscale) must add that URL to `network.hosts` in the **local author copy only** and keep the public source/marketplace manifest localhost-only. Never commit or submit private IPs/hostnames.

## Repository metadata

Keep the GitHub repository description and topics aligned with README:

- description: local-first Rust hub + Web UI + Cindy plugin/agent pack for Deye/Tuya, with REST/OpenAI/MCP, safety gate, cross-platform binaries and self-update.
- topics: `deye`, `tuya`, `solar`, `energy-hub`, `rust`, `web-ui`, `mcp`, `openai-compatible`, `raspberry-pi`, `home-automation`, `cindy-plugin`, `self-hosted`.
