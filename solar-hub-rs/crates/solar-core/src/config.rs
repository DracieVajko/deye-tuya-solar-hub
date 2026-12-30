use crate::error::{CoreError, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Top level configuration. Everything has a sane default so a fresh install
/// only needs a device list.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Config {
    pub hub: HubConfig,
    pub network: NetworkConfig,
    pub safety: SafetyConfig,
    pub storage: StorageConfig,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mqtt: Option<MqttConfig>,
    pub ai: AiConfig,
    pub energy: EnergyConfig,
    pub pv_system: PvSystemConfig,
    pub devices: Vec<DeviceConfig>,
    pub rules: Vec<RuleConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HubConfig {
    pub host: String,
    pub port: u16,
    /// Bearer token required by the REST API when set.
    pub api_token: String,
    pub poll_interval_secs: u64,
    pub log_level: String,
    /// Mark readings older than this as stale.
    pub stale_after_secs: i64,
    /// Watch config.toml/.env and hot-reload connectors, rules and safety.
    #[serde(default = "default_true")]
    pub watch_config: bool,
}

impl Default for HubConfig {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".into(),
            port: 8787,
            api_token: String::new(),
            poll_interval_secs: 15,
            log_level: "info".into(),
            stale_after_secs: 300,
            watch_config: true,
        }
    }
}

fn default_true() -> bool {
    true
}

/// Optional AI advisor: any OpenAI-compatible `/chat/completions` endpoint
/// (LM Studio, Ollama, llama.cpp server, or a hosted API).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AiConfig {
    pub enabled: bool,
    /// Base URL including `/v1`, e.g. `http://127.0.0.1:1234/v1` (LM Studio) or
    /// `http://127.0.0.1:11434/v1` (Ollama).
    pub base_url: String,
    pub model: String,
    /// Bearer token for hosted APIs; keep empty for local models.
    pub api_key: String,
    pub timeout_secs: u64,
    /// Maximum tokens for the answer.
    pub max_tokens: u32,
    /// Optional reasoning effort hint for reasoning models (`"none"` disables
    /// thinking on LM Studio / llama.cpp). Empty leaves the server default.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub reasoning_effort: String,
    /// Read-only wording appended to the system prompt.
    pub system_prompt: String,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            base_url: "http://127.0.0.1:1234/v1".into(),
            model: "local-model".into(),
            api_key: String::new(),
            timeout_secs: 60,
            max_tokens: 600,
            reasoning_effort: String::new(),
            system_prompt: "You are an energy advisor for a home solar system. Use only the telemetry supplied in the user message; never invent readings. If a value is missing or stale, say so. You are read-only: suggest actions for the user to confirm, never claim you changed a device."
                .into(),
        }
    }
}

/// Electricity prices and tariff assumptions used for cost/savings analysis,
/// AI optimisation context and Excel exports.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct EnergyConfig {
    pub currency: String,
    /// Default (high-tariff) import price per kWh.
    pub import_price_per_kwh: f64,
    /// Feed-in / export price per kWh.
    pub export_price_per_kwh: f64,
    /// Optional cheaper night/low-tariff window (e.g. 22:00-06:00).
    pub low_tariff_enabled: bool,
    pub low_tariff_import_price_per_kwh: f64,
    pub low_tariff_export_price_per_kwh: f64,
    /// Local time "HH:MM"; the window may cross midnight.
    pub low_tariff_start: String,
    pub low_tariff_end: String,
    /// Fixed grid fee per day (added to the period cost summary).
    pub grid_fee_per_day: f64,
    /// Local timezone offset from UTC in minutes (e.g. 60 for CET).
    pub timezone_offset_minutes: i32,
    /// CO2 intensity of grid import in kg/kWh (optional reporting).
    pub co2_kg_per_kwh: f64,
    /// Season mode: auto | winter | summer | off.
    /// - winter: prioritize heating / boiler, keep battery reserve for evenings.
    /// - summer: prioritize export / cooling, avoid overcharging battery.
    /// - auto: follow low-tariff window and measured surplus.
    /// - off: season mode ignored.
    pub season_mode: String,
}

