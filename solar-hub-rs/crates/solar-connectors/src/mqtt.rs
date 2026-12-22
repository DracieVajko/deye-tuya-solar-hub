//! MQTT publisher: telemetry topics plus optional Home Assistant discovery.
//!
//! MQTT is output only; commands always go through the hub's HTTP/MCP API so
//! the safety layer cannot be bypassed.

use crate::{ConnectorError, Result};
use rumqttc::{AsyncClient, MqttOptions, QoS};
use solar_core::config::MqttConfig;
use solar_core::model::{Device, Measurement};
use std::time::Duration;

pub struct MqttPublisher {
    client: AsyncClient,
    prefix: String,
    discovery: bool,
}

impl MqttPublisher {
    /// Connect and spawn the event loop. The returned handle lives for the
    /// lifetime of the process; dropping it stops the loop.
    pub fn connect(config: &MqttConfig) -> Result<(Self, tokio::task::JoinHandle<()>)> {
        let mut options = MqttOptions::new(
            config.client_id.clone(),
            config.host.clone(),
            config.port,
        );
        options.set_keep_alive(Duration::from_secs(30));
        if !config.username.is_empty() {
            options.set_credentials(config.username.clone(), config.password.clone());
        }
        let (client, mut eventloop) = AsyncClient::new(options, 64);
        let handle = tokio::spawn(async move {
            loop {
                match eventloop.poll().await {
                    Ok(_) => {}
                    Err(e) => {
                        tracing::warn!(error = %e, "MQTT connection error, retrying");
                        tokio::time::sleep(Duration::from_secs(5)).await;
                    }
                }
            }
        });
        Ok((
            Self {
                client,
                prefix: config.topic_prefix.trim_end_matches('/').to_string(),
                discovery: config.home_assistant_discovery,
            },
            handle,
        ))
    }

    pub async fn publish_measurement(&self, measurement: &Measurement) -> Result<()> {
        let topic = format!(
            "{}/{}/{}/state",
            self.prefix,
            measurement.device_id,
            measurement.metric.as_str()
        );
        let payload = serde_json::json!({
            "value": measurement.value,
            "unit": measurement.unit.as_str(),
            "ts": measurement.ts.to_rfc3339(),
            "source": measurement.source.as_str(),
            "quality": format!("{:?}", measurement.quality).to_lowercase(),
        });
        self.client
            .publish(topic, QoS::AtMostOnce, true, payload.to_string())
            .await
            .map_err(|e| ConnectorError::Network(format!("MQTT publish: {e}")))?;
        Ok(())
    }

    pub async fn publish_device(&self, device: &Device) -> Result<()> {
        let topic = format!("{}/{}/attributes", self.prefix, device.id);
        let payload = serde_json::json!({
            "name": device.name,
            "kind": device.kind.as_str(),
            "manufacturer": device.manufacturer,
            "model": device.model,
            "online": device.online,
        });
        self.client
            .publish(topic, QoS::AtMostOnce, true, payload.to_string())
            .await
            .map_err(|e| ConnectorError::Network(format!("MQTT publish: {e}")))?;
        Ok(())
    }

    /// Home Assistant MQTT discovery for one metric.
    pub async fn publish_discovery(
        &self,
        device: &Device,
        metric: solar_core::metric::CanonicalMetric,
    ) -> Result<()> {
        if !self.discovery {
            return Ok(());
        }
        let object_id = format!("{}_{}", device.id, metric.as_str());
        let topic = format!("homeassistant/sensor/{object_id}/config");
        let payload = serde_json::json!({
            "name": format!("{} {}", device.name, metric.as_str()),
            "unique_id": object_id,
            "state_topic": format!("{}/{}/{}/state", self.prefix, device.id, metric.as_str()),
            "value_template": "{{ value_json.value }}",
            "unit_of_measurement": metric.unit().as_str(),
            "availability_topic": format!("{}/{}/attributes", self.prefix, device.id),
            "device": {
                "identifiers": [device.id],
                "name": device.name,
                "manufacturer": device.manufacturer,
                "model": device.model,
            }
        });
        self.client
            .publish(topic, QoS::AtMostOnce, true, payload.to_string())
            .await
            .map_err(|e| ConnectorError::Network(format!("MQTT publish: {e}")))?;
        Ok(())
    }
}
