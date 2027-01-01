//! REST + WebSocket API.

use crate::agent;
use crate::ai::AiClient;
use crate::analysis;
use crate::engine::HubRuntime;
use crate::knowledge;
use crate::mcp::McpServer;
use crate::pv;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router, middleware};
use serde::Deserialize;
use serde_json::{Value, json};
use solar_connectors::discovery;
use solar_core::model::CommandRequest;
use std::sync::Arc;

pub type AppState = Arc<HubRuntime>;

pub struct ApiError {
    status: StatusCode,
    message: String,
}

impl ApiError {
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            message: message.into(),
        }
    }
    pub fn not_found(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::NOT_FOUND,
            message: message.into(),
        }
    }
    pub fn internal(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            message: message.into(),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(json!({"error": self.message}))).into_response()
    }
}

impl From<String> for ApiError {
    fn from(value: String) -> Self {
        ApiError::bad_request(value)
    }
}

pub fn router(runtime: AppState) -> Router {
    let state = runtime.clone();
    Router::new()
        .route("/", get(dashboard))
        .route("/favicon.svg", get(favicon))
        .route("/favicon.ico", get(favicon_ico))
        .route("/apple-touch-icon.png", get(apple_touch_icon))
        .route("/manifest.webmanifest", get(web_manifest))
        .route("/icons/{name}", get(icon_asset))
        .route("/openapi.json", get(openapi_spec))
        .route("/api/v1/openapi.json", get(openapi_spec))
        .route("/api/v1/healthz", get(healthz))
        .route("/api/v1/meta", get(meta))
        .route("/api/v1/devices", get(list_devices))
        .route("/api/v1/devices/{id}", get(get_device))
        .route("/api/v1/devices/{id}/telemetry", get(telemetry))
        .route("/api/v1/devices/{id}/command", post(command))
        .route("/api/v1/devices/{id}/query", post(device_query))
        .route("/api/v1/devices/{id}/settings", get(device_settings))
        .route(
            "/api/v1/devices/{id}/role",
            axum::routing::put(set_device_role),
        )
        .route(
            "/api/v1/devices/{id}/room",
            axum::routing::put(set_device_room),
        )
        .route(
            "/api/v1/devices/{id}/icon",
            axum::routing::put(set_device_icon),
        )
        .route("/api/v1/energy/overview", get(overview))
        .route("/api/v1/energy/history", get(history))
        .route("/api/v1/energy/report", get(energy_report))
        .route("/api/v1/export/xlsx", get(export_xlsx))
        .route("/api/v1/logs", get(logs))
        .route("/api/v1/sources/health", get(sources_health))
        .route("/api/v1/rules", get(list_rules).post(save_rule))
        .route("/api/v1/rules/{id}/enable", post(enable_rule))
        .route("/api/v1/rules/{id}", axum::routing::delete(delete_rule))
        .route("/api/v1/audit/commands", get(audit_commands))
        .route("/api/v1/events", get(list_events))
        .route("/api/v1/scan", post(scan))
        .route("/api/v1/ai/status", get(ai_status))
        .route("/api/v1/ai/models", get(ai_models))
        .route("/v1/models", get(openai_models))
        .route("/v1/chat/completions", post(openai_chat))
        .route("/api/v1/update/check", get(update_check))
        .route("/api/v1/update/apply", post(update_apply))
        .route("/api/v1/update/status", get(update_status))
        .route("/api/v1/maintenance/temp", get(temp_measure))
        .route("/api/v1/maintenance/temp/clean", post(temp_clean))
        .route("/api/v1/config", get(config_get))
        .route("/api/v1/config/hub", axum::routing::put(config_hub))
        .route("/api/v1/config/mqtt", axum::routing::put(config_mqtt))
        .route("/api/v1/config/ai", axum::routing::put(config_ai))
        .route("/api/v1/config/safety", axum::routing::put(config_safety))
        .route("/api/v1/config/energy", axum::routing::put(config_energy))
        .route("/api/v1/config/pv", axum::routing::put(config_pv))
        .route("/api/v1/pv/system", get(pv_system))
        .route("/api/v1/pv/pvgis/refresh", post(pvgis_refresh))
        .route("/api/v1/ai/knowledge", get(ai_knowledge))
        .route(
            "/api/v1/config/credentials",
            axum::routing::put(config_credentials),
        )
        .route("/api/v1/ai/ask", post(ai_ask))
        .route("/api/v1/ai/chat", post(ai_chat))
        .route("/api/v1/ai/skills", get(ai_skills))
        .route("/api/v1/ai/analysis", get(ai_analysis))
        .route("/api/v1/ai/dataset", get(ai_dataset))
        .route("/mcp", post(mcp_http))
        .route("/api/v1/tuya/discover", get(tuya_discover))
        .route("/api/v1/ws/telemetry", get(ws_telemetry))
        .with_state(state)
        .layer(middleware::from_fn_with_state(runtime.clone(), auth))
        .layer(middleware::from_fn_with_state(runtime, browser_guard))
        .layer(middleware::from_fn(security_headers))
}

/// Baseline hardening headers for the dashboard and API. The UI is a single
/// self-contained HTML file, so inline script/style stays allowed while all
/// network and framing origins are restricted to the hub itself.
async fn security_headers(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    let static_headers = [
        ("x-content-type-options", "nosniff"),
        ("x-frame-options", "DENY"),
        ("referrer-policy", "no-referrer"),
        (
            "permissions-policy",
            "camera=(), microphone=(), geolocation=()",
        ),
        (
            "content-security-policy",
            "default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self' ws: wss:; frame-ancestors 'none'; base-uri 'none'; form-action 'self'",
        ),
    ];
    for (name, value) in static_headers {
        headers.insert(
            axum::http::HeaderName::from_static(name),
            HeaderValue::from_static(value),
        );
    }
    response
}

/// `true` when the Host header names this computer directly: an IP literal or
/// `localhost`. DNS rebinding needs a domain name that the attacker controls.
fn host_is_direct(host: &str, configured: &str) -> bool {
    let name = if let Some(rest) = host.strip_prefix('[') {
        rest.split(']').next().unwrap_or_default()
    } else {
        host.rsplit_once(':').map_or(host, |(name, port)| {
            if port.chars().all(|c| c.is_ascii_digit()) {
                name
            } else {
                host
            }
        })
    };
    let name = name.trim_end_matches('.');
    name.eq_ignore_ascii_case("localhost")
        || name.parse::<std::net::IpAddr>().is_ok()
        || (!configured.is_empty() && name.eq_ignore_ascii_case(configured))
}

/// Without an API token the browser is the only gate, so refuse what a foreign
/// web page could send through it: DNS-rebinding requests (foreign Host),
/// cross-site writes and cross-site WebSocket connections (foreign Origin).
async fn browser_guard(State(runtime): State<AppState>, request: Request, next: Next) -> Response {
    let config = runtime.config_snapshot().await;
    if !config.hub.api_token.trim().is_empty() {
        return next.run(request).await;
    }
    let headers = request.headers();
    let host = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    if !host.is_empty() && !host_is_direct(host, &config.hub.host) {
        return (
            StatusCode::MISDIRECTED_REQUEST,
            Json(json!({"error": "unknown Host; open the hub by its IP address or localhost, or set hub.api_token"})),
        )
            .into_response();
    }
    let unsafe_method = !matches!(
        *request.method(),
        axum::http::Method::GET | axum::http::Method::HEAD | axum::http::Method::OPTIONS
    );
    let websocket = headers.contains_key(header::UPGRADE);
    if (unsafe_method || websocket) && !same_origin(headers) {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({"error": "cross-site request refused"})),
        )
            .into_response();
    }
    next.run(request).await
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

async fn auth(State(runtime): State<AppState>, request: Request, next: Next) -> Response {
    let config = runtime.config_snapshot().await;
    let token = config.hub.api_token.trim();
    let path = request.uri().path();
    // The dashboard shell is public HTML; its data calls still need the token.
    if token.is_empty()
        || path == "/api/v1/healthz"
        || path == "/"
        || path == "/favicon.svg"
        || path == "/favicon.ico"
        || path == "/apple-touch-icon.png"
        || path == "/manifest.webmanifest"
        || path.starts_with("/icons/")
        || path == "/openapi.json"
        || path == "/api/v1/openapi.json"
    {
        return next.run(request).await;
    }
    let expected = format!("Bearer {token}");
    let provided = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    if constant_time_eq(provided.as_bytes(), expected.as_bytes()) {
        next.run(request).await
    } else {
        (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error": "missing or invalid bearer token"})),
        )
            .into_response()
    }
}

