//! Minimal, dependency-light Modbus implementation.
//!
//! - TCP: MBAP framing over a persistent connection.
//! - RTU: CRC16 over a serial port (blocking call, run on a blocking thread).
//!
//! Only the safe function codes needed by Solar Hub are implemented:
//! 3 (read holding), 4 (read input), 6 (write single), 16 (write multiple).

use crate::{ConnectorError, Result};
use std::io::{Read, Write};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

pub fn crc16(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for byte in data {
        crc ^= *byte as u16;
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xA001;
            } else {
                crc >>= 1;
            }
        }
    }
    crc
}

fn rtu_frame(unit: u8, pdu: &[u8]) -> Vec<u8> {
    let mut frame = Vec::with_capacity(pdu.len() + 3);
    frame.push(unit);
    frame.extend_from_slice(pdu);
    let crc = crc16(&frame);
    frame.push((crc & 0xFF) as u8);
    frame.push((crc >> 8) as u8);
    frame
}

fn parse_pdu(response: &[u8], expected_function: u8) -> Result<Vec<u8>> {
    if response.len() < 2 {
        return Err(ConnectorError::Protocol("short Modbus response".into()));
    }
    let function = response[0];
    if function & 0x80 != 0 {
        let code = response.get(1).copied().unwrap_or(0);
        let text = match code {
            1 => "illegal function",
            2 => "illegal data address",
            3 => "illegal data value",
            4 => "server device failure",
            5 => "acknowledge",
            6 => "server device busy",
            8 => "memory parity error",
            10 => "gateway path unavailable",
            11 => "gateway target failed to respond",
            _ => "unknown exception",
        };
        return Err(ConnectorError::Device(format!(
            "Modbus exception {code}: {text}"
        )));
    }
    if function != expected_function {
        return Err(ConnectorError::Protocol(format!(
            "unexpected Modbus function {function}, expected {expected_function}"
        )));
    }
    Ok(response[1..].to_vec())
}

fn parse_register_payload(mut body: Vec<u8>) -> Result<Vec<u16>> {
    if body.is_empty() {
        return Err(ConnectorError::Protocol("empty Modbus payload".into()));
    }
    let byte_count = body.remove(0) as usize;
    if body.len() < byte_count || !byte_count.is_multiple_of(2) {
        return Err(ConnectorError::Protocol(
            "Modbus byte count does not match payload".into(),
        ));
    }
    Ok(body[..byte_count]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|chunk| u16::from_be_bytes(*chunk))
        .collect())
}

/// Modbus TCP client. One request at a time; the caller serializes access.
pub struct ModbusTcp {
    host: String,
    port: u16,
    unit: u8,
    timeout: Duration,
    transaction: std::sync::atomic::AtomicU16,
}

impl ModbusTcp {
    pub fn new(host: impl Into<String>, port: u16, unit: u8, timeout: Duration) -> Self {
        Self {
            host: host.into(),
            port,
            unit,
            timeout,
            transaction: std::sync::atomic::AtomicU16::new(1),
        }
    }

    async fn exchange(&self, pdu: &[u8]) -> Result<Vec<u8>> {
        let address = format!("{}:{}", self.host, self.port);
        let mut stream = tokio::time::timeout(self.timeout, TcpStream::connect(&address))
            .await
            .map_err(|_| ConnectorError::Timeout(format!("connect to {address}")))??
        ;
        stream.set_nodelay(true).ok();

        let transaction = self
            .transaction
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mut request = Vec::with_capacity(7 + pdu.len());
        request.extend_from_slice(&transaction.to_be_bytes());
        request.extend_from_slice(&0u16.to_be_bytes());
        request.extend_from_slice(&((pdu.len() + 1) as u16).to_be_bytes());
        request.push(self.unit);
        request.extend_from_slice(pdu);

        tokio::time::timeout(self.timeout, stream.write_all(&request))
            .await
            .map_err(|_| ConnectorError::Timeout("write".into()))??;

        let mut header = [0u8; 7];
        tokio::time::timeout(self.timeout, stream.read_exact(&mut header))
            .await
            .map_err(|_| ConnectorError::Timeout("read header".into()))??;
        let length = u16::from_be_bytes([header[4], header[5]]) as usize;
        if !(2..=254).contains(&length) {
            return Err(ConnectorError::Protocol(format!(
                "invalid MBAP length {length}"
            )));
        }
        let mut body = vec![0u8; length - 1];
        tokio::time::timeout(self.timeout, stream.read_exact(&mut body))
            .await
            .map_err(|_| ConnectorError::Timeout("read body".into()))??;
        Ok(body)
    }

