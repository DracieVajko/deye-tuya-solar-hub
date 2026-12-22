# Deye & Tuya Solar Hub — Raspberry Pi deployment

Tested target: Raspberry Pi 4/5, 64-bit Raspberry Pi OS (ARM64).

## 1. Binary

Either build on the Pi (`cargo build --release`, needs ~1 GB RAM and a few
minutes) or cross-compile on a PC with `cross`:

```bash
rustup target add aarch64-unknown-linux-gnu
cargo install cross --locked
cross build --release --target aarch64-unknown-linux-gnu
scp target/aarch64-unknown-linux-gnu/release/solarhub pi@raspberry:/tmp/
```

## 2. Install

```bash
sudo install -m 755 /tmp/solarhub /usr/local/bin/solarhub
sudo useradd --system --create-home --shell /usr/sbin/nologin solarhub
sudo -u solarhub /usr/local/bin/solarhub init
sudo -u solarhub nano /home/solarhub/.config/solarhub/config.toml
sudo -u solarhub /usr/local/bin/solarhub check
```

## 3. Serial access (Deye RS485)

Add the service user to the serial group (usually `dialout`):

```bash
sudo usermod -aG dialout solarhub
```

Then configure `kind = "deye_serial"` with `port = "/dev/ttyUSB0"`,
`baudrate = 9600` and `slave_id = 1` (or the address you set on the inverter).

## 4. Service (auto-start at boot)

The easiest path is the installer, which does steps 2–4 for you:

```bash
sudo ./deploy/install.sh
# then configure devices/credentials:
sudo -u solarhub -H solarhub --config /home/solarhub/.config/solarhub/config.toml setup
```

Or manually:

```bash
sudo cp deploy/systemd/solarhub.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now solarhub
journalctl -u solarhub -f
```

The service watches `config.toml` and `.env` and hot-reloads changes
(`watch_config = true`), so a new Tuya key or a new rule needs no restart. The
AI advisor (`solarhub setup` → menu 6, or the Cindy plugin settings page) can
point to a local OpenAI-compatible server or a hosted API; the plugin/CLI can
load the model list from that endpoint (`solarhub models`, `solarhub model <id>`).

### Everyday control on the Pi (no folder hunting)

`/usr/local/bin/solarhub` is already on `PATH`; no need to `cd` into the repo:

```bash
solarhub status                  # live PV / grid / load / battery summary
solarhub devices                 # devices + connector health through the hub
solarhub ask "Mám teraz dobíjať batériu?"   # uses the configured AI advisor
solarhub models                  # list models offered by the AI endpoint
solarhub model <model-id>        # pick the AI model (hot-saved)
solarhub service status          # shows running + auto-start at boot
solarhub service toggle          # flip auto-start: off+stop / enable+start
solarhub service restart         # restart now
solarhub service disable         # no auto-start and stop
solarhub service enable          # auto-start at boot + start now
```

`solarhub` finds the installed service config automatically
(`/home/solarhub/.config/solarhub/config.toml`) and auto-detects the local hub
port (8787/8788). Mutating `service` actions use `sudo systemctl` and may ask
for your password once. The OpenAI-compatible endpoint is available at
`http://<pi>:8787/v1` (non-streaming `/models` and `/chat/completions`).

## 5. Network note

The hub must be able to reach the inverter/logger and Tuya devices. If your
IoT devices are on a separate VLAN, allow the Pi to reach that subnet, or run
the hub on the same VLAN. `solarhub scan --subnet <cidr>` helps to find them.