async fn dashboard() -> axum::response::Html<&'static str> {
    axum::response::Html(include_str!("web/index.html"))
}

async fn favicon() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "image/svg+xml; charset=utf-8"),
            (header::CACHE_CONTROL, "public, max-age=86400"),
        ],
        include_str!("web/favicon.svg"),
    )
}

async fn favicon_ico() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "image/x-icon"),
            (header::CACHE_CONTROL, "public, max-age=86400"),
        ],
        include_bytes!("web/favicon.ico").as_slice(),
    )
}

async fn apple_touch_icon() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "image/png"),
            (header::CACHE_CONTROL, "public, max-age=86400"),
        ],
        include_bytes!("web/apple-touch-icon.png").as_slice(),
    )
}

async fn web_manifest() -> impl IntoResponse {
    (
        [
            (
                header::CONTENT_TYPE,
                "application/manifest+json; charset=utf-8",
            ),
            (header::CACHE_CONTROL, "public, max-age=3600"),
        ],
        include_str!("web/manifest.webmanifest"),
    )
}

async fn icon_asset(Path(name): Path<String>) -> Response {
    let bytes: Option<&'static [u8]> = match name.as_str() {
        "icon-16.png" => Some(include_bytes!("web/icons/icon-16.png").as_slice()),
        "icon-32.png" => Some(include_bytes!("web/icons/icon-32.png").as_slice()),
        "icon-48.png" => Some(include_bytes!("web/icons/icon-48.png").as_slice()),
        "icon-64.png" => Some(include_bytes!("web/icons/icon-64.png").as_slice()),
        "icon-180.png" => Some(include_bytes!("web/icons/icon-180.png").as_slice()),
        "icon-192.png" => Some(include_bytes!("web/icons/icon-192.png").as_slice()),
        "icon-256.png" => Some(include_bytes!("web/icons/icon-256.png").as_slice()),
        "icon-512.png" => Some(include_bytes!("web/icons/icon-512.png").as_slice()),
        _ => None,
    };
    match bytes {
        Some(bytes) => (
            [
                (header::CONTENT_TYPE, "image/png"),
                (header::CACHE_CONTROL, "public, max-age=86400"),
            ],
            bytes,
        )
            .into_response(),
        None => (StatusCode::NOT_FOUND, "icon not found").into_response(),
    }
}

async fn openapi_spec() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
        include_str!("../openapi.json"),
    )
}

async fn healthz(State(runtime): State<AppState>) -> Json<Value> {
    let config = runtime.config_snapshot().await;
    let registry = runtime.registry_snapshot().await;
    Json(json!({
        "status": "ok",
        "version": env!("CARGO_PKG_VERSION"),
        "uptime_seconds": (chrono::Utc::now() - runtime.started_at).num_seconds(),
        "started_at": runtime.started_at,
        "connectors": registry.connectors.len(),
        "devices": runtime.devices.read().await.len(),
        "poll_interval_secs": config.hub.poll_interval_secs,
        "ai_enabled": config.ai.enabled,
        "watch_config": config.hub.watch_config,
    }))
}

async fn meta(State(runtime): State<AppState>) -> Json<Value> {
    let config = runtime.config_snapshot().await;
    let mut roles = vec![
        json!({"id": "inverter", "label": "Inverter / hybrid", "category": "source", "icon": "inverter"}),
        json!({"id": "battery", "label": "Battery / storage", "category": "source", "icon": "battery"}),
        json!({"id": "meter", "label": "Energy meter", "category": "sensor", "icon": "meter"}),
        json!({"id": "sensor", "label": "Sensor", "category": "sensor", "icon": "sensor"}),
        json!({"id": "ev_charger", "label": "EV charger", "category": "load", "icon": "ev_charger"}),
        json!({"id": "smart_plug", "label": "Smart plug", "category": "load", "icon": "smart_plug"}),
        json!({"id": "boiler", "label": "Boiler / water heater", "category": "load", "icon": "boiler"}),
        json!({"id": "heat_pump", "label": "Heat pump", "category": "load", "icon": "heat_pump"}),
        json!({"id": "pool_pump", "label": "Pool pump", "category": "load", "icon": "pool_pump"}),
        json!({"id": "irrigation", "label": "Irrigation / pump", "category": "load", "icon": "irrigation"}),
        json!({"id": "lighting", "label": "Lighting", "category": "load", "icon": "lighting"}),
        json!({"id": "air_conditioner", "label": "Air conditioner", "category": "load", "icon": "air_conditioner"}),
        json!({"id": "appliance", "label": "Appliance", "category": "load", "icon": "appliance"}),
        json!({"id": "water_heater", "label": "Water heater", "category": "load", "icon": "water_heater"}),
        json!({"id": "washing_machine", "label": "Washing machine", "category": "load", "icon": "washing_machine"}),
        json!({"id": "dishwasher", "label": "Dishwasher", "category": "load", "icon": "dishwasher"}),
        json!({"id": "refrigerator", "label": "Refrigerator / freezer", "category": "load", "icon": "refrigerator"}),
        json!({"id": "dehumidifier", "label": "Dehumidifier", "category": "load", "icon": "dehumidifier"}),
        json!({"id": "camera", "label": "Camera", "category": "sensor", "icon": "camera"}),
        json!({"id": "gateway", "label": "Gateway / network", "category": "other", "icon": "gateway"}),
        json!({"id": "other", "label": "Other", "category": "other", "icon": "other"}),
    ];
    let mut seen: std::collections::BTreeSet<String> = roles
        .iter()
        .filter_map(|r| r.get("id").and_then(Value::as_str).map(str::to_string))
        .collect();
    for device in runtime.devices_snapshot().await {
        if let Some(role) = device.role
            && seen.insert(role.clone())
        {
            roles.push(json!({"id": role, "label": role, "category": "custom"}));
        }
    }
    Json(json!({
        "name": "Deye & Tuya Solar Hub",
        "version": env!("CARGO_PKG_VERSION"),
        "roles": roles,
        "metrics": [
            {"id": "pv_power", "label": "Solar production", "unit": "W"},
            {"id": "pv1_power", "label": "PV string 1", "unit": "W"},
            {"id": "pv2_power", "label": "PV string 2", "unit": "W"},
            {"id": "battery_soc", "label": "Battery SOC", "unit": "%"},
            {"id": "battery_power", "label": "Battery power (+charge / -discharge)", "unit": "W"},
            {"id": "battery_voltage", "label": "Battery voltage", "unit": "V"},
            {"id": "grid_power", "label": "Grid power (+import / -export)", "unit": "W"},
            {"id": "load_power", "label": "Home load", "unit": "W"},
            {"id": "inverter_temperature", "label": "Inverter temperature", "unit": "°C"},
            {"id": "energy_production_today", "label": "Production today", "unit": "kWh"},
            {"id": "energy_consumption_today", "label": "Consumption today", "unit": "kWh"},
            {"id": "energy_grid_import_today", "label": "Grid import today", "unit": "kWh"},
            {"id": "energy_grid_export_today", "label": "Grid export today", "unit": "kWh"}
        ],
        "commands": [
            "switch", "switch_1", "switch_2", "switch_led",
            "battery_max_charge_current", "battery_max_discharge_current",
            "work_mode", "energy_pattern", "solar_sell", "grid_charge_enabled", "grid_charge_current"
        ],
        "hub": {"host": config.hub.host, "port": config.hub.port},
    }))
}

async fn list_devices(State(runtime): State<AppState>) -> Json<Value> {
    let devices = runtime.devices_snapshot().await;
    Json(json!(devices))
}

#[derive(Debug, Deserialize)]
struct DeviceRoleBody {
    #[serde(default)]
    role: Option<String>,
}

async fn set_device_role(
    State(runtime): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<DeviceRoleBody>,
) -> Result<Json<Value>, ApiError> {
    let device = runtime
        .set_device_role(&id, body.role)
        .await
        .map_err(ApiError::bad_request)?;
    Ok(Json(json!({"device": device, "role": device.role})))
}

#[derive(Debug, Deserialize)]
struct DeviceRoomBody {
    #[serde(default)]
    room: Option<String>,
}

