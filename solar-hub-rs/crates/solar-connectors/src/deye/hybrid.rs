//! One logical Deye device with a local transport and an optional cloud
//! fallback. Local readings always win; the cloud is only used when the local
//! transport fails or returns nothing.

use crate::{ConnectorError, DeviceConnector, Result};
use async_trait::async_trait;
use solar_core::model::{
    Command, CommandResult, Device, Health, HealthState, Measurement, SourceKind,
};
use std::sync::Arc;

pub struct DeyeHybridConnector {
    id: String,
    name: String,
    local: Arc<dyn DeviceConnector>,
    cloud: Option<Arc<dyn DeviceConnector>>,
}

impl DeyeHybridConnector {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        local: Arc<dyn DeviceConnector>,
        cloud: Option<Arc<dyn DeviceConnector>>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            local,
            cloud,
        }
    }

    fn normalize(&self, measurements: &mut [Measurement]) {
        for measurement in measurements {
            measurement.device_id = self.id.clone();
        }
    }

    async fn read_cloud(&self, reason: &str) -> Result<Vec<Measurement>> {
        match &self.cloud {
            Some(cloud) => {
                tracing::warn!(reason, "falling back to Deye cloud");
                let mut measurements = cloud.read().await.map_err(|e| {
                    ConnectorError::Network(format!("{reason}; cloud also failed: {e}"))
                })?;
                self.normalize(&mut measurements);
                Ok(measurements)
            }
            None => Err(ConnectorError::Network(reason.to_string())),
        }
    }
}

#[async_trait]
impl DeviceConnector for DeyeHybridConnector {
    fn id(&self) -> &str {
        &self.id
    }
    fn name(&self) -> &str {
        &self.name
    }
    fn kind(&self) -> &str {
        "deye_hybrid"
    }
    fn source(&self) -> SourceKind {
        SourceKind::Local
    }

    async fn devices(&self) -> Result<Vec<Device>> {
        let mut devices = match self.local.devices().await {
            Ok(devices) if !devices.is_empty() => devices,
            _ => match &self.cloud {
                Some(cloud) => cloud.devices().await?,
                None => self.local.devices().await?,
            },
        };
        for device in &mut devices {
            device.id = self.id.clone();
            device.name = self.name.clone();
        }
        Ok(devices)
    }

    async fn read(&self) -> Result<Vec<Measurement>> {
        match self.local.read().await {
            Ok(mut measurements) if !measurements.is_empty() => {
                self.normalize(&mut measurements);
                Ok(measurements)
            }
            Ok(_) => {
                self.read_cloud("local transport returned no readings")
                    .await
            }
            Err(e) => {
                self.read_cloud(&format!("local transport failed: {e}"))
                    .await
            }
        }
    }

    async fn command(&self, command: &Command) -> Result<CommandResult> {
        // Only the local transport can write; the cloud connector rejects it.
        self.local.command(command).await
    }

    async fn settings(&self, device_id: &str) -> Result<serde_json::Value> {
        self.local.settings(device_id).await
    }

    async fn health(&self) -> Health {
        let local = self.local.health().await;
        if local.state == HealthState::Online {
            return local;
        }
        match &self.cloud {
            Some(cloud) => {
                let cloud_health = cloud.health().await;
                Health {
                    state: HealthState::Degraded,
                    message: format!("local: {}; cloud: {}", local.message, cloud_health.message),
                    checked_at: chrono::Utc::now(),
                    latency_ms: cloud_health.latency_ms,
                }
            }
            None => local,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::SimulatedConnector;
    use solar_core::metric::CanonicalMetric;
    use std::collections::HashMap;

    fn simulated(id: &str, online: bool, value: f64) -> Arc<dyn DeviceConnector> {
        let mut metrics = HashMap::new();
        metrics.insert("pv_power".to_string(), value);
        Arc::new(SimulatedConnector::new(id, id, online, metrics))
    }

    #[tokio::test]
    async fn uses_local_when_available() {
        let hybrid = DeyeHybridConnector::new(
            "main",
            "Main",
            simulated("local", true, 1000.0),
            Some(simulated("cloud", true, 900.0)),
        );
        let readings = hybrid.read().await.unwrap();
        assert_eq!(readings[0].value, 1000.0);
        assert!(readings.iter().all(|r| r.device_id == "main"));
    }

    #[tokio::test]
    async fn falls_back_to_cloud() {
        let hybrid = DeyeHybridConnector::new(
            "main",
            "Main",
            simulated("local", false, 1000.0),
            Some(simulated("cloud", true, 900.0)),
        );
        let readings = hybrid.read().await.unwrap();
        assert_eq!(readings[0].value, 900.0);
        assert_eq!(readings[0].device_id, "main");
        assert_eq!(readings[0].metric, CanonicalMetric::PvPower);
    }
}
