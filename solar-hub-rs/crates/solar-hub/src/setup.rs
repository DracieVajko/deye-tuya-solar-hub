//! Interactive setup wizard: `solarhub setup`.
//!
//! Edits the raw `config.toml` (no `${VAR}` expansion, so references stay
//! intact) and keeps credentials in a `.env` file next to the config, never in
//! the TOML itself.

use anyhow::Context;
use solar_core::config::{Config, DeviceConfig, MqttConfig, TransportConfig};
use std::io::{BufRead, Write};
use std::path::Path;

pub fn run(config_path: &Path) -> anyhow::Result<()> {
    let env_path = config_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .join(".env");

    let mut config = load_raw(config_path)?;
    let mut env = EnvFile::load(&env_path)?;
    let stdin = std::io::stdin();
    let mut input = stdin.lock();

    println!("Solar Hub setup");
    println!("  config: {}", config_path.display());
    println!("  secrets: {}", env_path.display());
    println!("  credentials are written to .env and referenced as ${{VAR}} in the config\n");

    loop {
        println!("1) Deye inverter (local logger/Modbus + optional cloud fallback)");
        println!("2) Tuya cloud (app API key, or IoT platform app)");
        println!("3) MQTT output (Home Assistant)");
        println!("4) Safety (control on/off, allowlist, cloud control)");
        println!("5) Hub server (port, API token)");
        println!("6) AI advisor (local LLM or API)");
        println!("7) Show current configuration");
        println!("8) Save and exit");
        println!("0) Exit without saving");
        let choice = ask(&mut input, "Choice", "8");
        match choice.as_str() {
            "1" => setup_deye(&mut config, &mut env, &mut input)?,
            "2" => setup_tuya(&mut config, &mut env, &mut input)?,
            "3" => setup_mqtt(&mut config, &mut env, &mut input)?,
            "4" => setup_safety(&mut config, &mut input),
            "5" => setup_hub(&mut config, &mut env, &mut input)?,
            "6" => setup_ai(&mut config, &mut env, &mut input)?,
            "7" => show(&config, &env),
            "8" => {
                save(config_path, &config)?;
                env.save(&env_path)?;
                println!("\nSaved {}", config_path.display());
                println!("Saved {}", env_path.display());
                println!("\nNext:");
                println!("  solarhub check     # validate config and probe devices");
                println!(
                    "  solarhub serve     # start the hub (REST/WS/MCP on http://127.0.0.1:{})",
                    config.hub.port
                );
                println!("  solarhub scan      # find devices on the LAN if something is missing");
                return Ok(());
            }
            "0" => {
                println!("Nothing was saved.");
                return Ok(());
            }
            _ => println!("Unknown choice\n"),
        }
    }
}

pub(crate) fn load_raw(path: &Path) -> anyhow::Result<Config> {
    if !path.exists() {
        return Ok(Config::default());
    }
    let text =
        std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    toml::from_str(&text).with_context(|| {
        format!(
            "cannot parse {} — fix the TOML syntax first or move the file away",
            path.display()
        )
    })
}

pub(crate) fn save(path: &Path, config: &Config) -> anyhow::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    let body = toml::to_string_pretty(config)?;
    let text = format!(
        "# Solar Hub configuration (written by `solarhub setup`).\n\
         # Secrets are stored in .env next to this file as ${{VAR}} references.\n\n{body}"
    );
    std::fs::write(path, text).with_context(|| format!("cannot write {}", path.display()))?;
    Ok(())
}