async fn set_device_room(
    State(runtime): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<DeviceRoomBody>,
) -> Result<Json<Value>, ApiError> {
    let device = runtime
        .set_device_room(&id, body.room)
        .await
        .map_err(ApiError::bad_request)?;
    Ok(Json(json!({"device": device, "room": device.room})))
}

#[derive(Debug, Deserialize)]
struct DeviceIconBody {
    #[serde(default)]
    icon: Option<String>,
}

async fn set_device_icon(
    State(runtime): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<DeviceIconBody>,
) -> Result<Json<Value>, ApiError> {
    let device = runtime
        .set_device_icon(&id, body.icon)
        .await
        .map_err(ApiError::bad_request)?;
    Ok(Json(json!({"device": device, "icon": device.icon})))
}

async fn get_device(
    State(runtime): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let devices = runtime.devices.read().await;
    let device = devices
        .get(&id)
        .ok_or_else(|| ApiError::not_found(format!("device '{id}' not found")))?;
    let telemetry = runtime.store.latest_for_device(&id).unwrap_or_default();
    Ok(Json(json!({"device": device, "telemetry": telemetry})))
}

async fn telemetry(
    State(runtime): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let readings = runtime
        .store
        .latest_for_device(&id)
        .map_err(|e| ApiError::internal(e.to_string()))?;
    Ok(Json(json!({"device_id": id, "readings": readings})))
}

async fn overview(State(runtime): State<AppState>) -> Json<Value> {
    Json(json!(runtime.overview().await))
}

#[derive(Debug, Deserialize)]
struct HistoryQuery {
    metric: String,
    #[serde(default)]
    device_id: Option<String>,
    #[serde(default = "default_hours")]
    hours: i64,
    #[serde(default = "default_limit")]
    limit: u32,
}

fn default_hours() -> i64 {
    24
}
fn default_limit() -> u32 {
    5000
}

async fn history(
    State(runtime): State<AppState>,
    Query(query): Query<HistoryQuery>,
) -> Result<Json<Value>, ApiError> {
    if query.hours <= 0 || query.hours > 24 * 365 {
        return Err(ApiError::bad_request("hours must be 1..8760"));
    }
    let from = chrono::Utc::now() - chrono::Duration::hours(query.hours);
    let points = runtime
        .store
        .history(
            query.device_id.as_deref(),
            &query.metric,
            Some(from),
            None,
            query.limit.clamp(1, 50_000),
        )
        .map_err(|e| ApiError::internal(e.to_string()))?;
    Ok(Json(json!({
        "metric": query.metric,
        "device_id": query.device_id,
        "from": from,
        "points": points,
    })))
}

#[derive(Debug, Deserialize)]
struct ReportQuery {
    #[serde(default = "default_hours")]
    hours: i64,
    #[serde(default)]
    metrics: Option<String>,
    #[serde(default)]
    device_id: Option<String>,
}

const REPORT_METRICS: &[&str] = &[
    "pv_power",
    "load_power",
    "grid_power",
    "battery_soc",
    "battery_power",
    "energy_production_today",
    "energy_consumption_today",
    "energy_grid_import_today",
    "energy_grid_export_today",
];

fn downsample_history(points: &[solar_core::store::HistoryPoint], max_points: usize) -> Vec<Value> {
    if points.len() <= max_points || max_points == 0 {
        return points
            .iter()
            .map(|p| json!({"ts": p.ts, "value": p.value}))
            .collect();
    }
    let bucket = (points.len() as f64 / max_points as f64).ceil() as usize;
    let mut out = Vec::with_capacity(max_points + 1);
    for chunk in points.chunks(bucket) {
        let Some(last) = chunk.last() else { continue };
        let sum: f64 = chunk.iter().map(|p| p.value).sum();
        out.push(json!({
            "ts": last.ts,
            "value": sum / chunk.len() as f64,
            "samples": chunk.len(),
        }));
    }
    out
}

async fn energy_report(
    State(runtime): State<AppState>,
    Query(query): Query<ReportQuery>,
) -> Result<Json<Value>, ApiError> {
    if query.hours <= 0 || query.hours > 24 * 365 {
        return Err(ApiError::bad_request("hours must be 1..8760"));
    }
    let requested: Vec<String> = query
        .metrics
        .as_deref()
        .map(|list| {
            list.split(',')
                .map(|m| m.trim().to_string())
                .filter(|m| !m.is_empty())
                .take(12)
                .collect()
        })
        .filter(|list: &Vec<String>| !list.is_empty())
        .unwrap_or_else(|| REPORT_METRICS.iter().map(|m| m.to_string()).collect());
    let from = chrono::Utc::now() - chrono::Duration::hours(query.hours);
    let mut series = serde_json::Map::new();
    let mut stats = serde_json::Map::new();
    for metric in &requested {
        let points = runtime
            .store
            .history(query.device_id.as_deref(), metric, Some(from), None, 50_000)
            .map_err(|e| ApiError::internal(e.to_string()))?;
        let latest = points.last().map(|p| p.value);
        let min = points
            .iter()
            .map(|p| p.value)
            .fold(None, |acc: Option<f64>, v| {
                Some(acc.map_or(v, |a| a.min(v)))
            });
        let max = points
            .iter()
            .map(|p| p.value)
            .fold(None, |acc: Option<f64>, v| {
                Some(acc.map_or(v, |a| a.max(v)))
            });
        let avg = if points.is_empty() {
            None
        } else {
            Some(points.iter().map(|p| p.value).sum::<f64>() / points.len() as f64)
        };
        stats.insert(
            metric.clone(),
            json!({
                "count": points.len(),
                "min": min,
                "max": max,
                "avg": avg,
                "latest": latest,
            }),
        );
        series.insert(metric.clone(), json!(downsample_history(&points, 360)));
    }
    let overview = runtime.overview().await;
    Ok(Json(json!({
        "from": from,
        "hours": query.hours,
        "metrics": requested,
        "series": series,
        "stats": stats,
        "values": overview.values,
        "updated_at": overview.updated_at,
    })))
}

#[derive(Debug, Deserialize)]
struct ExportQuery {
    #[serde(default = "default_hours")]
    hours: i64,
}

async fn export_xlsx(
    State(runtime): State<AppState>,
    Query(query): Query<ExportQuery>,
) -> Result<Response, ApiError> {
    let hours = query.hours.clamp(1, 24 * 365);
    let bytes = crate::export::build_workbook(&runtime, hours)
        .await
        .map_err(ApiError::internal)?;
    let filename = format!(
        "solarhub-energy-{}h-{}.xlsx",
        hours,
        chrono::Utc::now().format("%Y%m%d-%H%M")
    );
    let headers = [
        (
            header::CONTENT_TYPE,
            HeaderValue::from_static(
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            ),
        ),
        (
            header::CONTENT_DISPOSITION,
            HeaderValue::from_str(&format!("attachment; filename=\"{filename}\"")).unwrap_or_else(
                |_| HeaderValue::from_static("attachment; filename=solarhub-energy.xlsx"),
            ),
        ),
    ];
    Ok((headers, bytes).into_response())
}

async fn ai_analysis(
    State(runtime): State<AppState>,
    Query(query): Query<ExportQuery>,
) -> Result<Json<Value>, ApiError> {
    let hours = query.hours.clamp(1, 24 * 365);
    let config = runtime.config_snapshot().await;
    let devices = runtime.devices_snapshot().await;
    let overview = runtime.overview().await;
    let analysis = analysis::build_analysis(&runtime.store, &config, &devices, &overview, hours)
        .map_err(ApiError::internal)?;
    let mut value =
        serde_json::to_value(&analysis).map_err(|e| ApiError::internal(e.to_string()))?;
    let cached = runtime.store.list_cached_settings().unwrap_or_default();
    if let Some(obj) = value.as_object_mut() {
        obj.insert("settings_snapshot".into(), json!(cached));
        obj.insert(
            "analysis_text".into(),
            json!(analysis::analysis_summary(&analysis)),
        );
        obj.insert("rules".into(), json!(runtime.rules_snapshot().await));
    }
    Ok(Json(value))
}

async fn ai_dataset(
    State(runtime): State<AppState>,
    Query(query): Query<ExportQuery>,
) -> Result<Json<Value>, ApiError> {
    let hours = query.hours.clamp(1, 24 * 365);
    let dataset = crate::export::build_dataset(&runtime, hours)
        .await
        .map_err(ApiError::internal)?;
    Ok(Json(dataset))
}

