//! Deye/Solarman data-logger connector using Solarman V5 framing over TCP
//! (usually port 8899).
//!
//! Frame layout (verified against pysolarmanv5):
//! `A5 | len(u16 LE) | 10 | control | seq(u16 LE) | logger_serial(u32 LE) |
//!  02 | 0000 | delivery(4) | power-on(4) | offset(4) | modbus RTU | checksum | 15`
//! where `len = 15 + modbus_len` and `checksum = sum(frame[1..-2]) & 0xFF`.
//!
//! The connector is read-only: writing through a logger is not implemented
//! because a failed write through a cloud-connected stick is hard to verify.

use crate::deye::register_map::RegisterMap;
use crate::modbus::crc16;
use crate::{ConnectorError, DeviceConnector, Result};
use async_trait::async_trait;
use chrono::Utc;
use solar_core::model::{
    Capability, Command, CommandOutcome, CommandResult, Device, DeviceKind, Health, Measurement,
    SourceKind,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

pub struct SolarmanV5 {
    host: String,
    port: u16,
    serial: u32,
    slave: u8,
    sequence: AtomicU8,
    timeout: Duration,
}

impl SolarmanV5 {
    pub fn new(host: impl Into<String>, port: u16, serial: u32, slave: u8) -> Self {
        Self {
            host: host.into(),
            port,
            serial,
            slave,
            sequence: AtomicU8::new(1),
            timeout: Duration::from_secs(15),
        }
    }

    fn next_sequence(&self) -> u8 {
        let value = self.sequence.fetch_add(1, Ordering::Relaxed);
        if value == 0 { 1 } else { value }
    }

    fn encode(&self, modbus: &[u8], sequence: u8) -> Vec<u8> {
        let length = 15 + modbus.len() as u16;
        let mut frame = Vec::with_capacity(28 + modbus.len());
        frame.push(0xA5);
        frame.extend_from_slice(&length.to_le_bytes());
        frame.push(0x10);
        frame.push(0x45); // request control code
        frame.extend_from_slice(&[sequence, 0x00]);
        frame.extend_from_slice(&self.serial.to_le_bytes());
        frame.push(0x02); // frame type
        frame.extend_from_slice(&[0, 0]); // sensor type
        frame.extend_from_slice(&[0, 0, 0, 0]); // delivery time
        frame.extend_from_slice(&[0, 0, 0, 0]); // power-on time
        frame.extend_from_slice(&[0, 0, 0, 0]); // offset time
        frame.extend_from_slice(modbus);
        let checksum: u8 = frame[1..].iter().fold(0u8, |acc, b| acc.wrapping_add(*b));
        frame.push(checksum);
        frame.push(0x15);
        frame
    }

    fn decode(&self, frame: &[u8], sequence: u8) -> Result<Vec<u8>> {
        if frame.len() < 28 {
            return Err(ConnectorError::Protocol("short Solarman V5 frame".into()));
        }
        if frame[0] != 0xA5 || frame[frame.len() - 1] != 0x15 {
            return Err(ConnectorError::Protocol(
                "Solarman V5 start/end markers invalid".into(),
            ));
        }
        let checksum: u8 = frame[1..frame.len() - 2]
            .iter()
            .fold(0u8, |acc, b| acc.wrapping_add(*b));
        if checksum != frame[frame.len() - 2] {
            return Err(ConnectorError::Protocol(
                "Solarman V5 checksum mismatch".into(),
            ));
        }
        if frame[4] != 0x15 {
            return Err(ConnectorError::Protocol(format!(
                "unexpected Solarman control code 0x{:02X}",
                frame[4]
            )));
        }
        if frame[5] != sequence {
            return Err(ConnectorError::Protocol(
                "Solarman V5 sequence mismatch".into(),
            ));
        }
        let serial = u32::from_le_bytes([frame[7], frame[8], frame[9], frame[10]]);
        if serial != self.serial && self.serial != 0 {
            return Err(ConnectorError::Protocol(format!(
                "logger serial mismatch: got {serial}, expected {}",
                self.serial
            )));
        }
        Ok(frame[26..frame.len() - 2].to_vec())
    }

    async fn exchange(&self, modbus: &[u8]) -> Result<Vec<u8>> {
        let address = format!("{}:{}", self.host, self.port);
        let mut stream = tokio::time::timeout(self.timeout, TcpStream::connect(&address))
            .await
            .map_err(|_| ConnectorError::Timeout(format!("connect {address}")))??;
        stream.set_nodelay(true).ok();
        let sequence = self.next_sequence();
        let frame = self.encode(modbus, sequence);
        tokio::time::timeout(self.timeout, stream.write_all(&frame))
            .await
            .map_err(|_| ConnectorError::Timeout("write".into()))??;

        let mut header = [0u8; 3];
        tokio::time::timeout(self.timeout, stream.read_exact(&mut header))
            .await
            .map_err(|_| ConnectorError::Timeout("read header".into()))??;
        if header[0] != 0xA5 {
            return Err(ConnectorError::Protocol("bad V5 start byte".into()));
        }
        let payload_len = u16::from_le_bytes([header[1], header[2]]) as usize;
        let total = payload_len + 13;
        let mut rest = vec![0u8; total - 3];
        tokio::time::timeout(self.timeout, stream.read_exact(&mut rest))
            .await
            .map_err(|_| ConnectorError::Timeout("read body".into()))??;
        let mut frame = Vec::with_capacity(total);
        frame.extend_from_slice(&header);
        frame.extend_from_slice(&rest);
        self.decode(&frame, sequence)
    }

    pub async fn read_holding(&self, address: u16, count: u16) -> Result<Vec<u16>> {
        if count == 0 || count > 125 {
            return Err(ConnectorError::Config("register count 1..=125".into()));
        }
        let mut request = vec![self.slave, 3];
        request.extend_from_slice(&address.to_be_bytes());
        request.extend_from_slice(&count.to_be_bytes());
        let crc = crc16(&request);
        request.extend_from_slice(&crc.to_le_bytes());

        let response = self.exchange(&request).await?;
        if response.len() < 5 {
            return Err(ConnectorError::Protocol("short Modbus RTU response".into()));
        }
        if response[1] & 0x80 != 0 {
            return Err(ConnectorError::Device(format!(
                "Modbus exception {}",
                response.get(2).copied().unwrap_or(0)
            )));
        }
        let byte_count = response[2] as usize;
        if response.len() < 3 + byte_count + 2 {
            return Err(ConnectorError::Protocol(
                "truncated Modbus RTU response".into(),
            ));
        }
        let payload = &response[..3 + byte_count];
        let expected = crc16(payload);
        let actual = u16::from_le_bytes([
            response[3 + byte_count],
            response[3 + byte_count + 1],
        ]);
        if expected != actual {
            return Err(ConnectorError::Protocol(format!(
                "RTU CRC mismatch: expected {expected:04x}, got {actual:04x}"
            )));
        }
        Ok(response[3..3 + byte_count]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|chunk| u16::from_be_bytes(*chunk))
            .collect())
    }
}