fn show(config: &Config, env: &EnvFile) {
    println!("\nCurrent configuration");
    println!(
        "  hub: {}:{}  poll every {} s",
        config.hub.host, config.hub.port, config.hub.poll_interval_secs
    );
    println!(
        "  safety: control_enabled={} dry_run={} allow_cloud_control={} require_confirmation={} allowlist={:?}",
        config.safety.control_enabled,
        config.safety.dry_run,
        config.safety.allow_cloud_control,
        config.safety.require_confirmation,
        config.safety.allowlist
    );
    if config.devices.is_empty() {
        println!("  devices: none");
    }
    for device in &config.devices {
        let kind = match &device.transport {
            TransportConfig::DeyeModbus { host, port, .. } => {
                format!("deye_modbus {host}:{port}")
            }
            TransportConfig::DeyeSerial { port, baudrate, .. } => {
                format!("deye_serial {port} @ {baudrate}")
            }
            TransportConfig::DeyeSolarman { host, port, .. } => {
                format!("deye_solarman {host}:{port}")
            }
            TransportConfig::DeyeCloud { device_sn, .. } => {
                format!(
                    "deye_cloud sn={}",
                    if device_sn.is_empty() {
                        "(first)"
                    } else {
                        device_sn
                    }
                )
            }
            TransportConfig::DeyeHybrid { local, cloud } => format!(
                "deye_hybrid local={} cloud={}",
                short_transport(local),
                cloud
                    .as_deref()
                    .map(short_transport)
                    .unwrap_or_else(|| "none".to_string())
            ),
            TransportConfig::TuyaCloud {
                api_key, access_id, ..
            } => {
                if !api_key.is_empty() {
                    "tuya_cloud (api key)".to_string()
                } else {
                    format!(
                        "tuya_cloud (app {})",
                        if access_id.is_empty() {
                            "(not set)"
                        } else {
                            "set"
                        }
                    )
                }
            }
            TransportConfig::TuyaLocal { host, version, .. } => {
                format!("tuya_local {host} v{version}")
            }
            TransportConfig::Shelly { host, .. } => format!("shelly {host}"),
            TransportConfig::HttpJson { url, .. } => format!("http_json {url}"),
            TransportConfig::Simulated { .. } => "simulated".to_string(),
        };
        println!("  device [{}] {} — {}", device.id, device.name, kind);
    }
    if let Some(mqtt) = &config.mqtt {
        println!(
            "  mqtt: {}:{} topic prefix '{}'",
            mqtt.host, mqtt.port, mqtt.topic_prefix
        );
    } else {
        println!("  mqtt: off");
    }
    println!(
        "  ai advisor: {} ({} @ {}, model {})",
        if config.ai.enabled { "on" } else { "off" },
        if config.ai.api_key.trim().is_empty() {
            "no key"
        } else {
            "key set"
        },
        config.ai.base_url,
        config.ai.model
    );
    println!("  .env: {}", env.summary());
    println!();
}

fn short_transport(transport: &TransportConfig) -> String {
    match transport {
        TransportConfig::DeyeModbus { host, port, .. } => format!("modbus {host}:{port}"),
        TransportConfig::DeyeSerial { port, baudrate, .. } => format!("serial {port}@{baudrate}"),
        TransportConfig::DeyeSolarman { host, port, .. } => format!("solarman {host}:{port}"),
        TransportConfig::DeyeCloud { device_sn, .. } => format!("cloud sn={device_sn}"),
        _ => "other".to_string(),
    }
}

