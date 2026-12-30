//! Excel (.xlsx) export and the structured AI dataset for the hub.
//! The workbook is written without extra dependencies: a minimal stored ZIP
//! container with OOXML worksheets (inline strings + numbers).

use chrono::{DateTime, Utc};
use serde_json::Value;
use solar_core::model::Measurement;
use std::collections::HashMap;

use crate::analysis::{self, Analysis};

#[derive(Debug, Clone)]
pub enum Cell {
    Text(String),
    Number(f64),
    Bool(bool),
}

impl From<&str> for Cell {
    fn from(value: &str) -> Self {
        Cell::Text(value.to_string())
    }
}
impl From<String> for Cell {
    fn from(value: String) -> Self {
        Cell::Text(value)
    }
}
impl From<f64> for Cell {
    fn from(value: f64) -> Self {
        Cell::Number(value)
    }
}
impl From<u32> for Cell {
    fn from(value: u32) -> Self {
        Cell::Number(value as f64)
    }
}
impl From<usize> for Cell {
    fn from(value: usize) -> Self {
        Cell::Number(value as f64)
    }
}
impl From<bool> for Cell {
    fn from(value: bool) -> Self {
        Cell::Bool(value)
    }
}
impl From<i32> for Cell {
    fn from(value: i32) -> Self {
        Cell::Number(value as f64)
    }
}
impl From<i64> for Cell {
    fn from(value: i64) -> Self {
        Cell::Number(value as f64)
    }
}
impl From<&String> for Cell {
    fn from(value: &String) -> Self {
        Cell::Text(value.clone())
    }
}

macro_rules! xrow {
    ($($cell:expr),* $(,)?) => {
        vec![$(Cell::from($cell)),*]
    };
}

#[derive(Debug, Clone)]
pub struct Sheet {
    pub name: String,
    pub rows: Vec<Vec<Cell>>,
}

impl Sheet {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            rows: Vec::new(),
        }
    }
    pub fn row_owned(mut self, row: Vec<Cell>) -> Self {
        self.rows.push(row);
        self
    }
}