pub struct SolarmanConnector {
    id: String,
    name: String,
    map: RegisterMap,
    client: SolarmanV5,
}

impl SolarmanConnector {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        host: impl Into<String>,
        port: u16,
        serial: u32,
        slave: u8,
        model: &str,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            map: RegisterMap::for_model(model),
            client: SolarmanV5::new(host, port, serial, slave),
        }
    }

    async fn read_map(&self) -> Result<HashMap<u16, u16>> {
        let mut raw = HashMap::new();
        for (start, count) in self.map.read_blocks() {
            let words = self.client.read_holding(start, count).await?;
            for (offset, word) in words.into_iter().enumerate() {
                raw.insert(start + offset as u16, word);
            }
        }
        Ok(raw)
    }
}

#[async_trait]
impl DeviceConnector for SolarmanConnector {
    fn id(&self) -> &str {
        &self.id
    }
    fn name(&self) -> &str {
        &self.name
    }
    fn kind(&self) -> &str {
        "deye_solarman"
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
            if seen.insert(register.metric) {
                device.capabilities.push(Capability::read(register.metric));
            }
        }
        Ok(vec![device])
    }

    async fn read(&self) -> Result<Vec<Measurement>> {
        let raw = self.read_map().await?;
        Ok(self.map.decode_all(&self.id, &raw, SourceKind::Local))
    }

    async fn command(&self, command: &Command) -> Result<CommandResult> {
        Ok(CommandResult {
            outcome: CommandOutcome::Rejected,
            message: format!(
                "writes through the Solarman logger are not implemented ('{}'); use Modbus TCP/RTU or the vendor app",
                command.name
            ),
            readback: None,
        })
    }

    async fn health(&self) -> Health {
        let start = Instant::now();
        match self.client.read_holding(0x0000, 1).await {
            Ok(_) => {
                let mut health = Health::online("Solarman V5 reachable");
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v5_frame_roundtrip_shape() {
        let client = SolarmanV5::new("127.0.0.1", 8899, 12345, 1);
        let modbus = vec![1, 3, 0, 0, 0, 1, 0x84, 0x0A];
        let frame = client.encode(&modbus, 7);
        assert_eq!(frame[0], 0xA5);
        assert_eq!(*frame.last().unwrap(), 0x15);
        let payload_len = u16::from_le_bytes([frame[1], frame[2]]) as usize;
        assert_eq!(frame.len(), payload_len + 13);
        assert_eq!(&frame[26..frame.len() - 2], &modbus[..]);
        let checksum: u8 = frame[1..frame.len() - 2]
            .iter()
            .fold(0u8, |a, b| a.wrapping_add(*b));
        assert_eq!(frame[frame.len() - 2], checksum);
    }
}
