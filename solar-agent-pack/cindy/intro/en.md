# Deye & Tuya Solar Hub

Talk to your solar system and smart-energy devices in one place. The plugin is a
thin client for **Deye & Tuya Solar Hub**, a small local service that speaks to your Deye
inverter and Tuya devices and keeps their history on your own machine.

## What you can do

- **See the live state**: solar production, grid import/export, house load,
  battery charge and power.
- **Inspect devices**: everything the hub knows, including Shelly plugs and
  HTTP sensors, with online state.
- **Look back**: history for any metric (today, last week, a year).
- **Diagnose**: which source is offline or stale (local Modbus, Tuya cloud,
  Tuya LAN, MQTT).
- **Find devices**: scan your LAN for inverters, loggers and Tuya devices.
- **Read history & statistics**: stored metric history and Tuya hourly statistics.
- **Ask the AI advisor**: if the hub has a local LLM (LM Studio/Ollama) or hosted
  API configured, ask it to interpret the current state — advice only, it never
  switches devices.
- **Inspect settings & schedule**: Deye work mode, battery limits, grid charge
  and Time-of-Use slots; Tuya data points and ranges.
- **Change inverter settings or automate**: the agent can read a setting, change
  it after your confirmation and verify the read-back, and manage automation
  policies (e.g. PV surplus → Tuya boiler).
- **Act carefully**: switch a boiler or set a charge current only after you
  explicitly confirm; the hub enforces its own allowlist and audits every write.

## Getting started

1. On the computer that runs Solar Hub, configure the inverter/Tuya devices
   and credentials once: `solarhub setup`, then `solarhub serve`
   (default `http://127.0.0.1:8787`). The plugin itself only needs the hub URL
   in its settings — no passwords here.
2. Ask me something like *“What is my solar system doing right now?”* or
   *“Scan my network for the inverter.”*

If the hub runs on another machine, set its URL in the plugin settings.

Control is disabled by default. Every command first comes back as a dry run
until you enable control in the hub configuration and allow the specific
device and command.

## Settings page

The plugin settings hold the hub URL and, when Solar Hub is reachable, the rest of the configuration:

- **API keys & cloud credentials** – Tuya end-user `sk-` key, optional Tuya IoT Access ID/Secret, Deye Cloud App ID/Secret/e-mail/password/region.
- **AI advisor** – enable it, pick a local or OpenAI-compatible endpoint, choose the model from a picker loaded from that endpoint (LM Studio / Ollama / Unsloth / public API), set API key, reasoning effort and limits. The hub itself also exposes an OpenAI-compatible endpoint at `http://127.0.0.1:8787/v1` (`/models`, `/chat/completions`).
- **Safety & control** – control enabled, dry run, cloud control, confirmation, allowlist and rate limit.
- **Polling, data & network** – poll interval, stale threshold, history retention, log level, hot-reload, LAN scan subnet/ports/timeout, Tuya UDP discovery.
- **MQTT & Home Assistant** – broker host/port/client/credentials, topic prefix, HA discovery.
- **Device roles & types** – mark devices as EV charger, smart plug, boiler, heat pump, etc.
- **Automation policies** – create/edit/enable/delete rules; conditions over canonical metrics plus single-device, role-group, notify or rule-toggle actions.
- **Policies & devices** – a summary of configured devices and automation policies.

Windows/Linux/macOS stores these values on the hub machine in its git-ignored `.env` (secrets) and `config.toml`; the plugin only sends them over localhost and never writes secrets to its own storage. If the hub is on another computer, use the hub's CLI (`solarhub setup`) or its REST API/MCP instead — this plugin only reaches `127.0.0.1:8787` / `localhost:8787`.
