//! Deye Cloud OpenAPI connector (read-only).
//!
//! Cloud data is delayed (typically 1–5 minutes), so it is a monitoring and
//! fallback source, never a real-time control source.

use crate::deye::register_map::metric_from_alias;
use crate::{ConnectorError, DeviceConnector, Result};
use async_trait::async_trait;
use chrono::{TimeZone, Utc};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use solar_core::model::{
    Capability, Command, CommandOutcome, CommandResult, Device, DeviceKind, Health, Measurement,
    SourceKind,
};
use std::sync::Mutex;
use std::time::{Duration, Instant};

fn region_base(region: &str) -> &'static str {
    match region.to_ascii_lowercase().as_str() {
        "us" | "am" | "americas" => "https://us1-developer.deyecloud.com/v1.0",
        "india" | "in" => "https://india-developer.deyecloud.com/v1.0",
        _ => "https://eu1-developer.deyecloud.com/v1.0",
    }
}

/// DeyeCloud asks integrators to poll no faster than 1-2 minutes; a 60 s
/// client-side cache also protects the monthly quota and the 60 QPM limit.
const READ_CACHE_TTL: Duration = Duration::from_secs(60);
const DEVICE_CACHE_TTL: Duration = Duration::from_secs(3600);

pub struct DeyeCloudConnector {
    id: String,
    name: String,
    base_url: String,
    app_id: String,
    app_secret: String,
    email: String,
    password: String,
    device_sn: String,
    company_id: String,
    client: reqwest::Client,
    token: Mutex<Option<(String, Instant)>>,
    device_cache: Mutex<DeviceCache>,
    read_cache: Mutex<ReadCache>,
    order_lock: tokio::sync::Mutex<()>,
}

type DeviceCache = Option<(Vec<(String, String, String)>, Instant)>;
type ReadCache = Option<(Instant, Vec<Measurement>)>;

