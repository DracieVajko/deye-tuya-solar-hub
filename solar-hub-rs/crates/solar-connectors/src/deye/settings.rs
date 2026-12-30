//! Deye/Sunsynk three-phase LV settings and Time-of-Use schedule catalog.
//!
//! Addresses, scales, ranges and enum meanings come from public community
//! documentation (verified against live registers on 2026-12-21):
//! - kellerza/sunsynk `three_phase_common.py` / `three_phase_lv.py`
//! - davidrapan/ha-solarman `deye_p3.yaml`
//!
//! Writes are performed through the hub's safety layer only. Each setting has
//! a range; enum/bitfield values preserve unrelated bits (read-modify-write).

use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingKind {
    Number,
    Bool,
    Enum,
    Time,
}

#[derive(Debug, Clone)]
pub struct SettingDef {
    pub key: String,
    pub label: String,
    pub group: String,
    pub description: String,
    pub address: u16,
    pub kind: SettingKind,
    pub scale: f64,
    pub offset: f64,
    pub signed: bool,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub unit: &'static str,
    /// Allowed enum values: (meaning, raw integer).
    pub choices: Vec<(&'static str, i64)>,
    /// Bitfield mask inside the 16-bit register (optional).
    pub bit_mask: Option<u16>,
    pub bit_shift: u8,
    pub writable: bool,
    pub source: &'static str,
}

impl SettingDef {
    fn raw_value(&self, raw: u16) -> i64 {
        match self.bit_mask {
            Some(mask) => ((raw & mask) >> self.bit_shift) as i64,
            None => raw as i64,
        }
    }

    fn number(&self, raw: u16) -> f64 {
        let value = self.raw_value(raw) as f64;
        let signed = if self.signed && self.bit_mask.is_none() && raw > 0x7FFF {
            value - 65536.0
        } else {
            value
        };
        signed * self.scale + self.offset
    }

    pub fn meaning(&self, raw: u16) -> Option<&'static str> {
        if self.kind != SettingKind::Enum {
            return None;
        }
        let value = self.raw_value(raw);
        self.choices
            .iter()
            .find(|(_, v)| *v == value)
            .map(|(label, _)| *label)
    }

    pub fn display(&self, raw: u16) -> Value {
        match self.kind {
            SettingKind::Bool => json!(self.raw_value(raw) != 0),
            SettingKind::Enum => json!(self.meaning(raw).unwrap_or("unknown")),
            SettingKind::Time => {
                let hhmm = self.raw_value(raw);
                json!(format!("{:02}:{:02}", hhmm / 100, hhmm % 100))
            }
            SettingKind::Number => json!(self.number(raw)),
        }
    }

    pub fn to_json(&self, raw: u16) -> Value {
        let mut object = json!({
            "value": self.display(raw),
            "raw": self.raw_value(raw),
            "label": self.label,
            "group": self.group,
            "unit": self.unit,
            "writable": self.writable,
            "description": self.description,
            "address": format!("0x{:04X}", self.address),
            "source": self.source,
        });
        if let Some(min) = self.min {
            object["min"] = json!(min);
        }
        if let Some(max) = self.max {
            object["max"] = json!(max);
        }
        if self.kind == SettingKind::Enum {
            object["choices"] = json!(
                self.choices
                    .iter()
                    .map(|(label, value)| json!({"value": label, "raw": value}))
                    .collect::<Vec<_>>()
            );
        }
        if let Some(mask) = self.bit_mask {
            object["bit_mask"] = json!(format!("0x{mask:04X}"));
            object["bit_shift"] = json!(self.bit_shift);
        }
        object
    }