fn setup_deye(
    config: &mut Config,
    env: &mut EnvFile,
    input: &mut impl BufRead,
) -> anyhow::Result<()> {
    println!("\n-- Deye inverter --");
    let existing = config
        .devices
        .iter()
        .find(|d| {
            matches!(
                d.transport,
                TransportConfig::DeyeHybrid { .. }
                    | TransportConfig::DeyeCloud { .. }
                    | TransportConfig::DeyeModbus { .. }
                    | TransportConfig::DeyeSolarman { .. }
                    | TransportConfig::DeyeSerial { .. }
            )
        })
        .cloned();
    let default_id = existing
        .as_ref()
        .map(|d| d.id.clone())
        .unwrap_or_else(|| "deye-main".into());
    let id = ask(input, "Device id", &default_id);
    let name = ask(input, "Display name", "Deye inverter");
    let model = ask(input, "Model (register map family)", "SG05LP3");
    let slave_id: u8 = ask(input, "Modbus slave id", "1").parse().unwrap_or(1);

    println!("Local transport:");
    println!("  1) Modbus TCP (logger/host port 502)");
    println!("  2) Solarman V5 (logger port 8899)");
    println!("  3) Modbus RTU over serial (RS485/USB adapter)");
    println!("  4) None (cloud only)");
    let local_choice = ask(input, "Choice", "1");
    let local: Option<TransportConfig> = match local_choice.as_str() {
        "1" => {
            let host = ask(input, "Inverter/logger IP", "192.168.1.50");
            let port: u16 = ask(input, "Modbus TCP port", "502").parse().unwrap_or(502);
            Some(TransportConfig::DeyeModbus {
                host,
                port,
                slave_id,
                model: model.clone(),
            })
        }
        "2" => {
            let host = ask(input, "Logger IP", "192.168.1.50");
            let port: u16 = ask(input, "Solarman port", "8899").parse().unwrap_or(8899);
            let serial: u32 = ask(
                input,
                "Logger serial number (0 = check only when known)",
                "0",
            )
            .parse()
            .unwrap_or(0);
            Some(TransportConfig::DeyeSolarman {
                host,
                port,
                slave_id,
                model: model.clone(),
                logger_serial: serial,
            })
        }
        "3" => {
            let port = ask(
                input,
                "Serial port (/dev/ttyUSB0, COM3, ...)",
                if cfg!(windows) {
                    "COM3"
                } else {
                    "/dev/ttyUSB0"
                },
            );
            let baudrate: u32 = ask(input, "Baudrate", "9600").parse().unwrap_or(9600);
            Some(TransportConfig::DeyeSerial {
                port,
                baudrate,
                slave_id,
                model: model.clone(),
            })
        }
        _ => None,
    };

    let want_cloud = yes(
        &mut *input,
        "Add Deye Cloud as fallback/backup? (developer.deyecloud.com)",
        local.is_none(),
    );
    let cloud = if want_cloud {
        let app_id = ask(input, "Deye app id", "");
        let app_secret = secret_env(env, input, "DEYE_APP_SECRET", "Deye app secret");
        let email = ask(input, "Deye account e-mail", "");
        let password = secret_env(env, input, "DEYE_PASSWORD", "Deye account password");
        env.set("DEYE_APP_ID", &app_id).ok();
        env.set("DEYE_EMAIL", &email).ok();
        let region = ask(input, "Region (eu/us/india)", "eu");
        let device_sn = ask(
            input,
            "Device serial number (blank = first device on the account)",
            "",
        );
        let company_id = ask(
            input,
            "Company ID (business-member accounts only, blank otherwise)",
            "",
        );
        let _ = (app_secret, password);
        Some(TransportConfig::DeyeCloud {
            app_id: "${DEYE_APP_ID}".into(),
            app_secret: "${DEYE_APP_SECRET}".into(),
            email: "${DEYE_EMAIL}".into(),
            password: "${DEYE_PASSWORD}".into(),
            region,
            device_sn,
            company_id,
        })
    } else {
        None
    };

    let transport = match (local, cloud) {
        (Some(local), Some(cloud)) => TransportConfig::DeyeHybrid {
            local: Box::new(local),
            cloud: Some(Box::new(cloud)),
        },
        (Some(local), None) => local,
        (None, Some(cloud)) => cloud,
        (None, None) => {
            println!("Nothing selected — Deye device not changed.");
            return Ok(());
        }
    };

    upsert_device(
        config,
        DeviceConfig {
            id,
            name,
            poll_interval_secs: 0,
            transport,
        },
    );
    println!("Deye device saved in memory (menu 7 writes the files).\n");
    Ok(())
}

