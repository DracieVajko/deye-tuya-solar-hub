//! LAN discovery: TCP port sweep + protocol hints.
//!
//! This is an active scan of the user's own network. It only opens TCP
//! connections and performs at most one harmless HTTP GET per web port.

use crate::tuya::{DiscoveredTuya, discover_tuya};
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanResult {
    pub host: String,
    pub open_ports: Vec<u16>,
    pub hints: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanReport {
    pub subnet: String,
    pub scanned_hosts: usize,
    pub scanned_ports: Vec<u16>,
    pub duration_ms: u64,
    pub hosts: Vec<ScanResult>,
    pub tuya: Vec<DiscoveredTuya>,
}

/// Only scan address space that can plausibly be the user's own network:
/// RFC1918 private, loopback, link-local and Tailscale/CGNAT shared space.
pub fn is_scannable(address: Ipv4Addr) -> bool {
    let [a, b, _, _] = address.octets();
    a == 10
        || a == 127
        || (a == 172 && (16..=31).contains(&b))
        || (a == 192 && b == 168)
        || (a == 169 && b == 254)
        || (a == 100 && (64..=127).contains(&b))
}

/// Parse `a.b.c.d/nn` (IPv4 only). Returns the list of usable host addresses.
pub fn hosts_in_cidr(cidr: &str) -> Result<Vec<Ipv4Addr>, String> {
    let (address, prefix) = cidr
        .split_once('/')
        .ok_or_else(|| format!("CIDR '{cidr}' must look like 192.168.1.0/24"))?;
    let address: Ipv4Addr = address
        .parse()
        .map_err(|_| format!("invalid IPv4 address '{address}'"))?;
    let prefix: u32 = prefix
        .parse()
        .map_err(|_| format!("invalid prefix '{prefix}'"))?;
    if prefix > 30 {
        return Err("prefix must be <= 30 (a /31 or /32 has no usable hosts)".into());
    }
    let mask = if prefix == 0 {
        0
    } else {
        u32::MAX << (32 - prefix)
    };
    let network = u32::from(address) & mask;
    let broadcast = network | !mask;
    if !is_scannable(Ipv4Addr::from(network)) {
        return Err(format!(
            "refusing to scan {cidr}: only private, loopback, link-local and Tailscale ranges are allowed"
        ));
    }
    if prefix < 22 {
        return Err(format!(
            "refusing to scan {cidr}: {} hosts is too many (use /22 or smaller)",
            broadcast - network - 1
        ));
    }
    Ok(((network + 1)..broadcast).map(Ipv4Addr::from).collect())
}

/// Best-effort local subnet detection: /24 around the outbound interface.
pub async fn local_subnet() -> Option<String> {
    let socket = tokio::net::UdpSocket::bind("0.0.0.0:0").await.ok()?;
    socket.connect("8.8.8.8:80").await.ok()?;
    let address = socket.local_addr().ok()?.ip();
    match address {
        IpAddr::V4(v4) => {
            let octets = v4.octets();
            Some(format!("{}.{}.{}.0/24", octets[0], octets[1], octets[2]))
        }
        IpAddr::V6(_) => None,
    }
}

fn hints_for_port(port: u16) -> Option<&'static str> {
    match port {
        502 => Some("modbus/tcp (inverter, meter, BMS?)"),
        8899 => Some("solarman v5 / deye logger?"),
        6668 => Some("tuya lan protocol"),
        6666 | 6667 => Some("tuya udp discovery"),
        80 | 443 | 8080 => Some("http (shelly, router, inverter web UI?)"),
        1883 | 8883 => Some("mqtt broker"),
        554 => Some("rtsp"),
        _ => None,
    }
}