impl DeyeCloudConnector {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        app_id: impl Into<String>,
        app_secret: impl Into<String>,
        email: impl Into<String>,
        password: impl Into<String>,
        company_id: impl Into<String>,
        region: &str,
        device_sn: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            base_url: region_base(region).into(),
            app_id: app_id.into(),
            app_secret: app_secret.into(),
            email: email.into(),
            password: password.into(),
            device_sn: device_sn.into(),
            company_id: company_id.into(),
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(20))
                .build()
                .unwrap_or_default(),
            token: Mutex::new(None),
            device_cache: Mutex::new(None),
            read_cache: Mutex::new(None),
            order_lock: tokio::sync::Mutex::new(()),
        }
    }

    async fn ensure_token(&self) -> Result<String> {
        if let Some((token, at)) = self.token.lock().expect("token lock").clone()
            && at.elapsed() < Duration::from_secs(3600)
        {
            return Ok(token);
        }
        if self.app_id.is_empty() || self.app_secret.is_empty() {
            return Err(ConnectorError::Auth(
                "Deye cloud app_id/app_secret are not configured".into(),
            ));
        }
        let temporary = self.request_token(None).await?;
        let mut token = temporary.clone();

        // Business members need a token that carries companyId. Prefer the
        // configured company_id; otherwise try /account/info once per refresh.
        let company_id = if self.company_id.is_empty() {
            match self
                .post_with_token("/account/info", json!({}), &temporary)
                .await
            {
                Ok(info) => extract_company_id(&info),
                Err(_) => None,
            }
        } else {
            Some(self.company_id.clone())
        };
        if let Some(company_id) = company_id {
            match self.request_token(Some(&company_id)).await {
                Ok(business) => token = business,
                Err(e) => {
                    tracing::warn!(error = %e, "Deye business token failed, using personal token");
                }
            }
        }
        *self.token.lock().expect("token lock") = Some((token.clone(), Instant::now()));
        Ok(token)
    }

    async fn request_token(&self, company_id: Option<&str>) -> Result<String> {
        let password = hex::encode(Sha256::digest(self.password.as_bytes()));
        let url = format!("{}/account/token?appId={}", self.base_url, self.app_id);
        let mut body = json!({
            "appSecret": self.app_secret,
            "email": self.email,
            "password": password,
        });
        if let Some(company_id) = company_id {
            body["companyId"] = json!(company_id);
        }
        let response = self.client.post(&url).json(&body).send().await?;
        let status = response.status();
        let value: Value = response.json().await.unwrap_or_else(|_| json!({}));
        if !status.is_success() {
            return Err(ConnectorError::Network(format!(
                "Deye cloud HTTP {status} on /account/token"
            )));
        }
        let code = value.get("code").and_then(Value::as_str).unwrap_or("");
        if !matches!(code, "1000000" | "0" | "200") {
            return Err(ConnectorError::Auth(format!(
                "Deye cloud token failed: code={code} msg={}",
                value.get("msg").and_then(Value::as_str).unwrap_or("")
            )));
        }
        let raw = value
            .get("accessToken")
            .or_else(|| value.get("result").and_then(|r| r.get("accessToken")))
            .and_then(Value::as_str)
            .ok_or_else(|| ConnectorError::Auth("Deye cloud returned no token".into()))?;
        Ok(raw.split_whitespace().last().unwrap_or(raw).to_string())
    }

    async fn send_post_raw(
        &self,
        path: &str,
        body: Value,
        token: &str,
    ) -> Result<(reqwest::StatusCode, Value)> {
        let url = format!("{}{}", self.base_url, path);
        let response = self
            .client
            .post(&url)
            .bearer_auth(token)
            .json(&body)
            .send()
            .await?;
        let status = response.status();
        let value: Value = response.json().await.unwrap_or_else(|_| json!({}));
        Ok((status, value))
    }

    fn check_response(path: &str, status: reqwest::StatusCode, value: Value) -> Result<Value> {
        if !status.is_success() {
            return Err(ConnectorError::Network(format!(
                "Deye cloud HTTP {status} on {path}"
            )));
        }
        let code = value
            .get("code")
            .and_then(Value::as_str)
            .unwrap_or("1000000");
        if !matches!(code, "1000000" | "0" | "200") {
            return Err(ConnectorError::Protocol(format!(
                "Deye cloud error {code}: {}",
                value.get("msg").and_then(Value::as_str).unwrap_or("")
            )));
        }
        Ok(value
            .get("result")
            .or_else(|| value.get("data"))
            .cloned()
            .unwrap_or(value))
    }

    async fn post_with_token(&self, path: &str, body: Value, token: &str) -> Result<Value> {
        let (status, value) = self.send_post_raw(path, body, token).await?;
        Self::check_response(path, status, value)
    }

    /// Read request: retry 429 / 5xx with backoff, never a tight loop.
    async fn post(&self, path: &str, body: Value) -> Result<Value> {
        let token = self.ensure_token().await?;
        let mut attempt = 0u32;
        loop {
            let (status, value) = self.send_post_raw(path, body.clone(), &token).await?;
            let retryable = status.as_u16() == 429 || status.is_server_error();
            if retryable && attempt < 2 {
                tokio::time::sleep(Duration::from_secs(1 << attempt)).await;
                attempt += 1;
                continue;
            }
            return Self::check_response(path, status, value);
        }
    }

    /// Mutating request (order submission): one attempt only. A retry could
    /// submit the same command twice.
    async fn post_once(&self, path: &str, body: Value) -> Result<Value> {
        let token = self.ensure_token().await?;
        self.post_with_token(path, body, &token).await
    }

    async fn cloud_devices(&self) -> Result<Vec<(String, String, String)>> {
        if !self.device_sn.is_empty() {
            return Ok(vec![(
                self.device_sn.clone(),
                self.name.clone(),
                String::new(),
            )]);
        }
        if let Some((cached, at)) = self.device_cache.lock().expect("device cache").clone()
            && at.elapsed() < DEVICE_CACHE_TTL
        {
            return Ok(cached);
        }
        let result = self
            .post("/station/listWithDevice", json!({"page": 1, "size": 50}))
            .await?;
        let mut out = Vec::new();
        let stations = result
            .get("stationList")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for station in stations {
            let station_name = station
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let devices = station
                .get("deviceListItems")
                .or_else(|| station.get("deviceList"))
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let inverters: Vec<&Value> = devices
                .iter()
                .filter(|device| {
                    device
                        .get("deviceType")
                        .and_then(Value::as_str)
                        .map(|kind| kind.eq_ignore_ascii_case("INVERTER"))
                        .unwrap_or(false)
                })
                .collect();
            let selected: Vec<&Value> = if inverters.is_empty() {
                devices.iter().collect()
            } else {
                inverters
            };
            for device in selected {
                let sn = device
                    .get("deviceSn")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                if sn.is_empty() {
                    continue;
                }
                let device_type = device
                    .get("deviceType")
                    .and_then(Value::as_str)
                    .unwrap_or("DEVICE");
                let name = if station_name.is_empty() {
                    format!("Deye {device_type}")
                } else {
                    format!("{station_name} {device_type}")
                };
                let model = device
                    .get("productId")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                out.push((sn, name, model));
            }
        }
        *self.device_cache.lock().expect("device cache") = Some((out.clone(), Instant::now()));
        Ok(out)
    }

    async fn resolve_device_sn(&self, params: &serde_json::Value) -> Result<String> {
        if let Some(sn) = params
            .get("deviceSn")
            .or_else(|| params.get("device_sn"))
            .and_then(serde_json::Value::as_str)
            .filter(|sn| !sn.is_empty())
        {
            return Ok(sn.to_string());
        }
        if !self.device_sn.is_empty() {
            return Ok(self.device_sn.clone());
        }
        let devices = self.cloud_devices().await?;
        match devices.len() {
            1 => Ok(devices[0].0.clone()),
            0 => Err(ConnectorError::Config(
                "no Deye devices found on this cloud account".into(),
            )),
            n => Err(ConnectorError::Config(format!(
                "{n} Deye devices on this account: set device_sn in the config or pass deviceSn"
            ))),
        }
    }

    async fn latest_devices(&self, sns: &[String]) -> Result<Vec<Measurement>> {
        let mut out = Vec::new();
        for chunk in sns.chunks(10) {
            let body = json!({"deviceList": chunk});
            let result = self.post("/device/latest", body).await?;
            let rows = result
                .get("deviceDataList")
                .or_else(|| result.get("dataList"))
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            for row in rows {
                let sn = row
                    .get("deviceSn")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                if sn.is_empty() {
                    continue;
                }
                let collected = parse_collection_time(row.get("collectionTime"));
                let items = row
                    .get("dataList")
                    .or_else(|| row.get("data"))
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                for item in items {
                    let Some(key) = item.get("key").and_then(Value::as_str) else {
                        continue;
                    };
                    let Some(metric) = metric_from_alias(key) else {
                        continue;
                    };
                    let Some(value) = item.get("value").and_then(|v| {
                        v.as_f64()
                            .or_else(|| v.as_str()?.trim().parse::<f64>().ok())
                    }) else {
                        continue;
                    };
                    let mut measurement = Measurement::new(&sn, metric, value, SourceKind::Cloud)
                        .with_source_metric(key);
                    measurement.ts = collected;
                    out.push(measurement);
                }
            }
        }
        Ok(out)
    }
}

