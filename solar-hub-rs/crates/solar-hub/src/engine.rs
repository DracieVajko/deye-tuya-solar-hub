//! Hub runtime: polling scheduler, rule execution and audited commands.

use crate::safety::{GateDecision, SafetyGate};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use solar_connectors::DeviceConnector;
use solar_connectors::mqtt::MqttPublisher;
use solar_connectors::registry::{Registry, build};
use solar_core::config::{Config, RuleActionConfig, RuleConfig};
use solar_core::metric::CanonicalMetric;
use solar_core::model::{
    Command, CommandOutcome, CommandRequest, CommandResult, Device, DeviceKind, Health,
    HealthState, Measurement, Quality,
};
use solar_core::rules::{MetricValues, RuleEngine};
use solar_core::store::Store;
use std::collections::HashMap;
use std::path::Path;
use std::str::FromStr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, RwLock, broadcast};

#[derive(Debug, Clone, Serialize)]
pub struct HubEvent {
    pub ts: DateTime<Utc>,
    pub kind: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PollSummary {
    pub connectors: usize,
    pub measurements: usize,
    pub errors: Vec<String>,
    pub rules_fired: usize,
    pub duration_ms: u64,
}

#[derive(Default)]
struct SocGuard {
    last: HashMap<String, (f64, Instant)>,
    pending: HashMap<String, (f64, Instant)>,
    warned: HashMap<String, Instant>,
}

impl SocGuard {
    /// Reject implausible battery SOC jumps (for example a cloud glitch that
    /// reports 1% right after 50%). A jump larger than 15 percentage points is
    /// ignored and the previous value is carried forward (marked estimated)
    /// unless the new value persists for at least two minutes. Returns a
    /// warning message when a reading was substituted.
    fn sanitize(&mut self, m: &mut Measurement, now: Instant) -> Option<String> {
        if m.metric != CanonicalMetric::BatterySoc {
            return None;
        }
        let original = m.value;
        let valid = original.is_finite() && (0.0..=100.0).contains(&original);
        let Some((last, at)) = self.last.get(&m.device_id).copied() else {
            if valid {
                self.last.insert(m.device_id.clone(), (original, now));
            } else {
                m.value = 0.0;
                m.quality = Quality::Bad;
                return Some(format!("battery SOC {original} is outside 0–100%; clamped"));
            }
            return None;
        };
        let jump = (original - last).abs();
        if valid && (jump <= 15.0 || at.elapsed() >= Duration::from_secs(900)) {
            self.last.insert(m.device_id.clone(), (original, now));
            self.pending.remove(&m.device_id);
            return None;
        }
        let persistent = self
            .pending
            .get(&m.device_id)
            .is_some_and(|(candidate, since)| {
                (original - candidate).abs() <= 3.0 && since.elapsed() >= Duration::from_secs(120)
            });
        if valid && persistent {
            self.last.insert(m.device_id.clone(), (original, now));
            self.pending.remove(&m.device_id);
            return None;
        }
        if valid {
            self.pending
                .entry(m.device_id.clone())
                .or_insert((original, now));
        }
        m.value = last;
        m.quality = Quality::Estimated;
        let should_warn = self
            .warned
            .get(&m.device_id)
            .is_none_or(|at| at.elapsed() >= Duration::from_secs(120));
        if should_warn {
            self.warned.insert(m.device_id.clone(), now);
            return Some(format!(
                "ignored implausible battery SOC {original}% (previous {last}%); holding previous value"
            ));
        }
        None
    }
}

/// Validate an icon override: either a built-in key (`[a-z0-9_-]{1,32}`)
/// or a short custom emoji/glyph (1–8 chars, no control/markup characters).
pub fn normalize_device_icon(icon: Option<String>) -> Result<Option<String>, String> {
    let Some(raw) = icon else { return Ok(None) };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let key_like = trimmed.len() <= 32
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        && !trimmed.chars().all(|c| c.is_ascii_digit());
    if key_like {
        return Ok(Some(trimmed.to_ascii_lowercase()));
    }
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() > 8 {
        return Err("icon must be at most 8 characters".into());
    }
    if chars.iter().any(|c| c.is_control()) {
        return Err("icon contains control characters".into());
    }
    if chars
        .iter()
        .any(|c| matches!(c, '<' | '>' | '&' | '"' | '\''))
    {
        return Err("icon contains unsupported markup characters".into());
    }
    Ok(Some(trimmed.to_string()))
}

pub struct HubRuntime {
    /// Hot-reloadable configuration (watcher replaces this Arc).
    pub config: RwLock<Arc<Config>>,
    pub store: Store,
    /// Hot-reloadable connector registry.
    pub registry: RwLock<Arc<Registry>>,
    pub rules: Mutex<RuleEngine>,
    pub safety: Mutex<SafetyGate>,
    pub health: RwLock<HashMap<String, Health>>,
    pub devices: RwLock<HashMap<String, Device>>,
    pub device_owner: RwLock<HashMap<String, String>>,
    pub events: broadcast::Sender<HubEvent>,
    pub mqtt: Option<Arc<MqttPublisher>>,
    pub started_at: DateTime<Utc>,
    devices_refreshed: Mutex<Option<Instant>>,
    soc_guard: Mutex<SocGuard>,
    /// Last poll instant per connector id. Enables per-device polling
    /// intervals (H1): cloud connectors can poll less often than local ones.
    last_polled: Mutex<HashMap<String, Instant>>,
    /// Config file served by this runtime (watched for hot reload).
    config_path: Option<std::path::PathBuf>,
}

impl HubRuntime {
    pub async fn new(
        config: Config,
        config_path: Option<std::path::PathBuf>,
    ) -> anyhow::Result<Arc<Self>> {
        let store = Store::open(Path::new(&config.storage.db_path))?;
        let mut soc_guard = SocGuard::default();
        if let Ok(overview) = store.overview(86_400)
            && let Some(entry) = overview.values.get("battery_soc")
            && entry.value.is_finite()
            && (0.0..=100.0).contains(&entry.value)
        {
            soc_guard
                .last
                .insert(entry.device_id.clone(), (entry.value, Instant::now()));
        }
        let registry = Arc::new(build(&config));
        for warning in &registry.warnings {
            tracing::warn!("{warning}");
        }
        let rules =
            RuleEngine::new(merge_rules(&config, &store)).map_err(|e| anyhow::anyhow!("{e}"))?;
        let safety = SafetyGate::new(config.safety.clone());
        let (events, _) = broadcast::channel(256);
        let mqtt = match &config.mqtt {
            Some(mqtt_config) => match MqttPublisher::connect(mqtt_config) {
                Ok((publisher, _handle)) => Some(Arc::new(publisher)),
                Err(e) => {
                    tracing::warn!(error = %e, "MQTT disabled: cannot connect");
                    None
                }
            },
            None => None,
        };
        Ok(Arc::new(Self {
            config: RwLock::new(Arc::new(config)),
            store,
            registry: RwLock::new(registry),
            rules: Mutex::new(rules),
            safety: Mutex::new(safety),
            health: RwLock::new(HashMap::new()),
            devices: RwLock::new(HashMap::new()),
            device_owner: RwLock::new(HashMap::new()),
            events,
            mqtt,
            started_at: Utc::now(),
            devices_refreshed: Mutex::new(None),
            soc_guard: Mutex::new(soc_guard),
            last_polled: Mutex::new(HashMap::new()),
            config_path,
        }))
    }