async fn probe_http(host: Ipv4Addr, port: u16) -> Option<String> {
    let url = format!("http://{host}:{port}/");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_millis(800))
        .build()
        .ok()?;
    let response = client.get(&url).send().await.ok()?;
    let server = response
        .headers()
        .get("server")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    let body = response
        .text()
        .await
        .ok()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if server.contains("shelly") || body.contains("shelly") {
        Some("shelly".into())
    } else if body.contains("deye") || body.contains("solarman") {
        Some("deye/solarman web UI".into())
    } else if server.contains("lighttpd") || body.contains("tuya") {
        Some("tuya/embedded web".into())
    } else if !server.is_empty() {
        Some(format!("http server: {server}"))
    } else {
        None
    }
}

/// Scan every host/port in the subnet with bounded concurrency.
pub async fn scan(
    subnet: &str,
    ports: &[u16],
    timeout: Duration,
    concurrency: usize,
    tuya_discovery: bool,
) -> Result<ScanReport, String> {
    let started = std::time::Instant::now();
    let hosts = hosts_in_cidr(subnet)?;
    let semaphore = std::sync::Arc::new(Semaphore::new(concurrency.max(1)));
    let mut tasks = JoinSet::new();
    for host in hosts.iter().copied() {
        for port in ports.iter().copied() {
            let semaphore = semaphore.clone();
            tasks.spawn(async move {
                let _permit = semaphore.acquire_owned().await.ok()?;
                let address = SocketAddr::from((host, port));
                match tokio::time::timeout(timeout, TcpStream::connect(address)).await {
                    Ok(Ok(_)) => Some((host, port)),
                    _ => None,
                }
            });
        }
    }
    let mut by_host: std::collections::BTreeMap<Ipv4Addr, Vec<u16>> =
        std::collections::BTreeMap::new();
    while let Some(joined) = tasks.join_next().await {
        if let Ok(Some((host, port))) = joined {
            by_host.entry(host).or_default().push(port);
        }
    }

    let mut results = Vec::new();
    for (host, mut open_ports) in by_host {
        open_ports.sort_unstable();
        let mut hints: Vec<String> = open_ports
            .iter()
            .filter_map(|p| hints_for_port(*p).map(str::to_string))
            .collect();
        for port in open_ports
            .iter()
            .copied()
            .filter(|p| matches!(p, 80 | 8080))
        {
            if let Some(hint) = probe_http(host, port).await {
                hints.push(hint);
            }
        }
        hints.sort();
        hints.dedup();
        results.push(ScanResult {
            host: host.to_string(),
            open_ports,
            hints,
        });
    }

    let tuya = if tuya_discovery {
        discover_tuya(Duration::from_secs(4))
            .await
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    Ok(ScanReport {
        subnet: subnet.to_string(),
        scanned_hosts: hosts.len(),
        scanned_ports: ports.to_vec(),
        duration_ms: started.elapsed().as_millis() as u64,
        hosts: results,
        tuya,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cidr_hosts() {
        let hosts = hosts_in_cidr("192.168.1.0/30").unwrap();
        assert_eq!(
            hosts,
            vec![Ipv4Addr::new(192, 168, 1, 1), Ipv4Addr::new(192, 168, 1, 2)]
        );
    }

    #[test]
    fn rejects_huge_ranges() {
        assert!(hosts_in_cidr("10.0.0.0/8").is_err());
        assert!(hosts_in_cidr("192.168.1.0/31").is_err());
        assert!(hosts_in_cidr("nonsense").is_err());
    }

    #[test]
    fn refuses_public_ranges() {
        assert!(hosts_in_cidr("8.8.8.0/24").is_err());
        assert!(hosts_in_cidr("0.0.0.0/24").is_err());
        assert!(hosts_in_cidr("192.168.1.0/24").is_ok());
        assert!(hosts_in_cidr("100.64.0.0/24").is_ok());
        assert!(hosts_in_cidr("127.0.0.0/24").is_ok());
        assert!(is_scannable(Ipv4Addr::new(172, 16, 0, 1)));
        assert!(!is_scannable(Ipv4Addr::new(172, 32, 0, 1)));
    }

    #[test]
    fn port_hints() {
        assert!(hints_for_port(502).unwrap().contains("modbus"));
        assert!(hints_for_port(6668).unwrap().contains("tuya"));
        assert!(hints_for_port(12345).is_none());
    }
}