fn parse_collection_time(value: Option<&Value>) -> chrono::DateTime<Utc> {
    let Some(raw) = value.and_then(Value::as_i64) else {
        return Utc::now();
    };
    let ms = if raw > 100_000_000_000 {
        raw
    } else {
        raw * 1000
    };
    Utc.timestamp_millis_opt(ms)
        .single()
        .unwrap_or_else(Utc::now)
}

fn extract_company_id(value: &Value) -> Option<String> {
    for scope in [
        value,
        value.get("result").unwrap_or(&Value::Null),
        value.get("data").unwrap_or(&Value::Null),
    ] {
        let candidate = scope.get("companyId").or_else(|| scope.get("company_id"));
        match candidate {
            Some(Value::String(text)) if !text.is_empty() => return Some(text.clone()),
            Some(Value::Number(number)) => return Some(number.to_string()),
            _ => {}
        }
    }
    None
}

/// Command name -> (order path, default payload field). Only these orders can
/// ever be submitted; everything else is rejected before any network call.
const CLOUD_ORDERS: &[(&str, &str, &str)] = &[
    ("work_mode", "/order/sys/workMode/update", "workMode"),
    (
        "set_inverter_work_mode",
        "/order/sys/workMode/update",
        "workMode",
    ),
    (
        "energy_pattern",
        "/order/sys/energyPattern/update",
        "energyPattern",
    ),
    (
        "set_inverter_energy_pattern",
        "/order/sys/energyPattern/update",
        "energyPattern",
    ),
    ("solar_sell", "/order/sys/solarSell/control", "solarSell"),
    (
        "set_inverter_solar_sell",
        "/order/sys/solarSell/control",
        "solarSell",
    ),
    ("max_power", "/order/sys/power/update", "power"),
    ("set_inverter_max_power", "/order/sys/power/update", "power"),
    ("battery_parameter", "/order/battery/parameter/update", ""),
    (
        "set_battery_charge_current",
        "/order/battery/parameter/update",
        "",
    ),
    (
        "set_battery_discharge_current",
        "/order/battery/parameter/update",
        "",
    ),
    ("tou", "/order/sys/tou/update", ""),
    ("set_inverter_tou", "/order/sys/tou/update", ""),
    ("tou_switch", "/order/sys/tou/switch", "touSwitch"),
    (
        "set_inverter_tou_switch",
        "/order/sys/tou/switch",
        "touSwitch",
    ),
    ("peak_shaving", "/order/gridPeakShaving/control", ""),
    (
        "set_inverter_peak_shaving",
        "/order/gridPeakShaving/control",
        "",
    ),
    ("smart_load", "/order/smartload/update", ""),
    ("set_inverter_smart_load", "/order/smartload/update", ""),
];

