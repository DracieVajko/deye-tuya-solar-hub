-- Solar Hub schema. Applied idempotently on every start.
-- Timestamps are Unix milliseconds (UTC).

CREATE TABLE IF NOT EXISTS devices (
    id           TEXT PRIMARY KEY,
    name         TEXT NOT NULL,
    kind         TEXT NOT NULL,
    manufacturer TEXT,
    model        TEXT,
    firmware     TEXT,
    room         TEXT,
    online       INTEGER NOT NULL DEFAULT 0,
    last_seen    INTEGER
);

CREATE TABLE IF NOT EXISTS measurements (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    device_id     TEXT NOT NULL,
    metric        TEXT NOT NULL,
    value         REAL NOT NULL,
    unit          TEXT,
    ts            INTEGER NOT NULL,
    source        TEXT,
    quality       TEXT,
    source_metric TEXT
);

CREATE INDEX IF NOT EXISTS idx_measurements_device_metric_ts
    ON measurements (device_id, metric, ts);
CREATE INDEX IF NOT EXISTS idx_measurements_metric_ts
    ON measurements (metric, ts);
CREATE INDEX IF NOT EXISTS idx_measurements_ts
    ON measurements (ts);

-- One row per (device, metric): the newest measurement.
DROP VIEW IF EXISTS latest_measurements;
CREATE VIEW latest_measurements AS
SELECT m.device_id, m.metric, m.value, m.unit, m.ts, m.source, m.quality, m.source_metric
FROM measurements m
WHERE m.id = (
    SELECT m2.id FROM measurements m2
    WHERE m2.device_id = m.device_id AND m2.metric = m.metric
    ORDER BY m2.ts DESC, m2.id DESC LIMIT 1
);

CREATE TABLE IF NOT EXISTS commands (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    device_id       TEXT NOT NULL,
    command         TEXT NOT NULL,
    params          TEXT,
    requested_by    TEXT,
    outcome         TEXT NOT NULL,
    message         TEXT,
    idempotency_key TEXT,
    ts              INTEGER NOT NULL
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_commands_idempotency
    ON commands (idempotency_key) WHERE idempotency_key IS NOT NULL;

CREATE TABLE IF NOT EXISTS events (
    id      INTEGER PRIMARY KEY AUTOINCREMENT,
    ts      INTEGER NOT NULL,
    level   TEXT NOT NULL,
    kind    TEXT NOT NULL,
    message TEXT NOT NULL,
    data    TEXT
);

CREATE INDEX IF NOT EXISTS idx_events_ts ON events (ts);


-- Automation rules / optimisation policies saved through the API (merged over
-- the rules from config.toml; a row with the same id overrides the TOML rule).
CREATE TABLE IF NOT EXISTS custom_rules (
    id          TEXT PRIMARY KEY,
    config_json TEXT NOT NULL,
    updated_at  INTEGER NOT NULL
);

-- User-assigned semantic device role/type (ev_charger, smart_plug, boiler, ...).
CREATE TABLE IF NOT EXISTS device_roles (
    device_id  TEXT PRIMARY KEY,
    role       TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

-- Manual device room assignment (Tuya rooms are used as defaults when present).
CREATE TABLE IF NOT EXISTS device_rooms (
    device_id  TEXT PRIMARY KEY,
    room       TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

-- Per-device icon override (built-in icon key or short custom emoji/glyph).
CREATE TABLE IF NOT EXISTS device_icons (
    device_id  TEXT PRIMARY KEY,
    icon       TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

-- Last known device settings/DP snapshot (JSON), refreshed when the UI/API
-- reads device settings. Used by AI analysis and Excel exports without making
-- extra cloud calls.
CREATE TABLE IF NOT EXISTS device_settings_cache (
    device_id  TEXT PRIMARY KEY,
    data       TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);
