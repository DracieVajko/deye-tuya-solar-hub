//! Settings management API: read a sanitized configuration view and update
//! AI, safety and credential (.env) settings from the Cindy plugin or UI.

use crate::engine::HubRuntime;
use serde_json::{Value, json};
use solar_core::config::{Config, TransportConfig};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

fn env_path(runtime: &HubRuntime) -> Option<PathBuf> {
    runtime
        .config_path()
        .map(|path| path.parent().unwrap_or_else(|| Path::new(".")).join(".env"))
}

fn strip_quotes(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
    {
        trimmed[1..trimmed.len() - 1].to_string()
    } else {
        trimmed.to_string()
    }
}

fn read_env_file(path: &Path) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(text) = std::fs::read_to_string(path) else {
        return map;
    };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            map.insert(key.trim().to_string(), strip_quotes(value));
        }
    }
    map
}

/// Update `.env` next to the config; preserves comments and unrelated keys.
fn upsert_env_file(path: &Path, updates: &HashMap<String, String>) -> Result<(), String> {
    let mut lines: Vec<String> = std::fs::read_to_string(path)
        .map(|text| text.lines().map(str::to_string).collect())
        .unwrap_or_default();
    for (key, value) in updates {
        let assignment = format!("{key}={value}");
        let prefix = format!("{key}=");
        if let Some(line) = lines.iter_mut().find(|line| line.starts_with(&prefix)) {
            *line = assignment;
        } else {
            lines.push(assignment);
        }
    }
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut body = lines.join("\n");
    if !body.ends_with('\n') {
        body.push('\n');
    }
    std::fs::write(path, body).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn sanitize_transport(transport: &mut TransportConfig) {
    match transport {
        TransportConfig::DeyeHybrid { local, cloud } => {
            sanitize_transport(local);
            if let Some(cloud) = cloud {
                sanitize_transport(cloud);
            }
        }
        TransportConfig::DeyeModbus { host, .. } => {
            if !host.is_empty() {
                *host = "${DEYE_MODBUS_HOST}".into();
            }
        }
        TransportConfig::DeyeCloud {
            app_id,
            app_secret,
            email,
            password,
            region,
            ..
        } => {
            if !app_id.is_empty() {
                *app_id = "${DEYE_APP_ID}".into();
            }
            if !app_secret.is_empty() {
                *app_secret = "${DEYE_APP_SECRET}".into();
            }
            if !email.is_empty() {
                *email = "${DEYE_EMAIL}".into();
            }
            if !password.is_empty() {
                *password = "${DEYE_PASSWORD}".into();
            }
            if !region.is_empty() {
                *region = "${DEYE_REGION}".into();
            }
        }
        TransportConfig::TuyaCloud {
            api_key,
            access_id,
            access_secret,
            region,
            ..
        } => {
            if !api_key.is_empty() {
                *api_key = "${TUYA_API_KEY}".into();
            }
            if !access_id.is_empty() {
                *access_id = "${TUYA_ACCESS_ID}".into();
            }
            if !access_secret.is_empty() {
                *access_secret = "${TUYA_ACCESS_SECRET}".into();
            }
            if !region.is_empty() {
                *region = "${TUYA_REGION}".into();
            }
        }
        _ => {}
    }
}

/// Never write expanded secrets into config.toml: replace them with the
/// `${ENV_VAR}` references that the loader expands from `.env`.
fn sanitize_config(config: &Config) -> Config {
    let mut clean = config.clone();
    clean.hub.api_token = if clean.hub.api_token.trim().is_empty() {
        String::new()
    } else {
        "${SOLARHUB_API_TOKEN}".into()
    };
    // Always keep the reference so the key can be rotated in .env later.
    clean.ai.api_key = "${LLM_API_KEY}".into();
    if let Some(mqtt) = &mut clean.mqtt
        && !mqtt.password.is_empty()
    {
        mqtt.password = "${MQTT_PASSWORD}".into();
    }
    for device in &mut clean.devices {
        sanitize_transport(&mut device.transport);
    }
    clean
}

fn save_and_load(
    runtime: &HubRuntime,
    config: &Config,
    env_updates: &HashMap<String, String>,
) -> Result<Config, String> {
    let Some(path) = runtime.config_path() else {
        return Err(
            "the hub was started without a config file path; edit config.toml/.env with `solarhub setup` instead"
                .into(),
        );
    };
    let env_file = path.parent().unwrap_or_else(|| Path::new(".")).join(".env");
    if !env_updates.is_empty() {
        upsert_env_file(&env_file, env_updates)?;
    }
    let clean = sanitize_config(config);
    let body = toml::to_string_pretty(&clean).map_err(|e| e.to_string())?;
    std::fs::write(
        &path,
        format!("# Solar Hub configuration (updated via settings API).\n\n{body}"),
    )
    .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Config::load_from_files(&path, Some(&env_file)).map_err(|e| e.to_string())
}

fn env_set(env: &HashMap<String, String>, key: &str) -> bool {
    env.get(key).map(|v| !v.trim().is_empty()).unwrap_or(false)
}

fn has_tuya_key(config: &Config) -> bool {
    config.devices.iter().any(|device| match &device.transport {
        TransportConfig::TuyaCloud { api_key, .. } => !api_key.trim().is_empty(),
        _ => false,
    })
}

fn has_deye_cloud(config: &Config) -> (bool, bool) {
    let mut has_id = false;
    let mut has_secret = false;
    for device in &config.devices {
        let mut visit = |t: &TransportConfig| {
            if let TransportConfig::DeyeCloud {
                app_id,
                app_secret,
                ..
            } = t
            {
                has_id |= !app_id.trim().is_empty();
                has_secret |= !app_secret.trim().is_empty();
            }
        };
        visit(&device.transport);
        if let TransportConfig::DeyeHybrid { local, cloud } = &device.transport {
            visit(local);
            if let Some(cloud) = cloud {
                visit(cloud);
            }
        }
    }
    (has_id, has_secret)
}

fn first_deye_local(config: &Config) -> (String, u16) {
    for device in &config.devices {
        let visit = |t: &TransportConfig| -> Option<(String, u16)> {
            if let TransportConfig::DeyeModbus { host, port, .. } = t {
                return Some((host.clone(), *port));
            }
            None
        };
        if let Some(found) = visit(&device.transport) {
            return found;
        }
        if let TransportConfig::DeyeHybrid { local, .. } = &device.transport
            && let Some(found) = visit(local)
        {
            return found;
        }
    }
    (String::new(), 502)
}

pub async fn get_settings(runtime: &HubRuntime) -> Value {
    let config = runtime.config_snapshot().await;
    let env = env_path(runtime)
        .map(|path| read_env_file(&path))
        .unwrap_or_default();
    let (deye_id, deye_secret) = has_deye_cloud(&config);
    let (local_host, local_port) = first_deye_local(&config);
    let devices = runtime.devices_snapshot().await;
    let roles = runtime.store.list_device_roles().unwrap_or_default();
    let advertised_host = match config.hub.host.as_str() {
        "" | "0.0.0.0" | "::" => "127.0.0.1",
        other => other,
    };
    let mqtt = match &config.mqtt {
        Some(m) => json!({
            "enabled": true,
            "host": m.host,
            "port": m.port,
            "client_id": m.client_id,
            "username": m.username,
            "password_set": env_set(&env, "MQTT_PASSWORD") || !m.password.trim().is_empty(),
            "topic_prefix": m.topic_prefix,
            "home_assistant_discovery": m.home_assistant_discovery,
        }),
        None => json!({
            "enabled": false,
            "host": "127.0.0.1",
            "port": 1883,
            "client_id": "solarhub",
            "username": "",
            "password_set": env_set(&env, "MQTT_PASSWORD"),
            "topic_prefix": "solarhub",
            "home_assistant_discovery": true,
        }),
    };
    json!({
        "openai_endpoint": format!("http://{advertised_host}:{}/v1", config.hub.port),
        "openapi_endpoint": format!("http://{advertised_host}:{}/openapi.json", config.hub.port),
        "hub": {
            "host": config.hub.host,
            "port": config.hub.port,
            "api_token_set": !config.hub.api_token.trim().is_empty(),
            "poll_interval_secs": config.hub.poll_interval_secs,
            "stale_after_secs": config.hub.stale_after_secs,
            "log_level": config.hub.log_level,
            "watch_config": config.hub.watch_config,
            "retention_days": config.storage.retention_days,
            "db_path": config.storage.db_path,
        },
        "network": {
            "subnet": config.network.subnet,
            "scan_ports": config.network.scan_ports,
            "scan_timeout_ms": config.network.scan_timeout_ms,
            "tuya_discovery": config.network.tuya_discovery,
        },
        "mqtt": mqtt,
        "energy": config.energy,
        "safety": config.safety,
        "ai": {
            "enabled": config.ai.enabled,
            "base_url": config.ai.base_url,
            "model": config.ai.model,
            "timeout_secs": config.ai.timeout_secs,
            "max_tokens": config.ai.max_tokens,
            "reasoning_effort": config.ai.reasoning_effort,
            "system_prompt": config.ai.system_prompt,
            "api_key_set": !config.ai.api_key.trim().is_empty() || env_set(&env, "LLM_API_KEY"),
        },
        "credentials": {
            "tuya_api_key_set": env_set(&env, "TUYA_API_KEY") || has_tuya_key(&config),
            "tuya_access_id_set": env_set(&env, "TUYA_ACCESS_ID"),
            "tuya_access_secret_set": env_set(&env, "TUYA_ACCESS_SECRET"),
            "tuya_uid_set": env_set(&env, "TUYA_UID"),
            "deye_app_id_set": env_set(&env, "DEYE_APP_ID") || deye_id,
            "deye_app_secret_set": env_set(&env, "DEYE_APP_SECRET") || deye_secret,
            "deye_email_set": env_set(&env, "DEYE_EMAIL"),
            "deye_password_set": env_set(&env, "DEYE_PASSWORD"),
            "deye_modbus_host_set": env_set(&env, "DEYE_MODBUS_HOST") || !local_host.is_empty(),
            "deye_logger_url_set": env_set(&env, "DEYE_LOGGER_URL"),
            "deye_logger_user_set": env_set(&env, "DEYE_LOGGER_USER"),
            "deye_logger_password_set": env_set(&env, "DEYE_LOGGER_PASSWORD"),
            "deye_modbus_host": if local_host.is_empty() { env.get("DEYE_MODBUS_HOST").cloned().unwrap_or_default() } else { local_host },
            "deye_modbus_port": env.get("DEYE_MODBUS_PORT").cloned().unwrap_or_else(|| local_port.to_string()),
            "deye_solarman_port": env.get("DEYE_SOLARMAN_PORT").cloned().unwrap_or_else(|| "8899".into()),
            "deye_logger_url": env.get("DEYE_LOGGER_URL").cloned().unwrap_or_default(),
            "deye_logger_user": env.get("DEYE_LOGGER_USER").cloned().unwrap_or_default(),
            "tuya_uid": env.get("TUYA_UID").cloned().unwrap_or_default(),
        },
        "devices": devices.iter().map(|d| json!({
            "id": d.id,
            "name": d.name,
            "kind": d.kind.as_str(),
            "manufacturer": d.manufacturer,
            "model": d.model,
            "online": d.online,
            "role": d.role,
            "capabilities_count": d.capabilities.len(),
        })).collect::<Vec<_>>(),
        "roles": roles,
        "regions": {
            "deye": env.get("DEYE_REGION").cloned().unwrap_or_default(),
            "tuya": env.get("TUYA_REGION").cloned().unwrap_or_default(),
        },
        "rules_count": runtime.rules_snapshot().await.len(),
        "config_file": runtime.config_path().map(|p| p.display().to_string()),
    })
}

pub async fn update_ai(runtime: &HubRuntime, body: &Value) -> Result<Value, String> {
    let mut config = (*runtime.config_snapshot().await).clone();
    if let Some(value) = body.get("enabled").and_then(Value::as_bool) {
        config.ai.enabled = value;
    }
    if let Some(value) = body.get("base_url").and_then(Value::as_str) {
        config.ai.base_url = value.trim().to_string();
    }
    if let Some(value) = body.get("model").and_then(Value::as_str) {
        config.ai.model = value.trim().to_string();
    }
    if let Some(value) = body.get("timeout_secs").and_then(Value::as_u64) {
        config.ai.timeout_secs = value.clamp(5, 300);
    }
    if let Some(value) = body.get("max_tokens").and_then(Value::as_u64) {
        config.ai.max_tokens = value.clamp(16, 8192) as u32;
    }
    if let Some(value) = body.get("reasoning_effort").and_then(Value::as_str) {
        let effort = value.trim().to_ascii_lowercase();
        config.ai.reasoning_effort = if effort == "auto" || effort == "default" {
            String::new()
        } else {
            effort
        };
    }
    if let Some(value) = body.get("system_prompt").and_then(Value::as_str) {
        let prompt = value.trim();
        if !prompt.is_empty() {
            config.ai.system_prompt = prompt.to_string();
        }
    }
    let mut env = HashMap::new();
    if let Some(key) = body.get("api_key").and_then(Value::as_str) {
        if key == "-" {
            env.insert("LLM_API_KEY".into(), String::new());
        } else if !key.trim().is_empty() {
            env.insert("LLM_API_KEY".into(), key.trim().to_string());
        }
    }
    let reloaded = save_and_load(runtime, &config, &env)?;
    runtime.apply_config(reloaded).await.map_err(|e| e.to_string())?;
    Ok(get_settings(runtime).await)
}

pub async fn update_hub(runtime: &HubRuntime, body: &Value) -> Result<Value, String> {
    let mut config = (*runtime.config_snapshot().await).clone();
    if let Some(value) = body.get("poll_interval_secs").and_then(Value::as_u64) {
        config.hub.poll_interval_secs = value.clamp(5, 3600);
    }
    if let Some(value) = body.get("stale_after_secs").and_then(Value::as_i64) {
        config.hub.stale_after_secs = value.clamp(5, 86_400);
    }
    if let Some(value) = body.get("log_level").and_then(Value::as_str) {
        let level = value.trim().to_ascii_lowercase();
        if ["trace", "debug", "info", "warn", "error"].contains(&level.as_str()) {
            config.hub.log_level = level;
        }
    }
    if let Some(value) = body.get("watch_config").and_then(Value::as_bool) {
        config.hub.watch_config = value;
    }
    if let Some(value) = body.get("retention_days").and_then(Value::as_u64) {
        config.storage.retention_days = value.clamp(1, 3650) as u32;
    }
    if let Some(value) = body.get("subnet").and_then(Value::as_str) {
        config.network.subnet = value.trim().to_string();
    }
    if let Some(value) = body.get("scan_timeout_ms").and_then(Value::as_u64) {
        config.network.scan_timeout_ms = value.clamp(50, 10_000);
    }
    if let Some(value) = body.get("tuya_discovery").and_then(Value::as_bool) {
        config.network.tuya_discovery = value;
    }
    if let Some(list) = body.get("scan_ports").and_then(Value::as_array) {
        let ports: Vec<u16> = list
            .iter()
            .filter_map(|port| {
                port.as_u64()
                    .and_then(|p| u16::try_from(p).ok())
                    .or_else(|| port.as_str().and_then(|s| s.trim().parse::<u16>().ok()))
            })
            .filter(|p| *p > 0)
            .collect();
        if !ports.is_empty() {
            config.network.scan_ports = ports;
        }
    }
    let reloaded = save_and_load(runtime, &config, &HashMap::new())?;
    runtime.apply_config(reloaded).await.map_err(|e| e.to_string())?;
    Ok(get_settings(runtime).await)
}

pub async fn update_mqtt(runtime: &HubRuntime, body: &Value) -> Result<Value, String> {
    let mut config = (*runtime.config_snapshot().await).clone();
    let enabled = body
        .get("enabled")
        .and_then(Value::as_bool)
        .unwrap_or(config.mqtt.is_some());
    let mut env = HashMap::new();
    if !enabled {
        config.mqtt = None;
    } else {
        let mut mqtt = config.mqtt.clone().unwrap_or_default();
        if let Some(value) = body.get("host").and_then(Value::as_str) {
            mqtt.host = value.trim().to_string();
        }
        if let Some(value) = body.get("port").and_then(Value::as_u64) {
            mqtt.port = value.clamp(1, 65535) as u16;
        }
        if let Some(value) = body.get("client_id").and_then(Value::as_str) {
            mqtt.client_id = value.trim().to_string();
        }
        if let Some(value) = body.get("username").and_then(Value::as_str) {
            mqtt.username = value.trim().to_string();
        }
        if let Some(value) = body.get("topic_prefix").and_then(Value::as_str) {
            mqtt.topic_prefix = value.trim().to_string();
        }
        if let Some(value) = body.get("home_assistant_discovery").and_then(Value::as_bool) {
            mqtt.home_assistant_discovery = value;
        }
        if let Some(value) = body.get("password").and_then(Value::as_str) {
            if value == "-" {
                env.insert("MQTT_PASSWORD".into(), String::new());
                mqtt.password = String::new();
            } else if !value.trim().is_empty() {
                env.insert("MQTT_PASSWORD".into(), value.trim().to_string());
                mqtt.password = value.trim().to_string();
            }
        }
        config.mqtt = Some(mqtt);
    }
    let reloaded = save_and_load(runtime, &config, &env)?;
    runtime.apply_config(reloaded).await.map_err(|e| e.to_string())?;
    Ok(get_settings(runtime).await)
}

pub async fn update_energy(runtime: &HubRuntime, body: &Value) -> Result<Value, String> {
    let mut config = (*runtime.config_snapshot().await).clone();
    let energy = &mut config.energy;
    if let Some(value) = body.get("currency").and_then(Value::as_str) {
        let trimmed = value.trim();
        if !trimmed.is_empty() && trimmed.len() <= 8 {
            energy.currency = trimmed.to_string();
        }
    }
    if let Some(value) = body.get("import_price_per_kwh").and_then(Value::as_f64) {
        if !(0.0..=100.0).contains(&value) {
            return Err("import_price_per_kwh must be between 0 and 100".into());
        }
        energy.import_price_per_kwh = value;
    }
    if let Some(value) = body.get("export_price_per_kwh").and_then(Value::as_f64) {
        if !(0.0..=100.0).contains(&value) {
            return Err("export_price_per_kwh must be between 0 and 100".into());
        }
        energy.export_price_per_kwh = value;
    }
    if let Some(value) = body.get("low_tariff_enabled").and_then(Value::as_bool) {
        energy.low_tariff_enabled = value;
    }
    if let Some(value) = body.get("low_tariff_import_price_per_kwh").and_then(Value::as_f64) {
        if !(0.0..=100.0).contains(&value) {
            return Err("low_tariff_import_price_per_kwh must be between 0 and 100".into());
        }
        energy.low_tariff_import_price_per_kwh = value;
    }
    if let Some(value) = body.get("low_tariff_export_price_per_kwh").and_then(Value::as_f64) {
        if !(0.0..=100.0).contains(&value) {
            return Err("low_tariff_export_price_per_kwh must be between 0 and 100".into());
        }
        energy.low_tariff_export_price_per_kwh = value;
    }
    if let Some(value) = body.get("low_tariff_start").and_then(Value::as_str) {
        if valid_hhmm(value.trim()) {
            energy.low_tariff_start = value.trim().to_string();
        } else {
            return Err("low_tariff_start must be HH:MM".into());
        }
    }
    if let Some(value) = body.get("low_tariff_end").and_then(Value::as_str) {
        if valid_hhmm(value.trim()) {
            energy.low_tariff_end = value.trim().to_string();
        } else {
            return Err("low_tariff_end must be HH:MM".into());
        }
    }
    if let Some(value) = body.get("grid_fee_per_day").and_then(Value::as_f64) {
        if !(0.0..=1000.0).contains(&value) {
            return Err("grid_fee_per_day must be between 0 and 1000".into());
        }
        energy.grid_fee_per_day = value;
    }
    if let Some(value) = body.get("timezone_offset_minutes").and_then(Value::as_i64) {
        energy.timezone_offset_minutes = value.clamp(-840, 840) as i32;
    }
    if let Some(value) = body.get("co2_kg_per_kwh").and_then(Value::as_f64) {
        if !(0.0..=10.0).contains(&value) {
            return Err("co2_kg_per_kwh must be between 0 and 10".into());
        }
        energy.co2_kg_per_kwh = value;
    }
    if let Some(value) = body.get("season_mode").and_then(Value::as_str) {
        let mode = value.trim().to_ascii_lowercase();
        if !matches!(mode.as_str(), "auto" | "winter" | "summer" | "off") {
            return Err("season_mode must be auto, winter, summer or off".into());
        }
        energy.season_mode = mode;
    }
    let reloaded = save_and_load(runtime, &config, &HashMap::new())?;
    runtime.apply_config(reloaded).await.map_err(|e| e.to_string())?;
    Ok(get_settings(runtime).await)
}

fn valid_hhmm(value: &str) -> bool {
    let mut parts = value.split(':');
    let (Some(h), Some(m), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    matches!((h.parse::<u32>(), m.parse::<u32>()), (Ok(0..=23), Ok(0..=59)))
}

pub async fn update_safety(runtime: &HubRuntime, body: &Value) -> Result<Value, String> {
    let mut config = (*runtime.config_snapshot().await).clone();
    if let Some(value) = body.get("control_enabled").and_then(Value::as_bool) {
        config.safety.control_enabled = value;
    }
    if let Some(value) = body.get("dry_run").and_then(Value::as_bool) {
        config.safety.dry_run = value;
    }
    if let Some(value) = body.get("allow_cloud_control").and_then(Value::as_bool) {
        config.safety.allow_cloud_control = value;
    }
    if let Some(value) = body.get("require_confirmation").and_then(Value::as_bool) {
        config.safety.require_confirmation = value;
    }
    if let Some(value) = body.get("max_commands_per_minute").and_then(Value::as_u64) {
        config.safety.max_commands_per_minute = value.clamp(1, 1000) as u32;
    }
    if let Some(list) = body.get("allowlist").and_then(Value::as_array) {
        config.safety.allowlist = list
            .iter()
            .filter_map(Value::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
    }
    let reloaded = save_and_load(runtime, &config, &HashMap::new())?;
    runtime.apply_config(reloaded).await.map_err(|e| e.to_string())?;
    Ok(get_settings(runtime).await)
}

fn apply_deye_connection(
    config: &mut Config,
    host: Option<&str>,
    modbus_port: Option<u16>,
    solarman_port: Option<u16>,
) {
    fn visit(
        transport: &mut TransportConfig,
        host: Option<&str>,
        modbus_port: Option<u16>,
        solarman_port: Option<u16>,
    ) {
        match transport {
            TransportConfig::DeyeModbus { host: h, port, .. } => {
                if let Some(value) = host {
                    *h = value.to_string();
                }
                if let Some(value) = modbus_port {
                    *port = value;
                }
            }
            TransportConfig::DeyeSolarman { host: h, port, .. } => {
                if let Some(value) = host {
                    *h = value.to_string();
                }
                if let Some(value) = solarman_port {
                    *port = value;
                }
            }
            TransportConfig::DeyeHybrid { local, .. } => {
                visit(local.as_mut(), host, modbus_port, solarman_port);
            }
            _ => {}
        }
    }
    for device in &mut config.devices {
        visit(&mut device.transport, host, modbus_port, solarman_port);
    }
}

pub async fn update_credentials(runtime: &HubRuntime, body: &Value) -> Result<Value, String> {
    let mapping = [
        ("tuya_api_key", "TUYA_API_KEY"),
        ("tuya_access_id", "TUYA_ACCESS_ID"),
        ("tuya_access_secret", "TUYA_ACCESS_SECRET"),
        ("tuya_uid", "TUYA_UID"),
        ("tuya_region", "TUYA_REGION"),
        ("deye_app_id", "DEYE_APP_ID"),
        ("deye_app_secret", "DEYE_APP_SECRET"),
        ("deye_email", "DEYE_EMAIL"),
        ("deye_password", "DEYE_PASSWORD"),
        ("deye_region", "DEYE_REGION"),
        ("deye_modbus_host", "DEYE_MODBUS_HOST"),
        ("deye_modbus_port", "DEYE_MODBUS_PORT"),
        ("deye_solarman_port", "DEYE_SOLARMAN_PORT"),
        ("deye_logger_url", "DEYE_LOGGER_URL"),
        ("deye_logger_user", "DEYE_LOGGER_USER"),
        ("deye_logger_password", "DEYE_LOGGER_PASSWORD"),
    ];
    let mut env = HashMap::new();
    for (field, key) in mapping {
        if let Some(value) = body.get(field).and_then(Value::as_str) {
            let value = value.trim();
            if value == "-" {
                env.insert(key.into(), String::new());
            } else if !value.is_empty() {
                env.insert(key.into(), value.to_string());
            }
        }
    }
    if env.is_empty() {
        return Err("no credential fields supplied".into());
    }
    let mut config = (*runtime.config_snapshot().await).clone();
    let host = env
        .get("DEYE_MODBUS_HOST")
        .filter(|v| !v.is_empty())
        .cloned();
    let modbus_port = env
        .get("DEYE_MODBUS_PORT")
        .and_then(|v| v.parse::<u16>().ok());
    let solarman_port = env
        .get("DEYE_SOLARMAN_PORT")
        .and_then(|v| v.parse::<u16>().ok());
    apply_deye_connection(
        &mut config,
        host.as_deref(),
        modbus_port,
        solarman_port,
    );
    let reloaded = save_and_load(runtime, &config, &env)?;
    runtime.apply_config(reloaded).await.map_err(|e| e.to_string())?;
    Ok(get_settings(runtime).await)
}
