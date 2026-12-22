# Deye & Tuya Solar Hub — MCP / OpenAI / harness integration

All configs assume `solarhub` is on `PATH` and a hub is running locally.
`solarhub mcp` auto-detects the hub (8787 Windows/Pi, 8788 WSL) and the
installed service config. On Windows GUI apps that do not inherit your PATH,
run `solarhub integrate <harness> --write` — it writes the absolute binary path.

| File | Client | Where it goes |
|------|--------|---------------|
| `claude-code.json` | Claude Code | project `.mcp.json` (or `solarhub integrate claude-code --write`) |
| `claude-desktop.json` | Claude Desktop | `claude_desktop_config.json` |
| `codex.toml` | Codex CLI | `~/.codex/config.toml` |
| `opencode.json` | OpenCode | `~/.config/opencode/opencode.json` |
| `cursor.json` | Cursor | `~/.cursor/mcp.json` |
| `windsurf.json` | Windsurf | `~/.codeium/windsurf/mcp_config.json` |
| `generic.json` | Any MCP stdio client | merge `mcpServers.solarhub` |
| `cindy.md` | Cindy | plugin or MCP |
| `hermes.md` | Hermes | OpenAI endpoint + MCP |
| `openclaw.md` | Claw / OpenClaw | OpenAI endpoint + MCP |
| `chatgpt.md` | ChatGPT | HTTPS tunnel + OpenAPI Actions / remote MCP |

## One command per harness

```bash
solarhub integrate list              # show all harnesses + paths
solarhub integrate claude-code       # print snippet
solarhub integrate codex --write     # merge into ~/.codex/config.toml (backup first)
solarhub integrate opencode --write  # uses `opencode mcp add` or merges JSON
solarhub integrate claude-desktop --write
solarhub integrate cursor --write
solarhub integrate windsurf --write
solarhub integrate all --write       # apply all detected local configs
```

## OpenAI-compatible endpoint

Any OpenAI-style client/harness can use the hub directly:

- Base URL: `http://127.0.0.1:8787/v1` (WSL: `http://127.0.0.1:8788/v1`)
- Model: `solar-energy-advisor` (or the configured upstream model)
- API key: any non-empty placeholder, or the bearer token if configured
- `GET /v1/models`, `POST /v1/chat/completions` (non-streaming)

## OpenAPI (ChatGPT Actions / generic HTTP clients)

- Spec: `http://127.0.0.1:8787/openapi.json`
- REST: `http://127.0.0.1:8787/api/v1/...`
- HTTP MCP: `POST http://127.0.0.1:8787/mcp` (JSON-RPC `initialize` / `tools/list` / `tools/call`)

## Test without a client

```bash
printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' \
  '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"energy_status","arguments":{}}}' \
  | solarhub mcp
```
