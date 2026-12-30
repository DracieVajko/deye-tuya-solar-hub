//! Deye inverter connectors over Modbus TCP (port 502) and Modbus RTU
//! (RS485/USB serial).

use crate::deye::register_map::{RegisterAccess, RegisterMap};
use crate::deye::settings::{self, SettingDef};
use crate::modbus::{ModbusRtu, ModbusTcp};
use crate::{ConnectorError, DeviceConnector, Result};
use async_trait::async_trait;
use chrono::Utc;
use serde_json::{Value, json};
use solar_core::model::{
    Capability, Command, CommandOutcome, CommandResult, Device, DeviceKind, Health, Measurement,
    SourceKind,
};
use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub enum DeyeTransport {
    Tcp { host: String, port: u16 },
    Rtu { port: String, baudrate: u32 },
}

pub struct DeyeModbusConnector {
    id: String,
    name: String,
    slave: u8,
    map: RegisterMap,
    transport: DeyeTransport,
    timeout: Duration,
    kind: &'static str,
}

impl DeyeModbusConnector {
    pub fn tcp(
        id: impl Into<String>,
        name: impl Into<String>,
        host: impl Into<String>,
        port: u16,
        slave: u8,
        model: &str,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            slave,
            map: RegisterMap::for_model(model),
            transport: DeyeTransport::Tcp {
                host: host.into(),
                port,
            },
            timeout: Duration::from_secs(10),
            kind: "deye_modbus",
        }
    }

    pub fn rtu(
        id: impl Into<String>,
        name: impl Into<String>,
        port: impl Into<String>,
        baudrate: u32,
        slave: u8,
        model: &str,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            slave,
            map: RegisterMap::for_model(model),
            transport: DeyeTransport::Rtu {
                port: port.into(),
                baudrate,
            },
            timeout: Duration::from_secs(10),
            kind: "deye_serial",
        }
    }

    async fn read_block(&self, start: u16, count: u16) -> Result<Vec<u16>> {
        match &self.transport {
            DeyeTransport::Tcp { host, port } => {
                let client = ModbusTcp::new(host.clone(), *port, self.slave, self.timeout);
                client.read_holding(start, count).await
            }
            DeyeTransport::Rtu { port, baudrate } => {
                let rtu = ModbusRtu::new(port.clone(), *baudrate, self.slave, self.timeout);
                tokio::task::spawn_blocking(move || rtu.read_holding(start, count))
                    .await
                    .map_err(|e| ConnectorError::Device(format!("serial task: {e}")))?
            }
        }
    }

    async fn write_register(&self, address: u16, value: u16) -> Result<()> {
        match &self.transport {
            DeyeTransport::Tcp { host, port } => {
                let client = ModbusTcp::new(host.clone(), *port, self.slave, self.timeout);
                // Deye/Sunsynk expect function 16 (write multiple). Some
                // firmwares accept only function 6, so fall back on illegal function.
                match client.write_multiple(address, &[value]).await {
                    Ok(()) => Ok(()),
                    Err(ConnectorError::Device(message))
                        if message.contains("illegal function") =>
                    {
                        client.write_single(address, value).await
                    }
                    Err(e) => Err(e),
                }
            }
            DeyeTransport::Rtu { port, baudrate } => {
                let rtu = ModbusRtu::new(port.clone(), *baudrate, self.slave, self.timeout);
                tokio::task::spawn_blocking(move || rtu.write_single(address, value))
                    .await
                    .map_err(|e| ConnectorError::Device(format!("serial task: {e}")))?
            }
        }
    }

    async fn read_map(&self) -> Result<HashMap<u16, u16>> {
        let mut raw = HashMap::new();
        for (start, count) in self.map.read_blocks() {
            let words = self.read_block(start, count).await?;
            for (offset, word) in words.into_iter().enumerate() {
                raw.insert(start + offset as u16, word);
            }
        }
        Ok(raw)
    }
    async fn read_setting_raw(&self) -> Result<HashMap<u16, u16>> {
        let mut raw = HashMap::new();
        for (start, count) in self.map.setting_blocks() {
            let words = self.read_block(start, count).await?;
            for (offset, word) in words.into_iter().enumerate() {
                raw.insert(start + offset as u16, word);
            }
        }
        Ok(raw)
    }

    async fn apply_setting(&self, def: &SettingDef, params: &Value) -> Result<CommandResult> {
        let value = params.get("value").unwrap_or(params);
        let current = self.read_block(def.address, 1).await?;
        let current_raw = current.first().copied().unwrap_or(0);
        let new_raw = def
            .encode(value, current_raw)
            .map_err(ConnectorError::Config)?;
        self.write_register(def.address, new_raw).await?;
        let readback = self.read_block(def.address, 1).await?;
        let readback_raw = readback.first().copied().unwrap_or(0);
        let confirmed = readback_raw == new_raw;
        let readback_display = def.display(readback_raw);
        Ok(CommandResult {
            outcome: if confirmed {
                CommandOutcome::Executed
            } else {
                CommandOutcome::Unknown
            },
            message: if confirmed {
                format!(
                    "setting '{}' set to {} and read back {} (raw 0x{:04X}); verify on the inverter/app if needed",
                    def.key, value, readback_display, readback_raw
                )
            } else {
                format!(
                    "wrote setting '{}'={} but read back {} (raw 0x{:04X}, expected 0x{:04X}); verify on the inverter/app, not retried",
                    def.key, value, readback_display, readback_raw, new_raw
                )
            },
            readback: None,
        })
    }
}

