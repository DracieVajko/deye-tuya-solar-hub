//! Tuya Cloud (open platform) connector.
//!
//! Two authentication modes:
//! - Open-platform app (`access_id` + `access_secret`): every request is signed
//!   like the official SDK, `sign = HMAC-SHA256(secret, client_id
//!   [+ access_token] + t + method + "\n" + sha256(body) + "\n" + "\n" +
//!   "/path?query")`.
//! - End-user API key (`sk-...`, the key shown by the Tuya app / plugin):
//!   `Authorization: Bearer <key>`, region derived from the key prefix.
//!
//! The end-user API uses different device endpoints (`/v1.0/end-user/...`)
//! than the open-platform API (`/v1.0/devices/...`); both are handled below.

use crate::tuya::metric_from_dp;
use crate::{ConnectorError, DeviceConnector, Result};
use async_trait::async_trait;
use hmac::{Hmac, Mac};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use solar_core::metric::CanonicalMetric;
use solar_core::model::{
    Capability, Command, CommandOutcome, CommandResult, Device, DeviceControl, DeviceKind, Health,
    Measurement, SourceKind,
};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

type HmacSha256 = Hmac<Sha256>;

fn region_base(region: &str) -> &'static str {
    match region.to_ascii_lowercase().as_str() {
        "us" | "us-west" => "https://openapi.tuyaus.com",
        "cn" | "china" => "https://openapi.tuyacn.com",
        "in" | "india" => "https://openapi.tuyain.com",
        _ => "https://openapi.tuyaeu.com",
    }
}

/// End-user keys look like `sk-<region><account>`; the two characters after the
/// prefix select the data centre.
fn region_base_from_key(key: &str) -> Option<&'static str> {
    let body = key.trim().strip_prefix("sk-")?;
    let region = body.get(..2)?.to_ascii_uppercase();
    Some(match region.as_str() {
        "AY" => "https://openapi.tuyacn.com",
        "AZ" => "https://openapi.tuyaus.com",
        "EU" => "https://openapi.tuyaeu.com",
        "IN" => "https://openapi.tuyain.com",
        "UE" => "https://openapi-ueaz.tuyaus.com",
        "WE" => "https://openapi-weaz.tuyaeu.com",
        "SG" => "https://openapi-sg.iotbing.com",
        _ => return None,
    })
}

/// One data-point ("DP") description from a Tuya device model / specification.
#[derive(Debug, Clone, Default)]
struct DpSpec {
    /// Normalized type: Boolean, Float, Enum, String, Json, Raw, ...
    kind: String,
    writable: bool,
    /// Number of decimal places: raw = real * 10^scale.
    scale: i32,
    min: Option<f64>,
    max: Option<f64>,
    range: Vec<String>,
}

fn normalize_type(raw: &str) -> String {
    match raw.to_ascii_lowercase().as_str() {
        "bool" | "boolean" => "Boolean".into(),
        "value" | "integer" | "float" | "number" => "Float".into(),
        "enum" => "Enum".into(),
        "string" | "text" => "String".into(),
        "json" | "obj" | "object" => "Json".into(),
        other => other.to_string(),
    }
}

fn apply_numeric_constraints(spec: &mut DpSpec, value: &Value) {
    if let Some(scale) = value.get("scale").and_then(Value::as_i64) {
        spec.scale = scale as i32;
    }
    if let Some(min) = value.get("min").and_then(Value::as_f64) {
        spec.min = Some(min);
    }
    if let Some(max) = value.get("max").and_then(Value::as_f64) {
        spec.max = Some(max);
    }
    if let Some(range) = value.get("range").and_then(Value::as_array) {
        spec.range = range
            .iter()
            .map(|item| {
                item.as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| item.to_string().trim_matches('"').to_string())
            })
            .collect();
    }
}

fn dp_from_type_spec(type_spec: &Value, writable: bool) -> DpSpec {
    let kind = type_spec
        .get("type")
        .and_then(Value::as_str)
        .map(normalize_type)
        .unwrap_or_default();
    let mut spec = DpSpec {
        kind,
        writable,
        ..Default::default()
    };
    apply_numeric_constraints(&mut spec, type_spec);
    spec
}

fn dp_from_open_platform_item(item: &Value, writable: bool) -> DpSpec {
    let kind = item
        .get("type")
        .and_then(Value::as_str)
        .map(normalize_type)
        .unwrap_or_default();
    let mut spec = DpSpec {
        kind,
        writable,
        ..Default::default()
    };
    if let Some(values) = item.get("values") {
        let parsed: Value = match values {
            Value::String(text) => serde_json::from_str(text).unwrap_or(Value::Null),
            other => other.clone(),
        };
        apply_numeric_constraints(&mut spec, &parsed);
    }
    spec
}

fn scaled_raw(spec: &DpSpec, real: f64) -> i64 {
    (real * 10f64.powi(spec.scale)).round() as i64
}

fn scaled_real(spec: &DpSpec, raw: f64) -> f64 {
    if spec.scale == 0 {
        raw
    } else {
        raw / 10f64.powi(spec.scale)
    }
}

