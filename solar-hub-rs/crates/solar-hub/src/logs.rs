//! Small in-memory ring buffer of recent tracing events, exposed at
//! `GET /api/v1/logs` for the Web UI. Systemd/journald and the Windows log
//! files still keep the full process log.

use chrono::{DateTime, Utc};
use serde::Serialize;
use std::collections::VecDeque;
use std::fmt::Debug;
use std::sync::{Mutex, OnceLock};
use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::Context;

const MAX_ENTRIES: usize = 1200;

#[derive(Debug, Clone, Serialize)]
pub struct LogEntry {
    pub ts: DateTime<Utc>,
    pub level: String,
    pub target: String,
    pub message: String,
    pub fields: String,
}

static BUFFER: OnceLock<Mutex<VecDeque<LogEntry>>> = OnceLock::new();

fn buffer() -> &'static Mutex<VecDeque<LogEntry>> {
    BUFFER.get_or_init(|| Mutex::new(VecDeque::with_capacity(MAX_ENTRIES)))
}

pub fn push(entry: LogEntry) {
    if let Ok(mut guard) = buffer().lock() {
        guard.push_back(entry);
        while guard.len() > MAX_ENTRIES {
            guard.pop_front();
        }
    }
}

pub fn snapshot(limit: usize, min_level: Option<&str>, query: Option<&str>) -> Vec<LogEntry> {
    let min_rank = min_level.map(level_rank).unwrap_or(0);
    let needle = query
        .map(|q| q.trim().to_lowercase())
        .filter(|q| !q.is_empty());
    let guard = match buffer().lock() {
        Ok(g) => g,
        Err(e) => e.into_inner(),
    };
    guard
        .iter()
        .filter(|entry| level_rank(&entry.level) >= min_rank)
        .filter(|entry| {
            let Some(needle) = &needle else {
                return true;
            };
            entry.message.to_lowercase().contains(needle)
                || entry.target.to_lowercase().contains(needle)
                || entry.fields.to_lowercase().contains(needle)
        })
        .rev()
        .take(limit.clamp(1, 1000))
        .cloned()
        .collect()
}

fn level_rank(level: &str) -> u8 {
    match level.to_ascii_lowercase().as_str() {
        "trace" => 1,
        "debug" => 2,
        "info" => 3,
        "warn" | "warning" => 4,
        "error" => 5,
        _ => 3,
    }
}

pub struct RingLayer;

impl<S: Subscriber> Layer<S> for RingLayer {
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let metadata = event.metadata();
        let mut visitor = FieldVisitor::default();
        event.record(&mut visitor);
        let message = if visitor.message.is_empty() {
            visitor.fields.join(" ")
        } else {
            visitor.message.clone()
        };
        if message.trim().is_empty() {
            return;
        }
        push(LogEntry {
            ts: Utc::now(),
            level: match *metadata.level() {
                Level::TRACE => "trace",
                Level::DEBUG => "debug",
                Level::INFO => "info",
                Level::WARN => "warn",
                Level::ERROR => "error",
            }
            .to_string(),
            target: metadata.target().to_string(),
            message: truncate(&message, 700),
            fields: truncate(&visitor.fields.join(" "), 500),
        });
    }
}

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max).collect();
    out.push('…');
    out
}

#[derive(Default)]
struct FieldVisitor {
    message: String,
    fields: Vec<String>,
}

impl FieldVisitor {
    fn record(&mut self, field: &Field, value: String) {
        if field.name() == "message" {
            self.message = value;
        } else {
            self.fields.push(format!("{}={}", field.name(), value));
        }
    }
}

impl Visit for FieldVisitor {
    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        self.record(field, format!("{value:?}"));
    }
    fn record_str(&mut self, field: &Field, value: &str) {
        self.record(field, value.to_string());
    }
    fn record_i64(&mut self, field: &Field, value: i64) {
        self.record(field, value.to_string());
    }
    fn record_u64(&mut self, field: &Field, value: u64) {
        self.record(field, value.to_string());
    }
    fn record_f64(&mut self, field: &Field, value: f64) {
        self.record(field, value.to_string());
    }
    fn record_bool(&mut self, field: &Field, value: bool) {
        self.record(field, value.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_ranking_filters_errors() {
        assert!(level_rank("error") > level_rank("warn"));
        assert!(level_rank("warn") > level_rank("info"));
        assert!(level_rank("info") > level_rank("debug"));
        assert_eq!(level_rank("unknown"), 3);
    }
}
