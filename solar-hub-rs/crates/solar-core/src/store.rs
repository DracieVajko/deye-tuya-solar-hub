use crate::config::RuleConfig;
use crate::error::{CoreError, Result};
use crate::metric::{CanonicalMetric, MetricUnit};
use crate::model::{CommandOutcome, Device, DeviceKind, Measurement, Quality, SourceKind};
use chrono::{DateTime, TimeZone, Utc};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::str::FromStr;
use std::sync::{Arc, Mutex, MutexGuard};

const SCHEMA: &str = include_str!("schema.sql");

/// A single latest value with its provenance.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetricReading {
    pub value: f64,
    pub unit: String,
    pub ts: DateTime<Utc>,
    pub device_id: String,
    pub source: String,
    pub quality: String,
    pub stale: bool,
}

/// Latest known energy state, one entry per canonical metric.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EnergyOverview {
    /// Canonical (best) reading per metric, kept for single-value widgets and
    /// the legacy `values["<metric>"]` API.
    pub values: BTreeMap<String, MetricReading>,
    /// Latest readings per device and metric, keyed `device_id -> metric ->
    /// reading`. Multiple devices reporting the same canonical metric (for
    /// example two inverters both publishing `power`) no longer overwrite each
    /// other here (H4).
    pub per_device: BTreeMap<String, BTreeMap<String, MetricReading>>,
    pub updated_at: Option<DateTime<Utc>>,
    pub stale_metrics: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryPoint {
    pub ts: DateTime<Utc>,
    pub value: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandRecord {
    pub id: i64,
    pub device_id: String,
    pub command: String,
    pub params: String,
    pub requested_by: Option<String>,
    pub outcome: String,
    pub message: String,
    pub ts: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventRecord {
    pub id: i64,
    pub ts: DateTime<Utc>,
    pub level: String,
    pub kind: String,
    pub message: String,
    pub data: Option<String>,
}

/// SQLite backed storage. The connection is guarded by a mutex; calls are
/// short and the hub runs them on a blocking thread.
#[derive(Clone)]
pub struct Store {
    conn: Arc<Mutex<Connection>>,
}

impl Store {
    fn conn(&self) -> Result<MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|_| CoreError::Storage("store mutex poisoned".into()))
    }

    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|e| {
                crate::error::CoreError::Storage(format!("cannot create {}: {e}", parent.display()))
            })?;
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        let store = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        store.migrate()?;
        Ok(store)
    }

    pub fn open_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let store = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        store.migrate()?;
        Ok(store)
    }

    pub fn migrate(&self) -> Result<()> {
        let conn = self.conn()?;
        conn.execute_batch(SCHEMA)?;
        Ok(())
    }

    pub fn upsert_device(&self, device: &Device) -> Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "INSERT INTO devices (id, name, kind, manufacturer, model, firmware, room, online, last_seen)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name, kind = excluded.kind,
                manufacturer = COALESCE(excluded.manufacturer, devices.manufacturer),
                model = COALESCE(excluded.model, devices.model),
                firmware = COALESCE(excluded.firmware, devices.firmware),
                room = COALESCE(excluded.room, devices.room),
                online = excluded.online, last_seen = excluded.last_seen",
            params![
                device.id,
                device.name,
                device.kind.as_str(),
                device.manufacturer,
                device.model,
                device.firmware,
                device.room,
                device.online as i64,
                device.last_seen.map(to_millis),
            ],
        )?;
        Ok(())
    }

    pub fn list_devices(&self) -> Result<Vec<Device>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, name, kind, manufacturer, model, firmware, room, online, last_seen
             FROM devices ORDER BY name",
        )?;
        let rows = stmt.query_map([], |row| {
            let kind: String = row.get(2)?;
            Ok(Device {
                id: row.get(0)?,
                name: row.get(1)?,
                kind: DeviceKind::Other(kind),
                manufacturer: row.get(3)?,
                model: row.get(4)?,
                firmware: row.get(5)?,
                room: row.get(6)?,
                capabilities: Vec::new(),
                online: row.get::<_, i64>(7)? != 0,
                last_seen: row.get::<_, Option<i64>>(8)?.map(from_millis),
                role: None,
                icon: None,
                controls: Vec::new(),
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn insert_measurements(&self, measurements: &[Measurement]) -> Result<()> {
        if measurements.is_empty() {
            return Ok(());
        }
        let mut conn = self.conn()?;
        let tx = conn.transaction()?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO measurements (device_id, metric, value, unit, ts, source, quality, source_metric)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            )?;
            for m in measurements {
                let ts_ms = to_millis(m.ts);
                let exists: bool = tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM measurements WHERE device_id=?1 AND metric=?2 AND ts=?3 AND source=?4 AND value=?5)",
                    params![m.device_id, m.metric.as_str(), ts_ms, m.source.as_str(), m.value],
                    |row| row.get(0),
                )?;
                if exists {
                    continue;
                }
                stmt.execute(params![
                    m.device_id,
                    m.metric.as_str(),
                    m.value,
                    m.unit.as_str(),
                    ts_ms,
                    m.source.as_str(),
                    format!("{:?}", m.quality).to_lowercase(),
                    m.source_metric,
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn latest_for_device(&self, device_id: &str) -> Result<Vec<Measurement>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT device_id, metric, value, unit, ts, source, quality, source_metric
             FROM latest_measurements WHERE device_id = ?1",
        )?;
        let rows = stmt.query_map([device_id], row_to_measurement)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn latest_all(&self) -> Result<Vec<Measurement>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT device_id, metric, value, unit, ts, source, quality, source_metric
             FROM latest_measurements",
        )?;
        let rows = stmt.query_map([], row_to_measurement)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn overview(&self, stale_after_secs: i64) -> Result<EnergyOverview> {
        let latest = self.latest_all()?;
        let device_kinds: std::collections::HashMap<String, String> = self
            .list_devices()?
            .into_iter()
            .map(|d| (d.id, d.kind.as_str().to_string()))
            .collect();
        let device_roles = self.list_device_roles()?;
        let now = Utc::now();
        let mut values: BTreeMap<String, MetricReading> = BTreeMap::new();
        let mut per_device: BTreeMap<String, BTreeMap<String, MetricReading>> = BTreeMap::new();
        for m in latest {
            // Small Tuya devices (battery testers, cameras, toys) also report a
            // battery percentage; it must not overwrite the home battery SOC.
            if m.metric == CanonicalMetric::BatterySoc
                && device_kinds.get(&m.device_id).map(String::as_str) == Some("tuya_device")
                && device_roles.get(&m.device_id).map(String::as_str) != Some("battery")
            {
                continue;
            }
            let stale = (now - m.ts).num_seconds() > stale_after_secs;
            let key = m.metric.as_str().to_string();
            let reading = MetricReading {
                value: m.value,
                unit: m.unit.as_str().to_string(),
                ts: m.ts,
                device_id: m.device_id.clone(),
                source: m.source.as_str().to_string(),
                quality: format!("{:?}", m.quality).to_lowercase(),
                stale,
            };
            // Per-device copy: readings from different devices never collide (H4).
            per_device
                .entry(m.device_id.clone())
                .or_default()
                .insert(key.clone(), reading.clone());
            // Canonical copy: best reading across devices for single-value widgets.
            match values.get(&key) {
                Some(existing) if !better_reading(existing, &reading) => {}
                _ => {
                    values.insert(key, reading);
                }
            }
        }
        let stale_metrics = values
            .iter()
            .filter(|(_, reading)| reading.stale)
            .map(|(key, _)| key.clone())
            .collect();
        let updated_at = values.values().map(|r| r.ts).max();
        Ok(EnergyOverview {
            values,
            per_device,
            updated_at,
            stale_metrics,
        })
    }

    pub fn history(
        &self,
        device_id: Option<&str>,
        metric: &str,
        from: Option<DateTime<Utc>>,
        to: Option<DateTime<Utc>>,
        limit: u32,
    ) -> Result<Vec<HistoryPoint>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT ts, AVG(value) AS value FROM measurements
             WHERE metric = ?1
               AND (?2 IS NULL OR device_id = ?2)
               AND (
                    ?2 IS NOT NULL OR ?1 != 'battery_soc'
                    OR device_id NOT IN (SELECT id FROM devices WHERE kind = 'tuya_device')
                    OR device_id IN (SELECT device_id FROM device_roles WHERE role = 'battery')
               )
               AND (?3 IS NULL OR ts >= ?3)
               AND (?4 IS NULL OR ts <= ?4)
             GROUP BY ts
             ORDER BY ts DESC LIMIT ?5",
        )?;
        let rows = stmt.query_map(
            params![
                metric,
                device_id,
                from.map(to_millis),
                to.map(to_millis),
                limit
            ],
            |row| {
                Ok(HistoryPoint {
                    ts: from_millis(row.get(0)?),
                    value: row.get(1)?,
                })
            },
        )?;
        let mut out: Vec<HistoryPoint> = Vec::new();
        for row in rows {
            out.push(row?);
        }
        out.reverse();
        Ok(out)
    }

    /// Hourly aggregates for dashboards.
    pub fn history_hourly(&self, metric: &str, hours: u32) -> Result<Vec<HistoryPoint>> {
        let conn = self.conn()?;
        let since = to_millis(Utc::now() - chrono::Duration::hours(hours as i64));
        let mut stmt = conn.prepare(
            "SELECT (ts / 3600000) * 3600000 AS bucket, AVG(value)
             FROM measurements WHERE metric = ?1 AND ts >= ?2
             GROUP BY bucket ORDER BY bucket",
        )?;
        let rows = stmt.query_map(params![metric, since], |row| {
            Ok(HistoryPoint {
                ts: from_millis(row.get(0)?),
                value: row.get(1)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_command(
        &self,
        device_id: &str,
        command: &str,
        params: &str,
        requested_by: Option<&str>,
        outcome: CommandOutcome,
        message: &str,
        idempotency_key: Option<&str>,
    ) -> Result<i64> {
        let conn = self.conn()?;
        conn.execute(
            "INSERT INTO commands (device_id, command, params, requested_by, outcome, message, idempotency_key, ts)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                device_id,
                command,
                params,
                requested_by,
                outcome_str(outcome),
                message,
                idempotency_key,
                to_millis(Utc::now()),
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn find_command_by_key(&self, key: &str) -> Result<Option<CommandRecord>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, device_id, command, params, requested_by, outcome, message, ts
             FROM commands WHERE idempotency_key = ?1",
        )?;
        let row = stmt.query_row([key], row_to_command).optional()?;
        Ok(row)
    }

    pub fn list_commands(&self, limit: u32) -> Result<Vec<CommandRecord>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, device_id, command, params, requested_by, outcome, message, ts
             FROM commands ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map([limit], row_to_command)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn add_event(
        &self,
        level: &str,
        kind: &str,
        message: &str,
        data: Option<&str>,
    ) -> Result<i64> {
        let conn = self.conn()?;
        conn.execute(
            "INSERT INTO events (ts, level, kind, message, data) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![to_millis(Utc::now()), level, kind, message, data],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn list_events(&self, limit: u32) -> Result<Vec<EventRecord>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, ts, level, kind, message, data FROM events ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map([limit], |row| {
            Ok(EventRecord {
                id: row.get(0)?,
                ts: from_millis(row.get(1)?),
                level: row.get(2)?,
                kind: row.get(3)?,
                message: row.get(4)?,
                data: row.get(5)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    // --- Custom rules / optimisation policies -------------------------------

    pub fn list_custom_rules(&self) -> Result<Vec<RuleConfig>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare("SELECT config_json FROM custom_rules ORDER BY updated_at")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for row in rows {
            let text = row?;
            if let Ok(rule) = serde_json::from_str::<RuleConfig>(&text) {
                out.push(rule);
            }
        }
        Ok(out)
    }

    pub fn save_custom_rule(&self, rule: &RuleConfig) -> Result<()> {
        let conn = self.conn()?;
        let json = serde_json::to_string(rule)?;
        conn.execute(
            "INSERT INTO custom_rules (id, config_json, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(id) DO UPDATE SET config_json = excluded.config_json, updated_at = excluded.updated_at",
            params![rule.id, json, to_millis(Utc::now())],
        )?;
        Ok(())
    }

    pub fn delete_custom_rule(&self, id: &str) -> Result<bool> {
        let conn = self.conn()?;
        let changed = conn.execute("DELETE FROM custom_rules WHERE id = ?1", [id])?;
        Ok(changed > 0)
    }

    /// Set (or clear, when `role` is None/empty) a device's semantic role.
    pub fn set_device_role(&self, device_id: &str, role: Option<&str>) -> Result<()> {
        let conn = self.conn()?;
        match role.map(str::trim).filter(|r| !r.is_empty()) {
            Some(role) => {
                conn.execute(
                    "INSERT INTO device_roles (device_id, role, updated_at)
                     VALUES (?1, ?2, ?3)
                     ON CONFLICT(device_id) DO UPDATE SET
                        role = excluded.role, updated_at = excluded.updated_at",
                    params![device_id, role, Utc::now().timestamp_millis()],
                )?;
            }
            None => {
                conn.execute(
                    "DELETE FROM device_roles WHERE device_id = ?1",
                    params![device_id],
                )?;
            }
        }
        Ok(())
    }

    pub fn list_device_roles(&self) -> Result<HashMap<String, String>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare("SELECT device_id, role FROM device_roles")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut out = HashMap::new();
        for row in rows {
            let (id, role) = row?;
            out.insert(id, role);
        }
        Ok(out)
    }

    pub fn set_device_room(&self, device_id: &str, room: Option<&str>) -> Result<()> {
        let conn = self.conn()?;
        match room.map(str::trim).filter(|r| !r.is_empty()) {
            Some(room) => {
                conn.execute(
                    "INSERT INTO device_rooms (device_id, room, updated_at) VALUES (?1, ?2, ?3)
                     ON CONFLICT(device_id) DO UPDATE SET room = excluded.room, updated_at = excluded.updated_at",
                    params![device_id, room, to_millis(Utc::now())],
                )?;
            }
            None => {
                conn.execute(
                    "DELETE FROM device_rooms WHERE device_id = ?1",
                    params![device_id],
                )?;
            }
        }
        Ok(())
    }

    pub fn set_device_icon(&self, device_id: &str, icon: Option<&str>) -> Result<()> {
        let conn = self.conn()?;
        match icon.map(str::trim).filter(|i| !i.is_empty()) {
            Some(icon) => {
                conn.execute(
                    "INSERT INTO device_icons (device_id, icon, updated_at) VALUES (?1, ?2, ?3)
                     ON CONFLICT(device_id) DO UPDATE SET icon = excluded.icon, updated_at = excluded.updated_at",
                    params![device_id, icon, to_millis(Utc::now())],
                )?;
            }
            None => {
                conn.execute(
                    "DELETE FROM device_icons WHERE device_id = ?1",
                    params![device_id],
                )?;
            }
        }
        Ok(())
    }

    pub fn list_device_icons(&self) -> Result<HashMap<String, String>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare("SELECT device_id, icon FROM device_icons")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut out = HashMap::new();
        for row in rows {
            let (id, icon) = row?;
            out.insert(id, icon);
        }
        Ok(out)
    }

    pub fn list_device_rooms(&self) -> Result<HashMap<String, String>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare("SELECT device_id, room FROM device_rooms")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut out = HashMap::new();
        for row in rows {
            let (id, room) = row?;
            out.insert(id, room);
        }
        Ok(out)
    }

    /// Persist the latest settings/DP snapshot for a device so AI analysis
    /// and exports do not need extra cloud requests.
    pub fn cache_device_settings(&self, device_id: &str, data: &serde_json::Value) -> Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "INSERT INTO device_settings_cache (device_id, data, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(device_id) DO UPDATE SET data = excluded.data, updated_at = excluded.updated_at",
            params![device_id, serde_json::to_string(data)?, to_millis(Utc::now())],
        )?;
        Ok(())
    }

    pub fn list_cached_settings(&self) -> Result<HashMap<String, serde_json::Value>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare("SELECT device_id, data FROM device_settings_cache")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut out = HashMap::new();
        for row in rows {
            let (id, raw) = row?;
            if let Ok(value) = serde_json::from_str(&raw) {
                out.insert(id, value);
            }
        }
        Ok(out)
    }

    pub fn list_measurements_between(
        &self,
        from: Option<DateTime<Utc>>,
        to: Option<DateTime<Utc>>,
        limit: u32,
    ) -> Result<Vec<Measurement>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT device_id, metric, value, unit, ts, source, quality, source_metric
             FROM measurements
             WHERE (?1 IS NULL OR ts >= ?1) AND (?2 IS NULL OR ts <= ?2)
             ORDER BY ts ASC, id ASC LIMIT ?3",
        )?;
        let rows = stmt.query_map(
            params![from.map(to_millis), to.map(to_millis), limit],
            row_to_measurement,
        )?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn prune(&self, retention_days: u32) -> Result<usize> {
        let conn = self.conn()?;
        let cutoff = to_millis(Utc::now() - chrono::Duration::days(retention_days as i64));
        let deleted = conn.execute("DELETE FROM measurements WHERE ts < ?1", [cutoff])?;
        conn.execute("DELETE FROM events WHERE ts < ?1", [cutoff])?;
        conn.execute("DELETE FROM commands WHERE ts < ?1", [cutoff])?;
        Ok(deleted)
    }
}

fn outcome_str(outcome: CommandOutcome) -> &'static str {
    match outcome {
        CommandOutcome::Executed => "executed",
        CommandOutcome::DryRun => "dry_run",
        CommandOutcome::Rejected => "rejected",
        CommandOutcome::Unsupported => "unsupported",
        CommandOutcome::Failed => "failed",
        CommandOutcome::Unknown => "unknown",
    }
}