pub struct TuyaCloudConnector {
    id: String,
    name: String,
    access_id: String,
    access_secret: String,
    uid: String,
    api_key: String,
    base_url: String,
    client: reqwest::Client,
    token: Mutex<Option<(String, Instant)>>,
    specs: Mutex<HashMap<String, HashMap<String, DpSpec>>>,
    spec_failures: Mutex<HashMap<String, (Instant, String)>>,
    rate_limited_until: Mutex<Option<Instant>>,
    rate_limit_strikes: Mutex<u32>,
    last_error: Mutex<Option<String>>,
    rooms_cache: Mutex<Option<(HashMap<String, String>, Instant)>>,
    device_cache: Mutex<Option<(Vec<Value>, Instant)>>,
    read_cache: Mutex<Option<(Instant, Vec<Measurement>)>>,
    call_gate: tokio::sync::Mutex<Option<Instant>>,
}

/// Tuya rejects bursts with `1199 your requests are too frequent`; space
/// requests at least this far apart and retry rate-limited calls.
const TUYA_MIN_CALL_GAP: Duration = Duration::from_millis(1200);

/// Tuya cloud is polled slowly on purpose: the device list is cached for
/// 5 minutes and status reads for 60 seconds so a 15 s hub poll does not turn
/// into dozens of API calls per minute.
const TUYA_DEVICE_CACHE_TTL: Duration = Duration::from_secs(300);
const TUYA_READ_CACHE_TTL: Duration = Duration::from_secs(60);