    pub async fn read_holding(&self, address: u16, count: u16) -> Result<Vec<u16>> {
        if count == 0 || count > 125 {
            return Err(ConnectorError::Config(
                "register count must be 1..=125".into(),
            ));
        }
        let mut pdu = vec![3u8];
        pdu.extend_from_slice(&address.to_be_bytes());
        pdu.extend_from_slice(&count.to_be_bytes());
        let body = self.exchange(&pdu).await?;
        parse_register_payload(parse_pdu(&body, 3)?)
    }

    pub async fn read_input(&self, address: u16, count: u16) -> Result<Vec<u16>> {
        if count == 0 || count > 125 {
            return Err(ConnectorError::Config(
                "register count must be 1..=125".into(),
            ));
        }
        let mut pdu = vec![4u8];
        pdu.extend_from_slice(&address.to_be_bytes());
        pdu.extend_from_slice(&count.to_be_bytes());
        let body = self.exchange(&pdu).await?;
        parse_register_payload(parse_pdu(&body, 4)?)
    }

    /// Write one or more registers (function 16 / 0x10). Deye/Sunsynk
    /// inverters and loggers usually accept writes only through this function.
    pub async fn write_multiple(&self, address: u16, values: &[u16]) -> Result<()> {
        if values.is_empty() || values.len() > 123 {
            return Err(ConnectorError::Config(
                "register count must be 1..=123".into(),
            ));
        }
        let mut pdu = Vec::with_capacity(6 + values.len() * 2);
        pdu.push(16u8);
        pdu.extend_from_slice(&address.to_be_bytes());
        pdu.extend_from_slice(&(values.len() as u16).to_be_bytes());
        pdu.push((values.len() * 2) as u8);
        for value in values {
            pdu.extend_from_slice(&value.to_be_bytes());
        }
        let body = self.exchange(&pdu).await?;
        let echoed = parse_pdu(&body, 16)?;
        if echoed.len() < 4 {
            return Err(ConnectorError::Protocol("short write response".into()));
        }
        let echoed_address = u16::from_be_bytes([echoed[0], echoed[1]]);
        let echoed_count = u16::from_be_bytes([echoed[2], echoed[3]]);
        if echoed_address != address || echoed_count != values.len() as u16 {
            return Err(ConnectorError::Protocol(
                "write response does not match request".into(),
            ));
        }
        Ok(())
    }

    pub async fn write_single(&self, address: u16, value: u16) -> Result<()> {
        let mut pdu = vec![6u8];
        pdu.extend_from_slice(&address.to_be_bytes());
        pdu.extend_from_slice(&value.to_be_bytes());
        let body = self.exchange(&pdu).await?;
        let echoed = parse_pdu(&body, 6)?;
        if echoed.len() < 4 {
            return Err(ConnectorError::Protocol("short write response".into()));
        }
        let echoed_address = u16::from_be_bytes([echoed[0], echoed[1]]);
        let echoed_value = u16::from_be_bytes([echoed[2], echoed[3]]);
        if echoed_address != address || echoed_value != value {
            return Err(ConnectorError::Protocol(
                "write echo does not match request".into(),
            ));
        }
        Ok(())
    }
}

/// Modbus RTU over a serial port. Blocking I/O, intended for `spawn_blocking`.
pub struct ModbusRtu {
    port: String,
    baudrate: u32,
    unit: u8,
    timeout: Duration,
}

impl ModbusRtu {
    pub fn new(port: impl Into<String>, baudrate: u32, unit: u8, timeout: Duration) -> Self {
        Self {
            port: port.into(),
            baudrate,
            unit,
            timeout,
        }
    }

