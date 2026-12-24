//! Turns the running configuration back into `config.toml` text.
//!
//! The running configuration holds expanded values. Writing it as it is would
//! put secrets into `config.toml`, so for every save:
//!
//! 1. a value that came from a `${VAR}` reference gets that reference back,
//! 2. a secret typed directly into `config.toml` moves to `.env`,
//! 3. everything else (hosts, regions, names) stays exactly as it is.

use solar_core::config::{Config, TransportConfig, expand_vars};
use std::collections::{BTreeMap, HashMap, HashSet};
use toml::{Table, Value};

pub struct SavePlan {
    pub toml: String,
    /// Variables to store in `.env` before `config.toml` is written.
    pub env: BTreeMap<String, String>,
}

/// A field with special treatment. `var` is the variable the settings form
/// writes for the primary account; other accounts get a per-device name.
struct Field {
    name: &'static str,
    var: Option<&'static str>,
    secret: bool,
}

const fn secret(name: &'static str, var: Option<&'static str>) -> Field {
    Field {
        name,
        var,
        secret: true,
    }
}

const fn region(var: &'static str) -> Field {
    Field {
        name: "region",
        var: Some(var),
        secret: false,
    }
}

const DEYE_CLOUD: &[Field] = &[
    secret("app_id", Some("DEYE_APP_ID")),
    secret("app_secret", Some("DEYE_APP_SECRET")),
    secret("email", Some("DEYE_EMAIL")),
    secret("password", Some("DEYE_PASSWORD")),
    region("DEYE_REGION"),
];
const TUYA_CLOUD: &[Field] = &[
    secret("api_key", Some("TUYA_API_KEY")),
    secret("access_id", Some("TUYA_ACCESS_ID")),
    secret("access_secret", Some("TUYA_ACCESS_SECRET")),
    region("TUYA_REGION"),
];
const TUYA_LOCAL: &[Field] = &[secret("local_key", None)];
const SHELLY: &[Field] = &[secret("auth", None)];

/// HTTP headers that are safe to keep readable. Any other header may carry a
/// credential under a vendor-specific name.
const PUBLIC_HEADERS: &[&str] = &[
    "accept",
    "accept-language",
    "cache-control",
    "content-type",
    "user-agent",
];

/// Deliberately without a wildcard arm: a new transport does not compile until
/// someone decides which of its fields are secret.
fn fields(transport: &TransportConfig) -> &'static [Field] {
    match transport {
        TransportConfig::DeyeCloud { .. } => DEYE_CLOUD,
        TransportConfig::TuyaCloud { .. } => TUYA_CLOUD,
        TransportConfig::TuyaLocal { .. } => TUYA_LOCAL,
        TransportConfig::Shelly { .. } => SHELLY,
        // Headers have free-form names, see `Planner::transport`.
        TransportConfig::HttpJson { .. } => &[],
        // Children are visited separately.
        TransportConfig::DeyeHybrid { .. } => &[],
        TransportConfig::DeyeModbus { .. }
        | TransportConfig::DeyeSerial { .. }
        | TransportConfig::DeyeSolarman { .. }
        | TransportConfig::Simulated { .. } => &[],
    }
}

/// Cloud account a transport logs in to; the first one of each kind is the
/// account edited by the settings form.
fn account(transport: &TransportConfig) -> Option<[&str; 3]> {
    match transport {
        TransportConfig::DeyeCloud { app_id, email, .. } => Some(["deye", app_id, email]),
        TransportConfig::TuyaCloud {
            api_key, access_id, ..
        } => Some(["tuya", api_key, access_id]),
        _ => None,
    }
}

struct Planner<'a> {
    /// Variables as they are now.
    env: &'a HashMap<String, String>,
    /// Values entered by the user in this request.
    updates: &'a HashMap<String, String>,
    /// Secrets moved out of `config.toml`.
    moved: BTreeMap<String, String>,
    /// Variables referenced by the new `config.toml`.
    used: HashSet<String>,
    primary: Vec<[String; 3]>,
}

pub fn plan_save(
    current: &str,
    config: &Config,
    env: &HashMap<String, String>,
    updates: &HashMap<String, String>,
) -> Result<SavePlan, String> {
    let mut table = Table::try_from(config).map_err(|e| e.to_string())?;
    let mut after = env.clone();
    after.extend(updates.clone());
    // An unreadable file has no references to keep; its secrets still move.
    if let Ok(raw) = toml::from_str::<Table>(current) {
        restore_table(&mut table, &raw, &[env, &after]);
    }

    let mut planner = Planner {
        env,
        updates,
        moved: BTreeMap::new(),
        used: HashSet::new(),
        primary: Vec::new(),
    };
    for value in table.values() {
        collect_references(value, &mut planner.used);
    }
    for (section, name, var) in [
        ("hub", "api_token", "SOLARHUB_API_TOKEN"),
        ("ai", "api_key", "LLM_API_KEY"),
        ("mqtt", "password", "MQTT_PASSWORD"),
    ] {
        if let Some(Value::Table(section_table)) = table.get_mut(section) {
            planner.field(section_table, &secret(name, Some(var)), section, true);
        }
    }
    if let Some(Value::Table(ai)) = table.get_mut("ai")
        && ai.get("api_key").and_then(Value::as_str) == Some("")
        && planner.value_of("LLM_API_KEY").is_empty()
    {
        // Keep the reference so a key added to .env later is picked up.
        ai.insert("api_key".into(), Value::String("${LLM_API_KEY}".into()));
    }
    if let Some(Value::Array(devices)) = table.get_mut("devices") {
        for (device, value) in config.devices.iter().zip(devices) {
            if let Value::Table(device_table) = value {
                planner.transport(device_table, &device.transport, &device.id);
            }
        }
    }

    // Back to the typed form to keep the usual field order in the file.
    let clean: Config = table
        .try_into()
        .map_err(|e: toml::de::Error| e.to_string())?;
    let mut env = planner.moved;
    env.extend(updates.clone());
    Ok(SavePlan {
        toml: toml::to_string_pretty(&clean).map_err(|e| e.to_string())?,
        env,
    })
}