impl TuyaCloudConnector {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        access_id: impl Into<String>,
        access_secret: impl Into<String>,
        uid: impl Into<String>,
        region: &str,
        base_url: &str,
        api_key: &str,
    ) -> Self {
        let api_key = api_key.trim().to_string();
        let base = if !base_url.is_empty() {
            base_url.trim_end_matches('/').to_string()
        } else if let Some(from_key) = region_base_from_key(&api_key) {
            from_key.to_string()
        } else {
            region_base(region).to_string()
        };
        Self {
            id: id.into(),
            name: name.into(),
            access_id: access_id.into(),
            access_secret: access_secret.into(),
            uid: uid.into(),
            api_key,
            base_url: base,
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(20))
                .build()
                .unwrap_or_default(),
            token: Mutex::new(None),
            specs: Mutex::new(HashMap::new()),
            spec_failures: Mutex::new(HashMap::new()),
            rate_limited_until: Mutex::new(None),
            rate_limit_strikes: Mutex::new(0),
            last_error: Mutex::new(None),
            rooms_cache: Mutex::new(None),
            device_cache: Mutex::new(None),
            read_cache: Mutex::new(None),
            call_gate: tokio::sync::Mutex::new(None),
        }
    }

    fn sign(&self, token: Option<&str>, t: i64, method: &str, path: &str, body: &str) -> String {
        let mut payload = String::new();
        payload.push_str(&self.access_id);
        if let Some(token) = token {
            payload.push_str(token);
        }
        payload.push_str(&t.to_string());
        payload.push_str(method);
        payload.push('\n');
        payload.push_str(&hex::encode(Sha256::digest(body.as_bytes())));
        payload.push('\n');
        payload.push('\n');
        payload.push('/');
        payload.push_str(path);
        let mut mac = HmacSha256::new_from_slice(self.access_secret.as_bytes())
            .expect("HMAC accepts any key length");
        mac.update(payload.as_bytes());
        hex::encode_upper(mac.finalize().into_bytes())
    }

    fn bearer_mode(&self) -> bool {
        self.api_key.starts_with("sk-")
    }

    async fn request(&self, method: &str, path: &str, body: Option<Value>) -> Result<Value> {
        if let Some(until) = *self.rate_limited_until.lock().expect("rate limit lock") {
            let now = Instant::now();
            if now < until {
                let seconds = (until - now).as_secs().max(1);
                return Err(ConnectorError::Protocol(format!(
                    "Tuya error 1199: rate limit cooldown active, try again in {seconds}s"
                )));
            }
        }
        let result = if self.bearer_mode() {
            self.bearer_request(method, path, body).await
        } else {
            let token = if path.starts_with("v1.0/token") {
                None
            } else {
                Some(self.ensure_token().await?)
            };
            self.raw_request(method, path, body, token.as_deref()).await
        };
        let rate_limited = match &result {
            Err(ConnectorError::Protocol(message)) => {
                message.contains("1199")
                    || message.to_ascii_lowercase().contains("too frequent")
            }
            Err(ConnectorError::Network(message)) => message.contains("HTTP 429"),
            _ => false,
        };
        if rate_limited {
            // Back off globally with exponential cooldown instead of hammering
            // Tuya; repeated 1199s mean the quota window needs a longer pause.
            let mut strikes = self.rate_limit_strikes.lock().expect("rate limit strike lock");
            *strikes = strikes.saturating_add(1);
            let seconds = match *strikes {
                1 => 30,
                2 => 60,
                3 => 120,
                _ => 300,
            };
            drop(strikes);
            *self.rate_limited_until.lock().expect("rate limit lock") =
                Some(Instant::now() + Duration::from_secs(seconds));
        } else if result.is_ok() {
            *self.rate_limit_strikes.lock().expect("rate limit strike lock") = 0;
            *self.rate_limited_until.lock().expect("rate limit lock") = None;
            *self.last_error.lock().expect("last error lock") = None;
        } else if let Err(e) = &result {
            *self.last_error.lock().expect("last error lock") = Some(e.to_string());
        }
        result
    }

    async fn bearer_request(
        &self,
        method: &str,
        path: &str,
        body: Option<Value>,
    ) -> Result<Value> {
        // Reserve the next call slot under the lock, then sleep outside it so
        // concurrent readers cannot block each other while pacing Tuya calls.
        let wait = {
            let mut last = self.call_gate.lock().await;
            let now = Instant::now();
            let wait = last
                .map(|previous| (previous + TUYA_MIN_CALL_GAP).checked_duration_since(now).unwrap_or_default())
                .unwrap_or_default();
            *last = Some(now + wait);
            wait
        };
        if !wait.is_zero() {
            tokio::time::sleep(wait).await;
        }
        let method = reqwest::Method::from_bytes(method.as_bytes())
            .map_err(|e| ConnectorError::Config(format!("invalid HTTP method: {e}")))?;
        let url = format!("{}/{}", self.base_url, path);
        let mut request = self
            .client
            .request(method, &url)
            .bearer_auth(&self.api_key)
            .header("mode", "cors");
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await?;
        self.parse_response(response, path).await
    }

    async fn parse_response(
        &self,
        response: reqwest::Response,
        path: &str,
    ) -> Result<Value> {
        let status = response.status();
        let value: Value = response.json().await.unwrap_or_else(|_| json!({}));
        if !status.is_success() {
            return Err(ConnectorError::Network(format!(
                "Tuya cloud HTTP {status} on {path}: {}",
                value.get("msg").and_then(Value::as_str).unwrap_or("")
            )));
        }
        if value.get("success").and_then(Value::as_bool) != Some(true) {
            let code = value.get("code").and_then(Value::as_i64).unwrap_or(0);
            let msg = value.get("msg").and_then(Value::as_str).unwrap_or("");
            return Err(match code {
                1010 | 1004 | 1108 | 1013 => ConnectorError::Auth(format!(
                    "Tuya auth error {code}: {msg} (check the end-user API key; if it expired, issue a new sk- key or use access_id/access_secret)"
                )),
                _ => ConnectorError::Protocol(format!("Tuya error {code}: {msg}")),
            });
        }
        Ok(value.get("result").cloned().unwrap_or(Value::Null))
    }

    async fn raw_request(
        &self,
        method: &str,
        path: &str,
        body: Option<Value>,
        token: Option<&str>,
    ) -> Result<Value> {
        let t = chrono::Utc::now().timestamp_millis();
        let body_text = body.as_ref().map(|v| v.to_string()).unwrap_or_default();
        let sign = self.sign(token, t, method, path, &body_text);
        let url = format!("{}/{}", self.base_url, path);
        let mut request = match method {
            "POST" => self.client.post(&url),
            "PUT" => self.client.put(&url),
            "DELETE" => self.client.delete(&url),
            _ => self.client.get(&url),
        }
        .header("client_id", &self.access_id)
        .header("sign", sign)
        .header("t", t.to_string())
        .header("sign_method", "HMAC-SHA256")
        .header("mode", "cors");
        if let Some(token) = token {
            request = request.header("access_token", token);
        }
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await?;
        self.parse_response(response, path).await
    }

    async fn ensure_token(&self) -> Result<String> {
        if self.bearer_mode() {
            // The end-user API authenticates every request with the key.
            return Ok(String::new());
        }
        if let Some((token, at)) = self.token.lock().expect("token lock").clone()
            && at.elapsed() < Duration::from_secs(3600)
        {
            return Ok(token);
        }
        if self.access_id.is_empty() || self.access_secret.is_empty() {
            return Err(ConnectorError::Auth(
                "Tuya access_id/access_secret are not configured".into(),
            ));
        }
        let result = self
            .raw_request("GET", "v1.0/token?grant_type=1", None, None)
            .await?;
        let token = result
            .get("access_token")
            .and_then(Value::as_str)
            .ok_or_else(|| ConnectorError::Auth("Tuya returned no access_token".into()))?
            .to_string();
        *self.token.lock().expect("token lock") = Some((token.clone(), Instant::now()));
        Ok(token)
    }

    async fn homes(&self) -> Result<Vec<Value>> {
        let result = self.request("GET", "v1.0/end-user/homes/all", None).await?;
        Ok(match result {
            Value::Array(items) => items,
            Value::Object(map) => map
                .get("homes")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default(),
            _ => Vec::new(),
        })
    }

    async fn devices_raw(&self) -> Result<Vec<Value>> {
        if let Some((cached, at)) = self.device_cache.lock().expect("device cache").clone()
            && at.elapsed() < TUYA_DEVICE_CACHE_TTL
        {
            return Ok(cached);
        }
        let mut out = Vec::new();
        if !self.uid.is_empty() && !self.bearer_mode() {
            let result = self
                .request("GET", &format!("v1.0/users/{}/devices", self.uid), None)
                .await?;
            if let Some(items) = result.as_array() {
                out.extend(items.iter().cloned());
            }
        }
        if out.is_empty() {
            for home in self.homes().await? {
                let home_id = home.get("home_id").and_then(Value::as_str).unwrap_or("");
                if home_id.is_empty() {
                    continue;
                }
                let result = self
                    .request(
                        "GET",
                        &format!("v1.0/end-user/homes/{home_id}/devices"),
                        None,
                    )
                    .await?;
                match result {
                    Value::Array(items) => out.extend(items),
                    Value::Object(map) => {
                        if let Some(items) = map.get("devices").and_then(Value::as_array) {
                            out.extend(items.iter().cloned());
                        }
                    }
                    _ => {}
                }
            }
        }
        if !out.is_empty() {
            *self.device_cache.lock().expect("device cache") =
                Some((out.clone(), Instant::now()));
        }
        Ok(out)
    }

    async fn status_raw(&self, device_id: &str) -> Result<Vec<Value>> {
        if self.bearer_mode() {
            let detail = self
                .request(
                    "GET",
                    &format!("v1.0/end-user/devices/{device_id}/detail"),
                    None,
                )
                .await?;
            return Ok(extract_status(&detail));
        }
        let result = self
            .request("GET", &format!("v1.0/devices/{device_id}/status"), None)
            .await?;
        Ok(result.as_array().cloned().unwrap_or_default())
    }

    async fn spec(&self, device_id: &str) -> Result<HashMap<String, DpSpec>> {
        if let Some(cached) = self.specs.lock().expect("spec lock").get(device_id) {
            return Ok(cached.clone());
        }
        if let Some((at, message)) = self.spec_failures.lock().expect("spec failure lock").get(device_id)
            && at.elapsed() < Duration::from_secs(120)
        {
            return Err(ConnectorError::Protocol(message.clone()));
        }
        let result = self.fetch_spec(device_id).await;
        match result {
            Ok(map) => {
                self.spec_failures
                    .lock()
                    .expect("spec failure lock")
                    .remove(device_id);
                self.specs
                    .lock()
                    .expect("spec lock")
                    .insert(device_id.to_string(), map.clone());
                Ok(map)
            }
            Err(e) => {
                self.spec_failures
                    .lock()
                    .expect("spec failure lock")
                    .insert(device_id.to_string(), (Instant::now(), e.to_string()));
                Err(e)
            }
        }
    }

    async fn fetch_spec(&self, device_id: &str) -> Result<HashMap<String, DpSpec>> {
        let mut map = HashMap::new();
        if self.bearer_mode() {
            let result = self
                .request(
                    "GET",
                    &format!("v1.0/end-user/devices/{device_id}/model"),
                    None,
                )
                .await?;
            let raw = result.get("model").cloned().unwrap_or(result);
            let model: Value = match raw {
                Value::String(text) => serde_json::from_str(&text).unwrap_or(Value::Null),
                other => other,
            };
            for service in model
                .get("services")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                for property in service
                    .get("properties")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    let Some(code) = property.get("code").and_then(Value::as_str) else {
                        continue;
                    };
                    let writable = property
                        .get("accessMode")
                        .and_then(Value::as_str)
                        .map(|mode| mode.contains('w'))
                        .unwrap_or(false);
                    let spec = dp_from_type_spec(
                        property.get("typeSpec").unwrap_or(&Value::Null),
                        writable,
                    );
                    map.insert(code.to_string(), spec);
                }
            }
        } else {
            let result = self
                .request(
                    "GET",
                    &format!("v1.0/devices/{device_id}/specifications"),
                    None,
                )
                .await?;
            for (key, writable) in [("functions", true), ("status", false)] {
                for item in result
                    .get(key)
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    let Some(code) = item.get("code").and_then(Value::as_str) else {
                        continue;
                    };
                    map.insert(code.to_string(), dp_from_open_platform_item(item, writable));
                }
            }
        }
        Ok(map)
    }

    /// Best-effort Tuya room list (home rooms) mapped by room_id -> name.
    /// Cached for 5 minutes; failures are ignored so rooms never block reads.
    async fn room_map(&self, raw: &[Value]) -> HashMap<String, String> {
        if let Some((cached, at)) = self.rooms_cache.lock().expect("rooms cache").clone()
            && at.elapsed() < TUYA_DEVICE_CACHE_TTL
        {
            return cached;
        }
        let needs_lookup = raw.iter().any(|item| {
            item.get("room_id").is_some() && item.get("room_name").and_then(Value::as_str).is_none()
        });
        if !needs_lookup {
            return HashMap::new();
        }
        let mut map = HashMap::new();
        match self.homes().await {
            Ok(homes) => {
                for home in homes {
                    let home_id = home.get("home_id").and_then(Value::as_str).unwrap_or("");
                    if home_id.is_empty() {
                        continue;
                    }
                    match self
                        .request("GET", &format!("v1.0/end-user/homes/{home_id}/rooms"), None)
                        .await
                    {
                        Ok(result) => {
                            let items = result
                                .as_array()
                                .cloned()
                                .or_else(|| result.get("rooms").and_then(Value::as_array).cloned())
                                .unwrap_or_default();
                            for room in items {
                                let id = room
                                    .get("room_id")
                                    .or_else(|| room.get("id"))
                                    .and_then(|v| match v {
                                        Value::String(text) => Some(text.clone()),
                                        Value::Number(n) => Some(n.to_string()),
                                        _ => None,
                                    });
                                let name = room
                                    .get("name")
                                    .or_else(|| room.get("room_name"))
                                    .and_then(Value::as_str);
                                if let (Some(id), Some(name)) = (id, name) {
                                    map.insert(id, name.to_string());
                                }
                            }
                        }
                        Err(e) => tracing::debug!(error = %e, "Tuya room list unavailable"),
                    }
                }
            }
            Err(e) => tracing::debug!(error = %e, "Tuya homes unavailable for rooms"),
        }
        if !map.is_empty() {
            *self.rooms_cache.lock().expect("rooms cache") =
                Some((map.clone(), Instant::now()));
        }
        map
    }
}

