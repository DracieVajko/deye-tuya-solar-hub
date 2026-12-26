# AI advisor — local LLM or hosted API

The hub can ask an AI model to interpret the current energy state. It uses the
standard OpenAI-compatible `/chat/completions` shape, so it works with:

| Provider | `base_url` |
|----------|-----------|
| LM Studio (verified live) | `http://127.0.0.1:1234/v1` |
| Ollama | `http://127.0.0.1:11434/v1` |
| llama.cpp server | `http://127.0.0.1:8080/v1` |
| Any hosted OpenAI-compatible API | provider URL ending in `/v1` |

## Configure

Via `solarhub setup` → menu 6 (AI advisor), or in `config.toml`:

```toml
[ai]
enabled = true
base_url = "http://127.0.0.1:1234/v1"
model = "google/gemma-4-e4b"   # from GET /v1/models
api_key = "${LLM_API_KEY}"      # leave empty for local models
timeout_secs = 120
max_tokens = 900                # reasoning models need more room
```

The hub hot-reloads `config.toml` and `.env` (watcher), so enabling or changing
the model does not need a restart.

## What gets sent

Only the current state, never credentials:

- every metric in the overview: `metric: value unit (fresh|STALE, source)`
- the device list: name, id, kind, online/offline (can be turned off per
  request with `include_devices: false`)
- the user's question
- a fixed read-only system prompt telling the model not to invent readings and
  to suggest actions, never execute them

The answer is **advice only**. Nothing the model says changes a device; real
writes still go through the safety gate (allowlist, confirmation, audit).

## Sourced knowledge

`skills/pv-optimization-sources.md` holds short topics about panels, optimizers, dirt, battery care, inverter modes, EV charging, hot water, heat pumps and smart plugs. Every topic links to its sources. The advisor gets at most three topics that match the question, together with the described PV system, so small local models keep enough room. Other agents read the same text from `GET /api/v1/ai/knowledge?q=...` or with the MCP tools `get_solar_knowledge` and `get_pv_system`.

To add a fact, add or extend a `## id: Title` section with a `Keywords:` line (word beginnings, lower case, no accents; `ev=` asks for the whole word) and a link to the source. A test refuses topics without a source.

## Use

```bash
# REST (hub running)
curl -X POST http://127.0.0.1:8787/api/v1/ai/ask \
  -H 'Content-Type: application/json' \
  -d '{"question":"Is the home exporting solar power right now?"}'

# CLI (calls the running hub)
solarhub ask "Should I run the boiler now?"

# status (no key is ever returned)
curl http://127.0.0.1:8787/api/v1/ai/status
```

- MCP tool: `ask_energy_ai` (`question?`, `include_devices?`)
- Cindy plugin tool: `ask_energy_ai`

## Verified live (2026-12-21)

- LM Studio at `http://127.0.0.1:1234/v1`, model `google/gemma-4-e4b`:
  question *"is the home exporting solar power right now?"* with
  `grid_power = -1500 W`, `pv_power = 3200 W`, `battery_soc = 82 %` →
  `"Yes, the home is currently exporting solar power to the grid."`
- Reasoning variants of Gemma can return empty `content` and put the text in
  `reasoning_content`; the hub falls back to `reasoning_content` and accepts
  either shape.
- A mock OpenAI-compatible server was used to verify the exact prompt context
  (`pv_power` and the device id are included) and the error paths.

## Notes

- If the model is slow to load, raise `timeout_secs`. `solarhub ask` waits for
  the hub request (default hub timeout is the AI timeout up to 300 s).
- Empty `content` + `reasoning_content`: handled by the hub, but raising
  `max_tokens` usually lets the model finish its answer.
- The advisor is disabled by default; `enabled = false` returns a clear 400.
- For remote models, keep the API key in `.env` (`LLM_API_KEY`), never in
  `config.toml`.

## Small local reasoning models

Models such as Gemma 4 / Qwen3.5 / Nemotron "bolt" in LM Studio can spend most
of the token budget on hidden reasoning and answer slowly. Set
`reasoning_effort = "none"` under `[ai]` (or choose **None (fast, no thinking)**
in the plugin settings) to disable thinking for a quick answer, e.g.:

```toml
[ai]
enabled = true
base_url = "http://127.0.0.1:1234/v1"
model = "openset-2b"
reasoning_effort = "none"
timeout_secs = 120
max_tokens = 400
```

The setting is sent as `"reasoning_effort"` in the `/chat/completions` request
and ignored by servers that do not support it.

## OpenAI-compatible endpoint (hub as provider)

The hub itself exposes an OpenAI-compatible endpoint on its normal port:

- `GET /v1/models` — lists `solar-energy-advisor` and the configured upstream
  model id.
- `POST /v1/chat/completions` — takes the last `user` message, adds the current
  energy telemetry snapshot and asks the configured AI advisor. Non-streaming
  only (`stream: false` or omitted). Accepts `model: "solar-energy-advisor"` or
  the configured model id. When `hub.api_token` is set, clients send
  `Authorization: Bearer <token>`.

```bash
curl -s http://127.0.0.1:8787/v1/models
curl -s http://127.0.0.1:8787/v1/chat/completions \
  -H 'Content-Type: application/json' \
  -d '{"model":"solar-energy-advisor","messages":[{"role":"user","content":"Mám teraz dobíjať batériu zo siete?"}]}'
```

## Model discovery / picker

`GET /api/v1/ai/models` asks the configured upstream `[ai].base_url + /models`
with the configured API key and returns `{base_url, current_model, models, error?}`.
It is used by:

- the Cindy plugin settings page (**Model picker** + **Refresh model list**),
- the CLI:

```bash
solarhub models              # list models on the configured endpoint
solarhub model google/gemma-4-e4b   # select a model and hot-save it on the hub
```