fn cloud_order_for(name: &str) -> Option<(&'static str, &'static str)> {
    CLOUD_ORDERS
        .iter()
        .find(|(command, _, _)| *command == name)
        .map(|(_, path, field)| (*path, *field))
}

fn build_order_payload(
    device_sn: &str,
    default_field: &str,
    params: &serde_json::Value,
) -> Result<serde_json::Value> {
    let mut payload = serde_json::Map::new();
    payload.insert(
        "deviceSn".into(),
        serde_json::Value::String(device_sn.to_string()),
    );
    match params {
        serde_json::Value::Null => {}
        serde_json::Value::Object(map) => {
            let mut fields = 0;
            for (key, value) in map {
                if key == "deviceSn" || key == "device_sn" {
                    continue;
                }
                if key == "value" && !default_field.is_empty() {
                    payload.insert(default_field.to_string(), value.clone());
                    fields += 1;
                    continue;
                }
                // Reject nested or non-scalar fields: Deye order fields are scalars.
                if !(value.is_number() || value.is_boolean() || value.is_string()) {
                    return Err(ConnectorError::Config(format!(
                        "field '{key}' must be a scalar (number, bool or string)"
                    )));
                }
                payload.insert(key.clone(), value.clone());
                fields += 1;
            }
            if fields == 0 {
                return Err(ConnectorError::Config(
                    "command params are empty: pass a value or the order fields".into(),
                ));
            }
        }
        other => {
            let value = other.clone();
            if default_field.is_empty() {
                return Err(ConnectorError::Config(
                    "this order needs named fields, e.g. {\"maxChargeCurrent\": 80}".into(),
                ));
            }
            if !(value.is_number() || value.is_boolean() || value.is_string()) {
                return Err(ConnectorError::Config("value must be a scalar".into()));
            }
            payload.insert(default_field.to_string(), value);
        }
    }
    Ok(serde_json::Value::Object(payload))
}