fn setup_tuya(
    config: &mut Config,
    env: &mut EnvFile,
    input: &mut impl BufRead,
) -> anyhow::Result<()> {
    println!("\n-- Tuya cloud --");
    let id = ask(input, "Device id", "tuya-cloud");
    let name = ask(input, "Display name", "Tuya account");
    println!("  1) End-user API key from the Tuya app (sk-...)  [current/default]");
    println!(
        "  2) IoT platform app (access id + secret)         [optional, may require a paid plan]"
    );
    let choice = ask(input, "Choice", "1");
    let transport = if choice == "1" {
        let _ = secret_env_with_default(env, input, "TUYA_API_KEY", "Tuya API key (sk-...)", true);
        TransportConfig::TuyaCloud {
            access_id: String::new(),
            access_secret: String::new(),
            uid: String::new(),
            region: ask(input, "Region", "eu"),
            base_url: String::new(),
            api_key: "${TUYA_API_KEY}".into(),
        }
    } else {
        let access_id = secret_env(env, input, "TUYA_ACCESS_ID", "Tuya access id");
        let _ = access_id;
        let _ = secret_env(env, input, "TUYA_ACCESS_SECRET", "Tuya access secret");
        let uid = ask(input, "Tuya account uid (optional)", "");
        TransportConfig::TuyaCloud {
            access_id: "${TUYA_ACCESS_ID}".into(),
            access_secret: "${TUYA_ACCESS_SECRET}".into(),
            uid,
            region: ask(input, "Region (eu/us/cn/in)", "eu"),
            base_url: String::new(),
            api_key: String::new(),
        }
    };
    upsert_device(
        config,
        DeviceConfig {
            id,
            name,
            poll_interval_secs: 0,
            transport,
        },
    );
    println!("Tuya saved in memory (menu 7 writes the files).\n");
    Ok(())
}

fn setup_mqtt(
    config: &mut Config,
    env: &mut EnvFile,
    input: &mut impl BufRead,
) -> anyhow::Result<()> {
    println!("\n-- MQTT output --");
    if !yes(
        input,
        "Enable MQTT publishing (Home Assistant discovery included)?",
        config.mqtt.is_some(),
    ) {
        config.mqtt = None;
        println!("MQTT disabled.\n");
        return Ok(());
    }
    let current = config.mqtt.clone().unwrap_or_default();
    let host = ask(
        input,
        "Broker host",
        if current.host.is_empty() {
            "127.0.0.1"
        } else {
            &current.host
        },
    );
    let port: u16 = ask(input, "Broker port", "1883").parse().unwrap_or(1883);
    let prefix = ask(input, "Topic prefix", "solarhub");
    let username = ask(input, "Username (optional)", "");
    let _ = secret_env(env, input, "MQTT_PASSWORD", "MQTT password (optional)");
    let discovery = yes(input, "Home Assistant discovery?", true);
    config.mqtt = Some(MqttConfig {
        host,
        port,
        client_id: "solarhub".into(),
        username,
        password: "${MQTT_PASSWORD}".into(),
        topic_prefix: prefix,
        home_assistant_discovery: discovery,
    });
    println!("MQTT saved in memory.\n");
    Ok(())
}

fn setup_safety(config: &mut Config, input: &mut impl BufRead) {
    println!("\n-- Safety --");
    println!("Read-only is the default. Writes need: control_enabled, dry_run=false,");
    println!("an allowlist entry 'device:command', confirmation and the rate limit.");
    config.safety.control_enabled = yes(
        input,
        "Enable control (writes)? Keep OFF to stay read-only",
        config.safety.control_enabled,
    );
    config.safety.dry_run = yes(
        input,
        "Keep dry_run (evaluate and audit, never write)?",
        config.safety.dry_run,
    );
    config.safety.allow_cloud_control = yes(
        input,
        "Allow cloud control (delayed; separate from local writes)?",
        config.safety.allow_cloud_control,
    );
    config.safety.require_confirmation = yes(
        input,
        "Require explicit confirmation on every write?",
        config.safety.require_confirmation,
    );
    let current = config.safety.allowlist.join(", ");
    let allowlist = ask(
        input,
        "Allowlist entries 'device:command', comma separated",
        &current,
    );
    config.safety.allowlist = allowlist
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    println!("Safety saved in memory.\n");
}