impl Default for EnergyConfig {
    fn default() -> Self {
        Self {
            currency: "EUR".into(),
            import_price_per_kwh: 0.20,
            export_price_per_kwh: 0.08,
            low_tariff_enabled: false,
            low_tariff_import_price_per_kwh: 0.12,
            low_tariff_export_price_per_kwh: 0.05,
            low_tariff_start: "22:00".into(),
            low_tariff_end: "06:00".into(),
            grid_fee_per_day: 0.0,
            timezone_offset_minutes: 60,
            co2_kg_per_kwh: 0.15,
            season_mode: "auto".into(),
        }
    }
}

/// The owner's description of the panels, for the expected production and the
/// AI advisor. Empty fields mean "not filled in".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PvSystemConfig {
    /// Rounded to about one kilometre when it is saved from the page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latitude: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub longitude: Option<f64>,
    /// Largest AC output of the inverter in kW.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inverter_kw: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub battery_kwh: Option<f64>,
    /// Panel optimizers: unknown | yes | no | partial.
    pub optimizers: String,
    /// Shade on the panels: unknown | none | light | strong.
    pub shading: String,
    /// Cables, inverter, dirt and mismatch together; PVGIS suggests 14 %.
    pub loss_percent: f64,
    /// Ask the European PVGIS service for the expected production. Sends the
    /// rounded position and the panel data, so it is off until turned on.
    pub pvgis_enabled: bool,
    pub arrays: Vec<PvArrayConfig>,
}

impl Default for PvSystemConfig {
    fn default() -> Self {
        Self {
            latitude: None,
            longitude: None,
            inverter_kw: None,
            battery_kwh: None,
            optimizers: "unknown".into(),
            shading: "unknown".into(),
            loss_percent: 14.0,
            pvgis_enabled: false,
            arrays: Vec::new(),
        }
    }
}

/// Panels with the same tilt and direction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PvArrayConfig {
    pub name: String,
    pub peak_kwp: f64,
    /// Degrees from horizontal.
    pub tilt: f64,
    /// 0 = south, -90 = east, 90 = west (the PVGIS convention).
    pub azimuth: f64,
    /// free = air behind the panels, building = built into the roof.
    pub mounting: String,
    /// Inverter input (MPPT) the panels are connected to; 0 = not known.
    pub mppt: u8,
}