#[derive(Debug, Deserialize)]
struct LogsQuery {
    #[serde(default = "default_log_limit")]
    limit: usize,
    #[serde(default)]
    level: Option<String>,
    #[serde(default)]
    q: Option<String>,
}
fn default_log_limit() -> usize {
    200
}

async fn logs(Query(query): Query<LogsQuery>) -> Json<Value> {
    let entries = crate::logs::snapshot(query.limit, query.level.as_deref(), query.q.as_deref());
    Json(json!({
        "entries": entries,
        "count": entries.len(),
    }))
}

async fn sources_health(State(runtime): State<AppState>) -> Json<Value> {
    let health = runtime.health_snapshot().await;
    let registry = runtime.registry_snapshot().await;
    let entries: Vec<Value> = registry
        .connectors
        .iter()
        .map(|connector| {
            let h = health.get(connector.id());
            json!({
                "id": connector.id(),
                "name": connector.name(),
                "kind": connector.kind(),
                "source": connector.source().as_str(),
                "health": h,
            })
        })
        .collect();
    Json(json!({"sources": entries}))
}

async fn list_rules(State(runtime): State<AppState>) -> Json<Value> {
    Json(json!(runtime.rules_snapshot().await))
}

async fn save_rule(
    State(runtime): State<AppState>,
    Json(rule): Json<solar_core::config::RuleConfig>,
) -> Result<Json<Value>, ApiError> {
    match runtime.save_rule(rule).await {
        Ok(rules) => Ok(Json(json!({"rules": rules}))),
        Err(message) => Err(ApiError::bad_request(message)),
    }
}

async fn delete_rule(
    State(runtime): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let before = runtime.rules_snapshot().await.len();
    let rules = runtime.delete_rule(&id).await?;
    if rules.len() == before {
        return Err(ApiError::not_found(format!("rule '{id}' not found")));
    }
    Ok(Json(json!({"deleted": id, "rules": rules})))
}

#[derive(Debug, Deserialize)]
struct EnableRuleBody {
    enabled: bool,
}

async fn enable_rule(
    State(runtime): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<EnableRuleBody>,
) -> Result<Json<Value>, ApiError> {
    if runtime.set_rule_enabled(&id, body.enabled).await {
        Ok(Json(json!({"rule": id, "enabled": body.enabled})))
    } else {
        Err(ApiError::not_found(format!("rule '{id}' not found")))
    }
}

#[derive(Debug, Deserialize)]
struct CommandBody {
    command: String,
    #[serde(default)]
    params: Value,
    #[serde(default)]
    confirm: bool,
    #[serde(default)]
    requested_by: Option<String>,
    #[serde(default)]
    idempotency_key: Option<String>,
}

async fn command(
    State(runtime): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<CommandBody>,
) -> Result<Json<Value>, ApiError> {
    let request = CommandRequest {
        device_id: id,
        command: body.command,
        params: body.params,
        requested_by: body.requested_by.or_else(|| Some("api".into())),
        confirm: body.confirm,
        idempotency_key: body.idempotency_key,
    };
    let result = runtime.execute_command(request).await?;
    Ok(Json(json!(result)))
}

#[derive(Debug, Deserialize)]
struct DeviceQueryBody {
    action: String,
    #[serde(default)]
    params: Value,
}

async fn device_settings(
    State(runtime): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let owner = {
        let owners = runtime.device_owner.read().await;
        owners.get(&id).cloned()
    };
    let registry = runtime.registry_snapshot().await;
    let connector = match owner {
        Some(owner) => registry.find(&owner),
        None => registry.find(&id),
    }
    .ok_or_else(|| ApiError::not_found(format!("device '{id}' not found")))?;
    let result = connector
        .settings(&id)
        .await
        .map_err(|e| ApiError::bad_request(e.to_string()))?;
    let _ = runtime.store.cache_device_settings(&id, &result);
    Ok(Json(result))
}

async fn device_query(
    State(runtime): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<DeviceQueryBody>,
) -> Result<Json<Value>, ApiError> {
    let owner = {
        let owners = runtime.device_owner.read().await;
        owners.get(&id).cloned()
    };
    let registry = runtime.registry_snapshot().await;
    let connector = match owner {
        Some(owner) => registry.find(&owner),
        None => registry.find(&id),
    }
    .ok_or_else(|| ApiError::not_found(format!("device '{id}' not found")))?;
    let result = connector
        .query(&id, &body.action, body.params)
        .await
        .map_err(|e| ApiError::bad_request(e.to_string()))?;
    Ok(Json(
        json!({"device_id": id, "action": body.action, "result": result}),
    ))
}

#[derive(Debug, Deserialize)]
struct AuditQuery {
    #[serde(default = "default_limit")]
    limit: u32,
}

async fn audit_commands(
    State(runtime): State<AppState>,
    Query(query): Query<AuditQuery>,
) -> Result<Json<Value>, ApiError> {
    let records = runtime
        .store
        .list_commands(query.limit.clamp(1, 1000))
        .map_err(|e| ApiError::internal(e.to_string()))?;
    Ok(Json(json!(records)))
}

async fn list_events(
    State(runtime): State<AppState>,
    Query(query): Query<AuditQuery>,
) -> Result<Json<Value>, ApiError> {
    let records = runtime
        .store
        .list_events(query.limit.clamp(1, 1000))
        .map_err(|e| ApiError::internal(e.to_string()))?;
    Ok(Json(json!(records)))
}

#[derive(Debug, Deserialize, Default)]
struct ScanBody {
    #[serde(default)]
    subnet: Option<String>,
    #[serde(default)]
    ports: Option<Vec<u16>>,
}

async fn scan(
    State(runtime): State<AppState>,
    Json(body): Json<ScanBody>,
) -> Result<Json<Value>, ApiError> {
    let config = runtime.config_snapshot().await;
    let subnet = match body.subnet.or_else(|| {
        let configured = config.network.subnet.clone();
        if configured.is_empty() {
            None
        } else {
            Some(configured)
        }
    }) {
        Some(subnet) => subnet,
        None => discovery::local_subnet()
            .await
            .ok_or_else(|| ApiError::bad_request("cannot detect local subnet; pass one"))?,
    };
    let ports = body
        .ports
        .unwrap_or_else(|| config.network.scan_ports.clone());
    let report = discovery::scan(
        &subnet,
        &ports,
        std::time::Duration::from_millis(config.network.scan_timeout_ms),
        128,
        config.network.tuya_discovery,
    )
    .await
    .map_err(ApiError::bad_request)?;
    Ok(Json(json!(report)))
}

#[derive(Debug, Deserialize)]
struct TuyaQuery {
    #[serde(default = "default_tuya_seconds")]
    seconds: u64,
}
fn default_tuya_seconds() -> u64 {
    5
}

async fn tuya_discover(Query(query): Query<TuyaQuery>) -> Result<Json<Value>, ApiError> {
    let found = solar_connectors::tuya::discover_tuya(std::time::Duration::from_secs(
        query.seconds.clamp(1, 30),
    ))
    .await
    .map_err(|e| ApiError::internal(e.to_string()))?;
    Ok(Json(json!(found)))
}

async fn update_check() -> Json<Value> {
    let current = crate::update::current_version();
    let can_apply = crate::update::method() != crate::update::Method::Manual;
    let enable_command = crate::update::enable_command();
    match crate::update::check_latest(None, None).await {
        Ok(release) => {
            let asset = crate::update::platform_asset_name();
            let asset_available = asset
                .as_ref()
                .map(|name| release.assets.contains_key(name))
                .unwrap_or(false);
            Json(json!({
                "current_version": current,
                "latest_version": release.version,
                "latest_tag": release.tag,
                "update_available": crate::update::is_newer(&release.version, current),
                "release_url": release.html_url,
                "notes": release.notes,
                "asset": asset,
                "asset_available": asset_available,
                "can_apply": can_apply,
                "enable_command": enable_command,
                "releases_url": crate::update::RELEASES_URL,
            }))
        }
        Err(error) => Json(json!({
            "current_version": current,
            "error": error.to_string(),
            "can_apply": can_apply,
            "releases_url": crate::update::RELEASES_URL,
        })),
    }
}