/// Pull a `[{code, value}]` style status list out of the many shapes the
/// end-user API has used over time.
fn extract_status(value: &Value) -> Vec<Value> {
    for key in ["status", "properties"] {
        match value.get(key) {
            Some(Value::Array(items)) => return items.clone(),
            // End-user `detail` returns properties as a code -> value object.
            Some(Value::Object(map)) => {
                return map
                    .iter()
                    .map(|(code, value)| json!({"code": code, "value": value}))
                    .collect();
            }
            _ => {}
        }
    }
    if let Some(map) = value.get("dps").and_then(Value::as_object) {
        return map
            .iter()
            .map(|(code, value)| json!({"code": code, "value": value}))
            .collect();
    }
    // detail may itself be a flat map of code -> scalar
    if let Some(map) = value.as_object() {
        let flat: Vec<Value> = map
            .iter()
            .filter(|(_, v)| v.is_number() || v.is_boolean() || v.is_string())
            .map(|(code, value)| json!({"code": code, "value": value}))
            .collect();
        if !flat.is_empty() {
            return flat;
        }
    }
    Vec::new()


}

fn build_controls(specs: &HashMap<String, DpSpec>) -> Vec<DeviceControl> {
    let mut codes: Vec<&String> = specs.keys().collect();
    codes.sort();
    codes
        .into_iter()
        .map(|code| {
            let dp = &specs[code];
            let metric = metric_from_dp(code);
            let mapped = (metric != CanonicalMetric::Other).then_some(metric);
            let unit = mapped
                .map(|m| m.unit().as_str().to_string())
                .filter(|u| !u.is_empty());
            DeviceControl {
                code: code.clone(),
                kind: dp.kind.clone(),
                writable: dp.writable,
                min: dp.min,
                max: dp.max,
                choices: dp.range.clone(),
                metric: mapped.map(|m| m.as_str().to_string()),
                unit,
            }
        })
        .collect()
}

