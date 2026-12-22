//! Build connectors from configuration.

use crate::deye::cloud::DeyeCloudConnector;
use crate::deye::hybrid::DeyeHybridConnector;
use crate::deye::modbus::DeyeModbusConnector;
use crate::deye::solarman::SolarmanConnector;
use crate::http::HttpJsonConnector;
use crate::shelly::ShellyConnector;
use crate::tuya::cloud::TuyaCloudConnector;
use crate::tuya::local::TuyaLocalConnector;
use crate::{ConnectorError, DeviceConnector, Result};
use async_trait::async_trait;
use solar_core::config::{Config, TransportConfig};
use solar_core::metric::CanonicalMetric;
use solar_core::model::{
    Capability, Command, CommandOutcome, CommandResult, Device, DeviceKind, Health, Measurement,
    SourceKind,
};
use std::collections::HashMap;
use std::str::FromStr;
use std::sync::Arc;

pub struct Registry {
    pub connectors: Vec<Arc<dyn DeviceConnector>>,
    pub warnings: Vec<String>,
}

impl Registry {
    pub fn find(&self, id: &str) -> Option<Arc<dyn DeviceConnector>> {
        self.connectors.iter().find(|c| c.id() == id).cloned()
    }
}

pub fn build(config: &Config) -> Registry {
    let mut connectors: Vec<Arc<dyn DeviceConnector>> = Vec::new();
    let mut warnings = Vec::new();
    for device in &config.devices {
        match build_transport(&device.id, &device.name, &device.transport, &mut warnings, 0) {
            Ok(connector) => connectors.push(connector),
            Err(e) => warnings.push(format!("device '{}': {e}", device.id)),
        }
    }
    Registry {
        connectors,
        warnings,
    }
}

fn build_transport(
    id: &str,
    name: &str,
    transport: &TransportConfig,
    warnings: &mut Vec<String>,
    depth: usize,
) -> Result<Arc<dyn DeviceConnector>> {
    match transport {
        TransportConfig::DeyeHybrid { local, cloud } => {
            if depth >= 2 {
                return Err(ConnectorError::Config(
                    "nested deye_hybrid is too deep".into(),
                ));
            }
            let local = build_transport(id, name, local, warnings, depth + 1)?;
            let cloud = match cloud {
                Some(cloud) => Some(build_transport(id, name, cloud, warnings, depth + 1)?),
                None => None,
            };
            Ok(Arc::new(DeyeHybridConnector::new(id, name, local, cloud)))
        }
        TransportConfig::DeyeModbus {
            host,
            port,
            slave_id,
            model,
        } => Ok(Arc::new(DeyeModbusConnector::tcp(
            id, name, host, *port, *slave_id, model,
        ))),
        TransportConfig::DeyeSerial {
            port,
            baudrate,
            slave_id,
            model,
        } => Ok(Arc::new(DeyeModbusConnector::rtu(
            id, name, port, *baudrate, *slave_id, model,
        ))),
        TransportConfig::DeyeSolarman {
            host,
            port,
            slave_id,
            model,
            logger_serial,
        } => Ok(Arc::new(SolarmanConnector::new(
            id,
            name,
            host,
            *port,
            *logger_serial,
            *slave_id,
            model,
        ))),
        TransportConfig::DeyeCloud {
            app_id,
            app_secret,
            email,
            password,
            region,
            device_sn,
            company_id,
        } => Ok(Arc::new(DeyeCloudConnector::new(
            id,
            name,
            app_id,
            app_secret,
            email,
            password,
            company_id,
            region,
            device_sn,
        ))),
        TransportConfig::TuyaCloud {
            access_id,
            access_secret,
            uid,
            region,
            base_url,
            api_key,
        } => Ok(Arc::new(TuyaCloudConnector::new(
            id,
            name,
            access_id,
            access_secret,
            uid,
            region,
            base_url,
            api_key,
        ))),
        TransportConfig::TuyaLocal {
            host,
            port,
            device_id,
            local_key,
            version,
            metric_map,
        } => TuyaLocalConnector::new(
            id,
            name,
            host,
            *port,
            device_id,
            local_key,
            version,
            metric_map.clone(),
        )
        .map(|c| Arc::new(c) as Arc<dyn DeviceConnector>),
        TransportConfig::Shelly { host, auth } => {
            Ok(Arc::new(ShellyConnector::new(id, name, host, auth)))
        }
        TransportConfig::HttpJson {
            url,
            json_path,
            metric,
            headers,
            timeout_secs,
        } => HttpJsonConnector::new(
            id,
            name,
            url,
            json_path,
            metric,
            headers.clone(),
            *timeout_secs,
        )
        .map(|c| Arc::new(c) as Arc<dyn DeviceConnector>),
        TransportConfig::Simulated { online, metrics } => Ok(Arc::new(SimulatedConnector::new(
            id,
            name,
            *online,
            metrics.clone(),
        ))),
    }
}

/// Deterministic fake device used by tests, demos and `solarhub check`.
pub struct SimulatedConnector {
    id: String,
    name: String,
    online: bool,
    metrics: Vec<(CanonicalMetric, f64)>,
}

impl SimulatedConnector {
    pub fn new(id: &str, name: &str, online: bool, metrics: HashMap<String, f64>) -> Self {
        let metrics = metrics
            .into_iter()
            .map(|(name, value)| {
                (
                    CanonicalMetric::from_str(&name).unwrap_or(CanonicalMetric::Other),
                    value,
                )
            })
            .collect();
        Self {
            id: id.into(),
            name: name.into(),
            online,
            metrics,
        }
    }
}

#[async_trait]
impl DeviceConnector for SimulatedConnector {
    fn id(&self) -> &str {
        &self.id
    }
    fn name(&self) -> &str {
        &self.name
    }
    fn kind(&self) -> &str {
        "simulated"
    }
    fn source(&self) -> SourceKind {
        SourceKind::Simulated
    }

    async fn devices(&self) -> Result<Vec<Device>> {
        let mut device = Device::new(&self.id, &self.name, DeviceKind::Simulated);
        device.manufacturer = Some("Solar Hub".into());
        device.online = self.online;
        device.capabilities = self
            .metrics
            .iter()
            .map(|(metric, _)| Capability::read(*metric))
            .collect();
        Ok(vec![device])
    }

    async fn read(&self) -> Result<Vec<Measurement>> {
        if !self.online {
            return Err(ConnectorError::Device("simulated device is offline".into()));
        }
        Ok(self
            .metrics
            .iter()
            .map(|(metric, value)| {
                Measurement::new(&self.id, *metric, *value, SourceKind::Simulated)
            })
            .collect())
    }

    async fn command(&self, command: &Command) -> Result<CommandResult> {
        Ok(CommandResult {
            outcome: CommandOutcome::Executed,
            message: format!("simulated command '{}' accepted", command.name),
            readback: None,
        })
    }

    async fn health(&self) -> Health {
        if self.online {
            Health::online("simulated device online")
        } else {
            Health::offline("simulated device offline")
        }
    }
}