    pub async fn config_snapshot(&self) -> Arc<Config> {
        self.config.read().await.clone()
    }

    pub async fn registry_snapshot(&self) -> Arc<Registry> {
        self.registry.read().await.clone()
    }

    pub fn config_path(&self) -> Option<std::path::PathBuf> {
        self.config_path.clone()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<HubEvent> {
        self.events.subscribe()
    }

    pub fn emit(&self, kind: &str, message: impl Into<String>, data: Option<Value>) {
        let message = message.into();
        let event = HubEvent {
            ts: Utc::now(),
            kind: kind.into(),
            message: message.clone(),
            data,
        };
        let _ = self.store.add_event(
            if kind.contains("error") {
                "warn"
            } else {
                "info"
            },
            kind,
            &message,
            event.data.as_ref().map(|v| v.to_string()).as_deref(),
        );
        let _ = self.events.send(event);
    }

    /// Refresh the device inventory from every connector (rate limited to
    /// once every five minutes by `poll_once`).
    pub async fn refresh_devices(&self) {
        let registry = self.registry_snapshot().await;
        for connector in &registry.connectors {
            match connector.devices().await {
                Ok(devices) => {
                    let connector_health = connector.health().await;
                    let connector_online = matches!(connector_health.state, HealthState::Online);
                    let roles = self.store.list_device_roles().unwrap_or_default();
                    let manual_rooms = self.store.list_device_rooms().unwrap_or_default();
                    let icons = self.store.list_device_icons().unwrap_or_default();
                    let mut refreshed = Vec::new();
                    {
                        let mut device_map = self.devices.write().await;
                        let mut owner_map = self.device_owner.write().await;
                        for mut device in devices {
                            // Inverter connectors build their static inventory
                            // without a liveness probe; reflect connector health.
                            if matches!(device.kind, DeviceKind::DeyeInverter) {
                                device.online = connector_online;
                            }
                            device.role = roles.get(&device.id).cloned();
                            if let Some(room) = manual_rooms.get(&device.id) {
                                device.room = Some(room.clone());
                            }
                            device.icon = icons.get(&device.id).cloned();
                            let _ = self.store.upsert_device(&device);
                            owner_map.insert(device.id.clone(), connector.id().to_string());
                            device_map.insert(device.id.clone(), device.clone());
                            refreshed.push(device);
                        }
                    }
                    if let Some(publisher) = &self.mqtt {
                        for device in &refreshed {
                            for capability in &device.capabilities {
                                let _ =
                                    publisher.publish_discovery(device, capability.metric).await;
                            }
                            let _ = publisher.publish_device(device).await;
                        }
                    }
                }
                Err(e) => {
                    self.emit(
                        "device_refresh_error",
                        format!("{}: {e}", connector.id()),
                        None,
                    );
                }
            }
        }
        *self.devices_refreshed.lock().await = Some(Instant::now());
    }

    /// One polling cycle over all connectors, then evaluate automation rules.
    pub async fn poll_once(&self) -> PollSummary {
        let started = Instant::now();
        let mut summary = PollSummary::default();

        let needs_refresh = {
            let guard = self.devices_refreshed.lock().await;
            guard
                .map(|at| at.elapsed() > Duration::from_secs(300))
                .unwrap_or(true)
        };
        if needs_refresh {
            self.refresh_devices().await;
        }

        let mut measurements: Vec<Measurement> = Vec::new();
        let registry = self.registry_snapshot().await;
        let config = self.config_snapshot().await;
        let hub_interval = config.hub.poll_interval_secs.max(5);

        // Device id -> poll interval in seconds (0 = use hub interval).
        let device_intervals: HashMap<String, u64> = config
            .devices
            .iter()
            .map(|d| (d.id.clone(), d.poll_interval_secs))
            .collect();

        let now = Instant::now();

        // Determine which connectors are due for polling based on their
        // per-device interval (H1). Never-polled connectors are due immediately.
        let due: Vec<Arc<dyn DeviceConnector>> = {
            let last_polled = self.last_polled.lock().await;
            registry
                .connectors
                .iter()
                .filter_map(|connector| {
                    let device_interval =
                        device_intervals.get(connector.id()).copied().unwrap_or(0);
                    let effective_interval = if device_interval > 0 {
                        device_interval
                    } else {
                        hub_interval
                    };
                    let last = last_polled.get(connector.id()).copied().unwrap_or_else(|| {
                        Instant::now() - Duration::from_secs(effective_interval as u64 + 1)
                    });
                    if now.duration_since(last).as_secs() >= effective_interval {
                        Some(connector.clone())
                    } else {
                        None
                    }
                })
                .collect()
        };

        let due_ids: Vec<String> = due.iter().map(|c| c.id().to_string()).collect();

        // Poll due connectors in parallel instead of one after another.
        if !due.is_empty() {
            let futures: Vec<_> = due
                .into_iter()
                .map(|connector| {
                    let id = connector.id().to_string();
                    async move {
                        let start = Instant::now();
                        let result =
                            tokio::time::timeout(Duration::from_secs(25), connector.read()).await;
                        (id, start, result)
                    }
                })
                .collect();

            let results = futures_util::future::join_all(futures).await;

            for (id, start, result) in results {
                summary.connectors += 1;
                match result {
                    Ok(Ok(readings)) => {
                        let mut health = Health::online(format!("{} readings", readings.len()));
                        health.latency_ms = Some(start.elapsed().as_millis() as u64);
                        measurements.extend(readings);
                        self.health.write().await.insert(id, health);
                    }
                    Ok(Err(e)) => {
                        summary.errors.push(format!("{}: {e}", id));
                        let mut health = Health::offline(e.to_string());
                        health.latency_ms = Some(start.elapsed().as_millis() as u64);
                        self.health.write().await.insert(id, health);
                    }
                    Err(_) => {
                        summary.errors.push(format!("{}: timed out", id));
                        self.health
                            .write()
                            .await
                            .insert(id, Health::offline("read timed out after 25s"));
                    }
                }
            }

            // Record the poll instant so the per-device interval is respected
            // on the next cycle.
            {
                let mut last_polled = self.last_polled.lock().await;
                for id in &due_ids {
                    last_polled.insert(id.clone(), Instant::now());
                }
            }
        }

        let mut soc_warnings: Vec<String> = Vec::new();
        {
            let now = Instant::now();
            let mut guard = self.soc_guard.lock().await;
            for measurement in &mut measurements {
                if let Some(warning) = guard.sanitize(measurement, now) {
                    soc_warnings.push(format!("{}: {warning}", measurement.device_id));
                }
            }
        }
        for warning in soc_warnings {
            tracing::warn!("{warning}");
            self.emit("battery_soc_guard", warning, None);
        }
        summary.measurements = measurements.len();
        if let Err(e) = self.store.insert_measurements(&measurements) {
            summary.errors.push(format!("store: {e}"));
        }
        if let Some(publisher) = &self.mqtt {
            for measurement in &measurements {
                if let Err(e) = publisher.publish_measurement(measurement).await {
                    tracing::warn!(error = %e, "MQTT publish failed");
                }
            }
        }

        // Rules always see the priority-merged view (fresh local beats
        // fresher cloud, stale values are dropped), not just this poll's
        // readings, so one unavailable connector does not make them flap.
        let values: MetricValues = match self.store.overview(config.hub.stale_after_secs) {
            Ok(overview) => overview
                .values
                .iter()
                .filter_map(|(name, reading)| {
                    CanonicalMetric::from_str(name)
                        .ok()
                        .map(|metric| (metric, reading.value))
                })
                .collect(),
            Err(e) => {
                summary.errors.push(format!("overview: {e}"));
                MetricValues::new()
            }
        };

        let triggers = {
            let mut rules = self.rules.lock().await;
            rules.evaluate(&values, Utc::now())
        };
        for trigger in triggers {
            summary.rules_fired += 1;
            if trigger.dry_run {
                self.emit(
                    "rule_dry_run",
                    format!("rule '{}' would fire: {}", trigger.rule_id, trigger.reason),
                    Some(json!({"rule": trigger.rule_id, "action": trigger.action})),
                );
                continue;
            }
            self.run_rule_action(&trigger.rule_id, &trigger.action)
                .await;
        }

        summary.duration_ms = started.elapsed().as_millis() as u64;
        summary
    }

    async fn run_rule_action(&self, rule_id: &str, action: &RuleActionConfig) {
        match action {
            RuleActionConfig::Command {
                device,
                command,
                value,
            } => {
                self.run_rule_device_command(rule_id, device, command, value)
                    .await;
            }
            RuleActionConfig::CommandRole {
                role,
                command,
                value,
            } => {
                let targets: Vec<String> = self
                    .devices_snapshot()
                    .await
                    .into_iter()
                    .filter(|device| device.role.as_deref() == Some(role.as_str()))
                    .map(|device| device.id)
                    .collect();
                if targets.is_empty() {
                    self.emit(
                        "rule_command_error",
                        format!("rule '{rule_id}': no devices marked with role '{role}'"),
                        Some(json!({"rule": rule_id, "role": role})),
                    );
                    return;
                }
                for device in targets {
                    self.run_rule_device_command(rule_id, &device, command, value)
                        .await;
                }
            }
            RuleActionConfig::Notify { message } => {
                self.emit(
                    "rule_notify",
                    format!("rule '{rule_id}': {message}"),
                    Some(json!({"rule": rule_id})),
                );
            }
            RuleActionConfig::SetRuleEnabled { rule, enabled } => {
                let mut rules = self.rules.lock().await;
                rules.set_enabled(rule, *enabled);
                drop(rules);
                self.emit(
                    "rule_state",
                    format!("rule '{rule}' enabled={enabled} by '{rule_id}'"),
                    None,
                );
            }
        }
    }

    async fn run_rule_device_command(
        &self,
        rule_id: &str,
        device: &str,
        command: &str,
        value: &Value,
    ) {
        let request = CommandRequest {
            device_id: device.to_string(),
            command: command.to_string(),
            params: value.clone(),
            requested_by: Some(format!("rule:{rule_id}")),
            // Enabling a rule is the user's confirmation; the gate still
            // enforces control_enabled, allowlist and rate limit.
            confirm: true,
            idempotency_key: None,
        };
        match self.execute_command(request).await {
            Ok(result) => self.emit(
                "rule_command",
                format!("rule '{rule_id}' ({device}): {}", result.message),
                Some(json!({"rule": rule_id, "device": device, "outcome": result.outcome})),
            ),
            Err(e) => self.emit(
                "rule_command_error",
                format!("rule '{rule_id}' ({device}): {e}"),
                Some(json!({"rule": rule_id, "device": device})),
            ),
        }
    }

    /// Execute a command through the safety gate, with audit and idempotency.
    pub async fn execute_command(&self, request: CommandRequest) -> Result<CommandResult, String> {
        if let Some(key) = &request.idempotency_key
            && let Ok(Some(previous)) = self.store.find_command_by_key(key)
        {
            return Ok(CommandResult {
                outcome: match previous.outcome.as_str() {
                    "executed" => CommandOutcome::Executed,
                    "dry_run" => CommandOutcome::DryRun,
                    "rejected" => CommandOutcome::Rejected,
                    "unsupported" => CommandOutcome::Unsupported,
                    "failed" => CommandOutcome::Failed,
                    _ => CommandOutcome::Unknown,
                },
                message: format!(
                    "idempotency key '{key}' was already processed as '{}': {}",
                    previous.outcome, previous.message
                ),
                readback: None,
            });
        }

        let owner = {
            let owners = self.device_owner.read().await;
            owners.get(&request.device_id).cloned()
        };
        let registry = self.registry_snapshot().await;
        let connector = match owner.as_deref() {
            Some(owner) => registry.find(owner),
            None => registry.find(&request.device_id),
        };
        let Some(connector) = connector else {
            return Err(format!("unknown device '{}'", request.device_id));
        };

        let is_cloud = connector.source() == solar_core::model::SourceKind::Cloud;
        let decision = {
            let mut gate = self.safety.lock().await;
            gate.check_with_alias(
                &request.device_id,
                owner.as_deref(),
                &request.command,
                request.confirm,
                is_cloud,
            )
        };
        let params_text = request.params.to_string();
        match decision {
            GateDecision::Reject(reason) => {
                let _ = self.store.record_command(
                    &request.device_id,
                    &request.command,
                    &params_text,
                    request.requested_by.as_deref(),
                    CommandOutcome::Rejected,
                    &reason,
                    request.idempotency_key.as_deref(),
                );
                self.emit(
                    "command_rejected",
                    format!(
                        "{}:{} rejected: {reason}",
                        request.device_id, request.command
                    ),
                    None,
                );
                Err(reason)
            }
            GateDecision::DryRun(reason) => {
                let message = format!("dry run: {reason}");
                let _ = self.store.record_command(
                    &request.device_id,
                    &request.command,
                    &params_text,
                    request.requested_by.as_deref(),
                    CommandOutcome::DryRun,
                    &message,
                    request.idempotency_key.as_deref(),
                );
                self.emit(
                    "command_dry_run",
                    format!("{}:{} {message}", request.device_id, request.command),
                    None,
                );
                Ok(CommandResult {
                    outcome: CommandOutcome::DryRun,
                    message,
                    readback: None,
                })
            }
            GateDecision::Allow => {
                // Pass the target device id to connectors (Tuya cloud needs it
                // to address the right device); extra keys are ignored by others.
                let mut params = request.params.clone();
                if let Some(map) = params.as_object_mut()
                    && !map.contains_key("device_id")
                {
                    map.insert(
                        "device_id".into(),
                        serde_json::Value::String(request.device_id.clone()),
                    );
                }
                let command = Command::new(request.command.clone(), params);
                let result = connector.command(&command).await;
                match result {
                    Ok(result) => {
                        let _ = self.store.record_command(
                            &request.device_id,
                            &request.command,
                            &params_text,
                            request.requested_by.as_deref(),
                            result.outcome.clone(),
                            &result.message,
                            request.idempotency_key.as_deref(),
                        );
                        self.emit(
                            "command_result",
                            format!(
                                "{}:{} -> {}",
                                request.device_id, request.command, result.message
                            ),
                            Some(json!({"outcome": result.outcome})),
                        );
                        Ok(result)
                    }
                    Err(e) => {
                        // An error may mean the write landed anyway: record
                        // UNKNOWN and never retry automatically.
                        let _ = self.store.record_command(
                            &request.device_id,
                            &request.command,
                            &params_text,
                            request.requested_by.as_deref(),
                            CommandOutcome::Unknown,
                            &e.to_string(),
                            request.idempotency_key.as_deref(),
                        );
                        self.emit(
                            "command_error",
                            format!("{}:{} {e}", request.device_id, request.command),
                            None,
                        );
                        Err(e.to_string())
                    }
                }
            }
        }
    }

    pub async fn rules_snapshot(&self) -> Vec<RuleConfig> {
        self.rules.lock().await.rules().to_vec()
    }

    pub async fn save_rule(&self, rule: RuleConfig) -> Result<Vec<RuleConfig>, String> {
        if rule.id.trim().is_empty() || rule.name.trim().is_empty() || rule.when.trim().is_empty() {
            return Err("rule id, name and when are required".into());
        }
        // Validate the condition before saving anything.
        RuleEngine::new(vec![rule.clone()]).map_err(|e| e.to_string())?;
        self.store
            .save_custom_rule(&rule)
            .map_err(|e| e.to_string())?;
        let mut current = self.rules_snapshot().await;
        match current.iter_mut().find(|r| r.id == rule.id) {
            Some(existing) => *existing = rule.clone(),
            None => current.push(rule.clone()),
        }
        let engine = RuleEngine::new(current.clone()).map_err(|e| e.to_string())?;
        *self.rules.lock().await = engine;
        self.emit(
            "rule_saved",
            format!(
                "rule '{}' saved ({})",
                rule.id,
                if rule.enabled { "enabled" } else { "disabled" }
            ),
            Some(json!({"rule": rule.id})),
        );
        Ok(current)
    }

    pub async fn delete_rule(&self, rule_id: &str) -> Result<Vec<RuleConfig>, String> {
        self.store
            .delete_custom_rule(rule_id)
            .map_err(|e| e.to_string())?;
        let current: Vec<RuleConfig> = self
            .rules_snapshot()
            .await
            .into_iter()
            .filter(|r| r.id != rule_id)
            .collect();
        let engine = RuleEngine::new(current.clone()).map_err(|e| e.to_string())?;
        *self.rules.lock().await = engine;
        self.emit(
            "rule_deleted",
            format!("rule '{rule_id}' deleted"),
            Some(json!({"rule": rule_id})),
        );
        Ok(current)
    }

    pub async fn set_rule_enabled(&self, rule_id: &str, enabled: bool) -> bool {
        let existing = {
            let rules = self.rules.lock().await;
            rules.rules().iter().find(|r| r.id == rule_id).cloned()
        };
        let Some(mut rule) = existing else {
            return false;
        };
        rule.enabled = enabled;
        if self.store.save_custom_rule(&rule).is_err() {
            return false;
        }
        let mut rules = self.rules.lock().await;
        rules.set_enabled(rule_id, enabled)
    }

    /// Assign or clear a semantic role for a known device.
    pub async fn set_device_role(
        &self,
        device_id: &str,
        role: Option<String>,
    ) -> Result<Device, String> {
        let clean = role
            .map(|r| {
                r.trim()
                    .to_ascii_lowercase()
                    .chars()
                    .map(|c| {
                        if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                            c
                        } else {
                            '_'
                        }
                    })
                    .collect::<String>()
                    .trim_matches('_')
                    .to_string()
            })
            .filter(|r| !r.is_empty());
        if let Some(value) = &clean
            && (value.len() > 40
                || !value
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'))
        {
            return Err("role must be 1-40 characters (letters, digits, _ or -)".into());
        }
        let mut devices = self.devices.write().await;
        let Some(device) = devices.get_mut(device_id) else {
            return Err(format!("device '{device_id}' not found"));
        };
        self.store
            .set_device_role(device_id, clean.as_deref())
            .map_err(|e| e.to_string())?;
        device.role = clean.clone();
        let updated = device.clone();
        drop(devices);
        self.emit(
            "device_role_changed",
            match &clean {
                Some(role) => format!("device '{device_id}' marked as {role}"),
                None => format!("device '{device_id}' role cleared"),
            },
            Some(json!({"device_id": device_id, "role": clean})),
        );
        Ok(updated)
    }

    /// Assign or clear a per-device icon (built-in icon key or short custom
    /// emoji/glyph). Rejects control characters and markup characters.
    pub async fn set_device_icon(
        &self,
        device_id: &str,
        icon: Option<String>,
    ) -> Result<Device, String> {
        let clean = normalize_device_icon(icon)?;
        let mut devices = self.devices.write().await;
        let Some(device) = devices.get_mut(device_id) else {
            return Err(format!("device '{device_id}' not found"));
        };
        self.store
            .set_device_icon(device_id, clean.as_deref())
            .map_err(|e| e.to_string())?;
        device.icon = clean.clone();
        let updated = device.clone();
        drop(devices);
        self.emit(
            "device_icon_changed",
            match &clean {
                Some(icon) => format!("device '{device_id}' icon set to {icon}"),
                None => format!("device '{device_id}' icon reset to automatic"),
            },
            Some(json!({"device_id": device_id, "icon": clean})),
        );
        Ok(updated)
    }

    /// Assign or clear a room for a known device (manual override over
    /// connector/Tuya room names).
    pub async fn set_device_room(
        &self,
        device_id: &str,
        room: Option<String>,
    ) -> Result<Device, String> {
        let clean = room
            .map(|r| r.trim().chars().take(60).collect::<String>())
            .filter(|r| !r.is_empty());
        let mut devices = self.devices.write().await;
        let Some(device) = devices.get_mut(device_id) else {
            return Err(format!("device '{device_id}' not found"));
        };
        self.store
            .set_device_room(device_id, clean.as_deref())
            .map_err(|e| e.to_string())?;
        device.room = clean.clone();
        let updated = device.clone();
        drop(devices);
        self.emit(
            "device_room_changed",
            match &clean {
                Some(room) => format!("device '{device_id}' moved to room '{room}'"),
                None => format!("device '{device_id}' room cleared"),
            },
            Some(json!({"device_id": device_id, "room": clean})),
        );
        Ok(updated)
    }

    pub async fn health_snapshot(&self) -> HashMap<String, Health> {
        self.health.read().await.clone()
    }

    pub async fn overview(&self) -> solar_core::store::EnergyOverview {
        let config = self.config_snapshot().await;
        self.store
            .overview(config.hub.stale_after_secs)
            .unwrap_or_default()
    }

    pub async fn devices_snapshot(&self) -> Vec<Device> {
        let mut devices: Vec<Device> = self.devices.read().await.values().cloned().collect();
        devices.sort_by(|a, b| a.name.cmp(&b.name));
        devices
    }

    /// Apply a freshly loaded configuration: rebuild connectors, rules and
    /// the safety gate. Returns an error without touching running state when
    /// the configuration is invalid.
    pub async fn apply_config(&self, config: Config) -> anyhow::Result<()> {
        config.validate().map_err(|e| anyhow::anyhow!("{e}"))?;
        let registry = Arc::new(build(&config));
        for warning in &registry.warnings {
            tracing::warn!("{warning}");
        }
        let rules = RuleEngine::new(merge_rules(&config, &self.store))
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let safety = SafetyGate::new(config.safety.clone());
        *self.config.write().await = Arc::new(config);
        *self.registry.write().await = registry;
        *self.rules.lock().await = rules;
        *self.safety.lock().await = safety;
        // Force a device refresh on the next poll with the new connectors.
        *self.devices_refreshed.lock().await = Some(Instant::now() - Duration::from_secs(400));
        self.emit(
            "config_reloaded",
            "config.toml / .env reloaded (connectors, rules, safety)",
            None,
        );
        Ok(())
    }

    /// Watch config.toml and its `.env` for changes and hot-reload them.
    /// Listener address/port and MQTT setup still require a restart.
    pub fn spawn_watcher(self: &Arc<Self>) -> tokio::task::JoinHandle<()> {
        let runtime = self.clone();
        tokio::spawn(async move {
            let Some(config_path) = runtime.config_path.clone() else {
                return;
            };
            let env_path = config_path.parent().map(|parent| parent.join(".env"));
            let mut last = file_signature(&config_path, env_path.as_deref());
            loop {
                tokio::time::sleep(Duration::from_secs(2)).await;
                if !runtime.config.read().await.hub.watch_config {
                    continue;
                }
                let signature = file_signature(&config_path, env_path.as_deref());
                if signature == last {
                    continue;
                }
                last = signature;
                match Config::load_from_files(&config_path, env_path.as_deref()) {
                    Ok(new_config) => match runtime.apply_config(new_config).await {
                        Ok(()) => {
                            tracing::info!(path = %config_path.display(), "configuration reloaded")
                        }
                        Err(e) => runtime.emit("config_reload_error", format!("{e}"), None),
                    },
                    Err(e) => runtime.emit(
                        "config_reload_error",
                        format!("kept previous configuration: {e}"),
                        None,
                    ),
                }
            }
        })
    }

    /// Spawn the periodic polling loop.
    pub fn spawn_scheduler(self: &Arc<Self>) -> tokio::task::JoinHandle<()> {
        let runtime = self.clone();
        tokio::spawn(async move {
            let mut last_prune = Instant::now();
            loop {
                let config = runtime.config_snapshot().await;
                let interval = Duration::from_secs(config.hub.poll_interval_secs.max(5));
                tokio::time::sleep(interval).await;
                let summary = runtime.poll_once().await;
                if !summary.errors.is_empty() {
                    tracing::warn!(errors = ?summary.errors, "poll finished with errors");
                }
                if last_prune.elapsed() > Duration::from_secs(86_400) {
                    let retention = runtime.config_snapshot().await.storage.retention_days;
                    let _ = runtime.store.prune(retention);
                    last_prune = Instant::now();
                }
            }
        })
    }
}

type FileStamp = Option<(u128, u64)>;

fn file_stamp(path: &Path) -> FileStamp {
    std::fs::metadata(path).ok().and_then(|meta| {
        let modified = meta
            .modified()
            .ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_nanos();
        Some((modified, meta.len()))
    })
}

fn file_signature(config_path: &Path, env_path: Option<&Path>) -> (FileStamp, FileStamp) {
    (file_stamp(config_path), env_path.and_then(file_stamp))
}

/// Config rules plus custom rules persisted through the API; a stored rule
/// with the same id overrides the config.toml rule.
fn merge_rules(config: &Config, store: &Store) -> Vec<RuleConfig> {
    let mut merged = config.rules.clone();
    for custom in store.list_custom_rules().unwrap_or_default() {
        match merged.iter_mut().find(|r| r.id == custom.id) {
            Some(existing) => *existing = custom,
            None => merged.push(custom),
        }
    }
    merged
}

#[cfg(test)]
mod soc_guard_tests {
    use super::*;
    use solar_core::metric::MetricUnit;

