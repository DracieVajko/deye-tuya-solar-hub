# Hermes

Hermes can use the hub in either of two ways.

## 1. OpenAI-compatible provider/model

- Base URL: `http://127.0.0.1:8787/v1` (add `/v1` only once)
- API key: any non-empty placeholder, or the hub bearer token if `SOLARHUB_API_TOKEN` is set
- Model: `solar-energy-advisor`
- Chat: `POST /v1/chat/completions` (non-streaming)
- Models: `GET /v1/models`

```bash
curl -s http://127.0.0.1:8787/v1/chat/completions \
  -H 'Content-Type: application/json' \
  -d '{"model":"solar-energy-advisor","messages":[{"role":"user","content":"Mám teraz dobíjať batériu?"}]}'
```

## 2. MCP server

If Hermes supports MCP stdio, add:

```json
{
  "mcpServers": {
    "solarhub": { "command": "solarhub", "args": ["mcp"] }
  }
}
```

or the HTTP endpoint `http://127.0.0.1:8787/mcp` if remote MCP is supported.

Run `solarhub integrate hermes` on the hub machine for both snippets with the
detected hub URL.