impl Default for PvArrayConfig {
    fn default() -> Self {
        Self {
            name: String::new(),
            peak_kwp: 0.0,
            tilt: 35.0,
            azimuth: 0.0,
            mounting: "free".into(),
            mppt: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct NetworkConfig {
    /// CIDR scanned by `solarhub scan`. Empty means "use the local /24".
    pub subnet: String,
    pub scan_ports: Vec<u16>,
    pub scan_timeout_ms: u64,
    /// Listen for Tuya UDP broadcasts (ports 6666/6667).
    pub tuya_discovery: bool,
}

impl Default for NetworkConfig {
    fn default() -> Self {
        Self {
            subnet: String::new(),
            scan_ports: vec![502, 8899, 6668, 80, 443],
            scan_timeout_ms: 400,
            tuya_discovery: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SafetyConfig {
    /// Master switch. While false every command is a dry run.
    pub control_enabled: bool,
    /// When true commands are evaluated and audited but never sent.
    pub dry_run: bool,
    /// `device:command` or `*:command` patterns allowed to write.
    pub allowlist: Vec<String>,
    pub max_commands_per_minute: u32,
    pub require_confirmation: bool,
    /// Cloud control is separate because cloud data is delayed.
    pub allow_cloud_control: bool,
}

impl Default for SafetyConfig {
    fn default() -> Self {
        Self {
            control_enabled: false,
            dry_run: true,
            allowlist: Vec::new(),
            max_commands_per_minute: 10,
            require_confirmation: true,
            allow_cloud_control: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct StorageConfig {
    pub db_path: String,
    pub retention_days: u32,
}

impl Default for StorageConfig {
    fn default() -> Self {
        Self {
            db_path: String::new(),
            retention_days: 365,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MqttConfig {
    pub host: String,
    pub port: u16,
    pub client_id: String,
    pub username: String,
    pub password: String,
    pub topic_prefix: String,
    pub home_assistant_discovery: bool,
}

impl Default for MqttConfig {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".into(),
            port: 1883,
            client_id: "solarhub".into(),
            username: String::new(),
            password: String::new(),
            topic_prefix: "solarhub".into(),
            home_assistant_discovery: true,
        }
    }
}

/// One configured device. `kind` selects the transport; the remaining fields
/// are transport specific.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceConfig {
    pub id: String,
    pub name: String,
    /// Polling interval in seconds. `0` means "use the hub-wide
    /// `hub.poll_interval_secs`". Cloud connectors (Deye Cloud, Tuya Cloud)
    /// should use a longer interval (e.g. 300 s) to avoid rate limits; local
    /// connectors (Modbus, Tuya Local, Shelly) can stay at the hub default.
    #[serde(default = "default_device_poll_interval")]
    pub poll_interval_secs: u64,
    #[serde(flatten)]
    pub transport: TransportConfig,
}

fn default_device_poll_interval() -> u64 {
    0 // 0 = use hub.poll_interval_secs
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TransportConfig {
    /// Deye/Sunsynk hybrid inverter over Modbus TCP (port 502).
    DeyeModbus {
        host: String,
        #[serde(default = "default_modbus_port")]
        port: u16,
        #[serde(default = "default_slave_id")]
        slave_id: u8,
        #[serde(default = "default_deye_model")]
        model: String,
    },
    /// Deye over RS485/USB serial (Modbus RTU).
    DeyeSerial {
        port: String,
        #[serde(default = "default_baudrate")]
        baudrate: u32,
        #[serde(default = "default_slave_id")]
        slave_id: u8,
        #[serde(default = "default_deye_model")]
        model: String,
    },
    /// Deye/Solarman logger over TCP 8899 (Solarman V5 framing).
    DeyeSolarman {
        host: String,
        #[serde(default = "default_solarman_port")]
        port: u16,
        #[serde(default = "default_slave_id")]
        slave_id: u8,
        #[serde(default = "default_deye_model")]
        model: String,
        /// Logger serial number (printed on the stick / shown in the app).
        #[serde(default)]
        logger_serial: u32,
    },
    /// Deye Cloud OpenAPI (delayed data; never used for real-time control).
    DeyeCloud {
        #[serde(default)]
        app_id: String,
        #[serde(default)]
        app_secret: String,
        #[serde(default)]
        email: String,
        #[serde(default)]
        password: String,
        #[serde(default = "default_region")]
        region: String,
        #[serde(default)]
        device_sn: String,
        /// Business members: company id used for the token (optional).
        #[serde(default)]
        company_id: String,
    },
    /// Tuya cloud (open platform) account.
    TuyaCloud {
        #[serde(default)]
        access_id: String,
        #[serde(default)]
        access_secret: String,
        #[serde(default)]
        uid: String,
        #[serde(default = "default_region")]
        region: String,
        #[serde(default)]
        base_url: String,
        /// End-user API key (`sk-...`); when set it is used instead of
        /// access_id/access_secret.
        #[serde(default)]
        api_key: String,
    },
    /// Tuya device on the LAN (protocol 3.3/3.4; 3.5 is not supported).
    TuyaLocal {
        host: String,
        #[serde(default = "default_tuya_port")]
        port: u16,
        device_id: String,
        local_key: String,
        #[serde(default = "default_tuya_version")]
        version: String,
        /// DP code -> canonical metric overrides.
        #[serde(default)]
        metric_map: HashMap<String, String>,
    },
    /// Shelly device on the LAN (Gen1 and Gen2+ HTTP API).
    Shelly {
        host: String,
        #[serde(default)]
        auth: String,
    },
    /// Any JSON HTTP endpoint. `metric` names the canonical value to extract.
    HttpJson {
        url: String,
        #[serde(default = "default_json_path")]
        json_path: String,
        #[serde(default = "default_http_metric")]
        metric: String,
        #[serde(default)]
        headers: HashMap<String, String>,
        #[serde(default = "default_http_timeout")]
        timeout_secs: u64,
    },
    /// One logical device with a local transport and an optional cloud
    /// fallback (Deye local Modbus/Solarman first, Deye Cloud when local is
    /// unreachable). Child transports use the same device id.
    DeyeHybrid {
        local: Box<TransportConfig>,
        #[serde(default)]
        cloud: Option<Box<TransportConfig>>,
    },
    /// Deterministic fake device for tests and demos.
    Simulated {
        #[serde(default)]
        online: bool,
        #[serde(default)]
        metrics: HashMap<String, f64>,
    },
}

fn default_modbus_port() -> u16 {
    502
}
fn default_solarman_port() -> u16 {
    8899
}
fn default_slave_id() -> u8 {
    1
}
fn default_baudrate() -> u32 {
    9600
}
fn default_deye_model() -> String {
    "SG05LP3".into()
}
fn default_region() -> String {
    "eu".into()
}
fn default_tuya_port() -> u16 {
    6668
}
fn default_tuya_version() -> String {
    "3.3".into()
}
fn default_json_path() -> String {
    "value".into()
}
fn default_http_metric() -> String {
    "power".into()
}
fn default_http_timeout() -> u64 {
    10
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RuleConfig {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub dry_run: bool,
    /// Expression such as `grid_power < -1500 AND battery_soc > 80`.
    pub when: String,
    pub for_seconds: u64,
    pub cooldown_seconds: u64,
    pub action: RuleActionConfig,
}

impl Default for RuleConfig {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            enabled: false,
            dry_run: true,
            when: String::new(),
            for_seconds: 0,
            cooldown_seconds: 60,
            action: RuleActionConfig::Notify {
                message: String::new(),
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RuleActionConfig {
    Command {
        device: String,
        command: String,
        #[serde(default)]
        value: serde_json::Value,
    },
    /// Send the same command to every device carrying a semantic role
    /// (e.g. all `smart_plug` or `ev_charger` devices).
    CommandRole {
        role: String,
        command: String,
        #[serde(default)]
        value: serde_json::Value,
    },
    Notify {
        message: String,
    },
    SetRuleEnabled {
        rule: String,
        enabled: bool,
    },
}

impl Config {
    /// Load from an explicit path. `${VAR}` references are expanded from the
    /// environment so secrets do not have to be stored in the file.
    pub fn load(path: &Path) -> Result<Self> {
        Self::load_from_files(path, None)
    }

    /// Load the config and expand `${VAR}` from the process environment plus
    /// an optional `.env` file. Values in the `.env` file take precedence, so
    /// editing credentials in `.env` and hot-reloading works even after the
    /// process environment was populated at startup.
    pub fn load_from_files(path: &Path, env_file: Option<&Path>) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| CoreError::Config(format!("cannot read {}: {e}", path.display())))?;
        let vars = env_map(env_file);
        let mut config = Self::parse_with_vars(&text, &vars)?;
        if let Some(token) = vars.get("SOLARHUB_API_TOKEN")
            && !token.is_empty()
        {
            config.hub.api_token = token.clone();
        }
        config.resolve_paths(path);
        config.validate()?;
        Ok(config)
    }

    /// Parse TOML and expand `${VAR}` from `vars`. References inside strings
    /// are expanded after parsing, so a secret may contain quotes or
    /// backslashes. Files that only parse once expanded (`port = ${PORT}`)
    /// fall back to plain text expansion.
    pub fn parse_with_vars(text: &str, vars: &HashMap<String, String>) -> Result<Self> {
        if let Ok(mut table) = toml::from_str::<toml::Table>(text) {
            table
                .iter_mut()
                .for_each(|(_, value)| expand_value(value, vars));
            if let Ok(config) = table.try_into() {
                return Ok(config);
            }
        }
        Ok(toml::from_str(&expand_env_with(text, Some(vars)))?)
    }

    pub fn load_default() -> Result<Self> {
        let path = default_config_path();
        if path.exists() {
            return Self::load(&path);
        }
        let mut config = Config::default();
        config.resolve_paths(&path);
        config.validate()?;
        Ok(config)
    }

    fn resolve_paths(&mut self, config_path: &Path) {
        if self.storage.db_path.is_empty() {
            let dir = config_path
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_else(data_dir);
            self.storage.db_path = dir.join("solarhub.db").to_string_lossy().to_string();
        }
    }

    pub fn validate(&self) -> Result<()> {
        if self.devices.is_empty() {
            return Ok(());
        }
        let mut seen = std::collections::HashSet::new();
        for device in &self.devices {
            if device.id.trim().is_empty() {
                return Err(CoreError::Config("device id must not be empty".into()));
            }
            if !seen.insert(device.id.clone()) {
                return Err(CoreError::Config(format!(
                    "duplicate device id '{}'",
                    device.id
                )));
            }
        }
        for rule in &self.rules {
            if rule.id.trim().is_empty() {
                return Err(CoreError::Config("rule id must not be empty".into()));
            }
        }
        Ok(())
    }

    pub fn device(&self, id: &str) -> Option<&DeviceConfig> {
        self.devices.iter().find(|d| d.id == id)
    }

    /// Template written by `solarhub init`.
    pub fn example_toml() -> String {
        r#"# Solar Hub configuration
# Tip: run `solarhub setup` for an interactive menu that writes this file and
# the .env file (credentials) for you.
# Secrets can be referenced as ${ENV_VAR} and are expanded at load time.

[hub]
host = "127.0.0.1"
port = 8787
api_token = "${SOLARHUB_API_TOKEN}"
poll_interval_secs = 15
log_level = "info"
stale_after_secs = 300
watch_config = true      # hot-reload config.toml / .env (connectors, rules, safety)

[network]
subnet = ""              # empty = local /24
scan_ports = [502, 8899, 6668, 80, 443]
scan_timeout_ms = 400
tuya_discovery = true

[safety]
control_enabled = false  # master switch: false = dry run everywhere
dry_run = true
allowlist = []           # e.g. ["bojler-1:switch", "deye-main:battery_max_charge_current"]
max_commands_per_minute = 10
require_confirmation = true
allow_cloud_control = false   # cloud order control needs this too (delayed data)

[storage]
db_path = ""             # empty = next to this file
retention_days = 365

# --- Optional AI advisor (OpenAI-compatible endpoint) ------------------------
#[ai]
#enabled = false
#base_url = "http://127.0.0.1:1234/v1"   # LM Studio; Ollama: http://127.0.0.1:11434/v1
#model = "local-model"
#api_key = "${LLM_API_KEY}"               # empty for local models
#timeout_secs = 60

# --- Devices ---------------------------------------------------------------
#[[devices]]
#id = "deye-main"
#name = "Deye inverter"
#kind = "deye_modbus"
#host = "192.168.1.50"
#port = 502
#slave_id = 1
#model = "SG05LP3"

# Local first, cloud as fallback for the SAME logical device:
#[[devices]]
#id = "deye-main"
#name = "Deye inverter"
#kind = "deye_hybrid"
#[devices.local]
#kind = "deye_modbus"          # or deye_solarman (8899) / deye_serial (RS485)
#host = "192.168.1.50"
#port = 502
#slave_id = 1
#model = "SG05LP3"
#[devices.cloud]
#kind = "deye_cloud"
#app_id = "${DEYE_APP_ID}"
#app_secret = "${DEYE_APP_SECRET}"
#email = "${DEYE_EMAIL}"
#password = "${DEYE_PASSWORD}"
#region = "eu"                # eu / us (am) / india
#device_sn = ""                # blank = first device on the account
#company_id = ""               # only for business-member accounts

#[[devices]]
#id = "tuya-cloud"
#name = "Tuya account"
#kind = "tuya_cloud"
# Either the end-user key from the Tuya app:
#api_key = "${TUYA_API_KEY}"
# ... or an IoT platform app:
#access_id = "${TUYA_ACCESS_ID}"
#access_secret = "${TUYA_ACCESS_SECRET}"
#uid = "${TUYA_UID}"
#region = "eu"

#[[devices]]
#id = "bojler-1"
#name = "Boiler"
#kind = "tuya_local"
#host = "192.168.1.21"
#device_id = "bf..."
#local_key = "${BOJLER_LOCAL_KEY}"
#version = "3.3"

# --- Rules -----------------------------------------------------------------
#[[rules]]
#id = "surplus-to-boiler"
#name = "Use PV surplus for the boiler"
#enabled = false
#dry_run = true
#when = "grid_power < -1500 AND battery_soc > 70"
#for_seconds = 60
#cooldown_seconds = 300
#[rules.action]
#type = "command"
#device = "bojler-1"
#command = "switch"
#value = true
"#
        .to_string()
    }
}

/// Process environment overlaid with an optional `.env` file.
pub fn env_map(env_file: Option<&Path>) -> HashMap<String, String> {
    let mut vars: HashMap<String, String> = std::env::vars().collect();
    if let Some(path) = env_file
        && let Ok(text) = std::fs::read_to_string(path)
    {
        vars.extend(parse_env_text(&text));
    }
    vars
}

/// Parse `.env` text: `KEY=value`, `KEY='literal'` or `KEY="escaped"`.
pub fn parse_env_text(text: &str) -> HashMap<String, String> {
    let mut vars = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        vars.insert(key.to_string(), unquote_env_value(value.trim()));
    }
    vars
}

fn unquote_env_value(value: &str) -> String {
    let inner = |quote: char| {
        value
            .strip_prefix(quote)
            .and_then(|rest| rest.strip_suffix(quote))
    };
    if let Some(literal) = inner('\'') {
        return literal.to_string();
    }
    let Some(escaped) = inner('"') else {
        return value.to_string();
    };
    let mut out = String::with_capacity(escaped.len());
    let mut chars = escaped.chars().peekable();
    while let Some(c) = chars.next() {
        match chars.peek() {
            Some(next @ ('\\' | '"' | '$')) if c == '\\' => {
                out.push(*next);
                chars.next();
            }
            _ => out.push(c),
        }
    }
    out
}

/// Quote a value for `.env` so that both this parser and `dotenvy` (used at
/// startup) read it back unchanged. Control characters are rejected: a line
/// break would add another variable to the file.
pub fn quote_env_value(value: &str) -> Result<String> {
    if value.chars().any(char::is_control) {
        return Err(CoreError::Config(
            "a stored value must not contain line breaks or control characters".into(),
        ));
    }
    let plain = |c: char| c.is_ascii_alphanumeric() || "_-./:@+=,%~".contains(c);
    if value.chars().all(plain) {
        return Ok(value.to_string());
    }
    if !value.contains('\'') {
        return Ok(format!("'{value}'"));
    }
    let mut out = String::from("\"");
    for c in value.chars() {
        if matches!(c, '\\' | '"' | '$') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    Ok(out)
}

/// Replace `${VAR}` references; unknown variables become empty.
pub fn expand_vars(text: &str, vars: &HashMap<String, String>) -> String {
    expand_env_with(text, Some(vars))
}

fn expand_value(value: &mut toml::Value, vars: &HashMap<String, String>) {
    match value {
        toml::Value::String(text) if text.contains("${") => *text = expand_vars(text, vars),
        toml::Value::Array(items) => items.iter_mut().for_each(|item| expand_value(item, vars)),
        toml::Value::Table(table) => {
            table
                .iter_mut()
                .for_each(|(_, item)| expand_value(item, vars));
        }
        _ => {}
    }
}

#[cfg(test)]
fn expand_env(text: &str) -> String {
    expand_env_with(text, None)
}

fn expand_env_with(text: &str, vars: Option<&HashMap<String, String>>) -> String {
    let mut out = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '$'
            && i + 1 < chars.len()
            && chars[i + 1] == '{'
            && let Some(end) = chars[i + 2..].iter().position(|c| *c == '}')
        {
            let name: String = chars[i + 2..i + 2 + end].iter().collect();
            let value = match vars {
                Some(vars) => vars.get(&name).cloned(),
                None => std::env::var(&name).ok(),
            };
            if let Some(value) = value {
                out.push_str(&value);
            }
            i = i + 2 + end + 1;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

pub fn default_config_path() -> PathBuf {
    if let Ok(explicit) = std::env::var("SOLARHUB_CONFIG")
        && !explicit.is_empty()
    {
        return PathBuf::from(explicit);
    }
    config_dir().join("config.toml")
}

pub fn config_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata).join("solarhub");
        }
    }
    #[cfg(not(windows))]
    {
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME")
            && !xdg.is_empty()
        {
            return PathBuf::from(xdg).join("solarhub");
        }
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join(".config").join("solarhub");
        }
    }
    PathBuf::from(".").join("solarhub")
}

pub fn data_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            return PathBuf::from(local).join("solarhub");
        }
    }
    #[cfg(not(windows))]
    {
        if let Ok(xdg) = std::env::var("XDG_DATA_HOME")
            && !xdg.is_empty()
        {
            return PathBuf::from(xdg).join("solarhub");
        }
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("solarhub");
        }
    }
    PathBuf::from(".").join("solarhub-data")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tagged_device() {
        let config: Config = toml::from_str(
            r#"
            [[devices]]
            id = "d1"
            name = "Inverter"
            kind = "deye_modbus"
            host = "10.0.0.2"
            "#,
        )
        .unwrap();
        assert_eq!(config.devices.len(), 1);
        assert!(matches!(
            config.devices[0].transport,
            TransportConfig::DeyeModbus { .. }
        ));
    }

    #[test]
    fn duplicate_ids_rejected() {
        let config: Config = toml::from_str(
            r#"
            [[devices]]
            id = "d1"
            name = "A"
            kind = "simulated"
            [[devices]]
            id = "d1"
            name = "B"
            kind = "simulated"
            "#,
        )
        .unwrap();
        assert!(config.validate().is_err());
    }

    #[test]
    fn config_serializes_and_parses_back() {
        let mut config = Config::default();
        config.devices.push(DeviceConfig {
            id: "deye-main".into(),
            name: "Deye inverter".into(),
            poll_interval_secs: 0,
            transport: TransportConfig::DeyeHybrid {
                local: Box::new(TransportConfig::DeyeModbus {
                    host: "192.168.1.50".into(),
                    port: 502,
                    slave_id: 1,
                    model: "SG05LP3".into(),
                }),
                cloud: Some(Box::new(TransportConfig::DeyeCloud {
                    app_id: "${DEYE_APP_ID}".into(),
                    app_secret: "${DEYE_APP_SECRET}".into(),
                    email: "${DEYE_EMAIL}".into(),
                    password: "${DEYE_PASSWORD}".into(),
                    region: "eu".into(),
                    device_sn: String::new(),
                    company_id: String::new(),
                })),
            },
        });
        config.devices.push(DeviceConfig {
            id: "tuya-cloud".into(),
            name: "Tuya".into(),
            poll_interval_secs: 0,
            transport: TransportConfig::TuyaCloud {
                access_id: String::new(),
                access_secret: String::new(),
                uid: String::new(),
                region: "eu".into(),
                base_url: String::new(),
                api_key: "${TUYA_API_KEY}".into(),
            },
        });
        let text = toml::to_string_pretty(&config).expect("serialize");
        let parsed: Config = toml::from_str(&text).expect("parse back");
        assert_eq!(parsed.devices.len(), 2);
        assert!(matches!(
            parsed.devices[0].transport,
            TransportConfig::DeyeHybrid { .. }
        ));
        assert_eq!(parsed.hub.port, config.hub.port);
        // sanity: a hybrid device table must not lose its nested transport
        assert!(text.contains("deye_main") || text.contains("deye_modbus"));
    }

    #[test]
    fn env_file_overrides_process_env_for_expansion() {
        let dir = std::env::temp_dir().join("solarhub-config-test");
        std::fs::create_dir_all(&dir).unwrap();
        let env_path = dir.join(".env");
        std::fs::write(&env_path, "SOLARHUB_TEST_VAR=from-file\n").unwrap();
        let cfg_path = dir.join("config.toml");
        std::fs::write(
            &cfg_path,
            "[hub]\nport = 8787\n[[devices]]\nid = \"d\"\nname = \"v=${SOLARHUB_TEST_VAR}\"\nkind = \"simulated\"\n",
        )
        .unwrap();
        let config = Config::load_from_files(&cfg_path, Some(&env_path)).unwrap();
        assert_eq!(config.devices[0].name, "v=from-file");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn env_values_survive_quoting() {
        for value in [
            "",
            "plain-1.2",
            "with space",
            "a#b",
            "$HOME",
            "it's",
            r"C:\new",
            r#"\"'$ "#,
            "ľš",
        ] {
            let line = format!("KEY={}", quote_env_value(value).unwrap());
            assert_eq!(parse_env_text(&line)["KEY"], value, "{line}");
        }
        assert!(quote_env_value("a\nB=1").is_err());
    }

    #[test]
    fn unquoted_references_still_expand() {
        let vars = HashMap::from([("PORT".to_string(), "9000".to_string())]);
        let config = Config::parse_with_vars("[hub]\nport = ${PORT}\n", &vars).unwrap();
        assert_eq!(config.hub.port, 9000);
    }

    #[test]
    fn env_expansion_keeps_unknown_refs_empty() {
        let expanded = expand_env("a=${SOLARHUB_TEST_NOT_SET_XYZ}b");
        assert_eq!(expanded, "a=b");
    }
}
