use crate::metric::{CanonicalMetric, MetricUnit};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Where a value came from. Rules and clients can use this to decide how much
/// to trust a reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    #[default]
    Local,
    Cloud,
    Mqtt,
    Http,
    Simulated,
    Cache,
}

impl SourceKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            SourceKind::Local => "local",
            SourceKind::Cloud => "cloud",
            SourceKind::Mqtt => "mqtt",
            SourceKind::Http => "http",
            SourceKind::Simulated => "simulated",
            SourceKind::Cache => "cache",
        }
    }
}

/// Freshness/quality marker attached to every measurement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Quality {
    #[default]
    Good,
    Stale,
    Estimated,
    Bad,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Measurement {
    pub device_id: String,
    pub metric: CanonicalMetric,
    pub value: f64,
    pub unit: MetricUnit,
    pub ts: DateTime<Utc>,
    pub source: SourceKind,
    pub quality: Quality,
    /// Vendor-specific code (register name, Tuya DP code, ...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_metric: Option<String>,
}

impl Measurement {
    pub fn new(
        device_id: impl Into<String>,
        metric: CanonicalMetric,
        value: f64,
        source: SourceKind,
    ) -> Self {
        Self {
            device_id: device_id.into(),
            unit: metric.unit(),
            metric,
            value,
            ts: Utc::now(),
            source,
            quality: Quality::Good,
            source_metric: None,
        }
    }

    pub fn with_source_metric(mut self, code: impl Into<String>) -> Self {
        self.source_metric = Some(code.into());
        self
    }

    pub fn with_quality(mut self, quality: Quality) -> Self {
        self.quality = quality;
        self
    }

    pub fn is_stale(&self, max_age_seconds: i64) -> bool {
        (Utc::now() - self.ts).num_seconds() > max_age_seconds
    }
}

/// Supported device families. `kind` in the hub is a free-form string so a
/// connector can add a new family without touching the core enum.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceKind {
    DeyeInverter,
    TuyaDevice,
    Shelly,
    HttpSensor,
    Simulated,
    Other(String),
}

impl DeviceKind {
    pub fn as_str(&self) -> &str {
        match self {
            DeviceKind::DeyeInverter => "deye_inverter",
            DeviceKind::TuyaDevice => "tuya_device",
            DeviceKind::Shelly => "shelly",
            DeviceKind::HttpSensor => "http_sensor",
            DeviceKind::Simulated => "simulated",
            DeviceKind::Other(name) => name,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Capability {
    pub metric: CanonicalMetric,
    pub unit: MetricUnit,
    pub readable: bool,
    pub writable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enum_values: Option<Vec<String>>,
}

impl Capability {
    pub fn read(metric: CanonicalMetric) -> Self {
        Self {
            metric,
            unit: metric.unit(),
            readable: true,
            writable: false,
            min: None,
            max: None,
            enum_values: None,
        }
    }
}

/// One vendor-specific writable/readable control (for example a Tuya DP:
/// `Set32A`, `switch_1`, `relay_status`, `countdown_1`, ...). This lets UIs and
/// agents discover detailed controls beyond the small canonical metric set.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceControl {
    pub code: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub writable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metric: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub kind: DeviceKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manufacturer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub firmware: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room: Option<String>,
    #[serde(default)]
    pub capabilities: Vec<Capability>,
    #[serde(default)]
    pub online: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_seen: Option<DateTime<Utc>>,
    /// User-assigned semantic type (e.g. `ev_charger`, `smart_plug`,
    /// `boiler`). Stored in SQLite so it survives device rediscovery.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// Optional per-device icon override: a built-in icon key (e.g. `boiler`,
    /// `ev_charger`) or a short custom emoji/glyph (max 8 characters). Stored in
    /// SQLite so it survives device rediscovery.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Detailed vendor controls (Tuya DP codes with type/range/writability).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub controls: Vec<DeviceControl>,
}

impl Device {
    pub fn new(id: impl Into<String>, name: impl Into<String>, kind: DeviceKind) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            kind,
            manufacturer: None,
            model: None,
            firmware: None,
            room: None,
            capabilities: Vec::new(),
            online: false,
            last_seen: None,
            role: None,
            icon: None,
            controls: Vec::new(),
        }
    }
}

/// A command the agent or a rule wants to execute.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Command {
    pub name: String,
    #[serde(default)]
    pub params: Value,
}

impl Command {
    pub fn new(name: impl Into<String>, params: Value) -> Self {
        Self {
            name: name.into(),
            params,
        }
    }
}

/// Request accepted by the hub API / MCP server before safety checks.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandRequest {
    pub device_id: String,
    pub command: String,
    #[serde(default)]
    pub params: Value,
    #[serde(default)]
    pub requested_by: Option<String>,
    /// Explicit confirmation from the user is mandatory for real writes.
    #[serde(default)]
    pub confirm: bool,
    /// Client supplied idempotency key; the hub refuses to replay a key whose
    /// outcome is unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idempotency_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandOutcome {
    Executed,
    DryRun,
    Rejected,
    Unsupported,
    Failed,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandResult {
    pub outcome: CommandOutcome,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub readback: Option<Vec<Measurement>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum HealthState {
    #[default]
    Unknown,
    Online,
    Degraded,
    Offline,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Health {
    pub state: HealthState,
    pub message: String,
    pub checked_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latency_ms: Option<u64>,
}

impl Health {
    pub fn online(message: impl Into<String>) -> Self {
        Self {
            state: HealthState::Online,
            message: message.into(),
            checked_at: Utc::now(),
            latency_ms: None,
        }
    }

    pub fn offline(message: impl Into<String>) -> Self {
        Self {
            state: HealthState::Offline,
            message: message.into(),
            checked_at: Utc::now(),
            latency_ms: None,
        }
    }

    pub fn degraded(message: impl Into<String>) -> Self {
        Self {
            state: HealthState::Degraded,
            message: message.into(),
            checked_at: Utc::now(),
            latency_ms: None,
        }
    }
}