    fn soc(device: &str, value: f64) -> Measurement {
        Measurement {
            device_id: device.into(),
            metric: CanonicalMetric::BatterySoc,
            value,
            unit: MetricUnit::Percent,
            ts: Utc::now(),
            source: solar_core::model::SourceKind::Cloud,
            quality: Quality::Good,
            source_metric: None,
        }
    }

    #[test]
    fn soc_guard_holds_previous_value() {
        let mut guard = SocGuard::default();
        let now = Instant::now();
        let mut first = soc("inv", 50.0);
        assert!(guard.sanitize(&mut first, now).is_none());
        assert_eq!(first.value, 50.0);
        let mut glitch = soc("inv", 1.0);
        assert!(guard.sanitize(&mut glitch, now).is_some());
        assert_eq!(glitch.value, 50.0);
        assert_eq!(glitch.quality, Quality::Estimated);
        let mut recovered = soc("inv", 49.0);
        assert!(guard.sanitize(&mut recovered, now).is_none());
        assert_eq!(recovered.value, 49.0);
        let mut next = soc("inv", 48.0);
        assert!(guard.sanitize(&mut next, now).is_none());
        assert_eq!(next.value, 48.0);
    }

    #[test]
    fn soc_guard_clamps_out_of_range() {
        let mut guard = SocGuard::default();
        let now = Instant::now();
        let mut bad = soc("inv", 250.0);
        assert!(guard.sanitize(&mut bad, now).is_some());
        assert_eq!(bad.quality, Quality::Bad);
        assert_eq!(bad.value, 0.0);
    }
    #[test]
    fn normalize_device_icon_accepts_keys_and_glyphs() {
        assert_eq!(super::normalize_device_icon(None).unwrap(), None);
        assert_eq!(
            super::normalize_device_icon(Some("  ".into())).unwrap(),
            None
        );
        assert_eq!(
            super::normalize_device_icon(Some(" EV_Charger ".into()))
                .unwrap()
                .as_deref(),
            Some("ev_charger")
        );
        assert_eq!(
            super::normalize_device_icon(Some("🔥".into()))
                .unwrap()
                .as_deref(),
            Some("🔥")
        );
        assert!(super::normalize_device_icon(Some("123456789".into())).is_err());
        assert!(super::normalize_device_icon(Some("<svg>".into())).is_err());
        assert!(super::normalize_device_icon(Some("a\nb".into())).is_err());
    }

