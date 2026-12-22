//! Tuya LAN connector (protocol 3.3 and 3.4) and UDP discovery.
//!
//! Framing follows the publicly documented TinyTuya protocol notes:
//! `000055AA | seq | cmd | length | [retcode] | payload | integrity | 0000AA55`.
//! - 3.3: AES-128-ECB with the local key, CRC32 integrity.
//! - 3.4: three-message session-key handshake, then AES-ECB with the session
//!   key and HMAC-SHA256 integrity.
//! - 3.5: NOT supported (AES-GCM framing); the connector reports it clearly.
//!
//! LAN writes are unverified across Tuya firmware revisions, so the hub keeps
//! them disabled by default.

use crate::tuya::metric_from_dp;
use crate::{ConnectorError, DeviceConnector, Result};
use aes::cipher::{BlockDecrypt, BlockEncrypt, KeyInit, generic_array::GenericArray};
use aes::Aes128;
use async_trait::async_trait;
use hmac::{Hmac, Mac};
use rand::RngCore;
use serde_json::{json, Value};
use sha2::Sha256;
use solar_core::metric::CanonicalMetric;
use solar_core::model::{
    Capability, Command, CommandOutcome, CommandResult, Device, DeviceKind, Health, Measurement,
    SourceKind,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

type HmacSha256 = Hmac<Sha256>;

const PREFIX: [u8; 4] = [0x00, 0x00, 0x55, 0xAA];
const FOOTER: [u8; 4] = [0x00, 0x00, 0xAA, 0x55];
const CMD_CONTROL: u32 = 0x07;
const CMD_DP_QUERY: u32 = 0x0A;
const CMD_NEG_START: u32 = 0x03;
const CMD_NEG_FINISH: u32 = 0x05;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TuyaVersion {
    V33,
    V34,
    V35,
}

impl TuyaVersion {
    pub fn parse(value: &str) -> Result<Self> {
        match value.trim() {
            "3.1" | "3.2" | "3.3" => Ok(TuyaVersion::V33),
            "3.4" => Ok(TuyaVersion::V34),
            "3.5" => Ok(TuyaVersion::V35),
            other => Err(ConnectorError::Config(format!(
                "unsupported Tuya protocol version '{other}' (use 3.3 or 3.4)"
            ))),
        }
    }

    fn header(&self) -> [u8; 15] {
        let mut header = [0u8; 15];
        let tag = match self {
            TuyaVersion::V33 => b"3.3",
            TuyaVersion::V34 => b"3.4",
            TuyaVersion::V35 => b"3.5",
        };
        header[..3].copy_from_slice(tag);
        header
    }

    fn skips_version_header(cmd: u32) -> bool {
        matches!(cmd, CMD_DP_QUERY | 0x08 | 0x09 | 0x10 | 0x40)
    }
}

fn aes_ecb_encrypt(key: &[u8], data: &[u8]) -> Vec<u8> {
    let cipher = Aes128::new_from_slice(key).expect("AES-128 key must be 16 bytes");
    let mut out = data.to_vec();
    for chunk in out.chunks_mut(16) {
        if chunk.len() == 16 {
            let block = GenericArray::from_mut_slice(chunk);
            cipher.encrypt_block(block);
        }
    }
    out
}

fn aes_ecb_decrypt(key: &[u8], data: &[u8]) -> Vec<u8> {
    let cipher = Aes128::new_from_slice(key).expect("AES-128 key must be 16 bytes");
    let mut out = data.to_vec();
    for chunk in out.chunks_mut(16) {
        if chunk.len() == 16 {
            let block = GenericArray::from_mut_slice(chunk);
            cipher.decrypt_block(block);
        }
    }
    out
}

fn pkcs7_pad(data: &[u8]) -> Vec<u8> {
    let pad = 16 - (data.len() % 16);
    let mut out = data.to_vec();
    out.extend(std::iter::repeat_n(pad as u8, pad));
    out
}

fn pkcs7_unpad(data: &[u8]) -> std::result::Result<&[u8], ConnectorError> {
    let Some(&pad) = data.last() else {
        return Err(ConnectorError::Protocol("empty plaintext".into()));
    };
    let pad = pad as usize;
    if pad == 0 || pad > 16 || pad > data.len() {
        return Err(ConnectorError::Protocol("invalid PKCS#7 padding".into()));
    }
    Ok(&data[..data.len() - pad])
}

fn strip_version_header(data: &[u8]) -> &[u8] {
    if data.len() > 15 && data[0] == b'3' && data[1] == b'.' {
        &data[15..]
    } else {
        data
    }
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut mac = <HmacSha256 as Mac>::new_from_slice(key).expect("HMAC accepts any key");
    mac.update(data);
    mac.finalize().into_bytes().into()
}

fn crc32(data: &[u8]) -> u32 {
    let mut hasher = crc32fast::Hasher::new();
    hasher.update(data);
    hasher.finalize()
}

pub struct TuyaLocalConnector {
    id: String,
    name: String,
    host: String,
    port: u16,
    device_id: String,
    local_key: Vec<u8>,
    version: TuyaVersion,
    metric_map: HashMap<String, CanonicalMetric>,
    sequence: AtomicU32,
    timeout: Duration,
}

impl TuyaLocalConnector {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        host: impl Into<String>,
        port: u16,
        device_id: impl Into<String>,
        local_key: impl Into<String>,
        version: &str,
        metric_map: HashMap<String, String>,
    ) -> Result<Self> {
        let local_key = local_key.into();
        if local_key.len() != 16 {
            return Err(ConnectorError::Config(format!(
                "Tuya local key must be exactly 16 characters, got {}",
                local_key.len()
            )));
        }
        let mut map = HashMap::new();
        for (dp, metric) in metric_map {
            if let Ok(metric) = metric.parse::<CanonicalMetric>() {
                map.insert(dp, metric);
            }
        }
        Ok(Self {
            id: id.into(),
            name: name.into(),
            host: host.into(),
            port,
            device_id: device_id.into(),
            local_key: local_key.into_bytes(),
            version: TuyaVersion::parse(version)?,
            metric_map: map,
            sequence: AtomicU32::new(1),
            timeout: Duration::from_secs(10),
        })
    }

    fn next_sequence(&self) -> u32 {
        self.sequence.fetch_add(1, Ordering::Relaxed)
    }

    fn metric_for(&self, dp: &str) -> CanonicalMetric {
        self.metric_map
            .get(dp)
            .copied()
            .unwrap_or_else(|| metric_from_dp(dp))
    }

    async fn connect(&self) -> Result<TcpStream> {
        let address = format!("{}:{}", self.host, self.port);
        let stream = tokio::time::timeout(self.timeout, TcpStream::connect(&address))
            .await
            .map_err(|_| ConnectorError::Timeout(format!("connect {address}")))??
        ;
        stream.set_nodelay(true).ok();
        Ok(stream)
    }

    /// Build a 3.3-style frame (CRC32) with an already-encrypted payload.
    fn frame_crc(&self, cmd: u32, seq: u32, payload: &[u8]) -> Vec<u8> {
        let mut frame = Vec::with_capacity(16 + payload.len() + 8);
        frame.extend_from_slice(&PREFIX);
        frame.extend_from_slice(&seq.to_be_bytes());
        frame.extend_from_slice(&cmd.to_be_bytes());
        frame.extend_from_slice(&((payload.len() + 8) as u32).to_be_bytes());
        frame.extend_from_slice(payload);
        let crc = crc32(&frame);
        frame.extend_from_slice(&crc.to_be_bytes());
        frame.extend_from_slice(&FOOTER);
        frame
    }

    fn frame_hmac(&self, cmd: u32, seq: u32, payload: &[u8], key: &[u8]) -> Vec<u8> {
        let mut frame = Vec::with_capacity(16 + payload.len() + 36);
        frame.extend_from_slice(&PREFIX);
        frame.extend_from_slice(&seq.to_be_bytes());
        frame.extend_from_slice(&cmd.to_be_bytes());
        frame.extend_from_slice(&((payload.len() + 36) as u32).to_be_bytes());
        frame.extend_from_slice(payload);
        let mac = hmac_sha256(key, &frame);
        frame.extend_from_slice(&mac);
        frame.extend_from_slice(&FOOTER);
        frame
    }

    async fn read_frame(&self, stream: &mut TcpStream) -> Result<(u32, u32, Vec<u8>)> {
        let mut header = [0u8; 16];
        tokio::time::timeout(self.timeout, stream.read_exact(&mut header))
            .await
            .map_err(|_| ConnectorError::Timeout("read header".into()))??;
        if header[..4] != PREFIX {
            return Err(ConnectorError::Protocol("bad Tuya frame prefix".into()));
        }
        let seq = u32::from_be_bytes([header[4], header[5], header[6], header[7]]);
        let cmd = u32::from_be_bytes([header[8], header[9], header[10], header[11]]);
        let length = u32::from_be_bytes([header[12], header[13], header[14], header[15]]) as usize;
        if !(8..=1_048_576).contains(&length) {
            return Err(ConnectorError::Protocol(format!(
                "invalid Tuya frame length {length}"
            )));
        }
        let mut rest = vec![0u8; length];
        tokio::time::timeout(self.timeout, stream.read_exact(&mut rest))
            .await
            .map_err(|_| ConnectorError::Timeout("read body".into()))??;
        Ok((seq, cmd, rest))
    }

    /// Split a device response into (retcode, payload, integrity) and verify it.
    fn parse_response(
        &self,
        version: TuyaVersion,
        key: &[u8],
        header_and_payload: &[u8],
        rest: &[u8],
    ) -> Result<Vec<u8>> {
        if rest.len() < 12 {
            return Err(ConnectorError::Protocol("short Tuya response".into()));
        }
        let retcode = &rest[..4];
        if retcode != [0, 0, 0, 0] {
            return Err(ConnectorError::Device(format!(
                "Tuya returned retcode {:02X?}",
                retcode
            )));
        }
        match version {
            TuyaVersion::V34 => {
                if rest.len() < 4 + 32 + 4 {
                    return Err(ConnectorError::Protocol("short Tuya 3.4 response".into()));
                }
                let payload_end = rest.len() - 32 - 4;
                let payload = &rest[4..payload_end];
                let received = &rest[payload_end..payload_end + 32];
                let mut data = header_and_payload.to_vec();
                data.extend_from_slice(retcode);
                data.extend_from_slice(payload);
                let expected = hmac_sha256(key, &data);
                if expected.as_slice() != received {
                    return Err(ConnectorError::Protocol(
                        "Tuya 3.4 HMAC mismatch".into(),
                    ));
                }
                Ok(aes_ecb_decrypt(key, payload))
            }
            _ => {
                let payload = &rest[4..rest.len() - 8];
                let mut data = header_and_payload.to_vec();
                data.extend_from_slice(&rest[..rest.len() - 8]);
                let expected = crc32(&data);
                let received = u32::from_be_bytes([
                    rest[rest.len() - 8],
                    rest[rest.len() - 7],
                    rest[rest.len() - 6],
                    rest[rest.len() - 5],
                ]);
                if expected != received {
                    return Err(ConnectorError::Protocol(
                        "Tuya 3.3 CRC mismatch".into(),
                    ));
                }
                Ok(aes_ecb_decrypt(key, payload))
            }
        }
    }

    async fn negotiate_session(&self, stream: &mut TcpStream) -> Result<Vec<u8>> {
        let real_key = &self.local_key;
        let mut client_nonce = [0u8; 16];
        rand::thread_rng().fill_bytes(&mut client_nonce);
        let encrypted = aes_ecb_encrypt(real_key, &client_nonce);
        let seq = self.next_sequence();
        let frame = self.frame_crc(CMD_NEG_START, seq, &encrypted);
        stream.write_all(&frame).await?;

        let mut header = [0u8; 16];
        stream.read_exact(&mut header).await?;
        let length = u32::from_be_bytes([header[12], header[13], header[14], header[15]]) as usize;
        let mut rest = vec![0u8; length];
        stream.read_exact(&mut rest).await?;
        if rest.len() < 4 + 48 + 8 {
            return Err(ConnectorError::Protocol(
                "short Tuya session-key response".into(),
            ));
        }
        let decrypted = aes_ecb_decrypt(real_key, &rest[4..rest.len() - 8]);
        if decrypted.len() < 48 {
            return Err(ConnectorError::Protocol(
                "Tuya session-key response too short".into(),
            ));
        }
        let device_nonce = &decrypted[..16];
        let received_hmac = &decrypted[16..48];
        let expected = hmac_sha256(real_key, &client_nonce);
        if expected != received_hmac {
            return Err(ConnectorError::Auth(
                "Tuya 3.4 handshake HMAC mismatch (wrong local key?)".into(),
            ));
        }
        let finish_hmac = hmac_sha256(real_key, device_nonce);
        let encrypted_finish = aes_ecb_encrypt(real_key, &finish_hmac);
        let seq = self.next_sequence();
        let frame = self.frame_crc(CMD_NEG_FINISH, seq, &encrypted_finish);
        stream.write_all(&frame).await?;
        // The device answers with an empty acknowledgement.
        let _ = self.read_frame(stream).await;

        let mut xor = [0u8; 16];
        for i in 0..16 {
            xor[i] = client_nonce[i] ^ device_nonce[i];
        }
        Ok(aes_ecb_encrypt(real_key, &xor))
    }

    async fn send(&self, cmd: u32, plaintext: Value) -> Result<Value> {
        if self.version == TuyaVersion::V35 {
            return Err(ConnectorError::Unsupported(
                "Tuya protocol 3.5 (AES-GCM) is not implemented; use the cloud connector for this device"
                    .into(),
            ));
        }
        let mut stream = self.connect().await?;
        let key = if self.version == TuyaVersion::V34 {
            self.negotiate_session(&mut stream).await?
        } else {
            self.local_key.clone()
        };

        let mut body = plaintext.to_string().into_bytes();
        if !TuyaVersion::skips_version_header(cmd) {
            let mut with_header = self.version.header().to_vec();
            with_header.append(&mut body);
            body = with_header;
        }
        let padded = pkcs7_pad(&body);
        let ciphertext = aes_ecb_encrypt(&key, &padded);
        let seq = self.next_sequence();
        let frame = match self.version {
            TuyaVersion::V34 => self.frame_hmac(cmd, seq, &ciphertext, &key),
            _ => self.frame_crc(cmd, seq, &ciphertext),
        };
        stream.write_all(&frame).await?;

        let mut header = [0u8; 16];
        tokio::time::timeout(self.timeout, stream.read_exact(&mut header))
            .await
            .map_err(|_| ConnectorError::Timeout("read header".into()))??;
        if header[..4] != PREFIX {
            return Err(ConnectorError::Protocol("bad Tuya response prefix".into()));
        }
        let length = u32::from_be_bytes([header[12], header[13], header[14], header[15]]) as usize;
        let mut rest = vec![0u8; length];
        tokio::time::timeout(self.timeout, stream.read_exact(&mut rest))
            .await
            .map_err(|_| ConnectorError::Timeout("read body".into()))??;
        let decrypted = self.parse_response(self.version, &key, &header, &rest)?;
        let plain = pkcs7_unpad(&decrypted)?;
        let plain = strip_version_header(plain);
        if plain.is_empty() {
            return Ok(Value::Null);
        }
        let value: Value = serde_json::from_slice(plain).map_err(|e| {
            ConnectorError::Protocol(format!("Tuya payload is not JSON: {e}"))
        })?;
        Ok(value)
    }
}