/// A page of another site may not start an update through the visitor's browser.
fn same_origin(headers: &axum::http::HeaderMap) -> bool {
    let text = |name| headers.get(name).and_then(|value| value.to_str().ok());
    match (text(header::ORIGIN), text(header::HOST)) {
        (None, _) => true,
        (Some(origin), Some(host)) => origin
            .split_once("://")
            .is_some_and(|(_, from)| from.eq_ignore_ascii_case(host)),
        _ => false,
    }
}

async fn update_apply(headers: axum::http::HeaderMap) -> Result<Json<Value>, ApiError> {
    if !same_origin(&headers) {
        return Err(ApiError::bad_request(
            "updates can be started only from the hub's own page",
        ));
    }
    crate::update::start().map_err(|error| ApiError::bad_request(format!("{error:#}")))?;
    Ok(Json(json!({
        "started": true,
        "message": "Update started. The hub will restart automatically; this page will reconnect.",
    })))
}

/// Size of the hub's own temporary files (see `tempclean`).
async fn temp_measure() -> Json<Value> {
    let report = tokio::task::spawn_blocking(|| {
        crate::tempclean::measure(
            &crate::tempclean::Places::system(),
            crate::tempclean::FRESH_AGE,
        )
    })
    .await
    .unwrap_or_default();
    Json(json!({
        "bytes": report.bytes,
        "files": report.files,
        "busy": crate::update::status()["state"] == "running",
    }))
}

async fn temp_clean(headers: axum::http::HeaderMap) -> Result<Json<Value>, ApiError> {
    if !same_origin(&headers) {
        return Err(ApiError::bad_request(
            "temporary files can be removed only from the hub's own page",
        ));
    }
    if crate::update::status()["state"] == "running" {
        return Err(ApiError {
            status: StatusCode::CONFLICT,
            message: "an update is running; try again when it has finished".into(),
        });
    }
    let report = tokio::task::spawn_blocking(|| {
        crate::tempclean::clean(
            &crate::tempclean::Places::system(),
            crate::tempclean::FRESH_AGE,
        )
    })
    .await
    .map_err(|error| ApiError::internal(error.to_string()))?;
    Ok(Json(json!({
        "freed_bytes": report.bytes,
        "removed": report.files,
        "skipped": report.skipped,
    })))
}

async fn update_status() -> Json<Value> {
    Json(crate::update::status())
}

async fn config_get(State(runtime): State<AppState>) -> Json<Value> {
    Json(crate::config_api::get_settings(&runtime).await)
}

async fn config_hub(
    State(runtime): State<AppState>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    crate::config_api::update_hub(&runtime, &body)
        .await
        .map(Json)
        .map_err(ApiError::bad_request)
}

async fn config_mqtt(
    State(runtime): State<AppState>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    crate::config_api::update_mqtt(&runtime, &body)
        .await
        .map(Json)
        .map_err(ApiError::bad_request)
}

async fn config_ai(
    State(runtime): State<AppState>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    crate::config_api::update_ai(&runtime, &body)
        .await
        .map(Json)
        .map_err(ApiError::bad_request)
}

async fn config_safety(
    State(runtime): State<AppState>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    crate::config_api::update_safety(&runtime, &body)
        .await
        .map(Json)
        .map_err(ApiError::bad_request)
}

fn settings_snapshot_summary(id: &str, snapshot: &Value) -> String {
    let kind = snapshot
        .get("kind")
        .and_then(Value::as_str)
        .unwrap_or("unknown");
    let mut parts: Vec<String> = Vec::new();
    if let Some(settings) = snapshot.get("settings").and_then(Value::as_object) {
        for (key, entry) in settings {
            let value = entry.get("value").cloned().unwrap_or(Value::Null);
            let unit = entry.get("unit").and_then(Value::as_str).unwrap_or("");
            let text = match &value {
                Value::String(s) => s.clone(),
                Value::Null => "null".into(),
                other => other.to_string(),
            };
            parts.push(format!("{key}={text}{unit}"));
        }
    }
    if let Some(tou) = snapshot
        .get("schedule")
        .and_then(|s| s.get("tou"))
        .and_then(|t| t.get("programs"))
        .and_then(Value::as_array)
    {
        for p in tou {
            let index = p.get("index").and_then(Value::as_u64).unwrap_or(0);
            let time = p.get("time").and_then(Value::as_str).unwrap_or("");
            let power = p.get("power_w").and_then(Value::as_f64).unwrap_or(0.0);
            let soc = p.get("soc_percent").and_then(Value::as_f64).unwrap_or(0.0);
            let charge = p.get("charge").and_then(Value::as_str).unwrap_or("");
            parts.push(format!("tou{index}={time}/{power}W/{soc}%/{charge}"));
        }
    }
    if let Some(dps) = snapshot.get("dps").and_then(Value::as_array) {
        for dp in dps {
            let code = dp.get("code").and_then(Value::as_str).unwrap_or("");
            let value = dp.get("value").cloned().unwrap_or(Value::Null);
            let text = match &value {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            parts.push(format!("{code}={text}"));
        }
    }
    let joined = parts.join("; ");
    let clipped: String = joined.chars().take(1400).collect();
    format!("- {id} [{kind}]: {clipped}\n")
}

async fn config_energy(
    State(runtime): State<AppState>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    crate::config_api::update_energy(&runtime, &body)
        .await
        .map(Json)
        .map_err(ApiError::bad_request)
}

async fn config_pv(
    State(runtime): State<AppState>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    crate::config_api::update_pv_system(&runtime, &body)
        .await
        .map(Json)
        .map_err(ApiError::bad_request)
}

async fn pv_system(State(runtime): State<AppState>) -> Json<Value> {
    Json(pv::status(&runtime).await)
}

/// Ask PVGIS now. A failure is an answer too: the page explains `error.code`.
async fn pvgis_refresh(State(runtime): State<AppState>) -> Json<Value> {
    let error = pv::refresh(&runtime).await.err();
    Json(json!({"ok": error.is_none(), "error": error, "system": pv::status(&runtime).await}))
}

#[derive(Deserialize)]
struct KnowledgeQuery {
    /// Topic id, or words to look for. Everything when missing.
    q: Option<String>,
}

async fn ai_knowledge(Query(query): Query<KnowledgeQuery>) -> Json<Value> {
    let topics = match query.q.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
        Some(q) => knowledge::find(q, 6),
        None => knowledge::topics(),
    };
    Json(
        json!({"topics": topics, "all_topic_ids": knowledge::topics().iter().map(|t| t.id).collect::<Vec<_>>()}),
    )
}

async fn config_credentials(
    State(runtime): State<AppState>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    crate::config_api::update_credentials(&runtime, &body)
        .await
        .map(Json)
        .map_err(ApiError::bad_request)
}

async fn ai_status(State(runtime): State<AppState>) -> Json<Value> {
    let config = runtime.config_snapshot().await;
    Json(json!({
        "enabled": config.ai.enabled,
        "base_url": config.ai.base_url,
        "model": config.ai.model,
        "reasoning_effort": config.ai.reasoning_effort,
        "timeout_secs": config.ai.timeout_secs,
        "api_key_set": !config.ai.api_key.trim().is_empty(),
    }))
}

async fn ai_models(State(runtime): State<AppState>) -> Json<Value> {
    let config = runtime.config_snapshot().await;
    let current = config.ai.model.clone();
    let base_url = config.ai.base_url.clone();
    let client = AiClient::new(config.ai.clone());
    match client.list_models().await {
        Ok(models) => Json(json!({
            "base_url": base_url,
            "current_model": current,
            "models": models,
        })),
        Err(error) => Json(json!({
            "base_url": base_url,
            "current_model": current,
            "models": [],
            "error": error,
        })),
    }
}

fn openai_error(status: StatusCode, message: impl Into<String>, code: &str) -> Response {
    (
        status,
        Json(json!({
            "error": {
                "message": message.into(),
                "type": "invalid_request_error",
                "param": null,
                "code": code,
            }
        })),
    )
        .into_response()
}

async fn openai_models(State(runtime): State<AppState>) -> Json<Value> {
    let config = runtime.config_snapshot().await;
    let created = chrono::Utc::now().timestamp();
    let mut data = vec![json!({
        "id": "solar-energy-advisor",
        "object": "model",
        "created": created,
        "owned_by": "solarhub",
    })];
    let model = config.ai.model.trim();
    if !model.is_empty() && model != "solar-energy-advisor" {
        data.push(json!({
            "id": model,
            "object": "model",
            "created": created,
            "owned_by": "solarhub",
        }));
    }
    Json(json!({"object": "list", "data": data}))
}