#[async_trait]
impl DeviceConnector for TuyaCloudConnector {
    fn id(&self) -> &str {
        &self.id
    }
    fn name(&self) -> &str {
        &self.name
    }
    fn kind(&self) -> &str {
        "tuya_cloud"
    }
    fn source(&self) -> SourceKind {
        SourceKind::Cloud
    }

    async fn devices(&self) -> Result<Vec<Device>> {
        let raw = self.devices_raw().await?;
        let rooms = self.room_map(&raw).await;
        let mut devices = Vec::new();
        for item in raw {
            let Some(id) = item
                .get("id")
                .or_else(|| item.get("device_id"))
                .and_then(Value::as_str)
                .map(str::to_string)
            else {
                continue;
            };
            let name = item
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or(&id)
                .to_string();
            let mut device = Device::new(id.clone(), name, DeviceKind::TuyaDevice);
            device.manufacturer = Some("Tuya".into());
            device.room = item
                .get("room_name")
                .and_then(Value::as_str)
                .map(str::to_string)
                .or_else(|| {
                    item.get("room_id").and_then(|v| match v {
                        Value::String(text) => rooms.get(text).cloned(),
                        Value::Number(n) => rooms.get(&n.to_string()).cloned(),
                        _ => None,
                    })
                });
            device.model = item
                .get("product_name")
                .and_then(Value::as_str)
                .map(str::to_string);
            device.online = item.get("online").and_then(Value::as_bool).unwrap_or(false);

            // Capabilities come from the device's own Tuya model (DP codes,
            // ranges, enums) where a canonical metric exists.
            let specs = match self.spec(&id).await {
                Ok(specs) => specs,
                Err(e) => {
                    tracing::warn!(device = %id, error = %e, "Tuya model read failed");
                    HashMap::new()
                }
            };
            let mut capabilities: Vec<Capability> = Vec::new();
            for (code, dp) in &specs {
                let metric = metric_from_dp(code);
                if metric == CanonicalMetric::Other
                    || capabilities.iter().any(|c| c.metric == metric)
                {
                    continue;
                }
                let mut capability = Capability::read(metric);
                capability.writable = dp.writable;
                capability.min = dp.min;
                capability.max = dp.max;
                if !dp.range.is_empty() {
                    capability.enum_values = Some(dp.range.clone());
                }
                capabilities.push(capability);
            }
            if capabilities.is_empty() {
                capabilities = vec![
                    Capability::read(CanonicalMetric::Switch),
                    Capability::read(CanonicalMetric::Power),
                ];
            }
            device.capabilities = capabilities;
            device.controls = build_controls(&specs);
            devices.push(device);
        }
        Ok(devices)
    }

