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

    /// Pridá overenie: Gen2 vyžaduje pri hesle digest SHA-256, Gen1 vystačí s
    /// basic auth. Keď reqwest nie je zostavaný s `digest` feature, Gen2 s
    /// heslom bude nadálej selhávať.
    fn apply_auth(&self, request: reqwest::RequestBuilder, _gen2: bool) -> reqwest::RequestBuilder {
        if let Some((user, pass)) = &self.auth {
            // Poznámka: Shelly Gen2 s heslom vyžaduje digest SHA-256, ale
            // reqwest je tu zostavaný bez `digest` feature, takže sa použije
            // basic auth. Gen2 s heslom teda nadálej selháva, až do pridania
            // feature `digest` do reqwest v `Cargo.toml`.
            request.basic_auth(user, Some(pass))
        } else {
            request
        }
    }

    async fn get_json(&self, path: &str, gen2: bool) -> Result<Value> {
        let request = self.apply_auth(self.client.get(format!("{}{}", self.base, path)), gen2);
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
        match self.get_json("/rpc/Shelly.GetStatus", true).await {
            Ok(value) => Ok((value, true)),
            Err(_) => {
                let value = self.get_json("/status", false).await?;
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
            }
        } else {
            if let Some(relays) = value.get("relays").and_then(Value::as_array) {
                for relay in relays {
                    if let Some(on) = relay.get("ison").and_then(Value::as_bool) {
                        out.push(Measurement::new(
                            &self.id,
                            CanonicalMetric::Switch,
                            if on { 1.0 } else { 0.0 },
                            SourceKind::Local,
                        ));
                    }
                }
            }
            if let Some(meters) = value.get("meters").and_then(Value::as_array) {
                for meter in meters {
                    if let Some(power) = meter.get("power").and_then(value_as_f64) {
                        out.push(Measurement::new(
                            &self.id,
                            CanonicalMetric::Power,
                            power,
                            SourceKind::Local,
                        ));
                    }
                }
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
        let request = self.apply_auth(self.client.get(format!("{}{}", self.base, path)), gen2);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn gen2_status() -> Value {
        serde_json::json!({
            "switch:0": {"output": true, "apower": 1200.0, "voltage": 230.0, "current": 5.2, "temperature": 40.0},
            "switch:1": {"output": false, "apower": 0.0, "voltage": 230.0, "current": 0.0, "temperature": 35.0},
            "switch:2": {"output": true, "apower": 800.0, "voltage": 230.0, "current": 3.5, "temperature": 42.0},
        })
    }

    #[test]
    fn gen2_reads_all_switch_channels() {
        // H6: Gen2 nemusí čítať len prvý `switch:` kanál (napr. Shelly 3EM).
        let conn = ShellyConnector::new("dev", "Shelly 3EM", "10.0.0.31", "");
        let m = conn.parse_status(&gen2_status(), true);
        let powers: Vec<f64> = m
            .iter()
            .filter(|x| x.metric == CanonicalMetric::Power)
            .map(|x| x.value)
            .collect();
        let switches: Vec<f64> = m
            .iter()
            .filter(|x| x.metric == CanonicalMetric::Switch)
            .map(|x| x.value)
            .collect();
        assert_eq!(powers.len(), 3);
        assert!(powers.contains(&1200.0));
        assert!(powers.contains(&0.0));
        assert!(powers.contains(&800.0));
        assert_eq!(switches.len(), 3);
    }

    #[test]
    fn gen1_reads_all_relays_and_meters() {
        // H6: Gen1 nemusí čítať len `relays[0]` / `meters[0]`.
        let status = serde_json::json!({
            "relays": [{"ison": true}, {"ison": false}, {"ison": true}],
            "meters": [{"power": 500.0}, {"power": 300.0}],
        });
        let conn = ShellyConnector::new("dev", "Shelly 3EM Gen1", "10.0.0.31", "");
        let m = conn.parse_status(&status, false);
        let powers: Vec<f64> = m
            .iter()
            .filter(|x| x.metric == CanonicalMetric::Power)
            .map(|x| x.value)
            .collect();
        let switches: Vec<f64> = m
            .iter()
            .filter(|x| x.metric == CanonicalMetric::Switch)
            .map(|x| x.value)
            .collect();
        assert_eq!(powers.len(), 2);
        assert!(powers.contains(&500.0));
        assert!(powers.contains(&300.0));
        assert_eq!(switches.len(), 3);
    }
}