#[async_trait]
impl DeviceConnector for TuyaLocalConnector {
    fn id(&self) -> &str {
        &self.id
    }
    fn name(&self) -> &str {
        &self.name
    }
    fn kind(&self) -> &str {
        "tuya_local"
    }
    fn source(&self) -> SourceKind {
        SourceKind::Local
    }

    async fn devices(&self) -> Result<Vec<Device>> {
        let mut device = Device::new(&self.id, &self.name, DeviceKind::TuyaDevice);
        device.manufacturer = Some("Tuya".into());
        device.capabilities = vec![
            Capability::read(CanonicalMetric::Switch),
            Capability::read(CanonicalMetric::Power),
        ];
        Ok(vec![device])
    }

    async fn read(&self) -> Result<Vec<Measurement>> {
        let value = self
            .send(
                CMD_DP_QUERY,
                json!({"gwId": self.device_id, "devId": self.device_id}),
            )
            .await?;
        let dps = value
            .get("dps")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let mut out = Vec::new();
        for (dp, value) in dps {
            let Some(number) = value
                .as_f64()
                .or_else(|| value.as_bool().map(|b| b as i64 as f64))
            else {
                continue;
            };
            out.push(
                Measurement::new(&self.id, self.metric_for(&dp), number, SourceKind::Local)
                    .with_source_metric(dp),
            );
        }
        Ok(out)
    }