/// Prefer a fresh local value over a fresh cloud value; among equal sources
/// the newest wins. Stale values always lose to fresh ones.
fn better_reading(existing: &MetricReading, candidate: &MetricReading) -> bool {
    match (existing.stale, candidate.stale) {
        (false, true) => false,
        (true, false) => true,
        _ => {
            let existing_priority = source_priority(&existing.source);
            let candidate_priority = source_priority(&candidate.source);
            if candidate_priority != existing_priority {
                candidate_priority > existing_priority
            } else {
                candidate.ts >= existing.ts
            }
        }
    }
}

fn source_priority(source: &str) -> u8 {
    match source {
        "local" => 4,
        "mqtt" | "http" | "simulated" => 3,
        "cloud" => 2,
        "cache" => 1,
        _ => 0,
    }
}

fn row_to_measurement(row: &rusqlite::Row<'_>) -> rusqlite::Result<Measurement> {
    let metric: String = row.get(1)?;
    let source: String = row.get(5)?;
    let quality: String = row.get(6)?;
    let unit_text: String = row.get::<_, Option<String>>(3)?.unwrap_or_default();
    let unit = match unit_text.as_str() {
        "W" => MetricUnit::Watt,
        "Wh" => MetricUnit::WattHour,
        "kWh" => MetricUnit::KilowattHour,
        "V" => MetricUnit::Volt,
        "A" => MetricUnit::Ampere,
        "%" => MetricUnit::Percent,
        "°C" => MetricUnit::Celsius,
        "Hz" => MetricUnit::Hertz,
        "s" => MetricUnit::Second,
        "enum" => MetricUnit::Enum,
        "bool" => MetricUnit::Boolean,
        "dBm" => MetricUnit::Rssi,
        _ => MetricUnit::None,
    };
    Ok(Measurement {
        device_id: row.get(0)?,
        metric: CanonicalMetric::from_str(&metric).unwrap_or(CanonicalMetric::Other),
        value: row.get(2)?,
        unit,
        ts: from_millis(row.get(4)?),
        source: match source.as_str() {
            "cloud" => SourceKind::Cloud,
            "mqtt" => SourceKind::Mqtt,
            "http" => SourceKind::Http,
            "simulated" => SourceKind::Simulated,
            "cache" => SourceKind::Cache,
            _ => SourceKind::Local,
        },
        quality: match quality.as_str() {
            "stale" => Quality::Stale,
            "estimated" => Quality::Estimated,
            "bad" => Quality::Bad,
            _ => Quality::Good,
        },
        source_metric: row.get(7)?,
    })
}