#[derive(Debug, Deserialize)]
struct OpenAiMessage {
    #[serde(default)]
    role: String,
    #[serde(default)]
    content: Value,
}

#[derive(Debug, Deserialize)]
struct OpenAiChatRequest {
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    messages: Vec<OpenAiMessage>,
    #[serde(default)]
    stream: Option<bool>,
}

fn openai_message_text(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|part| {
                part.get("text")
                    .and_then(Value::as_str)
                    .or_else(|| part.as_str())
            })
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

async fn openai_chat(
    State(runtime): State<AppState>,
    Json(body): Json<OpenAiChatRequest>,
) -> Result<Json<Value>, Response> {
    if body.stream.unwrap_or(false) {
        return Err(openai_error(
            StatusCode::BAD_REQUEST,
            "streaming is not supported on this endpoint; send stream=false or omit it",
            "stream_not_supported",
        ));
    }
    let config = runtime.config_snapshot().await;
    if !config.ai.enabled {
        return Err(openai_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "AI advisor is disabled on the hub (set [ai] enabled = true)",
            "ai_disabled",
        ));
    }
    if let Some(requested) = body
        .model
        .as_deref()
        .map(str::trim)
        .filter(|m| !m.is_empty())
    {
        let configured = config.ai.model.trim();
        if requested != configured && requested != "solar-energy-advisor" {
            return Err(openai_error(
                StatusCode::NOT_FOUND,
                format!(
                    "model '{requested}' is not available; use 'solar-energy-advisor' or '{}'",
                    configured
                ),
                "model_not_found",
            ));
        }
    }
    let question = body
        .messages
        .iter()
        .rev()
        .find(|message| message.role == "user")
        .map(|message| openai_message_text(&message.content))
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| {
            "Summarize the current energy state in one short paragraph and suggest the single most useful next action."
                .into()
        });
    let overview = runtime.overview().await;
    let devices = runtime.devices_snapshot().await;
    let mut context = AiClient::build_context(&overview, &devices, true);
    if let Ok(analysis) = analysis::build_analysis(&runtime.store, &config, &devices, &overview, 24)
    {
        context.push('\n');
        context.push_str(&analysis::analysis_summary(&analysis));
    }
    context.push_str(&pv::context(&runtime).await);
    let cached_settings = runtime.store.list_cached_settings().unwrap_or_default();
    if !cached_settings.is_empty() {
        context.push_str("\nCached device settings / Tuya DP snapshots:\n");
        for (id, snapshot) in cached_settings {
            context.push_str(&settings_snapshot_summary(&id, &snapshot));
        }
    }
    let client = AiClient::new(config.ai.clone());
    let answer = client
        .ask(&context, &question)
        .await
        .map_err(|e| openai_error(StatusCode::BAD_GATEWAY, e.to_string(), "upstream_error"))?;
    runtime.emit(
        "ai_ask",
        format!(
            "OpenAI-compatible chat answered ({} chars, model {})",
            answer.len(),
            config.ai.model
        ),
        Some(json!({"model": config.ai.model, "endpoint": "/v1/chat/completions"})),
    );
    let model = body
        .model
        .map(|m| m.trim().to_string())
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| config.ai.model.clone());
    let prompt_tokens = (context.len() + question.len()).div_ceil(4);
    let completion_tokens = answer.len().div_ceil(4);
    let created = chrono::Utc::now().timestamp();
    Ok(Json(json!({
        "id": format!("chatcmpl-{}", chrono::Utc::now().timestamp_millis()),
        "object": "chat.completion",
        "created": created,
        "model": model,
        "choices": [{
            "index": 0,
            "message": {"role": "assistant", "content": answer},
            "finish_reason": "stop"
        }],
        "usage": {
            "prompt_tokens": prompt_tokens,
            "completion_tokens": completion_tokens,
            "total_tokens": prompt_tokens + completion_tokens
        }
    })))
}

#[derive(Debug, Deserialize)]
struct AiAskBody {
    #[serde(default)]
    question: Option<String>,
    #[serde(default)]
    include_devices: Option<bool>,
}

async fn ai_ask(
    State(runtime): State<AppState>,
    Json(body): Json<AiAskBody>,
) -> Result<Json<Value>, ApiError> {
    let config = runtime.config_snapshot().await;
    if !config.ai.enabled {
        return Err(ApiError::bad_request(
            "AI advisor is disabled: set [ai] enabled = true in config.toml (or run `solarhub setup`)",
        ));
    }
    let question = body
        .question
        .filter(|q| !q.trim().is_empty())
        .unwrap_or_else(|| {
            "Summarize the current energy state in one short paragraph and suggest the single most useful next action.".into()
        });
    let include_devices = body.include_devices.unwrap_or(true);
    let overview = runtime.overview().await;
    let devices = if include_devices {
        runtime.devices_snapshot().await
    } else {
        Vec::new()
    };
    let mut context = AiClient::build_context(&overview, &devices, include_devices);
    context.push_str(&pv::context(&runtime).await);
    context.push_str(&knowledge::context(&question));
    let client = AiClient::new(config.ai.clone());
    let answer = client
        .ask(&context, &question)
        .await
        .map_err(|e| ApiError::bad_request(e.to_string()))?;
    runtime.emit(
        "ai_ask",
        format!(
            "AI advisor answered ({} chars, model {})",
            answer.len(),
            config.ai.model
        ),
        Some(json!({"model": config.ai.model})),
    );
    Ok(Json(json!({
        "answer": answer,
        "model": config.ai.model,
        "question": question,
        "metrics": overview.values.len(),
    })))
}

#[derive(Debug, Deserialize)]
struct AiChatMessage {
    #[serde(default)]
    role: String,
    #[serde(default)]
    content: String,
}

#[derive(Debug, Deserialize)]
struct AiChatBody {
    #[serde(default)]
    messages: Vec<AiChatMessage>,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    confirm: bool,
    #[serde(default)]
    client_errors: Vec<String>,
}

async fn ai_skills() -> Json<Value> {
    let skills: Vec<Value> = agent::AGENT_SKILLS
        .iter()
        .map(|skill| {
            json!({
                "id": skill.id,
                "name": skill.name,
                "description": skill.description,
                "content": skill.content,
            })
        })
        .collect();
    Json(json!({
        "skill": agent::AGENT_SKILL,
        "rules": agent::AGENT_RULES,
        "skills": skills,
        "modes": {
            "chat": "advisory conversation only; never executes commands",
            "agent": "plans and executes device commands, automation rules and UI requests through the hub safety gate after confirmation",
        },
        "templates": [
            "pv-surplus-boiler", "boiler-off-no-surplus", "ev-solar-16a",
            "ev-stop-low-soc", "smart-plugs-night-off", "notify-surplus"
        ],
        "endpoints": {
            "analysis": "/api/v1/ai/analysis?hours=72",
            "dataset": "/api/v1/ai/dataset?hours=168",
            "excel": "/api/v1/export/xlsx?hours=168",
            "pv_system": "/api/v1/pv/system",
            "knowledge": "/api/v1/ai/knowledge?q=optimizers",
            "report": "/api/v1/energy/report?hours=24&metrics=pv_power,load_power,grid_power,battery_soc",
        },
    }))
}