    /// Encode a user/agent value into the 16-bit register value, applying
    /// read-modify-write semantics for bitfields.
    pub fn encode(&self, value: &Value, current_raw: u16) -> Result<u16, String> {
        let raw_field: i64 = match self.kind {
            SettingKind::Bool => match value {
                Value::Bool(b) => {
                    if *b {
                        1
                    } else {
                        0
                    }
                }
                Value::Number(n) if n.as_i64() == Some(0) || n.as_i64() == Some(1) => {
                    n.as_i64().unwrap()
                }
                Value::String(s) => match s.to_ascii_lowercase().as_str() {
                    "true" | "on" | "1" | "yes" | "enabled" => 1,
                    "false" | "off" | "0" | "no" | "disabled" => 0,
                    _ => return Err(format!("expected a boolean for '{}'", self.key)),
                },
                _ => return Err(format!("expected a boolean for '{}'", self.key)),
            },
            SettingKind::Time => {
                let raw = parse_time(value)?;
                if raw > 2359 {
                    return Err("time must be between 00:00 and 23:59".into());
                }
                raw as i64
            }
            SettingKind::Enum => match value {
                Value::String(text) => {
                    let normalized = text.to_ascii_lowercase().replace([' ', '-'], "_");
                    self.choices
                        .iter()
                        .find(|(label, _)| label.eq_ignore_ascii_case(&normalized))
                        .map(|(_, value)| *value)
                        .ok_or_else(|| {
                            format!(
                                "value '{text}' is not valid for '{}'; allowed: {:?}",
                                self.key,
                                self.choices.iter().map(|(l, _)| *l).collect::<Vec<_>>()
                            )
                        })?
                }
                Value::Number(n) => {
                    let raw = n.as_i64().ok_or_else(|| "invalid enum value".to_string())?;
                    if !self.choices.is_empty() && !self.choices.iter().any(|(_, v)| *v == raw) {
                        return Err(format!(
                            "raw enum value {raw} is not valid for '{}'; allowed: {:?}",
                            self.key, self.choices
                        ));
                    }
                    raw
                }
                _ => return Err(format!("expected an enum value for '{}'", self.key)),
            },
            SettingKind::Number => {
                let number = match value {
                    Value::Number(n) => n.as_f64(),
                    Value::String(s) => s.trim().parse::<f64>().ok(),
                    _ => None,
                }
                .ok_or_else(|| format!("expected a number for '{}'", self.key))?;
                if let Some(min) = self.min
                    && number < min
                {
                    return Err(format!(
                        "'{}' value {number} is below minimum {min}",
                        self.key
                    ));
                }
                if let Some(max) = self.max
                    && number > max
                {
                    return Err(format!(
                        "'{}' value {number} is above maximum {max}",
                        self.key
                    ));
                }
                ((number - self.offset) / self.scale).round() as i64
            }
        };

        // Range check on the raw field (after scale/bitfield) when no explicit
        // min/max exists (e.g. enum/time/bool).
        if let Some(mask) = self.bit_mask {
            let max_field = (mask >> self.bit_shift) as i64;
            if raw_field < 0 || raw_field > max_field {
                return Err(format!(
                    "'{}' value {raw_field} does not fit bitfield (0..{max_field})",
                    self.key
                ));
            }
            let cleared = current_raw & !mask;
            Ok(cleared | (((raw_field as u16) << self.bit_shift) & mask))
        } else {
            let raw_u16 = if self.signed {
                if !(-32768..=65535).contains(&raw_field) {
                    return Err(format!("'{}' raw value {raw_field} out of range", self.key));
                }
                (raw_field as i32 as i16) as u16
            } else {
                if !(0..=65535).contains(&raw_field) {
                    return Err(format!("'{}' raw value {raw_field} out of range", self.key));
                }
                raw_field as u16
            };
            Ok(raw_u16)
        }
    }
}

fn parse_time(value: &Value) -> Result<u16, String> {
    match value {
        Value::String(text) => {
            let compact = text.trim().replace(':', "");
            if compact.len() != 3 && compact.len() != 4 {
                return Err(format!("time '{text}' must look like HH:MM"));
            }
            let number: u32 = compact
                .parse()
                .map_err(|_| format!("time '{text}' must look like HH:MM"))?;
            let hours = number / 100;
            let minutes = number % 100;
            if hours > 23 || minutes > 59 {
                return Err(format!("time '{text}' is out of range (00:00..23:59)"));
            }
            Ok(number as u16)
        }
        Value::Number(n) => {
            let number = n
                .as_u64()
                .ok_or_else(|| "time must be HH:MM or HHMM".to_string())?;
            let hours = number / 100;
            let minutes = number % 100;
            if number > 2359 || hours > 23 || minutes > 59 {
                return Err(format!("time {number} is out of range (0000..2359)"));
            }
            Ok(number as u16)
        }
        _ => Err("expected a time as HH:MM or HHMM".into()),
    }
}

