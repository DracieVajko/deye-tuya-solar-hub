//! Device connectors for Solar Hub: Deye inverters (Modbus TCP/RTU,
//! Solarman V5, cloud), Tuya (cloud and LAN), Shelly, generic HTTP JSON and
//! simulated devices, plus LAN discovery helpers.

pub mod deye;
pub mod modbus;
pub mod http;
pub mod discovery;
pub mod mqtt;
pub mod registry;
pub mod shelly;
pub mod tuya;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use solar_core::model::{
    Command, CommandResult, Device, Health, Measurement,
};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ConnectorError {
    #[error("network error: {0}")]
    Network(String),
    #[error("timeout: {0}")]
    Timeout(String),
    #[error("authentication failed: {0}")]
    Auth(String),
    #[error("protocol error: {0}")]
    Protocol(String),
    #[error("unsupported: {0}")]
    Unsupported(String),
    #[error("device error: {0}")]
    Device(String),
    #[error("configuration error: {0}")]
    Config(String),
}

pub type Result<T> = std::result::Result<T, ConnectorError>;

impl From<std::io::Error> for ConnectorError {
    fn from(value: std::io::Error) -> Self {
        if value.kind() == std::io::ErrorKind::TimedOut {
            ConnectorError::Timeout(value.to_string())
        } else {
            ConnectorError::Network(value.to_string())
        }
    }
}

impl From<reqwest::Error> for ConnectorError {
    fn from(value: reqwest::Error) -> Self {
        if value.is_timeout() {
            ConnectorError::Timeout(value.to_string())
        } else if value.is_connect() {
            ConnectorError::Network(value.to_string())
        } else {
            ConnectorError::Protocol(value.to_string())
        }
    }
}

impl From<serde_json::Error> for ConnectorError {
    fn from(value: serde_json::Error) -> Self {
        ConnectorError::Protocol(format!("invalid JSON: {value}"))
    }
}

impl From<serialport::Error> for ConnectorError {
    fn from(value: serialport::Error) -> Self {
        ConnectorError::Network(format!("serial port: {value}"))
    }
}

/// A device connector is one transport to one device (or one cloud account
/// exposing several devices).
#[async_trait]
pub trait DeviceConnector: Send + Sync {
    /// Stable connector id (from configuration).
    fn id(&self) -> &str;
    fn name(&self) -> &str;
    /// Short family name: deye_modbus, tuya_local, ...
    fn kind(&self) -> &str;
    /// Source class for measurements.
    fn source(&self) -> solar_core::model::SourceKind;

    /// The devices this connector exposes. Cloud accounts may expose many.
    async fn devices(&self) -> Result<Vec<Device>>;

    /// Read the current values. Must be side-effect free.
    async fn read(&self) -> Result<Vec<Measurement>>;

    /// Execute a validated command. Safety policy lives in the hub; the
    /// connector only performs the vendor specific write and reads back.
    async fn command(&self, command: &Command) -> Result<CommandResult>;

    async fn health(&self) -> Health;

    /// Read the device's settings, schedule and writable data points as JSON.
    async fn settings(&self, _device_id: &str) -> Result<serde_json::Value> {
        Err(ConnectorError::Unsupported(
            "settings view is not supported by this connector".into(),
        ))
    }

    /// Optional vendor-specific read query (statistics, schedules, ...).
    /// `device_id` is already resolved by the hub; never mutates devices.
    async fn query(
        &self,
        _device_id: &str,
        _action: &str,
        _params: serde_json::Value,
    ) -> Result<serde_json::Value> {
        Err(ConnectorError::Unsupported(format!(
            "query '{}' is not supported by this connector",
            _action
        )))
    }
}

/// JSON friendly snapshot of a connector used by the API.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectorInfo {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub source: String,
}

pub fn info(connector: &dyn DeviceConnector) -> ConnectorInfo {
    ConnectorInfo {
        id: connector.id().into(),
        name: connector.name().into(),
        kind: connector.kind().into(),
        source: connector.source().as_str().into(),
    }
}

/// Convert a Unix millisecond timestamp into UTC.
pub fn utc_from_millis(ms: i64) -> DateTime<Utc> {
    use chrono::TimeZone;
    Utc.timestamp_millis_opt(ms).single().unwrap_or_else(Utc::now)
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn io_timeout_maps_to_connector_timeout() {
        let err: ConnectorError =
            std::io::Error::new(std::io::ErrorKind::TimedOut, "slow").into();
        assert!(matches!(err, ConnectorError::Timeout(_)));
    }

    #[test]
    fn io_other_maps_to_network_error() {
        let err: ConnectorError =
            std::io::Error::new(std::io::ErrorKind::ConnectionRefused, "refused").into();
        assert!(matches!(err, ConnectorError::Network(_)));
    }

    #[test]
    fn invalid_json_maps_to_protocol_error() {
        let err: ConnectorError = serde_json::from_str::<serde_json::Value>("{")
            .unwrap_err()
            .into();
        assert!(matches!(err, ConnectorError::Protocol(_)));
    }

    #[test]
    fn utc_from_millis_roundtrips_epoch() {
        let ts = utc_from_millis(1_700_000_000_000);
        assert_eq!(ts.timestamp_millis(), 1_700_000_000_000);
    }
}