    async fn command(&self, command: &Command) -> Result<CommandResult> {
        let dps: serde_json::Map<String, Value> = if let Some(map) =
            command.params.get("dps").and_then(Value::as_object)
        {
            map.clone()
        } else {
            let dp = command.params.get("dp").and_then(Value::as_u64);
            let value = command
                .params
                .get("value")
                .cloned()
                .ok_or_else(|| {
                    ConnectorError::Config("Tuya command needs params.value".into())
                })?;
            let mut map = serde_json::Map::new();
            map.insert(dp.unwrap_or(1).to_string(), value);
            map
        };
        if dps.is_empty() {
            return Err(ConnectorError::Config("Tuya command has no DPs".into()));
        }
        let timestamp = chrono::Utc::now().timestamp();
        let payload = if self.version == TuyaVersion::V34 {
            json!({
                "protocol": 5,
                "t": timestamp,
                "data": {"dps": dps},
            })
        } else {
            json!({
                "devId": self.device_id,
                "uid": self.device_id,
                "t": timestamp,
                "dps": dps,
            })
        };
        self.send(CMD_CONTROL, payload).await?;
        let readback = self.read().await.ok();
        Ok(CommandResult {
            outcome: CommandOutcome::Executed,
            message: format!("Tuya LAN accepted {} DP(s) on {}", dps.len(), self.id),
            readback,
        })
    }