    async fn read(&self) -> Result<Vec<Measurement>> {
        if let Some((at, cached)) = self.read_cache.lock().expect("read cache").clone()
            && at.elapsed() < TUYA_READ_CACHE_TTL
        {
            return Ok(cached);
        }
        let devices = self.devices().await?;
        let mut out = Vec::new();
        for device in devices {
            let specs = self.spec(&device.id).await.unwrap_or_default();
            match self.status_raw(&device.id).await {
                Ok(items) => {
                    for item in items {
                        let code = item.get("code").and_then(Value::as_str).unwrap_or("");
                        let metric = metric_from_dp(code);
                        if metric == CanonicalMetric::Other {
                            // Device-specific code with no canonical metric yet.
                            continue;
                        }
                        let Some(raw) = item
                            .get("value")
                            .and_then(|v| v.as_f64().or_else(|| v.as_bool().map(|b| b as i64 as f64)))
                        else {
                            continue;
                        };
                        let value = match specs.get(code) {
                            Some(spec) => scaled_real(spec, raw),
                            None => raw,
                        };
                        out.push(
                            Measurement::new(&device.id, metric, value, SourceKind::Cloud)
                                .with_source_metric(code),
                        );
                    }
                }
                Err(e) => {
                    tracing::warn!(device = %device.id, error = %e, "Tuya status read failed");
                }
            }
        }
        if !out.is_empty() {
            *self.read_cache.lock().expect("read cache") =
                Some((Instant::now(), out.clone()));
        }
        Ok(out)
    }

