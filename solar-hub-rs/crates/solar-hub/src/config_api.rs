//! Settings management API: read a sanitized configuration view and update
//! AI, safety and credential (.env) settings from the Cindy plugin or UI.

use crate::config_save::plan_save;
use crate::engine::HubRuntime;
use serde_json::{Value, json};
use solar_core::config::{
    Config, PvSystemConfig, TransportConfig, env_map, parse_env_text, quote_env_value,
};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

fn env_path(runtime: &HubRuntime) -> Option<PathBuf> {
    runtime
        .config_path()
        .map(|path| path.parent().unwrap_or_else(|| Path::new(".")).join(".env"))
}

fn read_env_file(path: &Path) -> HashMap<String, String> {
    std::fs::read_to_string(path)
        .map(|text| parse_env_text(&text))
        .unwrap_or_default()
}

/// `.env` text with `updates` applied; keeps comments and unrelated keys.
fn updated_env_text(path: &Path, updates: &BTreeMap<String, String>) -> Result<String, String> {
    let mut lines: Vec<String> = match std::fs::read_to_string(path) {
        Ok(text) => text.lines().map(str::to_string).collect(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        // Never replace a file we could not read: it holds the other secrets.
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    for (key, value) in updates {
        let quoted = quote_env_value(value).map_err(|e| format!("{key}: {e}"))?;
        let assignment = format!("{key}={quoted}");
        let is_key = |line: &String| line.split_once('=').is_some_and(|(k, _)| k.trim() == key);
        // The last assignment wins when the file is read.
        if let Some(line) = lines.iter_mut().rev().find(|line| is_key(line)) {
            *line = assignment;
        } else {
            lines.push(assignment);
        }
    }
    Ok(lines.join("\n") + "\n")
}

fn write_env_file(path: &Path, body: &str) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, body).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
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
    let current = std::fs::read_to_string(&path).unwrap_or_default();
    let env = env_map(Some(&env_file));
    let plan = plan_save(&current, config, &env, env_updates)?;

    // Check the result before touching either file.
    let body = format!(
        "# Solar Hub configuration (updated via settings API).\n\n{}",
        plan.toml
    );
    let env_text = updated_env_text(&env_file, &plan.env)?;
    let mut vars = env;
    vars.extend(parse_env_text(&env_text));
    Config::parse_with_vars(&body, &vars)
        .and_then(|config| config.validate())
        .map_err(|e| format!("settings were not saved: {e}"))?;

    // .env first: config.toml may already refer to the new variables.
    if !plan.env.is_empty() {
        write_env_file(&env_file, &env_text)?;
    }
    std::fs::write(&path, body).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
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
                app_id, app_secret, ..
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
        "pv_system": config.pv_system,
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
    runtime
        .apply_config(reloaded)
        .await
        .map_err(|e| e.to_string())?;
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
    runtime
        .apply_config(reloaded)
        .await
        .map_err(|e| e.to_string())?;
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
        if let Some(value) = body
            .get("home_assistant_discovery")
            .and_then(Value::as_bool)
        {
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
    runtime
        .apply_config(reloaded)
        .await
        .map_err(|e| e.to_string())?;
    Ok(get_settings(runtime).await)
}

/// Replace the description of the PV system.
pub async fn update_pv_system(runtime: &HubRuntime, body: &Value) -> Result<Value, String> {
    let mut pv: PvSystemConfig =
        serde_json::from_value(body.clone()).map_err(|e| format!("invalid PV system: {e}"))?;
    check_pv_system(&mut pv)?;
    let mut config = (*runtime.config_snapshot().await).clone();
    config.pv_system = pv;
    let reloaded = save_and_load(runtime, &config, &HashMap::new())?;
    runtime
        .apply_config(reloaded)
        .await
        .map_err(|e| e.to_string())?;
    Ok(get_settings(runtime).await)
}

pub fn check_pv_system(pv: &mut PvSystemConfig) -> Result<(), String> {
    fn range(name: &str, value: f64, min: f64, max: f64) -> Result<(), String> {
        if value.is_finite() && (min..=max).contains(&value) {
            Ok(())
        } else {
            Err(format!("{name} must be between {min} and {max}"))
        }
    }
    if pv.latitude.is_some() != pv.longitude.is_some() {
        return Err("latitude and longitude belong together".into());
    }
    for (name, value, max) in [
        ("latitude", &mut pv.latitude, 90.0),
        ("longitude", &mut pv.longitude, 180.0),
    ] {
        if let Some(value) = value {
            range(name, *value, -max, max)?;
            // A kilometre is enough for the sun and does not show the house.
            *value = (*value * 100.0).round() / 100.0;
        }
    }
    for (name, value) in [
        ("inverter_kw", pv.inverter_kw),
        ("battery_kwh", pv.battery_kwh),
    ] {
        if let Some(value) = value {
            range(name, value, 0.0, 1000.0)?;
        }
    }
    range("loss_percent", pv.loss_percent, 0.0, 60.0)?;
    if !matches!(pv.optimizers.as_str(), "unknown" | "yes" | "no" | "partial") {
        return Err("optimizers must be unknown, yes, no or partial".into());
    }
    if !matches!(pv.shading.as_str(), "unknown" | "none" | "light" | "strong") {
        return Err("shading must be unknown, none, light or strong".into());
    }
    if pv.arrays.len() > crate::pv::MAX_ARRAYS {
        return Err(format!("at most {} panel groups", crate::pv::MAX_ARRAYS));
    }
    for (index, array) in pv.arrays.iter_mut().enumerate() {
        // The name reaches the AI prompt: one short line without control characters.
        array.name = array
            .name
            .chars()
            .filter(|c| !c.is_control())
            .take(40)
            .collect::<String>()
            .trim()
            .to_string();
        if array.name.is_empty() {
            array.name = format!("{}", index + 1);
        }
        range("peak_kwp", array.peak_kwp, 0.05, 1000.0)?;
        range("tilt", array.tilt, 0.0, 90.0)?;
        range("azimuth", array.azimuth, -180.0, 180.0)?;
        if array.mppt > 12 {
            return Err("mppt must be between 0 and 12".into());
        }
        if !matches!(array.mounting.as_str(), "free" | "building") {
            return Err("mounting must be free or building".into());
        }
    }
    Ok(())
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
    if let Some(value) = body
        .get("low_tariff_import_price_per_kwh")
        .and_then(Value::as_f64)
    {
        if !(0.0..=100.0).contains(&value) {
            return Err("low_tariff_import_price_per_kwh must be between 0 and 100".into());
        }
        energy.low_tariff_import_price_per_kwh = value;
    }
    if let Some(value) = body
        .get("low_tariff_export_price_per_kwh")
        .and_then(Value::as_f64)
    {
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
    runtime
        .apply_config(reloaded)
        .await
        .map_err(|e| e.to_string())?;
    Ok(get_settings(runtime).await)
}

fn valid_hhmm(value: &str) -> bool {
    let mut parts = value.split(':');
    let (Some(h), Some(m), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    matches!(
        (h.parse::<u32>(), m.parse::<u32>()),
        (Ok(0..=23), Ok(0..=59))
    )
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
    runtime
        .apply_config(reloaded)
        .await
        .map_err(|e| e.to_string())?;
    Ok(get_settings(runtime).await)
}

/// Address of the first Deye LAN connection: the inverter shown in the form.
fn primary_deye_host(config: &Config) -> Option<String> {
    fn host(transport: &TransportConfig) -> Option<&String> {
        match transport {
            TransportConfig::DeyeModbus { host, .. }
            | TransportConfig::DeyeSolarman { host, .. } => Some(host),
            TransportConfig::DeyeHybrid { local, .. } => host(local),
            _ => None,
        }
    }
    let (modbus_host, _) = first_deye_local(config);
    if !modbus_host.is_empty() {
        return Some(modbus_host);
    }
    config
        .devices
        .iter()
        .find_map(|device| host(&device.transport))
        .cloned()
}

/// Apply the connection form to the inverter it shows. Other inverters have a
/// different address and must keep it.
fn apply_deye_connection(
    config: &mut Config,
    host: Option<&str>,
    modbus_port: Option<u16>,
    solarman_port: Option<u16>,
) {
    fn visit(
        transport: &mut TransportConfig,
        current: &str,
        host: Option<&str>,
        modbus_port: Option<u16>,
        solarman_port: Option<u16>,
    ) {
        let (h, port, new_port) = match transport {
            TransportConfig::DeyeModbus { host, port, .. } => (host, port, modbus_port),
            TransportConfig::DeyeSolarman { host, port, .. } => (host, port, solarman_port),
            TransportConfig::DeyeHybrid { local, .. } => {
                return visit(local, current, host, modbus_port, solarman_port);
            }
            _ => return,
        };
        if h != current {
            return;
        }
        if let Some(value) = host {
            *h = value.to_string();
        }
        if let Some(value) = new_port {
            *port = value;
        }
    }
    let Some(current) = primary_deye_host(config) else {
        return;
    };
    for device in &mut config.devices {
        visit(
            &mut device.transport,
            &current,
            host,
            modbus_port,
            solarman_port,
        );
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
    let host = env.get("DEYE_MODBUS_HOST").cloned();
    let modbus_port = env
        .get("DEYE_MODBUS_PORT")
        .and_then(|v| v.parse::<u16>().ok());
    let solarman_port = env
        .get("DEYE_SOLARMAN_PORT")
        .and_then(|v| v.parse::<u16>().ok());
    apply_deye_connection(&mut config, host.as_deref(), modbus_port, solarman_port);
    let reloaded = save_and_load(runtime, &config, &env)?;
    runtime
        .apply_config(reloaded)
        .await
        .map_err(|e| e.to_string())?;
    Ok(get_settings(runtime).await)
}

#[cfg(test)]
#[path = "config_api_tests.rs"]
mod tests;