#[async_trait]
impl DeviceConnector for DeyeCloudConnector {
    fn id(&self) -> &str {
        &self.id
    }
    fn name(&self) -> &str {
        &self.name
    }
    fn kind(&self) -> &str {
        "deye_cloud"
    }
    fn source(&self) -> SourceKind {
        SourceKind::Cloud
    }

    async fn devices(&self) -> Result<Vec<Device>> {
        let list = self.cloud_devices().await?;
        Ok(list
            .into_iter()
            .map(|(sn, name, model)| {
                let mut device = Device::new(sn, name, DeviceKind::DeyeInverter);
                device.manufacturer = Some("Deye".into());
                if !model.is_empty() {
                    device.model = Some(model);
                }
                device.capabilities = vec![
                    Capability::read(solar_core::metric::CanonicalMetric::PvPower),
                    Capability::read(solar_core::metric::CanonicalMetric::BatterySoc),
                    Capability::read(solar_core::metric::CanonicalMetric::GridPower),
                    Capability::read(solar_core::metric::CanonicalMetric::LoadPower),
                ];
                device
            })
            .collect())
    }

    async fn read(&self) -> Result<Vec<Measurement>> {
        if let Some((at, cached)) = self.read_cache.lock().expect("read cache").clone()
            && at.elapsed() < READ_CACHE_TTL
        {
            return Ok(cached);
        }
        let list = self.cloud_devices().await?;
        let sns: Vec<String> = list.into_iter().map(|(sn, _, _)| sn).collect();
        let out = match self.latest_devices(&sns).await {
            Ok(measurements) => measurements,
            Err(e) => {
                tracing::warn!(error = %e, "Deye cloud read failed");
                Vec::new()
            }
        };
        if !out.is_empty() {
            *self.read_cache.lock().expect("read cache") = Some((Instant::now(), out.clone()));
        }
        Ok(out)
    }

    async fn command(&self, command: &Command) -> Result<CommandResult> {
        let Some((path, field)) = cloud_order_for(&command.name) else {
            return Err(ConnectorError::Unsupported(format!(
                "command '{}' is not on the Deye cloud order allowlist",
                command.name
            )));
        };
        let sn = self.resolve_device_sn(&command.params).await?;
        let payload = build_order_payload(&sn, field, &command.params)?;

        // Deye runs one command per device at a time; a concurrent order is
        // rejected by the API with 2104004. Keep our own guard as well.
        let Ok(_order_guard) = self.order_lock.try_lock() else {
            return Ok(CommandResult {
                outcome: CommandOutcome::Rejected,
                message: "another Deye cloud order is still in progress; wait for it to finish"
                    .to_string(),
                readback: None,
            });
        };

        // One POST only: an accepted-but-unconfirmed order is never retried.
        let result = match self.post_once(path, payload).await {
            Ok(result) => result,
            Err(ConnectorError::Protocol(message)) if message.contains("2104004") => {
                return Ok(CommandResult {
                    outcome: CommandOutcome::Rejected,
                    message: format!("Deye reports another command still running: {message}"),
                    readback: None,
                });
            }
            Err(ConnectorError::Protocol(message)) if message.contains("2101027") => {
                return Ok(CommandResult {
                    outcome: CommandOutcome::Rejected,
                    message: format!("Deye denied write permission for this device: {message}"),
                    readback: None,
                });
            }
            Err(e) => return Err(e),
        };
        let order_id = result
            .get("orderId")
            .or_else(|| result.get("order_id"))
            .map(|v| match v {
                serde_json::Value::String(text) => text.clone(),
                other => other.to_string(),
            });
        let Some(order_id) = order_id.filter(|id| !id.is_empty() && id != "null") else {
            return Ok(CommandResult {
                outcome: CommandOutcome::Unknown,
                message: format!(
                    "Deye accepted '{}' but returned no orderId; verify the result in the Deye app",
                    command.name
                ),
                readback: None,
            });
        };

        // Order status is asynchronous; poll for up to ~30 s.
        let mut last_status = String::new();
        for attempt in 0..10 {
            if attempt > 0 {
                tokio::time::sleep(Duration::from_secs(3)).await;
            }
            match self
                .post(&format!("/order/{order_id}"), serde_json::json!({}))
                .await
            {
                Ok(status_value) => {
                    let state = status_value
                        .get("orderStatus")
                        .or_else(|| status_value.get("status"))
                        .map(|v| match v {
                            serde_json::Value::String(text) => text.clone(),
                            other => other.to_string(),
                        })
                        .unwrap_or_default();
                    last_status = state.clone();
                    match state.to_ascii_uppercase().as_str() {
                        "SUCCESS" | "SUCCEEDED" | "FINISHED" | "2" => {
                            return Ok(CommandResult {
                                outcome: CommandOutcome::Executed,
                                message: format!(
                                    "Deye order {order_id} for '{}' confirmed (status {state})",
                                    command.name
                                ),
                                readback: None,
                            });
                        }
                        "FAILED" | "FAILURE" | "3" | "4" => {
                            return Ok(CommandResult {
                                outcome: CommandOutcome::Failed,
                                message: format!(
                                    "Deye order {order_id} for '{}' failed (status {state}); nothing was retried",
                                    command.name
                                ),
                                readback: None,
                            });
                        }
                        _ => {}
                    }
                }
                Err(e) => {
                    return Ok(CommandResult {
                        outcome: CommandOutcome::Unknown,
                        message: format!(
                            "Deye order {order_id} was submitted but status could not be read ({e}); verify in the Deye app, not retried"
                        ),
                        readback: None,
                    });
                }
            }
        }
        Ok(CommandResult {
            outcome: CommandOutcome::Unknown,
            message: format!(
                "Deye order {order_id} for '{}' not confirmed within ~30 s (last status '{last_status}'); verify in the Deye app, not retried",
                command.name
            ),
            readback: None,
        })
    }