    fn exchange(&self, pdu: &[u8]) -> Result<Vec<u8>> {
        let mut serial = serialport::new(&self.port, self.baudrate)
            .timeout(self.timeout)
            .data_bits(serialport::DataBits::Eight)
            .parity(serialport::Parity::None)
            .stop_bits(serialport::StopBits::One)
            .open()?;
        serial.flush()?;
        let frame = rtu_frame(self.unit, pdu);
        serial.write_all(&frame)?;
        serial.flush()?;

        // Response: unit + function + ... ; read the fixed prefix first.
        let mut prefix = [0u8; 2];
        serial.read_exact(&mut prefix)?;
        if prefix[0] != self.unit {
            return Err(ConnectorError::Protocol(format!(
                "unexpected RTU unit id {}",
                prefix[0]
            )));
        }
        let function = prefix[1];
        let mut rest = Vec::new();
        if function & 0x80 != 0 {
            let mut exception = [0u8; 1];
            serial.read_exact(&mut exception)?;
            rest.extend_from_slice(&exception);
        } else if function == 3 || function == 4 {
            let mut count = [0u8; 1];
            serial.read_exact(&mut count)?;
            rest.push(count[0]);
            let mut data = vec![0u8; count[0] as usize];
            serial.read_exact(&mut data)?;
            rest.extend_from_slice(&data);
        } else {
            // echo of address/value for function 6, or byte count for 16
            let mut remaining = vec![0u8; 5];
            serial.read_exact(&mut remaining)?;
            rest.extend_from_slice(&remaining);
        }
        let mut crc = [0u8; 2];
        serial.read_exact(&mut crc)?;

        let mut full = vec![self.unit, function];
        full.extend_from_slice(&rest);
        let expected = crc16(&full);
        let actual = u16::from_le_bytes([crc[0], crc[1]]);
        if expected != actual {
            return Err(ConnectorError::Protocol(format!(
                "RTU CRC mismatch: expected {expected:04x}, got {actual:04x}"
            )));
        }
        Ok(full)
    }

    pub fn read_holding(&self, address: u16, count: u16) -> Result<Vec<u16>> {
        if count == 0 || count > 125 {
            return Err(ConnectorError::Config(
                "register count must be 1..=125".into(),
            ));
        }
        let mut pdu = vec![3u8];
        pdu.extend_from_slice(&address.to_be_bytes());
        pdu.extend_from_slice(&count.to_be_bytes());
        let response = self.exchange(&pdu)?;
        parse_register_payload(parse_pdu(&response[1..], 3)?)
    }

    pub fn write_single(&self, address: u16, value: u16) -> Result<()> {
        let mut pdu = vec![6u8];
        pdu.extend_from_slice(&address.to_be_bytes());
        pdu.extend_from_slice(&value.to_be_bytes());
        let response = self.exchange(&pdu)?;
        let echoed = parse_pdu(&response[1..], 6)?;
        if echoed.len() < 4
            || u16::from_be_bytes([echoed[0], echoed[1]]) != address
            || u16::from_be_bytes([echoed[2], echoed[3]]) != value
        {
            return Err(ConnectorError::Protocol(
                "RTU write echo does not match request".into(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc16_known_vector() {
        // Classic Modbus RTU example: 01 03 00 00 00 0A -> CRC C5 CD
        let crc = crc16(&[0x01, 0x03, 0x00, 0x00, 0x00, 0x0A]);
        assert_eq!(crc, 0xCDC5);
        assert_eq!(crc.to_le_bytes(), [0xC5, 0xCD]);
    }

    #[test]
    fn rtu_frame_appends_crc() {
        let frame = rtu_frame(1, &[3, 0, 0, 0, 10]);
        assert_eq!(frame, vec![1, 3, 0, 0, 0, 10, 0xC5, 0xCD]);
    }

    #[test]
    fn parses_register_response() {
        let body = vec![3, 4, 0x12, 0x34, 0xAB, 0xCD];
        let values = parse_register_payload(parse_pdu(&body, 3).unwrap()).unwrap();
        assert_eq!(values, vec![0x1234, 0xABCD]);
    }

    #[test]
    fn surfaces_modbus_exception() {
        let body = vec![0x83, 2];
        let err = parse_pdu(&body, 3).unwrap_err();
        assert!(err.to_string().contains("illegal data address"));
    }
}