    #[tokio::test]
    async fn poll_once_respects_per_device_interval() {
        // H1: connector s dlhým intervalom sa nemá opätovne pýtať, kým neuplynie jeho interval.
        let config_text = r#"
[hub]
poll_interval_secs = 15
[[devices]]
id = "fast"
name = "Fast"
kind = "simulated"
poll_interval_secs = 0
[[devices]]
id = "slow"
name = "Slow"
kind = "simulated"
poll_interval_secs = 3600
"#;
        let dir = std::env::temp_dir().join(format!("solarhub-h1-interval-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        std::fs::write(&path, config_text).unwrap();

        let loaded = Config::load_from_files(&path, None).unwrap();
        let runtime = HubRuntime::new(loaded, Some(path)).await.unwrap();

        // First poll: oba konektory sú povinné (nikdy neboli pýtané).
        let summary1 = runtime.poll_once().await;
        assert_eq!(summary1.connectors, 2, "prvý poll má pýtať oba konektory");

        // Second poll immediately: neither interval has elapsed (fast needs 15s,
        // slow needs 3600s), so nothing is polled.
        let summary2 = runtime.poll_once().await;
        assert_eq!(
            summary2.connectors, 0,
            "second poll immediate: neither interval elapsed yet"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn poll_once_polls_all_on_first_call() {
        // H1: prvý poll musí pýtať všetky konektory bez ohľadu na interval.
        let config_text = r#"
[hub]
poll_interval_secs = 15
[[devices]]
id = "a"
name = "A"
kind = "simulated"
poll_interval_secs = 60
[[devices]]
id = "b"
name = "B"
kind = "simulated"
poll_interval_secs = 60
"#;
        let dir = std::env::temp_dir().join(format!("solarhub-h1-first-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        std::fs::write(&path, config_text).unwrap();

        let loaded = Config::load_from_files(&path, None).unwrap();
        let runtime = HubRuntime::new(loaded, Some(path)).await.unwrap();

        let summary = runtime.poll_once().await;
        assert_eq!(summary.connectors, 2, "prvý poll má pýtať všetky konektory");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