fn base(
    key: &str,
    label: &str,
    group: &str,
    address: u16,
    kind: SettingKind,
    unit: &'static str,
    source: &'static str,
) -> SettingDef {
    SettingDef {
        key: key.to_string(),
        label: label.to_string(),
        group: group.to_string(),
        description: String::new(),
        address,
        kind,
        scale: 1.0,
        offset: 0.0,
        signed: false,
        min: None,
        max: None,
        unit,
        choices: Vec::new(),
        bit_mask: None,
        bit_shift: 0,
        writable: true,
        source,
    }
}

#[allow(clippy::too_many_arguments)]
fn number(
    key: &str,
    label: &str,
    group: &str,
    address: u16,
    unit: &'static str,
    scale: f64,
    min: f64,
    max: f64,
    description: &str,
    source: &'static str,
) -> SettingDef {
    let mut def = base(
        key,
        label,
        group,
        address,
        SettingKind::Number,
        unit,
        source,
    );
    def.scale = scale;
    def.min = Some(min);
    def.max = Some(max);
    def.description = description.into();
    def
}

fn boolean(
    key: &str,
    label: &str,
    group: &str,
    address: u16,
    description: &str,
    source: &'static str,
) -> SettingDef {
    let mut def = base(
        key,
        label,
        group,
        address,
        SettingKind::Bool,
        "bool",
        source,
    );
    def.description = description.into();
    def
}