async fn ai_chat(
    State(runtime): State<AppState>,
    Json(body): Json<AiChatBody>,
) -> Result<Json<Value>, ApiError> {
    let config = runtime.config_snapshot().await;
    let mode = if body.mode.as_deref() == Some("agent") {
        "agent"
    } else {
        "chat"
    };
    if mode == "chat" && !config.ai.enabled {
        return Err(ApiError::bad_request(
            "AI advisor is disabled: set [ai] enabled = true in config.toml (or run `solarhub setup`)",
        ));
    }
    let mut messages: Vec<AiChatMessage> = body
        .messages
        .into_iter()
        .filter(|m| !m.content.trim().is_empty() && (m.role == "user" || m.role == "assistant"))
        .collect();
    if let Some(extra) = body.message.filter(|m| !m.trim().is_empty()) {
        let duplicate = messages
            .last()
            .is_some_and(|m| m.role == "user" && m.content.trim() == extra.trim());
        if !duplicate {
            messages.push(AiChatMessage {
                role: "user".into(),
                content: extra,
            });
        }
    }
    let Some(last_user) = messages
        .iter()
        .rev()
        .find(|m| m.role == "user")
        .map(|m| m.content.trim().to_string())
    else {
        return Err(ApiError::bad_request("a user message is required"));
    };

    let overview = runtime.overview().await;
    let devices = runtime.devices_snapshot().await;
    let rules = runtime.rules_snapshot().await;
    let mut actions: Vec<Value> = Vec::new();
    let mut results: Vec<String> = Vec::new();
    let mut needs_confirmation = false;
    let optimize_requested = agent::wants_optimization(&last_user);
    let lowered = agent::normalize(&last_user);
    let analysis_hours =
        if lowered.contains("7d") || lowered.contains("tyzden") || lowered.contains("week") {
            168
        } else if lowered.contains("30d") || lowered.contains("mesiac") || lowered.contains("month")
        {
            720
        } else if optimize_requested {
            72
        } else {
            24
        };
    let analysis =
        analysis::build_analysis(&runtime.store, &config, &devices, &overview, analysis_hours).ok();

    if mode == "agent" {
        for intent in agent::plan(&last_user, &devices, &rules) {
            match intent {
                agent::Intent::Ui {
                    action,
                    device_id,
                    device_name,
                    value,
                    reason,
                } => {
                    actions.push(json!({
                        "type": "ui",
                        "action": action,
                        "device_id": device_id,
                        "device": device_name,
                        "value": value,
                        "reason": reason,
                        "status": "ready",
                    }));
                }
                agent::Intent::Command {
                    device_id,
                    device_name,
                    command,
                    value,
                    reason,
                } => {
                    if !body.confirm {
                        needs_confirmation = true;
                        actions.push(json!({
                            "type": "command",
                            "device_id": device_id,
                            "device": device_name,
                            "command": command,
                            "value": value,
                            "reason": reason,
                            "status": "proposed",
                        }));
                        continue;
                    }
                    let result = runtime
                        .execute_command(CommandRequest {
                            device_id: device_id.clone(),
                            command: command.clone(),
                            params: json!({"value": value}),
                            requested_by: Some("ai-agent".into()),
                            confirm: true,
                            idempotency_key: None,
                        })
                        .await;
                    match result {
                        Ok(res) => {
                            let outcome = format!("{:?}", res.outcome).to_lowercase();
                            results.push(format!(
                                "{}: {} = {} -> {} ({})",
                                device_name, command, value, outcome, res.message
                            ));
                            actions.push(json!({
                                "type": "command",
                                "device_id": device_id,
                                "device": device_name,
                                "command": command,
                                "value": value,
                                "reason": reason,
                                "status": "done",
                                "outcome": outcome,
                                "message": res.message,
                                "readback": res.readback,
                            }));
                        }
                        Err(error) => {
                            results.push(format!("{}: {} failed -> {error}", device_name, command));
                            actions.push(json!({
                                "type": "command",
                                "device_id": device_id,
                                "device": device_name,
                                "command": command,
                                "value": value,
                                "reason": reason,
                                "status": "failed",
                                "error": error,
                            }));
                        }
                    }
                }
                agent::Intent::SaveRule { rule, reason } => {
                    if !body.confirm {
                        needs_confirmation = true;
                        actions.push(json!({
                            "type": "rule",
                            "rule": rule,
                            "reason": reason,
                            "status": "proposed",
                        }));
                        continue;
                    }
                    let rule_id = rule.id.clone();
                    match runtime.save_rule(rule.clone()).await {
                        Ok(_) => {
                            results.push(format!(
                                "rule '{rule_id}' saved ({}): {}",
                                reason, rule.when
                            ));
                            actions.push(json!({
                                "type": "rule",
                                "rule": rule,
                                "reason": reason,
                                "status": "done",
                                "message": format!("rule '{rule_id}' saved"),
                            }));
                        }
                        Err(error) => {
                            results.push(format!("rule '{rule_id}' failed: {error}"));
                            actions.push(json!({
                                "type": "rule",
                                "rule": rule,
                                "reason": reason,
                                "status": "failed",
                                "error": error,
                            }));
                        }
                    }
                }
            }
        }
    }

    if mode == "agent"
        && optimize_requested
        && let Some(analysis) = &analysis
    {
        for rec in analysis.recommendations.iter().take(6) {
            actions.push(json!({
                "type": "schedule",
                "id": rec.id,
                "priority": rec.priority,
                "title": rec.title,
                "detail": rec.detail,
                "window": rec.window,
                "template": rec.template,
                "status": "info",
            }));
        }
        let existing_rule_ids: Vec<String> = rules.iter().map(|r| r.id.clone()).collect();
        let mut proposed_rule_ids: Vec<String> = Vec::new();
        for rec in &analysis.recommendations {
            let Some(rule) = &rec.rule else { continue };
            if proposed_rule_ids.contains(&rule.id) || existing_rule_ids.contains(&rule.id) {
                continue;
            }
            proposed_rule_ids.push(rule.id.clone());
            if !body.confirm {
                needs_confirmation = true;
                actions.push(json!({
                    "type": "rule",
                    "rule": rule,
                    "reason": format!("recommended by optimization analysis: {}", rec.title),
                    "status": "proposed",
                }));
                continue;
            }
            let rule_id = rule.id.clone();
            match runtime.save_rule(rule.clone()).await {
                Ok(_) => {
                    results.push(format!("rule '{rule_id}' saved: {}", rule.when));
                    actions.push(json!({
                        "type": "rule",
                        "rule": rule,
                        "reason": format!("recommended by optimization analysis: {}", rec.title),
                        "status": "done",
                        "message": format!("rule '{rule_id}' saved"),
                    }));
                }
                Err(error) => {
                    results.push(format!("rule '{rule_id}' failed: {error}"));
                    actions.push(json!({
                        "type": "rule",
                        "rule": rule,
                        "reason": format!("recommended by optimization analysis: {}", rec.title),
                        "status": "failed",
                        "error": error,
                    }));
                }
            }
        }
    }

    let mut context = AiClient::build_context(&overview, &devices, true);
    if let Some(analysis) = &analysis {
        context.push('\n');
        context.push_str(&analysis::analysis_summary(analysis));
    }
    context.push_str(&pv::context(&runtime).await);
    context.push_str(&knowledge::context(&last_user));
    context
        .push_str("\nCached device settings / Tuya DP snapshots (last read via settings API):\n");
    let cached_settings = runtime.store.list_cached_settings().unwrap_or_default();
    if cached_settings.is_empty() {
        context
            .push_str("- none cached yet (open device settings once to cache Deye/TOU/Tuya DPs)\n");
    } else {
        let mut ids: Vec<&String> = cached_settings.keys().collect();
        ids.sort();
        for id in ids {
            if let Some(snapshot) = cached_settings.get(id) {
                context.push_str(&settings_snapshot_summary(id, snapshot));
            }
        }
    }
    context.push_str("\nAutomation rules:\n");
    if rules.is_empty() {
        context.push_str("- none yet\n");
    }
    for rule in &rules {
        context.push_str(&format!(
            "- {} ({}) enabled={} dry_run={} when=\"{}\"\n",
            rule.id, rule.name, rule.enabled, rule.dry_run, rule.when
        ));
    }
    if !results.is_empty() {
        context.push_str("\nAgent action results:\n");
        for result in &results {
            context.push_str(&format!("- {result}\n"));
        }
    }
    if needs_confirmation {
        context
            .push_str("\nThe planned actions below are waiting for explicit user confirmation.\n");
    }
    context.push_str("\nRecent hub logs (newest first):\n");
    let recent_logs = crate::logs::snapshot(30, None, None);
    if recent_logs.is_empty() {
        context.push_str("- none\n");
    }
    for entry in &recent_logs {
        let msg: String = entry.message.chars().take(220).collect();
        let fields: String = entry.fields.chars().take(120).collect();
        context.push_str(&format!(
            "- {} [{}] {} {} {}\n",
            entry.ts.to_rfc3339(),
            entry.level,
            msg,
            fields,
            entry.target
        ));
    }
    let recent_events = runtime.store.list_events(15).unwrap_or_default();
    context.push_str("\nRecent hub events (newest first):\n");
    if recent_events.is_empty() {
        context.push_str("- none\n");
    }
    for event in &recent_events {
        let msg: String = event.message.chars().take(200).collect();
        context.push_str(&format!(
            "- {} [{}] {}\n",
            event.ts.to_rfc3339(),
            event.kind,
            msg
        ));
    }
    let recent_commands = runtime.store.list_commands(15).unwrap_or_default();
    context.push_str("\nRecent command audit (newest first):\n");
    if recent_commands.is_empty() {
        context.push_str("- none\n");
    }
    for cmd in &recent_commands {
        let msg: String = cmd.message.chars().take(160).collect();
        context.push_str(&format!(
            "- {} {} {} -> {} ({})\n",
            cmd.ts.to_rfc3339(),
            cmd.device_id,
            cmd.command,
            cmd.outcome,
            msg
        ));
    }
    if !body.client_errors.is_empty() {
        context.push_str("\nRecent UI/API errors reported by the user's browser (newest first):\n");
        for err in body.client_errors.iter().take(10) {
            let short: String = err.chars().take(300).collect();
            context.push_str(&format!("- {short}\n"));
        }
    }
    context.push_str(
        "\nAnswer in the user's language. Be concise, use units, ground answers in the telemetry above, and suggest one concrete next step or follow-up question.",
    );
    let system_prompt = agent::system_prompt(&config.ai.system_prompt);
    let mut api_messages: Vec<Value> = vec![json!({
        "role": "system",
        "content": format!("{system_prompt}\n\n{context}")
    })];
    for message in messages.iter().rev().take(12).rev() {
        api_messages.push(json!({"role": message.role, "content": message.content}));
    }
    let client = AiClient::new(config.ai.clone());
    let schedule_lines: Vec<String> = actions
        .iter()
        .filter(|a| a.get("type").and_then(Value::as_str) == Some("schedule"))
        .map(|a| {
            format!(
                "{}: {}{}",
                a.get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("Recommendation"),
                a.get("detail").and_then(Value::as_str).unwrap_or(""),
                a.get("window")
                    .and_then(Value::as_str)
                    .map(|w| format!(" [window: {w}]"))
                    .unwrap_or_default()
            )
        })
        .collect();
    let answer = if !config.ai.enabled {
        if !results.is_empty() {
            format!(
                "AI advisor is disabled; executed actions:\n- {}",
                results.join("\n- ")
            )
        } else if !schedule_lines.is_empty() {
            format!(
                "AI advisor is disabled. Deterministic optimization plan{}:\n- {}",
                if needs_confirmation {
                    " (rules waiting for confirmation)"
                } else {
                    ""
                },
                schedule_lines.join("\n- ")
            )
        } else if actions
            .iter()
            .any(|a| a.get("status").and_then(Value::as_str) == Some("proposed"))
        {
            "AI advisor is disabled. Planned actions are waiting for confirmation (Confirm & run)."
                .to_string()
        } else if actions
            .iter()
            .any(|a| a.get("type").and_then(Value::as_str) == Some("ui"))
        {
            "AI advisor is disabled; UI actions were applied.".to_string()
        } else {
            return Err(ApiError::bad_request(
                "AI advisor is disabled: set [ai] enabled = true in config.toml (or run `solarhub setup`)",
            ));
        }
    } else {
        match client.chat(api_messages).await {
            Ok(answer) => {
                if results.is_empty() {
                    answer
                } else {
                    format!("{answer}\n\nExecuted actions:\n- {}", results.join("\n- "))
                }
            }
            Err(error) => {
                if actions.is_empty() {
                    return Err(ApiError::bad_request(error.to_string()));
                }
                if results.is_empty() {
                    format!(
                        "AI response failed ({error}). Planned actions are waiting for confirmation or are ready."
                    )
                } else {
                    format!(
                        "AI response failed ({error}).\n\nExecuted actions:\n- {}",
                        results.join("\n- ")
                    )
                }
            }
        }
    };
    runtime.emit(
        "ai_chat",
        format!(
            "AI {mode} answered ({} chars, {} action(s))",
            answer.len(),
            actions.len()
        ),
        Some(json!({
            "mode": mode,
            "model": config.ai.model,
            "actions": actions.len(),
            "needs_confirmation": needs_confirmation,
        })),
    );
    Ok(Json(json!({
        "answer": answer,
        "analysis_hours": analysis_hours,
        "optimization": analysis.as_ref().map(|a| json!({
            "totals": &a.totals,
            "peak_pv_window": &a.peak_pv_window,
            "recommendations": &a.recommendations,
        })),
        "mode": mode,
        "model": config.ai.model,
        "actions": actions,
        "needs_confirmation": needs_confirmation,
    })))
}