fn row_to_command(row: &rusqlite::Row<'_>) -> rusqlite::Result<CommandRecord> {
    Ok(CommandRecord {
        id: row.get(0)?,
        device_id: row.get(1)?,
        command: row.get(2)?,
        params: row.get(3)?,
        requested_by: row.get(4)?,
        outcome: row.get(5)?,
        message: row.get(6)?,
        ts: from_millis(row.get(7)?),
    })
}

fn to_millis(ts: DateTime<Utc>) -> i64 {
    ts.timestamp_millis()
}

fn from_millis(ms: i64) -> DateTime<Utc> {
    Utc.timestamp_millis_opt(ms)
        .single()
        .unwrap_or_else(Utc::now)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Measurement {
        Measurement::new("dev1", CanonicalMetric::PvPower, 1234.0, SourceKind::Local)
    }

    #[test]
    fn stores_and_reads_latest() {
        let store = Store::open_memory().unwrap();
        store.insert_measurements(&[sample()]).unwrap();
        let latest = store.latest_for_device("dev1").unwrap();
        assert_eq!(latest.len(), 1);
        assert_eq!(latest[0].value, 1234.0);
    }

    #[test]
    fn overview_marks_fresh_values() {
        let store = Store::open_memory().unwrap();
        store.insert_measurements(&[sample()]).unwrap();
        let overview = store.overview(300).unwrap();
        assert_eq!(overview.values["pv_power"].value, 1234.0);
        assert!(overview.stale_metrics.is_empty());
    }

    #[test]
    fn local_wins_over_newer_cloud() {
        let store = Store::open_memory().unwrap();
        let mut local = Measurement::new(
            "local-dev",
            CanonicalMetric::PvPower,
            1000.0,
            SourceKind::Local,
        );
        local.ts = Utc::now() - chrono::Duration::seconds(20);
        let mut cloud = Measurement::new(
            "cloud-dev",
            CanonicalMetric::PvPower,
            900.0,
            SourceKind::Cloud,
        );
        cloud.ts = Utc::now();
        store.insert_measurements(&[cloud, local]).unwrap();
        let overview = store.overview(300).unwrap();
        assert_eq!(overview.values["pv_power"].source, "local");
        assert_eq!(overview.values["pv_power"].value, 1000.0);
    }

    #[test]
    fn history_roundtrip() {
        let store = Store::open_memory().unwrap();
        store.insert_measurements(&[sample()]).unwrap();
        let history = store.history(None, "pv_power", None, None, 10).unwrap();
        assert_eq!(history.len(), 1);
    }

    #[test]
    fn commands_are_audited() {
        let store = Store::open_memory().unwrap();
        store
            .record_command(
                "dev1",
                "switch",
                "{\"value\":true}",
                Some("test"),
                CommandOutcome::DryRun,
                "dry run",
                Some("key-1"),
            )
            .unwrap();
        let commands = store.list_commands(10).unwrap();
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].outcome, "dry_run");
        assert!(store.find_command_by_key("key-1").unwrap().is_some());
    }
    #[test]
    fn stores_and_clears_device_roles() {
        let store = Store::open_memory().unwrap();
        let mut dev = Device::new("dev-1", "Plug", DeviceKind::TuyaDevice);
        dev.online = true;
        store.upsert_device(&dev).unwrap();
        store.set_device_role("dev-1", Some("smart_plug")).unwrap();
        assert_eq!(
            store
                .list_device_roles()
                .unwrap()
                .get("dev-1")
                .map(String::as_str),
            Some("smart_plug")
        );
        store.set_device_role("dev-1", None).unwrap();
        assert!(store.list_device_roles().unwrap().is_empty());
    }

    #[test]
    fn tuya_battery_does_not_override_inverter_soc() {
        let store = Store::open_memory().unwrap();
        let mut inverter = Device::new("inv-1", "Deye inverter", DeviceKind::DeyeInverter);
        inverter.online = true;
        store.upsert_device(&inverter).unwrap();
        let mut toy = Device::new("toy-1", "Battery tester", DeviceKind::TuyaDevice);
        toy.online = true;
        store.upsert_device(&toy).unwrap();
        let inv_soc = Measurement::new(
            "inv-1",
            CanonicalMetric::BatterySoc,
            49.0,
            SourceKind::Cloud,
        );
        store.insert_measurements(&[inv_soc]).unwrap();
        let mut toy_soc =
            Measurement::new("toy-1", CanonicalMetric::BatterySoc, 1.0, SourceKind::Cloud);
        toy_soc.ts = Utc::now() + chrono::Duration::seconds(5);
        store.insert_measurements(&[toy_soc]).unwrap();
        let overview = store.overview(300).unwrap();
        assert_eq!(overview.values["battery_soc"].value, 49.0);
        assert_eq!(overview.values["battery_soc"].device_id, "inv-1");
    }

    #[test]
    fn overview_keeps_per_device_readings_for_same_metric() {
        // H4: dva meniče hlásia rovnakú kanonickú metriku `power`; nesmú sa
        // prepísať navzájom, per_device musí obsahovať hodnoty oboch.
        let store = Store::open_memory().unwrap();
        let inv_a = Measurement::new("deye-a", CanonicalMetric::Power, 3000.0, SourceKind::Local);
        let inv_b = Measurement::new("deye-b", CanonicalMetric::Power, 2000.0, SourceKind::Local);
        store.insert_measurements(&[inv_a, inv_b]).unwrap();
        let overview = store.overview(300).unwrap();
        assert_eq!(
            overview
                .per_device
                .get("deye-a")
                .and_then(|m| m.get("power"))
                .map(|r| r.value),
            Some(3000.0)
        );
        assert_eq!(
            overview
                .per_device
                .get("deye-b")
                .and_then(|m| m.get("power"))
                .map(|r| r.value),
            Some(2000.0)
        );
        // Kanónne `values` obsahuje pre túto metriku jednu najlepšiu hodnotu.
        assert!(
            overview.values["power"].value == 3000.0 || overview.values["power"].value == 2000.0
        );
        assert_eq!(overview.per_device.len(), 2);
    }

    #[test]
    fn duplicate_timestamps_are_not_inserted_twice_and_unit_survives() {
        let store = Store::open_memory().unwrap();
        store.insert_measurements(&[sample(), sample()]).unwrap();
        let latest = store.latest_for_device("dev1").unwrap();
        assert_eq!(latest.len(), 1);
        assert_eq!(latest[0].unit, MetricUnit::Watt);
        let overview = store.overview(300).unwrap();
        assert_eq!(overview.values["pv_power"].unit, "W");
    }

    #[test]
    fn history_collapses_same_timestamp_rows() {
        let store = Store::open_memory().unwrap();
        let mut a = sample();
        let mut b = sample();
        b.value = 900.0;
        a.device_id = "deye-a".into();
        b.device_id = "deye-b".into();
        a.ts = b.ts;
        store.insert_measurements(&[a, b]).unwrap();
        let points = store.history(None, "pv_power", None, None, 100).unwrap();
        assert_eq!(points.len(), 1);
        assert!((points[0].value - 1067.0).abs() < 1e-9);
    }

    #[test]
    fn device_icon_override_roundtrip_and_clear() {
        let store = Store::open_memory().unwrap();
        store.set_device_icon("dev-1", Some("boiler")).unwrap();
        assert_eq!(
            store
                .list_device_icons()
                .unwrap()
                .get("dev-1")
                .map(String::as_str),
            Some("boiler")
        );
        store.set_device_icon("dev-1", Some("🔥")).unwrap();
        assert_eq!(
            store
                .list_device_icons()
                .unwrap()
                .get("dev-1")
                .map(String::as_str),
            Some("🔥")
        );
        store.set_device_icon("dev-1", None).unwrap();
        assert!(store.list_device_icons().unwrap().is_empty());
    }

    #[test]
    fn caches_device_settings_snapshot() {
        let store = Store::open_memory().unwrap();
        let snapshot = serde_json::json!({"kind": "tuya_device", "dps": [{"code": "switch_1", "value": true}]});
        store.cache_device_settings("dev-1", &snapshot).unwrap();
        let cached = store.list_cached_settings().unwrap();
        assert_eq!(cached.get("dev-1").unwrap()["kind"], "tuya_device");
        store
            .cache_device_settings("dev-1", &serde_json::json!({"kind": "tuya_device"}))
            .unwrap();
        assert_eq!(store.list_cached_settings().unwrap().len(), 1);
    }
}
