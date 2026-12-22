//! Generic JSON-over-HTTP sensor connector.

use crate::{ConnectorError, DeviceConnector, Result};
use async_trait::async_trait;
use serde_json::Value;
use solar_core::metric::CanonicalMetric;
use solar_core::model::{
    Capability, Command, CommandOutcome, CommandResult, Device, DeviceKind, Health, Measurement,
    SourceKind,
};
use std::collections::HashMap;
use std::str::FromStr;
use std::time::Duration;

pub struct HttpJsonConnector {
    id: String,
    name: String,
    url: String,
    json_path: String,
    metric: CanonicalMetric,
    headers: HashMap<String, String>,
    client: reqwest::Client,
}

impl HttpJsonConnector {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        url: impl Into<String>,
        json_path: impl Into<String>,
        metric: &str,
        headers: HashMap<String, String>,
        timeout_secs: u64,
    ) -> Result<Self> {
        let metric = CanonicalMetric::from_str(metric).unwrap_or(CanonicalMetric::Other);
        Ok(Self {
            id: id.into(),
            name: name.into(),
            url: url.into(),
            json_path: json_path.into(),
            metric,
            headers,
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(timeout_secs.max(1)))
                .build()
                .map_err(|e| ConnectorError::Config(e.to_string()))?,
        })
    }

    async fn fetch(&self) -> Result<Value> {
        let mut request = self.client.get(&self.url);
        for (key, value) in &self.headers {
            request = request.header(key, value);
        }
        let response = request.send().await?;
        let status = response.status();
        if !status.is_success() {
            return Err(ConnectorError::Network(format!(
                "HTTP {status} from {}",
                self.url
            )));
        }
        Ok(response.json().await?)
    }
}

/// Resolve `a.b.0.c` style paths.
pub fn json_path<'a>(value: &'a Value, path: &str) -> Option<&'a Value> {
    let mut current = value;
    for part in path.split('.').filter(|p| !p.is_empty()) {
        current = match current {
            Value::Object(map) => map.get(part)?,
            Value::Array(items) => items.get(part.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(current)
}

pub fn value_as_f64(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64(),
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

#[async_trait]
impl DeviceConnector for HttpJsonConnector {
    fn id(&self) -> &str {
        &self.id
    }
    fn name(&self) -> &str {
        &self.name
    }
    fn kind(&self) -> &str {
        "http_json"
    }
    fn source(&self) -> SourceKind {
        SourceKind::Http
    }

    async fn devices(&self) -> Result<Vec<Device>> {
        let mut device = Device::new(&self.id, &self.name, DeviceKind::HttpSensor);
        device.capabilities = vec![Capability::read(self.metric)];
        Ok(vec![device])
    }

    async fn read(&self) -> Result<Vec<Measurement>> {
        let value = self.fetch().await?;
        let extracted = json_path(&value, &self.json_path).ok_or_else(|| {
            ConnectorError::Protocol(format!(
                "JSON path '{}' not found in response from {}",
                self.json_path, self.url
            ))
        })?;
        let number = value_as_f64(extracted).ok_or_else(|| {
            ConnectorError::Protocol(format!(
                "value at '{}' is not numeric: {extracted}",
                self.json_path
            ))
        })?;
        Ok(vec![Measurement::new(
            &self.id,
            self.metric,
            number,
            SourceKind::Http,
        )])
    }

    async fn command(&self, command: &Command) -> Result<CommandResult> {
        Ok(CommandResult {
            outcome: CommandOutcome::Unsupported,
            message: format!(
                "HTTP JSON connector is read-only; '{}' was not sent",
                command.name
            ),
            readback: None,
        })
    }

    async fn health(&self) -> Health {
        match self.fetch().await {
            Ok(_) => Health::online("HTTP endpoint reachable"),
            Err(e) => Health::offline(e.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn path_lookup() {
        let value = json!({"data": {"items": [{"power": 12.5}]}});
        let found = json_path(&value, "data.items.0.power").unwrap();
        assert_eq!(value_as_f64(found), Some(12.5));
        assert!(json_path(&value, "data.missing").is_none());
    }

    #[test]
    fn numeric_coercion() {
        assert_eq!(value_as_f64(&json!("42.5")), Some(42.5));
        assert_eq!(value_as_f64(&json!(true)), Some(1.0));
        assert_eq!(value_as_f64(&json!(null)), None);
    }
}