fn xml_escape(input: &str) -> String {
    let sanitized: String = input
        .chars()
        .filter(|c| *c == '\n' || *c == '\r' || *c == '\t' || (*c as u32) >= 0x20)
        .take(32767)
        .collect();
    sanitized
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn column_name(mut index: usize) -> String {
    let mut out = String::new();
    loop {
        out.insert(0, (b'A' + (index % 26) as u8) as char);
        if index < 26 {
            break;
        }
        index = index / 26 - 1;
    }
    out
}

fn sheet_xml(sheet: &Sheet) -> String {
    let mut xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
    );
    for (r, row) in sheet.rows.iter().enumerate() {
        let row_num = r + 1;
        xml.push_str(&format!(r#"<row r="{row_num}">"#));
        for (c, cell) in row.iter().enumerate() {
            let reference = format!("{}{}", column_name(c), row_num);
            let style = if r == 0 { r#" s="1""# } else { "" };
            match cell {
                Cell::Text(text) => {
                    if text.is_empty() {
                        xml.push_str(&format!(r#"<c r="{reference}"{style}/>"#));
                    } else {
                        xml.push_str(&format!(
                            r#"<c r="{reference}"{style} t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#,
                            xml_escape(text)
                        ));
                    }
                }
                Cell::Number(number) => {
                    if number.is_finite() {
                        xml.push_str(&format!(r#"<c r="{reference}"{style}><v>{number}</v></c>"#));
                    } else {
                        xml.push_str(&format!(r#"<c r="{reference}"{style}/>"#));
                    }
                }
                Cell::Bool(value) => {
                    xml.push_str(&format!(
                        r#"<c r="{reference}"{style} t="b"><v>{}</v></c>"#,
                        if *value { 1 } else { 0 }
                    ));
                }
            }
        }
        xml.push_str("</row>");
    }
    xml.push_str("</sheetData></worksheet>");
    xml
}

fn content_types_xml(sheet_count: usize) -> String {
    let mut xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>"#,
    );
    for i in 1..=sheet_count {
        xml.push_str(&format!(
            r#"<Override PartName="/xl/worksheets/sheet{i}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#
        ));
    }
    xml.push_str("</Types>");
    xml
}

fn root_rels_xml() -> String {
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#.to_string()
}

fn workbook_xml(sheets: &[Sheet]) -> String {
    let mut xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets>"#,
    );
    for (i, sheet) in sheets.iter().enumerate() {
        let name: String = sheet
            .name
            .chars()
            .map(|c| match c {
                '\\' | '/' | '?' | '*' | '[' | ']' | ':' => ' ',
                _ => c,
            })
            .take(31)
            .collect();
        let name = if name.trim().is_empty() {
            format!("Sheet{}", i + 1)
        } else {
            name
        };
        xml.push_str(&format!(
            r#"<sheet name="{}" sheetId="{}" r:id="rId{}"/>"#,
            xml_escape(&name),
            i + 1,
            i + 1
        ));
    }
    xml.push_str("</sheets></workbook>");
    xml
}

fn workbook_rels_xml(sheet_count: usize) -> String {
    let mut xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    );
    for i in 1..=sheet_count {
        xml.push_str(&format!(
            r#"<Relationship Id="rId{i}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet{i}.xml"/>"#
        ));
    }
    xml.push_str(&format!(
        r#"<Relationship Id="rId{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#,
        sheet_count + 1
    ));
    xml
}

fn styles_xml() -> String {
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><fonts count="2"><font><sz val="11"/><name val="Calibri"/></font><font><b/><sz val="11"/><name val="Calibri"/></font></fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border/></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="2"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="0" fontId="1" fillId="0" borderId="0" xfId="0" applyFont="1"/></cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>"#.to_string()
}

struct ZipEntry {
    name: String,
    data: Vec<u8>,
    crc: u32,
}

fn build_zip(entries: &[ZipEntry]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();
    for entry in entries {
        let offset = out.len() as u32;
        let name_bytes = entry.name.as_bytes();
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 names
        out.extend_from_slice(&0u16.to_le_bytes()); // stored
        out.extend_from_slice(&0u16.to_le_bytes()); // time
        out.extend_from_slice(&0x0021u16.to_le_bytes()); // date 1980-01-01
        out.extend_from_slice(&entry.crc.to_le_bytes());
        out.extend_from_slice(&(entry.data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(entry.data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(&entry.data);

        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes()); // version made by
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0x0800u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0x0021u16.to_le_bytes());
        central.extend_from_slice(&entry.crc.to_le_bytes());
        central.extend_from_slice(&(entry.data.len() as u32).to_le_bytes());
        central.extend_from_slice(&(entry.data.len() as u32).to_le_bytes());
        central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name_bytes);
    }
    let central_offset = out.len() as u32;
    let central_size = central.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&central_size.to_le_bytes());
    out.extend_from_slice(&central_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

pub fn write_xlsx(sheets: &[Sheet]) -> Vec<u8> {
    let mut entries = Vec::new();
    let mut push = |name: &str, content: String| {
        let data = content.into_bytes();
        let crc = crc32fast::hash(&data);
        entries.push(ZipEntry {
            name: name.to_string(),
            data,
            crc,
        });
    };
    push("[Content_Types].xml", content_types_xml(sheets.len()));
    push("_rels/.rels", root_rels_xml());
    push("xl/workbook.xml", workbook_xml(sheets));
    push(
        "xl/_rels/workbook.xml.rels",
        workbook_rels_xml(sheets.len()),
    );
    push("xl/styles.xml", styles_xml());
    for (i, sheet) in sheets.iter().enumerate() {
        push(
            &format!("xl/worksheets/sheet{}.xml", i + 1),
            sheet_xml(sheet),
        );
    }
    build_zip(&entries)
}

fn opt_number(value: Option<f64>) -> Cell {
    match value {
        Some(v) if v.is_finite() => Cell::Number(v),
        _ => Cell::from(""),
    }
}

fn flatten_json_value(value: &Value) -> Cell {
    match value {
        Value::Null => Cell::from(""),
        Value::Bool(b) => Cell::Bool(*b),
        Value::Number(n) => n
            .as_f64()
            .map(Cell::Number)
            .unwrap_or_else(|| Cell::from(n.to_string())),
        Value::String(s) => Cell::from(s.clone()),
        other => Cell::from(other.to_string()),
    }
}

fn settings_rows(device_id: &str, snapshot: &Value, out: &mut Vec<Vec<Cell>>) {
    let kind = snapshot.get("kind").and_then(Value::as_str).unwrap_or("");
    if let Some(settings) = snapshot.get("settings").and_then(Value::as_object) {
        for (key, entry) in settings {
            let value = entry.get("value").cloned().unwrap_or(Value::Null);
            let label = entry.get("label").and_then(Value::as_str).unwrap_or(key);
            let unit = entry.get("unit").and_then(Value::as_str).unwrap_or("");
            let group = entry.get("group").and_then(Value::as_str).unwrap_or("");
            let writable = entry
                .get("writable")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            out.push(vec![
                Cell::from(device_id),
                Cell::from(kind),
                Cell::from("setting"),
                Cell::from(key.clone()),
                Cell::from(label),
                flatten_json_value(&value),
                Cell::from(unit),
                Cell::from(group),
                Cell::Bool(writable),
            ]);
        }
    }
    if let Some(tou) = snapshot
        .get("schedule")
        .and_then(|s| s.get("tou"))
        .and_then(|t| t.get("programs"))
        .and_then(Value::as_array)
    {
        for program in tou {
            let index = program.get("index").and_then(Value::as_u64).unwrap_or(0);
            let time = program.get("time").and_then(Value::as_str).unwrap_or("");
            let power = program
                .get("power_w")
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
            let soc = program
                .get("soc_percent")
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
            let charge = program.get("charge").and_then(Value::as_str).unwrap_or("");
            out.push(vec![
                Cell::from(device_id),
                Cell::from(kind),
                Cell::from("tou_program"),
                Cell::from(format!("tou_prog{index}")),
                Cell::from(time.to_string()),
                Cell::Number(power),
                Cell::from("W"),
                Cell::from(format!("charge={charge}; soc={soc}%")),
                Cell::Bool(true),
            ]);
        }
    }
    if let Some(dps) = snapshot.get("dps").and_then(Value::as_array) {
        for dp in dps {
            let code = dp.get("code").and_then(Value::as_str).unwrap_or("");
            let value = dp.get("value").cloned().unwrap_or(Value::Null);
            let kind_field = dp.get("kind").and_then(Value::as_str).unwrap_or("");
            let writable = dp.get("writable").and_then(Value::as_bool).unwrap_or(false);
            let unit = dp.get("unit").and_then(Value::as_str).unwrap_or("");
            let min = dp.get("min").and_then(Value::as_f64);
            let max = dp.get("max").and_then(Value::as_f64);
            out.push(vec![
                Cell::from(device_id),
                Cell::from(kind),
                Cell::from("tuya_dp"),
                Cell::from(code),
                Cell::from(kind_field),
                flatten_json_value(&value),
                Cell::from(unit),
                Cell::from(format!(
                    "writable={writable}; range={}..{}",
                    min.map(|v| v.to_string()).unwrap_or_default(),
                    max.map(|v| v.to_string()).unwrap_or_default()
                )),
                Cell::Bool(writable),
            ]);
        }
    }
}

pub fn build_sheets(
    analysis: &Analysis,
    measurements: &[Measurement],
    latest: &[Measurement],
    devices: &[solar_core::model::Device],
    cached_settings: &HashMap<String, Value>,
    generated_at: DateTime<Utc>,
    version: &str,
) -> Vec<Sheet> {
    let currency = &analysis.prices.currency;
    let summary = Sheet::new("Summary")
        .row_owned(xrow!("Metric", "Value", "Unit"))
        .row_owned(xrow!("generated_at", generated_at.to_rfc3339(), ""))
        .row_owned(xrow!("hub_version", version, ""))
        .row_owned(xrow!("period_hours", analysis.hours, "h"))
        .row_owned(xrow!("period_from", analysis.from.to_rfc3339(), ""))
        .row_owned(xrow!("period_to", analysis.to.to_rfc3339(), ""))
        .row_owned(xrow!("currency", currency.as_str(), ""))
        .row_owned(xrow!(
            "import_price_per_kwh",
            analysis.prices.import_price_per_kwh,
            currency.as_str()
        ))
        .row_owned(xrow!(
            "export_price_per_kwh",
            analysis.prices.export_price_per_kwh,
            currency.as_str()
        ))
        .row_owned(xrow!(
            "low_tariff_enabled",
            analysis.prices.low_tariff_enabled,
            ""
        ))
        .row_owned(xrow!(
            "low_tariff_import_price_per_kwh",
            analysis.prices.low_tariff_import_price_per_kwh,
            currency.as_str()
        ))
        .row_owned(xrow!(
            "low_tariff_export_price_per_kwh",
            analysis.prices.low_tariff_export_price_per_kwh,
            currency.as_str()
        ))
        .row_owned(xrow!(
            "low_tariff_window",
            format!(
                "{}–{}",
                analysis.prices.low_tariff_start, analysis.prices.low_tariff_end
            ),
            ""
        ))
        .row_owned(xrow!(
            "grid_fee_per_day",
            analysis.prices.grid_fee_per_day,
            currency.as_str()
        ))
        .row_owned(xrow!(
            "timezone_offset_minutes",
            analysis.prices.timezone_offset_minutes,
            "min"
        ))
        .row_owned(xrow!("pv_kwh", analysis.totals.pv_kwh, "kWh"))
        .row_owned(xrow!("load_kwh", analysis.totals.load_kwh, "kWh"))
        .row_owned(xrow!(
            "grid_import_kwh",
            analysis.totals.grid_import_kwh,
            "kWh"
        ))
        .row_owned(xrow!(
            "grid_export_kwh",
            analysis.totals.grid_export_kwh,
            "kWh"
        ))
        .row_owned(xrow!(
            "battery_charge_kwh",
            analysis.totals.battery_charge_kwh,
            "kWh"
        ))
        .row_owned(xrow!(
            "battery_discharge_kwh",
            analysis.totals.battery_discharge_kwh,
            "kWh"
        ))
        .row_owned(xrow!(
            "self_consumed_kwh",
            analysis.totals.self_consumed_kwh,
            "kWh"
        ))
        .row_owned(xrow!(
            "import_cost",
            analysis.totals.import_cost,
            currency.as_str()
        ))
        .row_owned(xrow!(
            "export_revenue",
            analysis.totals.export_revenue,
            currency.as_str()
        ))
        .row_owned(xrow!(
            "grid_fee",
            analysis.totals.grid_fee,
            currency.as_str()
        ))
        .row_owned(xrow!(
            "net_cost",
            analysis.totals.net_cost,
            currency.as_str()
        ))
        .row_owned(xrow!(
            "savings_vs_grid",
            analysis.totals.savings_vs_grid,
            currency.as_str()
        ))
        .row_owned(xrow!(
            "self_consumption_rate",
            analysis.totals.self_consumption_rate,
            "%"
        ))
        .row_owned(xrow!(
            "self_sufficiency_rate",
            analysis.totals.self_sufficiency_rate,
            "%"
        ))
        .row_owned(xrow!(
            "co2_avoided_kg",
            analysis.totals.co2_avoided_kg,
            "kg"
        ))
        .row_owned(xrow!(
            "peak_pv_hours",
            analysis.peak_pv_window.clone().unwrap_or_default(),
            ""
        ))
        .row_owned(xrow!(
            "peak_load_hours",
            analysis.peak_load_window.clone().unwrap_or_default(),
            ""
        ));

    let mut daily = Sheet::new("Daily energy").row_owned(xrow!(
        "date",
        "pv_kwh",
        "load_kwh",
        "grid_import_kwh",
        "grid_export_kwh",
        "battery_charge_kwh",
        "battery_discharge_kwh",
        "import_cost",
        "export_revenue",
        "net_cost",
        "currency"
    ));
    for d in &analysis.daily {
        daily = daily.row_owned(vec![
            Cell::from(d.date.clone()),
            d.pv_kwh.into(),
            d.load_kwh.into(),
            d.grid_import_kwh.into(),
            d.grid_export_kwh.into(),
            d.battery_charge_kwh.into(),
            d.battery_discharge_kwh.into(),
            d.import_cost.into(),
            d.export_revenue.into(),
            d.net_cost.into(),
            Cell::from(currency.as_str()),
        ]);
    }

    let mut hourly = Sheet::new("Hourly profile").row_owned(xrow!(
        "hour",
        "pv_w",
        "load_w",
        "grid_w",
        "battery_soc_pct",
        "samples",
    ));
    for p in &analysis.hourly_profile {
        hourly = hourly.row_owned(vec![
            Cell::from(format!("{:02}:00", p.hour)),
            p.pv_w.into(),
            p.load_w.into(),
            p.grid_w.into(),
            p.battery_soc_pct.into(),
            p.samples.into(),
        ]);
    }

    let mut usage = Sheet::new("Device usage").row_owned(xrow!(
        "device_id",
        "name",
        "kind",
        "role",
        "room",
        "online",
        "latest_power_w",
        "energy_total_kwh",
        "energy_today_kwh",
        "period_energy_kwh",
        "estimated_cost",
        "currency",
        "metrics_count",
    ));
    for d in &analysis.devices {
        usage = usage.row_owned(vec![
            Cell::from(d.device_id.clone()),
            Cell::from(d.name.clone()),
            Cell::from(d.kind.clone()),
            Cell::from(d.role.clone().unwrap_or_default()),
            Cell::from(d.room.clone().unwrap_or_default()),
            Cell::Bool(d.online),
            opt_number(d.latest_power_w),
            opt_number(d.energy_total_kwh),
            opt_number(d.energy_today_kwh),
            d.period_energy_kwh.into(),
            d.estimated_cost.into(),
            Cell::from(currency.as_str()),
            d.metrics_count.into(),
        ]);
    }

    let mut device_sheet = Sheet::new("Devices").row_owned(xrow!(
        "id",
        "name",
        "kind",
        "manufacturer",
        "model",
        "firmware",
        "role",
        "room",
        "icon",
        "online",
        "controls",
    ));
    for d in devices {
        device_sheet = device_sheet.row_owned(vec![
            Cell::from(d.id.clone()),
            Cell::from(d.name.clone()),
            Cell::from(d.kind.as_str().to_string()),
            Cell::from(d.manufacturer.clone().unwrap_or_default()),
            Cell::from(d.model.clone().unwrap_or_default()),
            Cell::from(d.firmware.clone().unwrap_or_default()),
            Cell::from(d.role.clone().unwrap_or_default()),
            Cell::from(d.room.clone().unwrap_or_default()),
            Cell::from(d.icon.clone().unwrap_or_default()),
            Cell::Bool(d.online),
            d.controls.len().into(),
        ]);
    }

    let mut latest_sheet = Sheet::new("Latest telemetry").row_owned(xrow!(
        "device_id",
        "metric",
        "source_metric",
        "value",
        "unit",
        "ts",
        "source",
        "quality",
    ));
    for m in latest {
        latest_sheet = latest_sheet.row_owned(vec![
            Cell::from(m.device_id.clone()),
            Cell::from(m.metric.as_str().to_string()),
            Cell::from(m.source_metric.clone().unwrap_or_default()),
            m.value.into(),
            Cell::from(m.unit.as_str().to_string()),
            Cell::from(m.ts.to_rfc3339()),
            Cell::from(m.source.as_str().to_string()),
            Cell::from(format!("{:?}", m.quality).to_lowercase()),
        ]);
    }

    let mut history = Sheet::new("History").row_owned(xrow!(
        "device_id",
        "metric",
        "source_metric",
        "value",
        "unit",
        "ts",
        "source",
        "quality",
    ));
    for m in measurements {
        history = history.row_owned(vec![
            Cell::from(m.device_id.clone()),
            Cell::from(m.metric.as_str().to_string()),
            Cell::from(m.source_metric.clone().unwrap_or_default()),
            m.value.into(),
            Cell::from(m.unit.as_str().to_string()),
            Cell::from(m.ts.to_rfc3339()),
            Cell::from(m.source.as_str().to_string()),
            Cell::from(format!("{:?}", m.quality).to_lowercase()),
        ]);
    }

    let mut settings = Sheet::new("Settings snapshot").row_owned(xrow!(
        "device_id",
        "kind",
        "section",
        "key",
        "label_or_time",
        "value",
        "unit",
        "details",
        "writable",
    ));
    let mut cached_ids: Vec<&String> = cached_settings.keys().collect();
    cached_ids.sort();
    for id in cached_ids {
        if let Some(snapshot) = cached_settings.get(id) {
            settings_rows(id, snapshot, &mut settings.rows);
        }
    }

    let mut recs = Sheet::new("AI recommendations").row_owned(xrow!(
        "id",
        "priority",
        "title",
        "detail",
        "window",
        "template",
        "rule_when",
        "rule_action",
    ));
    for r in &analysis.recommendations {
        let (rule_when, rule_action) = r
            .rule
            .as_ref()
            .map(|rule| {
                (
                    rule.when.clone(),
                    serde_json::to_string(&rule.action).unwrap_or_default(),
                )
            })
            .unwrap_or_default();
        recs = recs.row_owned(vec![
            Cell::from(r.id.clone()),
            Cell::from(r.priority.clone()),
            Cell::from(r.title.clone()),
            Cell::from(r.detail.clone()),
            Cell::from(r.window.clone().unwrap_or_default()),
            Cell::from(r.template.clone().unwrap_or_default()),
            Cell::from(rule_when),
            Cell::from(rule_action),
        ]);
    }

    let mut ai_summary = Sheet::new("AI summary").row_owned(xrow!("context", "text"));
    for line in analysis::analysis_summary(analysis).lines() {
        ai_summary = ai_summary.row_owned(xrow!(line.to_string(), String::new()));
    }

    vec![
        summary,
        daily,
        hourly,
        usage,
        device_sheet,
        latest_sheet,
        history,
        settings,
        recs,
        ai_summary,
    ]
}

/// Build the Excel workbook for the given lookback window.
pub async fn build_workbook(
    runtime: &crate::engine::HubRuntime,
    hours: i64,
) -> Result<Vec<u8>, String> {
    let hours = hours.clamp(1, 24 * 365);
    let config = runtime.config_snapshot().await;
    let devices = runtime.devices_snapshot().await;
    let overview = runtime.overview().await;
    let analysis = analysis::build_analysis(&runtime.store, &config, &devices, &overview, hours)?;
    let from = analysis.from;
    let to = analysis.to;
    let measurements = runtime
        .store
        .list_measurements_between(Some(from), Some(to), 100_000)
        .map_err(|e| e.to_string())?;
    let latest = runtime.store.latest_all().map_err(|e| e.to_string())?;
    let cached_settings = runtime.store.list_cached_settings().unwrap_or_default();
    let sheets = build_sheets(
        &analysis,
        &measurements,
        &latest,
        &devices,
        &cached_settings,
        Utc::now(),
        env!("CARGO_PKG_VERSION"),
    );
    Ok(write_xlsx(&sheets))
}

/// Structured dataset for AI models (also reused by `/api/v1/ai/dataset`).
pub async fn build_dataset(
    runtime: &crate::engine::HubRuntime,
    hours: i64,
) -> Result<Value, String> {
    let hours = hours.clamp(1, 24 * 365);
    let config = runtime.config_snapshot().await;
    let devices = runtime.devices_snapshot().await;
    let overview = runtime.overview().await;
    let analysis = analysis::build_analysis(&runtime.store, &config, &devices, &overview, hours)?;
    let cached = runtime.store.list_cached_settings().unwrap_or_default();
    let latest_all = runtime.store.latest_all().unwrap_or_default();
    let mut device_payload = Vec::new();
    for device in &devices {
        let usage = analysis
            .devices
            .iter()
            .find(|u| u.device_id == device.id)
            .cloned();
        let telemetry: Vec<Value> = latest_all
            .iter()
            .filter(|m| m.device_id == device.id)
            .map(|m| {
                serde_json::json!({
                    "metric": m.metric.as_str(),
                    "source_metric": m.source_metric,
                    "value": m.value,
                    "unit": m.unit.as_str(),
                    "ts": m.ts,
                    "source": m.source.as_str(),
                    "quality": format!("{:?}", m.quality).to_lowercase(),
                })
            })
            .collect();
        device_payload.push(serde_json::json!({
            "id": device.id,
            "name": device.name,
            "kind": device.kind.as_str(),
            "manufacturer": device.manufacturer,
            "model": device.model,
            "online": device.online,
            "role": device.role,
            "room": device.room,
            "icon": device.icon,
            "capabilities": device.capabilities,
            "controls": device.controls,
            "usage": usage,
            "telemetry": telemetry,
            "settings_snapshot": cached.get(&device.id),
        }));
    }
    let rules = runtime.rules_snapshot().await;
    let mut prices = serde_json::to_value(&analysis.prices).unwrap_or_default();
    if let Some(obj) = prices.as_object_mut() {
        obj.insert(
            "co2_kg_per_kwh".into(),
            serde_json::json!(config.energy.co2_kg_per_kwh),
        );
    }
    Ok(serde_json::json!({
        "generated_at": Utc::now(),
        "hub_version": env!("CARGO_PKG_VERSION"),
        "hours": hours,
        "currency": analysis.prices.currency,
        "prices": prices,
        "overview": overview,
        "totals": analysis.totals,
        "daily": analysis.daily,
        "hourly_profile": analysis.hourly_profile,
        "devices": device_payload,
        "peak_pv_window": analysis.peak_pv_window,
        "peak_load_window": analysis.peak_load_window,
        "cheapest_grid_window": analysis.cheapest_grid_window,
        "recommendations": analysis.recommendations,
        "rules": rules,
        "analysis_text": analysis::analysis_summary(&analysis),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_valid_stored_xlsx_container() {
        let mut sheet = Sheet::new("Summary").row_owned(xrow!("key", "value"));
        sheet = sheet.row_owned(vec![Cell::from("pv_kwh"), Cell::Number(1.5)]);
        let bytes = write_xlsx(&[sheet]);
        assert_eq!(&bytes[..4], b"PK\x03\x04");
        // EOCD signature near the end
        let tail = &bytes[bytes.len() - 22..];
        assert_eq!(&tail[..4], b"PK\x05\x06");
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("[Content_Types].xml"));
        assert!(text.contains("xl/worksheets/sheet1.xml"));
        assert!(text.contains("pv_kwh"));
    }

    #[test]
    fn escapes_xml_in_cells() {
        let sheet = Sheet::new("Test").row_owned(xrow!("<tag>", "a&b"));
        let xml = String::from_utf8_lossy(&write_xlsx(&[sheet])).to_string();
        assert!(xml.contains("&lt;tag&gt;"));
        assert!(xml.contains("a&amp;b"));
    }
}