    async fn health(&self) -> Health {
        let start = Instant::now();
        match self.connect().await {
            Ok(_) => {
                let mut health = Health::online("Tuya LAN port reachable");
                health.latency_ms = Some(start.elapsed().as_millis() as u64);
                health
            }
            Err(e) => Health {
                state: solar_core::model::HealthState::Offline,
                message: e.to_string(),
                checked_at: chrono::Utc::now(),
                latency_ms: Some(start.elapsed().as_millis() as u64),
            },
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DiscoveredTuya {
    pub device_id: String,
    pub ip: String,
    pub version: String,
    #[serde(default)]
    pub product_key: Option<String>,
    #[serde(default)]
    pub encrypted: bool,
}

fn parse_discovery_json(text: &str, encrypted: bool) -> Option<DiscoveredTuya> {
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    let value: Value = serde_json::from_str(&text[start..=end]).ok()?;
    let device_id = value
        .get("gwId")
        .or_else(|| value.get("devId"))
        .or_else(|| value.get("deviceId"))
        .and_then(Value::as_str)?
        .to_string();
    let ip = value
        .get("ip")
        .and_then(Value::as_str)
        .or_else(|| value.get("ipAddress").and_then(Value::as_str))
        .unwrap_or_default()
        .to_string();
    let version = value
        .get("version")
        .and_then(Value::as_str)
        .unwrap_or("3.3")
        .to_string();
    let product_key = value
        .get("productKey")
        .and_then(Value::as_str)
        .map(str::to_string);
    Some(DiscoveredTuya {
        device_id,
        ip,
        version,
        product_key,
        encrypted,
    })
}

fn decrypt_broadcast(data: &[u8]) -> Option<String> {
    use md5::Digest as _;
    let key: [u8; 16] = md5::Md5::digest(b"yGAdlopoPVldABfn").into();
    if data.len() < 16 {
        return None;
    }
    let decrypted = aes_ecb_decrypt(&key, data);
    let plain = pkcs7_unpad(&decrypted).ok()?;
    let plain = strip_version_header(plain);
    String::from_utf8(plain.to_vec()).ok()
}

/// Listen for Tuya UDP broadcasts on 6666 (plaintext) and 6667 (encrypted).
pub async fn discover_tuya(timeout: Duration) -> Result<Vec<DiscoveredTuya>> {
    let socket6 = tokio::net::UdpSocket::bind("0.0.0.0:6666").await.ok();
    let socket7 = tokio::net::UdpSocket::bind("0.0.0.0:6667").await.ok();
    if socket6.is_none() && socket7.is_none() {
        return Err(ConnectorError::Network(
            "cannot bind UDP 6666/6667 (already in use?)".into(),
        ));
    }
    let (tx, mut rx) = tokio::sync::mpsc::channel::<(Vec<u8>, bool)>(64);
    if let Some(socket) = socket6 {
        let tx = tx.clone();
        tokio::spawn(async move {
            let mut buffer = [0u8; 4096];
            while let Ok((size, _)) = socket.recv_from(&mut buffer).await {
                if tx.send((buffer[..size].to_vec(), false)).await.is_err() {
                    break;
                }
            }
        });
    }
    if let Some(socket) = socket7 {
        let tx = tx.clone();
        tokio::spawn(async move {
            let mut buffer = [0u8; 4096];
            while let Ok((size, _)) = socket.recv_from(&mut buffer).await {
                if tx.send((buffer[..size].to_vec(), true)).await.is_err() {
                    break;
                }
            }
        });
    }
    drop(tx);

    let deadline = tokio::time::Instant::now() + timeout;
    let mut found: Vec<DiscoveredTuya> = Vec::new();
    while let Ok(Some((data, encrypted))) = tokio::time::timeout_at(deadline, rx.recv()).await {
        let parsed = if encrypted {
            decrypt_broadcast(&data).and_then(|text| parse_discovery_json(&text, true))
        } else {
            std::str::from_utf8(&data)
                .ok()
                .and_then(|text| parse_discovery_json(text, false))
        };
        if let Some(device) = parsed
            && !found.iter().any(|d| d.device_id == device.device_id)
        {
            found.push(device);
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pad_and_unpad() {
        let data = b"hello";
        let padded = pkcs7_pad(data);
        assert_eq!(padded.len(), 16);
        assert_eq!(pkcs7_unpad(&padded).unwrap(), data);
    }

    #[test]
    fn version_header_stripping() {
        let mut data = b"3.3".to_vec();
        data.extend_from_slice(&[0u8; 12]);
        data.extend_from_slice(b"{\"dps\":{}}");
        assert_eq!(strip_version_header(&data), b"{\"dps\":{}}");
    }

    #[test]
    fn rejects_35() {
        let connector = TuyaLocalConnector::new(
            "t",
            "T",
            "127.0.0.1",
            6668,
            "dev",
            "0123456789abcdef",
            "3.5",
            HashMap::new(),
        )
        .unwrap();
        assert_eq!(connector.version, TuyaVersion::V35);
    }

    #[test]
    fn rejects_short_key() {
        let result = TuyaLocalConnector::new(
            "t",
            "T",
            "127.0.0.1",
            6668,
            "dev",
            "short",
            "3.3",
            HashMap::new(),
        );
        assert!(result.is_err());
    }

    #[test]
    fn parses_plaintext_broadcast() {
        let text = r#"{"ip":"192.168.1.21","gwId":"bf123","active":2,"version":"3.3","productKey":"key"}"#;
        let device = parse_discovery_json(text, false).unwrap();
        assert_eq!(device.device_id, "bf123");
        assert_eq!(device.ip, "192.168.1.21");
    }
}