fn setup_hub(
    config: &mut Config,
    env: &mut EnvFile,
    input: &mut impl BufRead,
) -> anyhow::Result<()> {
    println!("\n-- Hub server --");
    config.hub.host = ask(
        input,
        "Bind address (127.0.0.1 = local only)",
        &config.hub.host,
    );
    let port: u16 = ask(input, "Port", &config.hub.port.to_string())
        .parse()
        .unwrap_or(config.hub.port);
    config.hub.port = port;
    let interval: u64 = ask(
        input,
        "Polling interval seconds",
        &config.hub.poll_interval_secs.to_string(),
    )
    .parse()
    .unwrap_or(config.hub.poll_interval_secs);
    config.hub.poll_interval_secs = interval.max(5);
    println!("Leave the token blank for localhost. Set one before binding to a LAN address.");
    let _ = secret_env(env, input, "SOLARHUB_API_TOKEN", "API token (optional)");
    if config.hub.host != "127.0.0.1"
        && config.hub.host != "localhost"
        && config.hub.api_token.is_empty()
    {
        let _ = secret_env(
            env,
            input,
            "SOLARHUB_API_TOKEN",
            "API token (required for non-loopback bind)",
        );
    }
    println!("Hub settings saved in memory.\n");
    Ok(())
}

fn setup_ai(
    config: &mut Config,
    env: &mut EnvFile,
    input: &mut impl BufRead,
) -> anyhow::Result<()> {
    println!("\n-- AI advisor (local LLM or API) --");
    println!("Any OpenAI-compatible /chat/completions endpoint:");
    println!("  LM Studio: http://127.0.0.1:1234/v1   Ollama: http://127.0.0.1:11434/v1");
    println!("  llama.cpp server: http://127.0.0.1:8080/v1   or a hosted API");
    config.ai.enabled = yes(input, "Enable AI advisor?", config.ai.enabled);
    config.ai.base_url = ask(input, "Base URL (with /v1)", &config.ai.base_url);
    config.ai.model = ask(input, "Model", &config.ai.model);
    config.ai.timeout_secs = ask(
        input,
        "Timeout seconds",
        &config.ai.timeout_secs.to_string(),
    )
    .parse::<u64>()
    .unwrap_or(config.ai.timeout_secs)
    .clamp(5, 300);
    let _ = secret_env(
        env,
        input,
        "LLM_API_KEY",
        "API key (blank for local models)",
    );
    config.ai.api_key = "${LLM_API_KEY}".into();
    println!("AI advisor saved in memory.\n");
    Ok(())
}

pub(crate) fn upsert_device(config: &mut Config, device: DeviceConfig) {
    match config.devices.iter_mut().find(|d| d.id == device.id) {
        Some(existing) => *existing = device,
        None => config.devices.push(device),
    }
}

fn ask(input: &mut impl BufRead, label: &str, default: &str) -> String {
    print!("{label}");
    if !default.is_empty() {
        print!(" [{default}]");
    }
    print!(": ");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    let read = input.read_line(&mut line).unwrap_or(0);
    if read == 0 {
        println!();
        return default.to_string();
    }
    let value = line.trim().to_string();
    if value.is_empty() {
        default.to_string()
    } else {
        value
    }
}

fn yes(input: &mut impl BufRead, label: &str, default: bool) -> bool {
    let answer = ask(
        input,
        &format!("{label} (y/n)"),
        if default { "y" } else { "n" },
    );
    matches!(
        answer.to_ascii_lowercase().as_str(),
        "y" | "yes" | "a" | "ano"
    )
}

/// Prompt for a secret. Blank keeps the value already stored in `.env`;
/// a single `-` clears it.
fn secret_env_with_default(
    env: &mut EnvFile,
    input: &mut impl BufRead,
    key: &str,
    label: &str,
    required: bool,
) -> anyhow::Result<String> {
    let has_value = env.has_nonempty(key);
    let hint = if has_value {
        " (blank keeps current)"
    } else {
        ""
    };
    print!("{label}{hint}: ");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    let read = input.read_line(&mut line).unwrap_or(0);
    let value = line.trim().to_string();
    if read == 0 || value.is_empty() {
        if required && !has_value {
            println!("warning: {key} is still empty");
        }
        return Ok(String::new());
    }
    if value == "-" {
        env.set(key, "")?;
        println!("cleared {key}");
        return Ok(String::new());
    }
    env.set(key, &value)?;
    Ok(value)
}