    async fn command(&self, command: &Command) -> Result<CommandResult> {
        let device_id = command
            .params
            .get("device_id")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                ConnectorError::Config("Tuya command needs params.device_id".into())
            })?;
        let mut code = command
            .params
            .get("code")
            .and_then(Value::as_str)
            .or_else(|| {
                let name = command.name.as_str();
                (!name.is_empty() && !matches!(name, "set_dp" | "set_device_property"))
                    .then_some(name)
            })
            .unwrap_or("switch_1")
            .to_string();
        let value = command
            .params
            .get("value")
            .cloned()
            .ok_or_else(|| ConnectorError::Config("Tuya command needs params.value".into()))?;

        let spec = self.spec(device_id).await?;
        if !spec.contains_key(&code)
            && code == "switch"
            && let Some(found) = spec
                .iter()
                .filter(|(name, dp)| name.starts_with("switch") && dp.writable)
                .map(|(name, _)| name.clone())
                .min()
        {
            code = found;
        }
        let Some(dp) = spec.get(&code) else {
            let writable: Vec<&str> = spec
                .iter()
                .filter(|(_, dp)| dp.writable)
                .map(|(name, _)| name.as_str())
                .collect();
            return Err(ConnectorError::Config(format!(
                "DP code '{code}' does not exist on {device_id}; writable DPs: {}",
                if writable.is_empty() { "(none)".into() } else { writable.join(", ") }
            )));
        };
        if !dp.writable {
            return Err(ConnectorError::Config(format!(
                "DP code '{code}' on {device_id} is read-only"
            )));
        }
        let raw_value: Value = match dp.kind.as_str() {
            "Boolean" => {
                if !value.is_boolean() {
                    return Err(ConnectorError::Config(format!(
                        "DP '{code}' expects true/false, got {value}"
                    )));
                }
                value.clone()
            }
            "Float" => {
                let Some(number) = value.as_f64() else {
                    return Err(ConnectorError::Config(format!(
                        "DP '{code}' expects a number, got {value}"
                    )));
                };
                if let Some(min) = dp.min
                    && number < min
                {
                    return Err(ConnectorError::Config(format!(
                        "DP '{code}' value {number} is below minimum {min}"
                    )));
                }
                if let Some(max) = dp.max
                    && number > max
                {
                    return Err(ConnectorError::Config(format!(
                        "DP '{code}' value {number} is above maximum {max}"
                    )));
                }
                json!(scaled_raw(dp, number))
            }
            "Enum" => {
                let Some(text) = value.as_str() else {
                    return Err(ConnectorError::Config(format!(
                        "DP '{code}' expects one of {:?}, got {value}",
                        dp.range
                    )));
                };
                if !dp.range.is_empty() && !dp.range.iter().any(|allowed| allowed == text) {
                    return Err(ConnectorError::Config(format!(
                        "DP '{code}' value '{text}' is not one of {:?}",
                        dp.range
                    )));
                }
                value.clone()
            }
            "String" => {
                if !value.is_string() {
                    return Err(ConnectorError::Config(format!(
                        "DP '{code}' expects a string, got {value}"
                    )));
                }
                value.clone()
            }
            "Json" => {
                if !(value.is_object() || value.is_string()) {
                    return Err(ConnectorError::Config(format!(
                        "DP '{code}' expects an object or JSON string, got {value}"
                    )));
                }
                value.clone()
            }
            other => {
                return Err(ConnectorError::Config(format!(
                    "DP '{code}' type '{other}' cannot be written through the cloud API"
                )));
            }
        };

        if self.bearer_mode() {
            let properties = json!({ code.clone(): raw_value }).to_string();
            self.request(
                "POST",
                &format!("v1.0/end-user/devices/{device_id}/shadow/properties/issue"),
                Some(json!({"properties": properties})),
            )
            .await?;
        } else {
            let body = json!({"commands": [{"code": code.clone(), "value": raw_value}]});
            self.request(
                "POST",
                &format!("v1.0/devices/{device_id}/commands"),
                Some(body),
            )
            .await?;
        }

        *self.read_cache.lock().expect("read cache") = None;
        let readback = self
            .status_raw(device_id)
            .await
            .ok()
            .and_then(|items| {
                items
                    .iter()
                    .find(|item| item.get("code").and_then(Value::as_str) == Some(code.as_str()))
                    .and_then(|item| item.get("value"))
                    .and_then(|v| v.as_f64().or_else(|| v.as_bool().map(|b| b as i64 as f64)))
                    .map(|v| {
                        vec![
                            Measurement::new(
                                device_id,
                                metric_from_dp(&code),
                                scaled_real(dp, v),
                                SourceKind::Cloud,
                            )
                            .with_source_metric(&code),
                        ]
                    })
            });
        Ok(CommandResult {
            outcome: CommandOutcome::Executed,
            message: format!("Tuya cloud accepted {code}={value} on {device_id}"),
            readback,
        })
    }

    async fn health(&self) -> Health {
        if self.bearer_mode() {
            // Avoid spending an API call on every health check; report the
            // outcome of recent requests and the active cooldown instead.
            if let Some(until) = *self.rate_limited_until.lock().expect("rate limit lock")
                && Instant::now() < until
            {
                let seconds = (until - Instant::now()).as_secs().max(1);
                return Health::offline(format!(
                    "Tuya rate limit cooldown active ({seconds}s remaining)"
                ));
            }
            if let Some(error) = self.last_error.lock().expect("last error lock").clone() {
                return Health::offline(error);
            }
            return Health::online("Tuya end-user API key configured");
        }
        match self.ensure_token().await {
            Ok(_) => Health::online("Tuya cloud token valid"),
            Err(e) => Health::offline(e.to_string()),
        }
    }

    async fn settings(&self, device_id: &str) -> Result<serde_json::Value> {
        let specs = self.spec(device_id).await?;
        let items = self.status_raw(device_id).await.unwrap_or_default();
        let mut current: HashMap<String, serde_json::Value> = HashMap::new();
        for item in items {
            if let (Some(code), Some(value)) = (
                item.get("code").and_then(serde_json::Value::as_str),
                item.get("value"),
            ) {
                current.insert(code.to_string(), value.clone());
            }
        }
        let mut dps: Vec<serde_json::Value> = Vec::new();
        let mut codes: Vec<&String> = specs.keys().collect();
        codes.sort();
        for code in codes {
            let dp = &specs[code];
            let raw = current.get(code).cloned().unwrap_or(serde_json::Value::Null);
            let value = match &raw {
                serde_json::Value::Number(number) => {
                    json!(scaled_real(dp, number.as_f64().unwrap_or(0.0)))
                }
                other => other.clone(),
            };
            dps.push(json!({
                "code": code,
                "kind": dp.kind,
                "writable": dp.writable,
                "scale": dp.scale,
                "min": dp.min,
                "max": dp.max,
                "choices": dp.range,
                "value": value,
                "raw": raw,
            }));
        }
        Ok(json!({
            "device_id": device_id,
            "kind": "tuya_device",
            "dps": dps,
            "note": "Set values with POST /api/v1/devices/{id}/command using params {device_id, code, value}.",
        }))
    }

    async fn query(
        &self,
        device_id: &str,
        action: &str,
        params: serde_json::Value,
    ) -> Result<serde_json::Value> {
        if !self.bearer_mode() {
            return Err(ConnectorError::Unsupported(
                "hourly statistics are implemented for the end-user sk- key".into(),
            ));
        }
        match action {
            "statistics_config" => {
                self.request("GET", "v1.0/end-user/statistics/hour/config", None)
                    .await
            }
            "statistics" => {
                let code = params
                    .get("code")
                    .and_then(Value::as_str)
                    .unwrap_or("add_ele");
                if code.is_empty()
                    || !code
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    return Err(ConnectorError::Config(format!(
                        "invalid DP code '{code}'"
                    )));
                }
                let statistic_type = params
                    .get("statistic_type")
                    .and_then(Value::as_str)
                    .unwrap_or("SUM");
                if !matches!(statistic_type, "SUM" | "AVG" | "AVERAGE" | "MAX" | "MIN") {
                    return Err(ConnectorError::Config(format!(
                        "statistic_type must be SUM, AVG, MAX or MIN, got '{statistic_type}'"
                    )));
                }
                // Tuya caps one statistics query at 24 hours.
                let hours = params
                    .get("hours")
                    .and_then(Value::as_u64)
                    .unwrap_or(24)
                    .clamp(1, 24);
                let now = chrono::Local::now();
                let start = now - chrono::Duration::hours(hours as i64);
                let path = format!(
                    "v1.0/end-user/statistics/hour/data?dev_id={}&dp_code={}&statistic_type={}&start_time={}&end_time={}",
                    device_id,
                    code,
                    statistic_type,
                    start.format("%Y%m%d%H"),
                    now.format("%Y%m%d%H"),
                );
                self.request("GET", &path, None).await
            }
            other => Err(ConnectorError::Unsupported(format!(
                "unknown Tuya query '{other}' (available: statistics_config, statistics)"
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signature_is_deterministic() {
        let connector = TuyaCloudConnector::new(
            "t", "T", "key123", "secret", "", "eu", "", "",
        );
        let a = connector.sign(None, 1700000000000, "GET", "v1.0/token?grant_type=1", "");
        let b = connector.sign(None, 1700000000000, "GET", "v1.0/token?grant_type=1", "");
        assert_eq!(a, b);
        assert_eq!(a.len(), 64);
        let c = connector.sign(Some("tok"), 1700000000000, "GET", "v1.0/devices", "");
        assert_ne!(a, c);
    }

    #[test]
    fn region_urls() {
        assert_eq!(region_base("eu"), "https://openapi.tuyaeu.com");
        assert_eq!(region_base("us"), "https://openapi.tuyaus.com");
    }

    #[test]
    fn end_user_key_selects_region() {
        assert_eq!(
            region_base_from_key("sk-EUabc123"),
            Some("https://openapi.tuyaeu.com")
        );
        assert_eq!(
            region_base_from_key("sk-AZabc123"),
            Some("https://openapi.tuyaus.com")
        );
        assert_eq!(region_base_from_key("not-a-key"), None);
        let connector = TuyaCloudConnector::new(
            "t", "T", "", "", "", "eu", "", "sk-EUabc123",
        );
        assert!(connector.bearer_mode());
        assert_eq!(connector.base_url, "https://openapi.tuyaeu.com");
    }

    #[test]
    fn extract_status_shapes() {
        let list = json!({"status": [{"code": "switch_1", "value": true}]});
        assert_eq!(extract_status(&list).len(), 1);
        let dps = json!({"dps": {"1": true, "19": 12.5}});
        assert_eq!(extract_status(&dps).len(), 2);
        let flat = json!({"switch_1": true, "cur_power": 10});
        assert_eq!(extract_status(&flat).len(), 2);
        let detail = json!({"device_id": "x", "properties": {"switch_1": true, "countdown": 0}});
        let items = extract_status(&detail);
        assert_eq!(items.len(), 2);
        assert!(items.iter().any(|i| i["code"] == "switch_1"));
    }
}


#[cfg(test)]
mod spec_tests {
    use super::*;

    #[test]
    fn parses_end_user_type_spec() {
        let spec = dp_from_type_spec(
            &json!({"type": "value", "min": 8, "max": 50, "scale": 1, "step": 1}),
            true,
        );
        assert_eq!(spec.kind, "Float");
        assert!(spec.writable);
        assert_eq!(spec.min, Some(8.0));
        assert_eq!(spec.max, Some(50.0));
        assert_eq!(spec.scale, 1);
        assert_eq!(scaled_raw(&spec, 16.5), 165);
        assert_eq!(scaled_real(&spec, 165.0), 16.5);
    }

    #[test]
    fn parses_open_platform_values_json() {
        let spec = dp_from_open_platform_item(
            &json!({"code": "mode", "type": "Enum", "values": "{\"range\":[\"auto\",\"manual\"]}"}),
            true,
        );
        assert_eq!(spec.kind, "Enum");
        assert_eq!(spec.range, vec!["auto", "manual"]);
    }

    #[test]
    fn normalizes_types() {
        assert_eq!(normalize_type("bool"), "Boolean");
        assert_eq!(normalize_type("value"), "Float");
        assert_eq!(normalize_type("raw"), "raw");
    }
    #[test]
    fn controls_include_ev_current_setpoints() {
        let mut specs = HashMap::new();
        specs.insert(
            "Set32A".to_string(),
            DpSpec {
                kind: "Float".into(),
                writable: true,
                scale: 1,
                min: Some(8.0),
                max: Some(32.0),
                range: vec![],
            },
        );
        specs.insert(
            "switch_1".to_string(),
            DpSpec {
                kind: "Boolean".into(),
                writable: true,
                scale: 0,
                min: None,
                max: None,
                range: vec![],
            },
        );
        specs.insert(
            "cur_current".to_string(),
            DpSpec {
                kind: "Float".into(),
                writable: false,
                scale: 2,
                min: None,
                max: None,
                range: vec![],
            },
        );
        let controls = build_controls(&specs);
        assert_eq!(controls.len(), 3);
        let set32 = controls.iter().find(|c| c.code == "Set32A").unwrap();
        assert!(set32.writable);
        assert_eq!(set32.min, Some(8.0));
        assert_eq!(set32.max, Some(32.0));
        let current = controls.iter().find(|c| c.code == "cur_current").unwrap();
        assert_eq!(current.metric.as_deref(), Some("current"));
        assert_eq!(current.unit.as_deref(), Some("A"));
    }

}
