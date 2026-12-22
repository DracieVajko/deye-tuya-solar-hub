# ChatGPT (web / desktop custom GPT)

ChatGPT cannot reach `127.0.0.1` directly. Expose the hub over HTTPS first:

```bash
cloudflared tunnel --url http://127.0.0.1:8787
# or: tailscale funnel 8787
```

Then in the GPT Actions editor import:

```
https://<your-tunnel>/openapi.json
```

The spec covers read-only energy overview, devices, telemetry, settings,
history, source health and `POST /api/v1/ai/ask` / `POST /v1/chat/completions`.
Use bearer authentication if `SOLARHUB_API_TOKEN` is set.

If your ChatGPT plan supports remote MCP connectors, add
`https://<your-tunnel>/mcp` instead.

Keep device-command endpoints off the public tunnel or protect them with a
strong bearer token and the hub's allowlist/confirmation settings.

`solarhub integrate chatgpt` prints these steps with your local URL.
