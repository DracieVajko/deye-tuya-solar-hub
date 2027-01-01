# Agent quick start

1. Download and install Solar Hub (see the README).
2. Tell your agent: *"Set up Solar Hub."*

The agent then runs, in this order:

```sh
solarhub agent doctor                 # what is missing; each problem has a fix command
solarhub agent setup --deye-host <inverter IP>         # shows the plan
solarhub agent setup --deye-host <inverter IP> --yes   # writes config.toml, .env, database
solarhub agent providers set ollama --model <model>    # or a hosted API with --key-env VAR
solarhub agent integrate all --write --skill           # adds the MCP server to your harnesses
solarhub service start
solarhub agent doctor                 # should now say "ok": true
```

If the inverter IP is unknown, the agent runs `solarhub scan` first.

When a key is needed (Tuya, a hosted AI API, the hub token), the agent asks you to put it
into an environment variable or a file and passes only the name (`--tuya-key-env TUYA_KEY`).
You can also type it yourself with `--ask` in a terminal. The agent never sees the key.

Undo: `solarhub agent integrate all --remove` takes the MCP entries out again (a backup of
every changed file is kept as `*.bak-solarhub-<time>`).
