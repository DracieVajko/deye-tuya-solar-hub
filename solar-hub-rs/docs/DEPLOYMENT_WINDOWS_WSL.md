# Deye & Tuya Solar Hub — Windows + WSL deployment

## Windows (installed 2026-12-21)

- Installed with `install.ps1` (release binary): `%LOCALAPPDATA%\solarhub\solarhub.exe`
- Config: `%APPDATA%\solarhub\config.toml` + `.env` (copied from the repo on first install; existing config is preserved)
- Background helper: `%LOCALAPPDATA%\solarhub\solarhub-tray.ps1` — hidden PowerShell
  tray supervisor; launches the hub with a hidden window, restarts it if it exits,
  and shows a notification-area icon with Open dashboard / Start / Stop / Restart /
  Auto-start / Exit. No cmd.exe console window is left open.
- Launch shim: `%LOCALAPPDATA%\solarhub\solarhub-start.vbs` (wscript launches the hidden tray helper)
- Start menu entry: `Solar Hub` (starts the tray helper again after Exit)
- Auto-start at user logon: `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Startup\SolarHub.vbs`
  (replaces the old `SolarHub.cmd`; no Administrator rights needed; toggle with
  `solarhub service toggle` or the tray menu)
- Logs: `solarhub.out.log`, `solarhub.err.log`, `tray.log` in `%LOCALAPPDATA%\solarhub`
- CLI wrapper: `%LOCALAPPDATA%\Microsoft\WindowsApps\solarhub.cmd` so `solarhub` works in any terminal
- API/dashboard: `http://127.0.0.1:8787/` — port 8787
- AI: LM Studio `http://127.0.0.1:1234/v1`, model `google/gemma-4-e4b`,
  `reasoning_effort = "none"` (small local reasoning models are much faster with thinking disabled)

CLI examples:

```powershell
$bin = "$env:LOCALAPPDATA\solarhub\solarhub.exe"
$cfg = "<repo>\solar-hub-rs\config.toml"
& $bin version
& $bin --config $cfg check
& $bin --config $cfg devices
$env:SOLARHUB_CONFIG = $cfg
& $bin ask "V jednej slovenskej vete: mám teraz dobíjať batériu zo siete?"
```

## WSL Ubuntu 24.04 (installed 2026-12-21)

- Installed with `deploy/install.sh` to `/usr/local/bin/solarhub`
- systemd service `solarhub` — `enabled` and `active` (auto-starts with the WSL distro;
  `deploy/systemd/solarhub.service` was updated so `ReadWritePaths` also covers
  `/home/solarhub/.config/solarhub` for the settings API to write `config.toml`/`.env`)
- Config: `/home/solarhub/.config/solarhub/config.toml` (owned by `solarhub`)
- Secrets: `/home/solarhub/.config/solarhub/.env` (mode `600`, copied from the hub's `.env`)
- SQLite: `/home/solarhub/.local/share/solarhub/solarhub.db`
- Port: `8788` (Windows keeps `8787`; the WSL hub binds `127.0.0.1` inside WSL)
- AI: Windows LM Studio through the WSL gateway `http://172.20.144.1:1234/v1`,
  model `google/gemma-4-e4b`, `reasoning_effort = "none"`.
  If the WSL gateway changes after a reboot, update `[ai].base_url`
  (or `PUT /api/v1/config/ai`).

Commands:

```bash
wsl -d Ubuntu-24.04
systemctl status solarhub
curl -s http://127.0.0.1:8788/api/v1/energy/overview
sudo -u solarhub -H /usr/local/bin/solarhub --config /home/solarhub/.config/solarhub/config.toml check
sudo -u solarhub -H /usr/local/bin/solarhub --config /home/solarhub/.config/solarhub/config.toml devices
sudo -u solarhub -H /usr/local/bin/solarhub ask --hub http://127.0.0.1:8788 "Otázka..."
```

Note: both hubs poll the same Deye inverter and Tuya account; the Windows hub is
the one used by the Cindy plugin (`127.0.0.1:8787`). To disable the WSL copy:
`wsl -d Ubuntu-24.04 -- sudo systemctl disable --now solarhub`.

## Settings from the Cindy plugin

Plugin `solar-energy-hub` v0.4.2 settings page (`http://127.0.0.1:8787` only) edits
Tuya/Deye credentials, AI advisor (including Reasoning effort), and safety on the
Windows hub via `GET /api/v1/config` and `PUT /api/v1/config/{ai,safety,credentials}`.
WSL settings are changed with the same API through `http://127.0.0.1:8788` inside WSL
or by editing its `config.toml`.

## Easy CLI (Windows + WSL / Raspberry Pi)

The installed `solarhub` command can auto-detect the local hub port
(8787 Windows, 8788 WSL, 8787 Pi) and the installed service config:

```powershell
solarhub status                 # live PV / grid / load / battery summary
solarhub devices                # devices and connector health via the hub
solarhub ask "Mám teraz dobíjať batériu?"
solarhub models                 # models available on the AI endpoint
solarhub model google/gemma-4-e4b
solarhub service status         # auto-start + running state
solarhub service toggle         # enable+start / disable+stop
solarhub service restart
solarhub service enable
solarhub service disable
```

On Windows `SOLARHUB_CONFIG` is set in the user environment,
`%LOCALAPPDATA%\\solarhub` is added to the user `PATH`, and a wrapper at
`%LOCALAPPDATA%\\Microsoft\\WindowsApps\\solarhub.cmd` makes `solarhub` work in
any terminal immediately (even ones opened before the PATH update). On
Linux/WSL/Raspberry Pi the CLI falls back to the readable, sanitized
`/home/solarhub/.config/solarhub/config.toml` and probes the local hub ports
(8787/8788), so no folder path or `--config`/`--hub` is needed for daily use.

`service enable` = turn autostart on + start now; `service disable` = turn
autostart off + stop now; `service toggle` flips between the two. On Raspberry
Pi/Linux these call `sudo systemctl`, on Windows they manage the Startup folder
and `solarhub.exe` process, and on macOS they use `launchctl`.

The hub also exposes an OpenAI-compatible endpoint:
`http://127.0.0.1:8787/v1` (or `:8788/v1` in WSL) with `GET /models` and
`POST /chat/completions` (non-streaming).

## Updating standalone installs

- Windows tray menu: **Update from GitHub**; CLI: `solarhub update --check` / `solarhub update --yes`; Web UI Settings → Software update.
- WSL/Linux/Pi: `solarhub update --check`, then `sudo solarhub update` (or `solarhub update` where the binary dir is writable); systemd restarts automatically.
- Updater pulls the latest GitHub release `DracieVajko/deye-tuya-solar-hub` matching OS/arch, verifies `.sha256`, and replaces the binary.