    async fn health(&self) -> Health {
        match self.ensure_token().await {
            Ok(_) => Health::online("Deye cloud token valid"),
            Err(e) => Health::offline(e.to_string()),
        }
    }
}

#[cfg(test)]
mod order_tests {
    use super::*;

    #[test]
    fn extracts_company_id_shapes() {
        assert_eq!(
            extract_company_id(&serde_json::json!({"companyId": 42})).as_deref(),
            Some("42")
        );
        assert_eq!(
            extract_company_id(&serde_json::json!({"result": {"companyId": "c-9"}})).as_deref(),
            Some("c-9")
        );
        assert_eq!(extract_company_id(&serde_json::json!({"result": {}})), None);
    }

    #[test]
    fn americas_region_alias() {
        assert_eq!(region_base("am"), region_base("us"));
    }

    #[test]
    fn only_allowlisted_orders_exist() {
        assert_eq!(
            cloud_order_for("work_mode"),
            Some(("/order/sys/workMode/update", "workMode"))
        );
        assert_eq!(cloud_order_for("firmware_update"), None);
        assert_eq!(cloud_order_for("custom_control"), None);
        for (_, path, _) in CLOUD_ORDERS {
            assert!(path.starts_with("/order/"));
        }
    }

    #[test]
    fn payload_accepts_value_or_named_fields() {
        let payload =
            build_order_payload("SN1", "workMode", &serde_json::json!({"value": 1})).unwrap();
        assert_eq!(payload["deviceSn"], "SN1");
        assert_eq!(payload["workMode"], 1);

        let payload = build_order_payload(
            "SN1",
            "",
            &serde_json::json!({"maxChargeCurrent": 80, "device_sn": "ignored"}),
        )
        .unwrap();
        assert_eq!(payload["maxChargeCurrent"], 80);
        assert_eq!(payload["deviceSn"], "SN1");
        assert!(payload.get("device_sn").is_none());
    }

    #[test]
    fn payload_rejects_empty_and_nested_fields() {
        assert!(build_order_payload("SN1", "workMode", &serde_json::json!({})).is_err());
        assert!(build_order_payload("SN1", "", &serde_json::json!({"a": {"b": 1}})).is_err());
    }
}