fn secret_env(env: &mut EnvFile, input: &mut impl BufRead, key: &str, label: &str) -> String {
    secret_env_with_default(env, input, key, label, false).unwrap_or_default()
}

/// Minimal `.env` editor that preserves comments and unrelated keys.
pub struct EnvFile {
    lines: Vec<String>,
}

impl EnvFile {
    pub(crate) fn load(path: &Path) -> anyhow::Result<Self> {
        let lines = std::fs::read_to_string(path)
            .map(|text| text.lines().map(str::to_string).collect())
            .unwrap_or_default();
        let _ = path;
        Ok(Self { lines })
    }

    pub(crate) fn value(&self, key: &str) -> Option<String> {
        let prefix = format!("{key}=");
        self.lines.iter().rev().find_map(|line| {
            line.strip_prefix(&prefix)
                .map(|value| value.trim().trim_matches('"').to_string())
        })
    }

    pub(crate) fn has_nonempty(&self, key: &str) -> bool {
        self.value(key).map(|v| !v.is_empty()).unwrap_or(false)
    }

    pub(crate) fn set(&mut self, key: &str, value: &str) -> anyhow::Result<()> {
        let assignment = if value.is_empty() {
            format!("{key}=")
        } else {
            format!("{key}={}", quote_if_needed(value))
        };
        let prefix = format!("{key}=");
        if let Some(line) = self.lines.iter_mut().find(|line| line.starts_with(&prefix)) {
            *line = assignment;
        } else {
            self.lines.push(assignment);
        }
        Ok(())
    }

    fn summary(&self) -> String {
        let keys: Vec<&str> = self
            .lines
            .iter()
            .filter_map(|line| line.split_once('='))
            .filter(|(k, v)| !k.starts_with('#') && !v.trim().is_empty())
            .map(|(k, _)| k.trim())
            .collect();
        if keys.is_empty() {
            "no values set".to_string()
        } else {
            format!("{} key(s) set", keys.len())
        }
    }

    pub(crate) fn save(&mut self, path: &Path) -> anyhow::Result<()> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        let mut body = self.lines.join("\n");
        if !body.ends_with('\n') {
            body.push('\n');
        }
        std::fs::write(path, body).with_context(|| format!("cannot write {}", path.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }
}

fn quote_if_needed(value: &str) -> String {
    if value.contains(' ')
        || value.contains('#')
        || value.contains('=')
        || value.contains('"')
        || value.contains('\'')
    {
        format!("\"{}\"", value.replace('"', "\\\""))
    } else {
        value.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_editor_updates_existing_and_keeps_comments() {
        let mut env = EnvFile {
            lines: vec![
                "# comment".into(),
                "DEYE_EMAIL=old@example.com".into(),
                "OTHER=keep".into(),
            ],
        };
        env.set("DEYE_EMAIL", "new@example.com").unwrap();
        env.set("TUYA_API_KEY", "sk-EUabc").unwrap();
        assert_eq!(env.value("DEYE_EMAIL").as_deref(), Some("new@example.com"));
        assert_eq!(env.value("OTHER").as_deref(), Some("keep"));
        assert!(env.lines.iter().any(|l| l == "# comment"));
        assert!(env.has_nonempty("TUYA_API_KEY"));
        assert!(!env.has_nonempty("MISSING"));
        env.set("TUYA_API_KEY", "").unwrap();
        assert!(!env.has_nonempty("TUYA_API_KEY"));
    }

    #[test]
    fn secrets_with_spaces_are_quoted() {
        assert_eq!(quote_if_needed("simple"), "simple");
        assert_eq!(quote_if_needed("has space"), "\"has space\"");
    }

    #[test]
    fn upsert_device_replaces_same_id() {
        let mut config = Config::default();
        let device = |name: &str| DeviceConfig {
            id: "d".into(),
            name: name.into(),
            poll_interval_secs: 0,
            transport: TransportConfig::Simulated {
                online: true,
                metrics: Default::default(),
            },
        };
        upsert_device(&mut config, device("first"));
        upsert_device(&mut config, device("second"));
        assert_eq!(config.devices.len(), 1);
        assert_eq!(config.devices[0].name, "second");
    }
}
