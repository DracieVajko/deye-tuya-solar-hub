//! Shelly local HTTP connector (Gen1 and Gen2+).

use crate::http::value_as_f64;
use crate::{ConnectorError, DeviceConnector, Result};
use async_trait::async_trait;
use serde_json::Value;
use solar_core::metric::CanonicalMetric;
use solar_core::model::{
    Capability, Command, CommandOutcome, CommandResult, Device, DeviceKind, Health, Measurement,
    SourceKind,
};
use std::time::Duration;

pub struct ShellyConnector {
    id: String,
    name: String,
    base: String,
    auth: Option<(String, String)>,
    client: reqwest::Client,
}

impl ShellyConnector {
    pub fn new(id: impl Into<String>, name: impl Into<String>, host: &str, auth: &str) -> Self {
        let base = if host.starts_with("http://") || host.starts_with("https://") {
            host.trim_end_matches('/').to_string()
        } else {
            format!("http://{}", host.trim_end_matches('/'))
        };
        let auth = if auth.contains(':') {
            let (user, pass) = auth.split_once(':').unwrap();
            Some((user.to_string(), pass.to_string()))
        } else {
            None
        };
        Self {
            id: id.into(),
            name: name.into(),
            base,
            auth,
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(8))
                .build()
                .unwrap_or_default(),
        }
    }

    async fn get_json(&self, path: &str) -> Result<Value> {
        let mut request = self.client.get(format!("{}{}", self.base, path));
        if let Some((user, pass)) = &self.auth {
            request = request.basic_auth(user, Some(pass));
        }
        let response = request.send().await?;
        if !response.status().is_success() {
            return Err(ConnectorError::Network(format!(
                "Shelly HTTP {} on {path}",
                response.status()
            )));
        }
        Ok(response.json().await?)
    }

    /// Prefer the Gen2 RPC API, fall back to Gen1 `/status`.
    async fn status(&self) -> Result<(Value, bool)> {
        match self.get_json("/rpc/Shelly.GetStatus").await {
            Ok(value) => Ok((value, true)),
            Err(_) => {
                let value = self.get_json("/status").await?;
                Ok((value, false))
            }
        }
    }

    fn parse_status(&self, value: &Value, gen2: bool) -> Vec<Measurement> {
        let mut out = Vec::new();
        if gen2 {
            for (key, channel) in value.as_object().into_iter().flatten() {
                if !key.starts_with("switch:") {
                    continue;
                }
                if let Some(on) = channel.get("output").and_then(Value::as_bool) {
                    out.push(Measurement::new(
                        &self.id,
                        CanonicalMetric::Switch,
                        if on { 1.0 } else { 0.0 },
                        SourceKind::Local,
                    ));
                }
                for (json_key, metric) in [
                    ("apower", CanonicalMetric::Power),
                    ("voltage", CanonicalMetric::Voltage),
                    ("current", CanonicalMetric::Current),
                    ("temperature", CanonicalMetric::Temperature),
                ] {
                    if let Some(v) = channel.get(json_key).and_then(value_as_f64) {
                        out.push(Measurement::new(&self.id, metric, v, SourceKind::Local));
                    }
                }
                break;
            }
        } else {
            if let Some(on) = value
                .get("relays")
                .and_then(Value::as_array)
                .and_then(|r| r.first())
                .and_then(|r| r.get("ison"))
                .and_then(Value::as_bool)
            {
                out.push(Measurement::new(
                    &self.id,
                    CanonicalMetric::Switch,
                    if on { 1.0 } else { 0.0 },
                    SourceKind::Local,
                ));
            }
            if let Some(power) = value
                .get("meters")
                .and_then(Value::as_array)
                .and_then(|m| m.first())
                .and_then(|m| m.get("power"))
                .and_then(value_as_f64)
            {
                out.push(Measurement::new(
                    &self.id,
                    CanonicalMetric::Power,
                    power,
                    SourceKind::Local,
                ));
            }
        }
        out
    }
}

#[async_trait]
impl DeviceConnector for ShellyConnector {
    fn id(&self) -> &str {
        &self.id
    }
    fn name(&self) -> &str {
        &self.name
    }
    fn kind(&self) -> &str {
        "shelly"
    }
    fn source(&self) -> SourceKind {
        SourceKind::Local
    }

    async fn devices(&self) -> Result<Vec<Device>> {
        let mut device = Device::new(&self.id, &self.name, DeviceKind::Shelly);
        device.manufacturer = Some("Shelly".into());
        device.capabilities = vec![
            Capability::read(CanonicalMetric::Switch),
            Capability::read(CanonicalMetric::Power),
            Capability::read(CanonicalMetric::Voltage),
            Capability::read(CanonicalMetric::Current),
        ];
        Ok(vec![device])
    }

    async fn read(&self) -> Result<Vec<Measurement>> {
        let (status, gen2) = self.status().await?;
        Ok(self.parse_status(&status, gen2))
    }

    async fn command(&self, command: &Command) -> Result<CommandResult> {
        let on = command
            .params
            .get("on")
            .or_else(|| command.params.get("value"))
            .and_then(Value::as_bool)
            .ok_or_else(|| {
                ConnectorError::Config("Shelly command needs a boolean 'on' or 'value'".into())
            })?;
        let (_, gen2) = self.status().await?;
        let path = if gen2 {
            format!("/rpc/Switch.Set?id=0&on={on}")
        } else {
            format!("/relay/0?turn={}", if on { "on" } else { "off" })
        };
        let mut request = self.client.get(format!("{}{}", self.base, path));
        if let Some((user, pass)) = &self.auth {
            request = request.basic_auth(user, Some(pass));
        }
        let response = request.send().await?;
        if !response.status().is_success() {
            return Err(ConnectorError::Device(format!(
                "Shelly rejected command: HTTP {}",
                response.status()
            )));
        }
        let readback = self.read().await.ok();
        Ok(CommandResult {
            outcome: CommandOutcome::Executed,
            message: format!("Shelly switch set to {on}"),
            readback,
        })
    }

    async fn health(&self) -> Health {
        match self.status().await {
            Ok(_) => Health::online("Shelly HTTP reachable"),
            Err(e) => Health::offline(e.to_string()),
        }
    }
}
