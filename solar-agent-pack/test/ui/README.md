# UI test suite (Playwright + axe)

Covers the Solar Hub dashboard and the Cindy plugin panel/settings pages:
responsive overflow (320/375/640/768/1280/1920), dark mode, keyboard operability,
error state and WCAG 2.2 AA axe scans (wcag2a, wcag2aa, wcag21a, wcag21aa, wcag22aa)
run on Chromium, Firefox and WebKit.

## Run

```bash
# install the tools in a throwaway folder, never in this project
mkdir -p /tmp/solar-ui && cd /tmp/solar-ui
npm init -y && npm i -D @playwright/test @axe-core/playwright
npx playwright install chromium chromium-headless-shell firefox webkit

# start the hub (tokenless, demo config with simulated devices)
solarhub --config /tmp/solarhub-demo/config.toml serve   # http://127.0.0.1:18787

# run
cd /path/to/this/folder
HUB_URL=http://127.0.0.1:18787 \
PLUGIN_DIR=/path/to/solar-agent-pack/cindy \
ARTIFACTS=/tmp/solar-ui/artifacts \
npx playwright test --config playwright.config.js
```

The plugin pages are loaded from a small static server started by the spec;
the Cindy host bridge (`/kv`, `cindy-ghost://…`, BroadcastChannel) is stubbed in
`addInitScript`, so this checks the pages, not the real Cindy host.