impl Planner<'_> {
    fn transport(&mut self, table: &mut Table, transport: &TransportConfig, id: &str) {
        if let TransportConfig::DeyeHybrid { local, cloud } = transport {
            for (key, child) in [("local", Some(local)), ("cloud", cloud.as_ref())] {
                if let (Some(child), Some(Value::Table(child_table))) = (child, table.get_mut(key))
                {
                    self.transport(child_table, child, id);
                }
            }
            return;
        }
        let primary = self.is_primary(transport);
        for field in fields(transport) {
            self.field(table, field, id, primary);
        }
        if let TransportConfig::HttpJson { .. } = transport
            && let Some(Value::Table(headers)) = table.get_mut("headers")
        {
            for (name, value) in headers.iter_mut() {
                if !PUBLIC_HEADERS.contains(&name.to_ascii_lowercase().as_str()) {
                    self.move_literal(value, None, &format!("{id}_{name}"));
                }
            }
        }
    }

    fn is_primary(&mut self, transport: &TransportConfig) -> bool {
        let Some(account) = account(transport) else {
            return false;
        };
        match self.primary.iter().find(|known| known[0] == account[0]) {
            Some(known) => known.iter().eq(account.iter()),
            None => {
                self.primary.push(account.map(str::to_string));
                true
            }
        }
    }

    fn field(&mut self, table: &mut Table, field: &Field, owner: &str, primary: bool) {
        let Some(value) = table.get_mut(field.name) else {
            return;
        };
        if let Some(var) = field.var
            && primary
            && self.updates.contains_key(var)
        {
            self.used.insert(var.to_string());
            *value = reference(var);
        } else if field.secret {
            self.move_literal(value, field.var, &format!("{owner}_{}", field.name));
        }
    }

    fn move_literal(&mut self, value: &mut Value, var: Option<&str>, label: &str) {
        let Some(text) = value.as_str() else { return };
        if text.is_empty() || text.contains("${") {
            return;
        }
        let secret = text.to_string();
        let name = self.variable_for(&secret, var, label);
        if self.value_of(&name) != secret {
            self.moved.insert(name.clone(), secret);
        }
        self.used.insert(name.clone());
        *value = reference(&name);
    }

    /// The usual variable when it is free or already holds this secret,
    /// otherwise a name of its own for this device.
    fn variable_for(&self, secret: &str, var: Option<&str>, label: &str) -> String {
        if let Some(var) = var
            && !self.updates.contains_key(var)
            && (self.value_of(var) == secret
                || self.value_of(var).is_empty() && !self.used.contains(var))
        {
            return var.to_string();
        }
        let label: String = label
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_uppercase()
                } else {
                    '_'
                }
            })
            .collect();
        let base = format!("SOLARHUB_SECRET_{label}");
        let mut name = base.clone();
        let mut n = 2;
        while self.used.contains(&name) && self.value_of(&name) != secret {
            name = format!("{base}_{n}");
            n += 1;
        }
        name
    }

    fn value_of(&self, var: &str) -> &str {
        self.updates
            .get(var)
            .or_else(|| self.moved.get(var))
            .or_else(|| self.env.get(var))
            .map_or("", String::as_str)
    }
}

fn reference(var: &str) -> Value {
    Value::String(format!("${{{var}}}"))
}

/// Put back `${VAR}` references whose value did not change.
fn restore_table(new: &mut Table, raw: &Table, envs: &[&HashMap<String, String>; 2]) {
    for (key, value) in new.iter_mut() {
        if let Some(raw_value) = raw.get(key) {
            restore(value, raw_value, envs);
        }
    }
}

fn restore(new: &mut Value, raw: &Value, envs: &[&HashMap<String, String>; 2]) {
    match (new, raw) {
        (Value::String(value), Value::String(template)) if template.contains("${") => {
            if envs.iter().any(|env| expand_vars(template, env) == *value) {
                *value = template.clone();
            }
        }
        (Value::Table(new), Value::Table(raw)) => restore_table(new, raw, envs),
        (Value::Array(new), Value::Array(raw)) => {
            for item in new {
                // Devices and rules are matched by id, never by position.
                if let Some(id) = item.get("id").cloned()
                    && let Some(raw_item) = raw.iter().find(|raw| raw.get("id") == Some(&id))
                {
                    restore(item, raw_item, envs);
                }
            }
        }
        _ => {}
    }
}

fn collect_references(value: &Value, used: &mut HashSet<String>) {
    match value {
        Value::String(text) => {
            for part in text.split("${").skip(1) {
                if let Some((name, _)) = part.split_once('}') {
                    used.insert(name.to_string());
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|item| collect_references(item, used)),
        Value::Table(table) => table
            .values()
            .for_each(|item| collect_references(item, used)),
        _ => {}
    }
}