fn param_value(params: &serde_json::Value) -> Option<f64> {
    if let Some(value) = params.get("value").and_then(|v| v.as_f64()) {
        return Some(value);
    }
    params.as_f64()
}

#[async_trait]
impl DeviceConnector for DeyeModbusConnector {
    fn id(&self) -> &str {
        &self.id
    }
    fn name(&self) -> &str {
        &self.name
    }
    fn kind(&self) -> &str {
        self.kind
    }
    fn source(&self) -> SourceKind {
        SourceKind::Local
    }

    async fn devices(&self) -> Result<Vec<Device>> {
        let mut device = Device::new(&self.id, &self.name, DeviceKind::DeyeInverter);
        device.manufacturer = Some("Deye".into());
        device.model = Some(self.map.model.clone());
        let mut seen = std::collections::HashSet::new();
        for register in &self.map.registers {
            if !seen.insert(register.metric) {
                continue;
            }
            let mut capability = Capability::read(register.metric);
            if register.access == RegisterAccess::WriteAllowlisted {
                capability.writable = true;
                capability.min = register.min;
                capability.max = register.max;
            }
            device.capabilities.push(capability);
        }
        Ok(vec![device])
    }

    async fn read(&self) -> Result<Vec<Measurement>> {
        let raw = self.read_map().await?;
        Ok(self.map.decode_all(&self.id, &raw, SourceKind::Local))
    }

    async fn command(&self, command: &Command) -> Result<CommandResult> {
        if let Some(setting) = self.map.get_setting(&command.name).cloned() {
            return self.apply_setting(&setting, &command.params).await;
        }
        let Some(register) = self.map.get(&command.name) else {
            return Err(ConnectorError::Unsupported(format!(
                "unknown Deye register '{}'",
                command.name
            )));
        };
        if register.access != RegisterAccess::WriteAllowlisted {
            return Err(ConnectorError::Unsupported(format!(
                "register '{}' is read-only",
                command.name
            )));
        }
        let Some(value) = param_value(&command.params) else {
            return Err(ConnectorError::Config(
                "command params must contain a numeric 'value'".into(),
            ));
        };
        let Some(encoded) = register.encode(value) else {
            return Err(ConnectorError::Config(format!(
                "value {value} outside allowed range {:?}..{:?} for '{}'",
                register.min, register.max, command.name
            )));
        };

        self.write_register(register.address, encoded).await?;
        // Read back and compare. A mismatch is reported, never retried.
        let readback_raw = self.read_block(register.address, 1).await?;
        let readback_value = register.decode(&readback_raw);
        let readback = readback_value.map(|v| {
            vec![
                Measurement::new(&self.id, register.metric, v, SourceKind::Local)
                    .with_source_metric(register.name),
            ]
        });
        let confirmed = readback_value
            .map(|v| (v - value).abs() <= register.scale.max(1e-6))
            .unwrap_or(false);
        Ok(CommandResult {
            outcome: if confirmed {
                CommandOutcome::Executed
            } else {
                CommandOutcome::Unknown
            },
            message: if confirmed {
                format!(
                    "wrote {}={} and read back {:?}",
                    command.name, value, readback_value
                )
            } else {
                format!(
                    "wrote {}={} but read back {:?} (verify on the inverter display)",
                    command.name, value, readback_value
                )
            },
            readback,
        })
    }

    async fn settings(&self, _device_id: &str) -> Result<Value> {
        let raw = self.read_setting_raw().await?;
        let mut settings_map = serde_json::Map::new();
        for def in &self.map.settings {
            if let Some(value) = raw.get(&def.address) {
                settings_map.insert(def.key.clone(), def.to_json(*value));
            }
        }
        let schedule = settings::tou_summary(&self.map.settings, &raw);
        Ok(json!({
            "device_id": self.id,
            "kind": self.kind,
            "model": self.map.model,
            "read_at": Utc::now(),
            "settings": settings_map,
            "schedule": schedule,
        }))
    }

    async fn health(&self) -> Health {
        let start = Instant::now();
        match self.read_block(0x0000, 1).await {
            Ok(_) => {
                let mut health = Health::online("Modbus reachable");
                health.latency_ms = Some(start.elapsed().as_millis() as u64);
                health
            }
            Err(e) => Health {
                state: solar_core::model::HealthState::Offline,
                message: e.to_string(),
                checked_at: Utc::now(),
                latency_ms: Some(start.elapsed().as_millis() as u64),
            },
        }
    }
}
