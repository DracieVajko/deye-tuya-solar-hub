# Claw / OpenClaw

Use either the OpenAI-compatible endpoint or MCP (stdio or HTTP).

## OpenAI-compatible provider

- Base URL: `http://127.0.0.1:8787/v1`
- Model: `solar-energy-advisor`
- API key: any non-empty placeholder (or the hub bearer token if configured)

The endpoint is non-streaming and adds the current PV/grid/battery telemetry to
every answer. It is advisory only; it does not execute device commands.

## MCP server

```json
{
  "mcpServers": {
    "solarhub": { "command": "solarhub", "args": ["mcp"] }
  }
}
```

HTTP MCP: `POST http://127.0.0.1:8787/mcp` (JSON-RPC; bearer header if the hub
has a token). Point an agent at `solar-agent-pack/SKILL.md` for instructions on
using the tools safely.

`solarhub integrate claw` prints the exact snippets with your hub URL.