fn loopback_base(host: &str, port: u16) -> String {
    let host = match host.trim() {
        "" | "0.0.0.0" => "127.0.0.1".to_string(),
        "::" | "[::]" => "[::1]".to_string(),
        h if h.contains(':') && !h.starts_with('[') => format!("[{h}]"),
        h => h.to_string(),
    };
    format!("http://{host}:{port}")
}

async fn mcp_http(State(runtime): State<AppState>, Json(message): Json<Value>) -> Response {
    let config = runtime.config_snapshot().await;
    // Never take the address from the request: a forged Host header would make
    // the hub send its own API token to another server.
    let base = loopback_base(&config.hub.host, config.hub.port);
    let audit_dir = runtime
        .config_path()
        .map(|path| crate::agent_cli::data_dir_for(&path));
    let server = McpServer::new(&base, &config.hub.api_token).with_audit(audit_dir);
    match server.handle_message(&message).await {
        Some(envelope) => Json(envelope).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    }
}

async fn ws_telemetry(State(runtime): State<AppState>, ws: WebSocketUpgrade) -> Response {
    ws.on_upgrade(move |socket| handle_socket(socket, runtime))
}

async fn handle_socket(mut socket: WebSocket, runtime: AppState) {
    let mut receiver = runtime.subscribe();
    let hello = json!({"kind": "hello", "message": "solarhub telemetry stream"});
    if socket
        .send(Message::Text(hello.to_string().into()))
        .await
        .is_err()
    {
        return;
    }
    loop {
        tokio::select! {
            event = receiver.recv() => {
                match event {
                    Ok(event) => {
                        let text = serde_json::to_string(&event).unwrap_or_default();
                        if socket.send(Message::Text(text.into())).await.is_err() {
                            break;
                        }
                    }
                    Err(broadcast_error) => {
                        if matches!(broadcast_error, tokio::sync::broadcast::error::RecvError::Closed) {
                            break;
                        }
                    }
                }
            }
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Err(_)) => break,
                    _ => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{constant_time_eq, host_is_direct, loopback_base, same_origin};
    use axum::http::{HeaderMap, HeaderValue, header};

    #[test]
    fn rebinding_hosts_are_refused_and_direct_hosts_pass() {
        for ok in [
            "127.0.0.1:8787",
            "localhost:8787",
            "[::1]:8787",
            "192.168.1.5",
            "LOCALHOST",
            "solarhub.lan:80",
        ] {
            assert!(host_is_direct(ok, "solarhub.lan"), "{ok}");
        }
        for bad in [
            "evil.example:8787",
            "127.0.0.1.evil.example",
            "localhost.evil.example:8787",
        ] {
            assert!(!host_is_direct(bad, "127.0.0.1"), "{bad}");
        }
    }

    #[test]
    fn cross_site_origin_is_detected() {
        let mut headers = HeaderMap::new();
        headers.insert(header::HOST, HeaderValue::from_static("127.0.0.1:8787"));
        assert!(same_origin(&headers));
        headers.insert(
            header::ORIGIN,
            HeaderValue::from_static("http://127.0.0.1:8787"),
        );
        assert!(same_origin(&headers));
        headers.insert(
            header::ORIGIN,
            HeaderValue::from_static("https://evil.example"),
        );
        assert!(!same_origin(&headers));
    }

    #[test]
    fn mcp_base_ignores_request_host() {
        assert_eq!(loopback_base("0.0.0.0", 8787), "http://127.0.0.1:8787");
        assert_eq!(loopback_base("127.0.0.1", 9000), "http://127.0.0.1:9000");
        assert_eq!(loopback_base("::", 1), "http://[::1]:1");
    }

    #[test]
    fn bearer_compare_is_constant_time_equivalent() {
        assert!(constant_time_eq(b"Bearer abc", b"Bearer abc"));
        assert!(!constant_time_eq(b"Bearer abc", b"Bearer abd"));
        assert!(!constant_time_eq(b"Bearer abc", b"Bearer abcd"));
    }
}