fn enumeration(
    key: &str,
    label: &str,
    group: &str,
    address: u16,
    choices: Vec<(&'static str, i64)>,
    description: &str,
    source: &'static str,
) -> SettingDef {
    let mut def = base(
        key,
        label,
        group,
        address,
        SettingKind::Enum,
        "enum",
        source,
    );
    def.choices = choices;
    def.min = Some(0.0);
    def.max = Some((def.choices.len().saturating_sub(1)) as f64);
    def.description = description.into();
    def
}

/// Full settings catalog for the three-phase LV hybrid family.
pub fn three_phase_lv_settings() -> Vec<SettingDef> {
    let mut out: Vec<SettingDef> = Vec::with_capacity(96);

    // --- Energy management / work mode (d_p3 Work Mode + Sunsynk settings) ---
    out.push(enumeration(
        "work_mode",
        "Work mode",
        "Energy management",
        0x008E,
        vec![
            ("export_first", 0),
            ("zero_export_to_load", 1),
            ("zero_export_to_ct", 2),
        ],
        "How surplus PV is handled: export/sell first, zero export to essential loads, or zero export with external CT.",
        "ha-solarman deye_p3 / sunsynk three_phase_common",
    ));
    out.push(enumeration(
        "energy_pattern",
        "Energy pattern",
        "Energy management",
        0x008D,
        vec![("battery_first", 0), ("load_first", 1)],
        "Dispatch priority between battery and load.",
        "ha-solarman deye_p3",
    ));
    out.push(boolean(
        "solar_sell",
        "Solar sell (export surplus)",
        "Energy management",
        0x0091,
        "Allow exporting surplus PV to the grid.",
        "ha-solarman deye_p3 / sunsynk three_phase_common",
    ));
    out.push(number(
        "export_limit_power",
        "Export surplus / max sell power",
        "Energy management",
        0x008F,
        "W",
        1.0,
        0.0,
        30000.0,
        "Maximum export power (W). Verify the scale on your firmware (some maps report 0.1 W steps).",
        "ha-solarman deye_p3 / sunsynk three_phase_common",
    ));
    out.push(number(
        "max_solar_power",
        "Max solar power limiter",
        "Energy management",
        0x0154,
        "W",
        1.0,
        0.0,
        32000.0,
        "Maximum PV power the inverter may use (W). Some firmware uses 10 W steps.",
        "ha-solarman deye_p3",
    ));
    out.push(boolean(
        "asymmetric_phase_feeding",
        "Export asymmetry",
        "Energy management",
        0x00ED,
        "Allow asymmetric phase feeding (export on individual phases).",
        "ha-solarman deye_p3",
    ));

    // --- Grid charge ---
    out.push(boolean(
        "grid_charge_enabled",
        "Grid charge enabled",
        "Grid & backup",
        0x0082,
        "Allow charging the battery from the grid when a TOU/grid-charge rule applies.",
        "sunsynk three_phase_common",
    ));
    out.push(number(
        "grid_charge_current",
        "Grid charge battery current",
        "Grid & backup",
        0x0080,
        "A",
        1.0,
        0.0,
        185.0,
        "Maximum charging current from the grid (A).",
        "sunsynk three_phase_common",
    ));
    out.push(number(
        "grid_charge_start_soc",
        "Grid charge start SOC",
        "Grid & backup",
        0x007F,
        "%",
        1.0,
        0.0,
        100.0,
        "Battery SOC at/below which grid charging starts (when enabled).",
        "sunsynk three_phase_common",
    ));

    // --- Battery limits & protection ---
    out.push(number(
        "battery_max_charge_current",
        "Battery max charge current",
        "Battery",
        0x006C,
        "A",
        1.0,
        0.0,
        350.0,
        "Maximum battery charging current (A).",
        "sunsynk three_phase_common / ha-solarman deye_p3",
    ));
    out.push(number(
        "battery_max_discharge_current",
        "Battery max discharge current",
        "Battery",
        0x006D,
        "A",
        1.0,
        0.0,
        350.0,
        "Maximum battery discharging current (A).",
        "sunsynk three_phase_common / ha-solarman deye_p3",
    ));
    out.push(number(
        "battery_equalization_voltage",
        "Battery equalization voltage",
        "Battery",
        0x0063,
        "V",
        0.01,
        41.0,
        60.0,
        "Equalization voltage for lead-acid/AGM (41–60 V). Not used by lithium BMS profiles.",
        "sunsynk three_phase_common",
    ));
    out.push(number(
        "battery_absorption_voltage",
        "Battery absorption voltage",
        "Battery",
        0x0064,
        "V",
        0.01,
        41.0,
        60.0,
        "Absorption voltage (41–60 V).",
        "sunsynk three_phase_common",
    ));
    out.push(number(
        "battery_float_voltage",
        "Battery float voltage",
        "Battery",
        0x0065,
        "V",
        0.01,
        41.0,
        60.0,
        "Float voltage (41–60 V).",
        "sunsynk three_phase_common",
    ));
    out.push(number(
        "battery_shutdown_soc",
        "Battery shutdown SOC",
        "Battery",
        0x0073,
        "%",
        1.0,
        0.0,
        100.0,
        "SOC at which the inverter shuts down the battery output.",
        "sunsynk three_phase_common",
    ));
    out.push(number(
        "battery_restart_soc",
        "Battery restart SOC",
        "Battery",
        0x0074,
        "%",
        1.0,
        0.0,
        100.0,
        "SOC at which battery output restarts after a shutdown.",
        "sunsynk three_phase_common",
    ));
    out.push(number(
        "battery_low_soc",
        "Battery low SOC",
        "Battery",
        0x0075,
        "%",
        1.0,
        0.0,
        100.0,
        "Low battery warning threshold (SOC).",
        "sunsynk three_phase_common",
    ));
    out.push(number(
        "battery_shutdown_voltage",
        "Battery shutdown voltage",
        "Battery",
        0x0076,
        "V",
        0.01,
        41.0,
        60.0,
        "Voltage at which the inverter shuts down the battery output.",
        "sunsynk three_phase_common",
    ));
    out.push(number(
        "battery_restart_voltage",
        "Battery restart voltage",
        "Battery",
        0x0077,
        "V",
        0.01,
        41.0,
        60.0,
        "Voltage at which battery output restarts.",
        "sunsynk three_phase_common",
    ));
    out.push(number(
        "battery_low_voltage",
        "Battery low voltage",
        "Battery",
        0x0078,
        "V",
        0.01,
        41.0,
        60.0,
        "Low battery warning threshold (voltage).",
        "sunsynk three_phase_common",
    ));

    // --- Time of Use master switch / weekday mask (0x0092) ---
    let mut tou_enabled = base(
        "tou_enabled",
        "Time of Use enabled",
        "Schedule (Time of Use)",
        0x0092,
        SettingKind::Bool,
        "bool",
        "sunsynk three_phase_common / ha-solarman deye_p3",
    );
    tou_enabled.description =
        "Master switch for the Time-of-Use schedule (bit 0 of register 0x0092).".into();
    tou_enabled.bit_mask = Some(0x0001);
    out.push(tou_enabled);

    let mut tou_days = number(
        "tou_days_mask",
        "TOU days mask",
        "Schedule (Time of Use)",
        0x0092,
        "mask",
        1.0,
        0.0,
        127.0,
        "Weekday bits: bit0 Monday … bit6 Sunday (preserves the enable bit).",
        "sunsynk three_phase_common / ha-solarman deye_p3",
    );
    tou_days.bit_mask = Some(0x00FE);
    tou_days.bit_shift = 1;
    out.push(tou_days);

    let tou_charge_choices = vec![("disabled", 0), ("grid", 1), ("generator", 2), ("both", 3)];
    let tou_mode_choices = vec![("none", 0), ("general", 1), ("backup", 2), ("charge", 3)];

    for index in 1..=6u16 {
        let time_addr = 0x0093 + index; // 0x0094..0x0099
        let power_addr = 0x0099 + index; // 0x009A..0x009F
        let voltage_addr = 0x009F + index; // 0x00A0..0x00A5
        let soc_addr = 0x00A5 + index; // 0x00A6..0x00AB
        let flags_addr = 0x00AB + index; // 0x00AC..0x00B1
        let group = "Schedule (Time of Use)";

        let mut time = base(
            &format!("tou_prog{index}_time"),
            &format!("Program {index} time"),
            group,
            time_addr,
            SettingKind::Time,
            "HH:MM",
            "sunsynk three_phase_common / ha-solarman deye_p3",
        );
        time.description = format!("Start time of TOU slot {index} (HH:MM, 24h clock).");
        out.push(time);

        out.push(number(
            &format!("tou_prog{index}_power"),
            &format!("Program {index} power"),
            group,
            power_addr,
            "W",
            1.0,
            0.0,
            32000.0,
            &format!("Power limit for TOU slot {index} (W)."),
            "sunsynk three_phase_common / ha-solarman deye_p3",
        ));

        out.push(number(
            &format!("tou_prog{index}_voltage"),
            &format!("Program {index} voltage"),
            group,
            voltage_addr,
            "V",
            0.01,
            41.0,
            60.0,
            &format!("Target battery voltage for TOU slot {index} (V)."),
            "sunsynk three_phase_common / ha-solarman deye_p3",
        ));

        out.push(number(
            &format!("tou_prog{index}_soc"),
            &format!("Program {index} SOC"),
            group,
            soc_addr,
            "%",
            1.0,
            0.0,
            100.0,
            &format!("Target/stop SOC for TOU slot {index} (%)."),
            "sunsynk three_phase_common / ha-solarman deye_p3",
        ));

        let mut charge = enumeration(
            &format!("tou_prog{index}_charge"),
            &format!("Program {index} charging"),
            group,
            flags_addr,
            tou_charge_choices.clone(),
            &format!("Allowed charging source during TOU slot {index}."),
            "sunsynk three_phase_common / ha-solarman deye_p3",
        );
        charge.bit_mask = Some(0x0003);
        out.push(charge);

        let mut mode = enumeration(
            &format!("tou_prog{index}_mode"),
            &format!("Program {index} work mode"),
            group,
            flags_addr,
            tou_mode_choices.clone(),
            &format!("Work mode during TOU slot {index}: none, general, backup or charge."),
            "sunsynk three_phase_common",
        );
        mode.bit_mask = Some(0x001C);
        mode.bit_shift = 2;
        out.push(mode);

        let mut sell = boolean(
            &format!("tou_prog{index}_sell"),
            &format!("Program {index} sell"),
            group,
            flags_addr,
            &format!("Allow selling to the grid during TOU slot {index} (bit 5)."),
            "sunsynk three_phase_common",
        );
        sell.bit_mask = Some(0x0020);
        sell.bit_shift = 5;
        out.push(sell);
    }

    out
}

/// Readable TOU view built from decoded setting values (raw registers).
pub fn tou_summary(defs: &[SettingDef], raw: &std::collections::HashMap<u16, u16>) -> Value {
    let mut programs = Vec::new();
    for index in 1..=6u16 {
        let get = |suffix: &str| -> Option<&SettingDef> {
            let key = format!("tou_prog{index}_{suffix}");
            defs.iter().find(|d| d.key == key)
        };
        let read = |suffix: &str| -> Value {
            get(suffix)
                .and_then(|d| raw.get(&d.address).map(|r| d.display(*r)))
                .unwrap_or(Value::Null)
        };
        programs.push(json!({
            "index": index,
            "time": read("time"),
            "power_w": read("power"),
            "voltage_v": read("voltage"),
            "soc_percent": read("soc"),
            "charge": read("charge"),
            "mode": read("mode"),
            "sell": read("sell"),
        }));
    }
    let mask = raw.get(&0x0092).copied().unwrap_or(0);
    let days = [
        "monday",
        "tuesday",
        "wednesday",
        "thursday",
        "friday",
        "saturday",
        "sunday",
    ]
    .iter()
    .enumerate()
    .filter(|(bit, _)| mask & (1 << (bit + 1)) != 0)
    .map(|(_, name)| *name)
    .collect::<Vec<_>>();
    json!({
        "tou": {
            "enabled": mask & 0x0001 != 0,
            "days_mask": (mask >> 1) & 0x7F,
            "days": days,
            "programs": programs,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn def(name: &str) -> SettingDef {
        three_phase_lv_settings()
            .into_iter()
            .find(|d| d.key == name)
            .unwrap()
    }

    #[test]
    fn decodes_work_mode_and_battery_limits() {
        let work = def("work_mode");
        assert_eq!(work.display(2), json!("zero_export_to_ct"));
        assert_eq!(work.encode(&json!("zero_export_to_load"), 2).unwrap(), 1);
        assert!(work.encode(&json!("nonsense"), 2).is_err());

        let charge = def("battery_max_charge_current");
        assert_eq!(charge.display(210), json!(210.0));
        assert_eq!(charge.encode(&json!(180), 210).unwrap(), 180);
        assert!(charge.encode(&json!(500), 210).is_err());
    }

    #[test]
    fn time_encoding_formats() {
        let time = def("tou_prog1_time");
        assert_eq!(time.display(1500), json!("15:00"));
        assert_eq!(time.encode(&json!("15:00"), 0).unwrap(), 1500);
        assert_eq!(time.encode(&json!("7:05"), 0).unwrap(), 705);
        assert_eq!(time.encode(&json!(2130), 0).unwrap(), 2130);
        assert!(time.encode(&json!("24:00"), 0).is_err());
    }

    #[test]
    fn bitfield_preserves_other_bits() {
        let charge = def("tou_prog1_charge");
        // current 0xAC = 0b0010_0001 (grid + sell bit 5) -> switch charge to generator
        let updated = charge.encode(&json!("generator"), 0b0010_0001).unwrap();
        assert_eq!(updated, 0b0010_0010);
        let mode = def("tou_prog1_mode");
        let updated = mode.encode(&json!("charge"), 0b0010_0010).unwrap();
        assert_eq!(updated, 0b0010_1110);
    }

    #[test]
    fn tou_summary_days() {
        let defs = three_phase_lv_settings();
        let mut raw = std::collections::HashMap::new();
        raw.insert(0x0092u16, 0x00FFu16);
        let summary = tou_summary(&defs, &raw);
        assert_eq!(summary["tou"]["enabled"], json!(true));
        assert_eq!(summary["tou"]["days_mask"], json!(127));
        assert_eq!(summary["tou"]["days"].as_array().unwrap().len(), 7);
    }
}
