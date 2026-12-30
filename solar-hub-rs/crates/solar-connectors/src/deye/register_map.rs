//! Versioned Deye register maps.
//!
//! The current map targets the **three-phase LV hybrid** family
//! (`SUN-*K-SG05LP3-EU` / `SG04LP3`). Addresses and scales were corrected and
//! verified against live hardware on 2026-12-21 using the public
//! `kellerza/sunsynk` three-phase LV definitions and the `davidrapan/ha-solarman`
//! `deye_p3.yaml` register map. They are still community maps, not vendor
//! documentation: compare with the inverter display before enabling writes.
//!
//! Notes:
//! - Temperatures use `raw * 0.1 - 100`.
//! - Energy counters are 32-bit with the low word first (`swap_words`).
//! - Sign conventions kept by this map: `grid_power` positive = importing,
//!   `battery_power` positive = discharging (charging is negative).
//! - Only registers marked `WriteAllowlisted` may be written, and only through
//!   the hub's safety layer.

use crate::deye::settings::{SettingDef, three_phase_lv_settings};
use solar_core::metric::CanonicalMetric;
use solar_core::model::{Measurement, SourceKind};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegisterAccess {
    Read,
    WriteAllowlisted,
}

#[derive(Debug, Clone)]
pub struct RegisterDef {
    pub address: u16,
    pub name: &'static str,
    pub metric: CanonicalMetric,
    pub scale: f64,
    pub offset: f64,
    pub signed: bool,
    pub words: u8,
    /// 32-bit values: `true` when the first word is the low 16 bits.
    pub swap_words: bool,
    pub access: RegisterAccess,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

impl RegisterDef {
    const fn read(
        address: u16,
        name: &'static str,
        metric: CanonicalMetric,
        scale: f64,
        signed: bool,
        words: u8,
    ) -> Self {
        Self {
            address,
            name,
            metric,
            scale,
            offset: 0.0,
            signed,
            words,
            swap_words: false,
            access: RegisterAccess::Read,
            min: None,
            max: None,
        }
    }

    const fn temperature(address: u16, name: &'static str, metric: CanonicalMetric) -> Self {
        Self {
            offset: -100.0,
            ..Self::read(address, name, metric, 0.1, true, 1)
        }
    }

    const fn read_u32_low_first(
        address: u16,
        name: &'static str,
        metric: CanonicalMetric,
        scale: f64,
    ) -> Self {
        Self {
            swap_words: true,
            ..Self::read(address, name, metric, scale, false, 2)
        }
    }

    const fn write(
        address: u16,
        name: &'static str,
        metric: CanonicalMetric,
        min: f64,
        max: f64,
    ) -> Self {
        Self {
            address,
            name,
            metric,
            scale: 1.0,
            offset: 0.0,
            signed: false,
            words: 1,
            swap_words: false,
            access: RegisterAccess::WriteAllowlisted,
            min: Some(min),
            max: Some(max),
        }
    }

    /// Decode one register definition from raw 16-bit words.
    pub fn decode(&self, raw: &[u16]) -> Option<f64> {
        if raw.len() < self.words as usize {
            return None;
        }
        let combined: u32 = if self.words == 2 {
            if self.swap_words {
                ((raw[1] as u32) << 16) | raw[0] as u32
            } else {
                ((raw[0] as u32) << 16) | raw[1] as u32
            }
        } else {
            raw[0] as u32
        };
        let value = if self.signed {
            if self.words == 2 {
                (combined as i32) as f64
            } else {
                (combined as u16 as i16) as f64
            }
        } else {
            combined as f64
        };
        Some(value * self.scale + self.offset)
    }

    pub fn encode(&self, value: f64) -> Option<u16> {
        if let Some(min) = self.min
            && value < min
        {
            return None;
        }
        if let Some(max) = self.max
            && value > max
        {
            return None;
        }
        let raw = ((value - self.offset) / self.scale).round();
        if !(0.0..=65535.0).contains(&raw) {
            return None;
        }
        Some(raw as u16)
    }
}

#[derive(Debug, Clone)]
pub struct RegisterMap {
    pub model: String,
    pub registers: Vec<RegisterDef>,
    /// Readable/writable settings catalog (see `settings.rs`).
    pub settings: Vec<SettingDef>,
}

impl RegisterMap {
    pub fn for_model(model: &str) -> Self {
        let upper = model.to_ascii_uppercase();
        let model = if upper.contains("SG05LP3") || upper.contains("LP3") {
            "SUN-*K-SG05LP3-EU (three-phase LV hybrid)".to_string()
        } else {
            format!("Deye three-phase LV compatible ({model})")
        };
        Self {
            model,
            registers: three_phase_lv_registers(),
            settings: three_phase_lv_settings(),
        }
    }

    pub fn get(&self, name: &str) -> Option<&RegisterDef> {
        self.registers.iter().find(|r| r.name == name)
    }

    pub fn writable(&self) -> impl Iterator<Item = &RegisterDef> {
        self.registers
            .iter()
            .filter(|r| r.access == RegisterAccess::WriteAllowlisted)
    }

    pub fn get_setting(&self, key: &str) -> Option<&SettingDef> {
        self.settings.iter().find(|s| s.key == key)
    }

    /// Contiguous read blocks covering every setting register address.
    pub fn setting_blocks(&self) -> Vec<(u16, u16)> {
        let mut addresses: Vec<u16> = self.settings.iter().map(|s| s.address).collect();
        addresses.sort_unstable();
        addresses.dedup();
        let mut blocks: Vec<(u16, u16)> = Vec::new();
        for address in addresses {
            match blocks.last_mut() {
                Some((start, count)) if address == *start + *count && *count < 40 => *count += 1,
                _ => blocks.push((address, 1)),
            }
        }
        blocks
    }

    /// Merge contiguous registers into Modbus read blocks (max 40 registers).
    pub fn read_blocks(&self) -> Vec<(u16, u16)> {
        let mut addresses: Vec<u16> = self
            .registers
            .iter()
            .filter(|r| r.access == RegisterAccess::Read)
            .flat_map(|r| (0..r.words).map(move |offset| r.address + offset as u16))
            .collect();
        addresses.sort_unstable();
        addresses.dedup();

        let mut blocks: Vec<(u16, u16)> = Vec::new();
        for address in addresses {
            match blocks.last_mut() {
                Some((start, count)) if address == *start + *count && *count < 40 => {
                    *count += 1;
                }
                _ => blocks.push((address, 1)),
            }
        }
        blocks
    }

    /// Decode raw registers into canonical measurements. Writable-only
    /// settings are skipped so they never collide with live telemetry.
    pub fn decode_all(
        &self,
        device_id: &str,
        raw: &HashMap<u16, u16>,
        source: SourceKind,
    ) -> Vec<Measurement> {
        let mut out = Vec::new();
        for def in &self.registers {
            if def.access != RegisterAccess::Read {
                continue;
            }
            let words: Vec<u16> = (0..def.words)
                .filter_map(|offset| raw.get(&(def.address + offset as u16)).copied())
                .collect();
            if words.len() != def.words as usize {
                continue;
            }
            if let Some(value) = def.decode(&words) {
                out.push(
                    Measurement::new(device_id, def.metric, value, source)
                        .with_source_metric(def.name),
                );
            }
        }

        // PV total is not a single register on this family: sum the MPPTs.
        let pv1 = out
            .iter()
            .find(|m| m.source_metric.as_deref() == Some("pv1_power"))
            .map(|m| m.value);
        let pv2 = out
            .iter()
            .find(|m| m.source_metric.as_deref() == Some("pv2_power"))
            .map(|m| m.value);
        if let (Some(pv1), Some(pv2)) = (pv1, pv2) {
            out.push(
                Measurement::new(device_id, CanonicalMetric::PvPower, pv1 + pv2, source)
                    .with_source_metric("pv1_power+pv2_power"),
            );
        }
        out
    }
}

fn three_phase_lv_registers() -> Vec<RegisterDef> {
    use CanonicalMetric::*;
    vec![
        // --- Inverter identity / state ---
        RegisterDef::read(0x0002, "protocol_version", InverterFirmware, 1.0, false, 1),
        RegisterDef::read(0x01F4, "device_state", InverterStatus, 1.0, false, 1),
        RegisterDef::read(
            0x008E,
            "inverter_work_mode",
            InverterWorkMode,
            1.0,
            false,
            1,
        ),
        RegisterDef::read(
            0x008D,
            "inverter_energy_pattern",
            InverterEnergyPattern,
            1.0,
            false,
            1,
        ),
        RegisterDef::read(0x0091, "solar_sell", SolarSell, 1.0, false, 1),
        RegisterDef::temperature(0x021D, "inverter_temperature", InverterTemperature),
        // --- PV / solar (verified live: 0x02A4 = 345.2 V, 0x02A0 = 59 W) ---
        RegisterDef::read(0x02A0, "pv1_power", Pv1Power, 1.0, true, 1),
        RegisterDef::read(0x02A1, "pv2_power", Pv2Power, 1.0, true, 1),
        RegisterDef::read(0x02A4, "pv1_voltage", Pv1Voltage, 0.1, false, 1),
        RegisterDef::read(0x02A5, "pv1_current", PvCurrent, 0.1, false, 1),
        RegisterDef::read(0x02A6, "pv2_voltage", Pv2Voltage, 0.1, false, 1),
        // --- Battery (verified live: 0x24A temp, 0x24B 53.58 V, 0x24C 95 %) ---
        RegisterDef::temperature(0x024A, "battery_temperature", BatteryTemperature),
        RegisterDef::read(0x024B, "battery_voltage", BatteryVoltage, 0.01, false, 1),
        RegisterDef::read(0x024C, "battery_soc", BatterySoc, 1.0, false, 1),
        // Positive = discharging, negative = charging (raw sign kept).
        RegisterDef::read(0x024E, "battery_power", BatteryPower, 1.0, true, 1),
        RegisterDef::read(0x024F, "battery_current", BatteryCurrent, 0.01, true, 1),
        // --- Grid (verified live: 0x256 = 232.1 V, 0x261 = 50.04 Hz) ---
        RegisterDef::read(0x0256, "grid_voltage", GridVoltage, 0.1, false, 1),
        RegisterDef::read(0x0257, "grid_l2_voltage", GridL2Voltage, 0.1, false, 1),
        RegisterDef::read(0x0258, "grid_l3_voltage", GridL3Voltage, 0.1, false, 1),
        RegisterDef::read(0x0261, "grid_frequency", GridFrequency, 0.01, false, 1),
        // Per-phase grid power (verified live: 92 + 109 + 99 = 300 = total).
        RegisterDef::read(0x026E, "grid_l1_power", GridL1Power, 1.0, true, 1),
        RegisterDef::read(0x026F, "grid_l2_power", GridL2Power, 1.0, true, 1),
        RegisterDef::read(0x0270, "grid_l3_power", GridL3Power, 1.0, true, 1),
        // Total grid power, positive = importing (verified sign vs balance).
        RegisterDef::read(0x0271, "grid_power", GridPower, 1.0, true, 1),
        // --- Load (verified live: 0x28D = 250 W; phases 13 + 180 + 57 = 250) ---
        RegisterDef::read(0x028A, "load_l1_power", LoadL1Power, 1.0, true, 1),
        RegisterDef::read(0x028B, "load_l2_power", LoadL2Power, 1.0, true, 1),
        RegisterDef::read(0x028C, "load_l3_power", LoadL3Power, 1.0, true, 1),
        RegisterDef::read(0x028D, "load_power", LoadPower, 1.0, true, 1),
        // --- Energy counters (low word first, 0.1 kWh) ---
        RegisterDef::read_u32_low_first(
            0x0216,
            "energy_production_total",
            EnergyProductionTotal,
            0.1,
        ),
        RegisterDef::read(
            0x0211,
            "energy_production_today",
            EnergyProductionToday,
            0.1,
            false,
            1,
        ),
        RegisterDef::read(
            0x020E,
            "energy_consumption_today",
            EnergyConsumptionToday,
            0.1,
            false,
            1,
        ),
        RegisterDef::read_u32_low_first(
            0x020F,
            "energy_consumption_total",
            EnergyConsumptionTotal,
            0.1,
        ),
        RegisterDef::read(
            0x0208,
            "energy_grid_import_today",
            EnergyGridImportToday,
            0.1,
            false,
            1,
        ),
        RegisterDef::read(
            0x0209,
            "energy_grid_export_today",
            EnergyGridExportToday,
            0.1,
            false,
            1,
        ),
        RegisterDef::read(
            0x0202,
            "energy_battery_charge_today",
            EnergyBatteryChargeToday,
            0.1,
            false,
            1,
        ),
        RegisterDef::read(
            0x0203,
            "energy_battery_discharge_today",
            EnergyBatteryDischargeToday,
            0.1,
            false,
            1,
        ),
        // --- Readable settings reported as telemetry (same addresses as the
        // writable registers below; live on 2026-12-21: 210 A, 210 A) ---
        RegisterDef::read(
            0x006C,
            "battery_max_charge_current_reading",
            BatteryMaxChargeCurrent,
            1.0,
            false,
            1,
        ),
        RegisterDef::read(
            0x006D,
            "battery_max_discharge_current_reading",
            BatteryMaxDischargeCurrent,
            1.0,
            false,
            1,
        ),
        // --- Writable settings (allowlist only, verified addresses; live
        // values: max charge/discharge current 210 A, work mode 2) ---
        RegisterDef::write(
            0x006C,
            "battery_max_charge_current",
            BatteryCurrent,
            0.0,
            350.0,
        ),
        RegisterDef::write(
            0x006D,
            "battery_max_discharge_current",
            BatteryCurrent,
            0.0,
            350.0,
        ),
        RegisterDef::write(0x008E, "work_mode", InverterWorkMode, 0.0, 2.0),
    ]
}

/// Deye cloud measure-point aliases (lowercase, no separators).
pub fn metric_from_alias(key: &str) -> Option<CanonicalMetric> {
    use CanonicalMetric::*;
    let normalized: String = key
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect();
    let metric = match normalized.as_str() {
        // Local/Modbus-style aliases
        "pvpower" | "totalpvpower" | "generationpower" | "totalsolarpower" => PvPower,
        "pv1power" | "dcpowerpv1" => Pv1Power,
        "pv2power" | "dcpowerpv2" => Pv2Power,
        "pv1voltage" | "dcvoltagepv1" => Pv1Voltage,
        "pv2voltage" | "dcvoltagepv2" => Pv2Voltage,
        "pv1current" | "pv2current" | "dccurrentpv1" => PvCurrent,
        "batterysoc" | "soc" | "batterycapacity" | "bmssoc" => BatterySoc,
        "batterypower" => BatteryPower,
        "batteryvoltage" => BatteryVoltage,
        "batterycurrent" | "batterycurrent1" | "batterytotalcurrent" | "bmscurrent" => {
            BatteryCurrent
        }
        "batterytemperature" | "batterytemp" | "temperaturebattery" => BatteryTemperature,
        "gridpower" | "totalgridpower" | "gridctpower" | "totalexternalctpower" => GridPower,
        "gridpowerl1" => GridL1Power,
        "gridpowerl2" => GridL2Power,
        "gridpowerl3" => GridL3Power,
        "gridvoltage" | "gridvoltagel1" => GridVoltage,
        "gridvoltagel2" => GridL2Voltage,
        "gridvoltagel3" => GridL3Voltage,
        "gridfrequency" => GridFrequency,
        "loadpower" | "totalloadpower" | "consumptionpower" | "totalconsumptionpower" => LoadPower,
        "loadpowerl1" => LoadL1Power,
        "loadpowerl2" => LoadL2Power,
        "loadpowerl3" => LoadL3Power,
        "upspower" | "upsloadpower" => UpsPower,
        "invertertemperature" | "dctemperature" | "actemperature" => InverterTemperature,
        "workmode" => InverterWorkMode,
        "todayproduction" | "todaygeneration" | "dailyactiveproduction" => EnergyProductionToday,
        "totalproduction" | "totalgeneration" | "totalactiveproduction" => EnergyProductionTotal,
        "todayconsumption" | "dailyconsumption" => EnergyConsumptionToday,
        "totalconsumption" => EnergyConsumptionTotal,
        "todaygridimport" | "dailyenergypurchased" | "dailygridimport" => EnergyGridImportToday,
        "todaygridexport" | "dailygridfeedin" | "dailygridexport" => EnergyGridExportToday,
        "dailychargingenergy" | "dailybatterycharge" => EnergyBatteryChargeToday,
        "dailydischargingenergy" | "dailybatterydischarge" => EnergyBatteryDischargeToday,
        _ => return None,
    };
    Some(metric)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_are_contiguous_and_limited() {
        let map = RegisterMap::for_model("SG05LP3");
        let blocks = map.read_blocks();
        assert!(!blocks.is_empty());
        for (start, count) in blocks {
            assert!(count <= 40);
            assert!(start as u32 + count as u32 <= 0x10000);
        }
    }

    #[test]
    fn decodes_live_captured_values() {
        let map = RegisterMap::for_model("SG05LP3");
        // Raw registers captured from http://192.168.1.50:502 on 2026-12-21.
        let battery_temp = map.get("battery_temperature").unwrap();
        assert!((battery_temp.decode(&[1080]).unwrap() - 8.0).abs() < 1e-9);
        let battery_voltage = map.get("battery_voltage").unwrap();
        assert!((battery_voltage.decode(&[5358]).unwrap() - 53.58).abs() < 1e-9);
        let soc = map.get("battery_soc").unwrap();
        assert_eq!(soc.decode(&[95]), Some(95.0));
        let grid_frequency = map.get("grid_frequency").unwrap();
        assert!((grid_frequency.decode(&[5004]).unwrap() - 50.04).abs() < 1e-9);
        let grid_voltage = map.get("grid_voltage").unwrap();
        assert!((grid_voltage.decode(&[2321]).unwrap() - 232.1).abs() < 1e-9);
        let pv_voltage = map.get("pv1_voltage").unwrap();
        assert!((pv_voltage.decode(&[3452]).unwrap() - 345.2).abs() < 1e-9);
        let today = map.get("energy_production_today").unwrap();
        assert!((today.decode(&[2]).unwrap() - 0.2).abs() < 1e-9);
        let total = map.get("energy_production_total").unwrap();
        assert!((total.decode(&[313, 0]).unwrap() - 31.3).abs() < 1e-9);
        let consumption = map.get("energy_consumption_total").unwrap();
        assert!((consumption.decode(&[5861, 0]).unwrap() - 586.1).abs() < 1e-9);
        let battery_power = map.get("battery_power").unwrap();
        assert_eq!(battery_power.decode(&[65503]), Some(-33.0));
        let inverter_temp = map.get("inverter_temperature").unwrap();
        assert!((inverter_temp.decode(&[1259]).unwrap() - 25.9).abs() < 1e-9);
    }

    #[test]
    fn pv_total_is_summed_and_settings_are_not_decoded() {
        let map = RegisterMap::for_model("SG05LP3");
        let mut raw = HashMap::new();
        raw.insert(0x02A0u16, 59u16);
        raw.insert(0x02A1u16, 0u16);
        raw.insert(0x006Cu16, 210u16); // writable setting
        let decoded = map.decode_all("dev", &raw, SourceKind::Local);
        let pv_total = decoded
            .iter()
            .find(|m| m.metric == CanonicalMetric::PvPower)
            .unwrap();
        assert_eq!(pv_total.value, 59.0);
        assert!(
            !decoded
                .iter()
                .any(|m| m.source_metric.as_deref() == Some("battery_max_charge_current"))
        );
    }

    #[test]
    fn writable_registers_are_bounded() {
        let map = RegisterMap::for_model("SG05LP3");
        let charge = map.get("battery_max_charge_current").unwrap();
        assert_eq!(charge.address, 0x006C);
        assert_eq!(charge.encode(100.0), Some(100));
        assert_eq!(charge.encode(1_000.0), None);
        let mode = map.get("work_mode").unwrap();
        assert_eq!(mode.address, 0x008E);
        assert_eq!(mode.encode(2.0), Some(2));
        assert_eq!(mode.encode(3.0), None);
    }

    #[test]
    fn alias_mapping() {
        assert_eq!(
            metric_from_alias("PV1Power"),
            Some(CanonicalMetric::Pv1Power)
        );
        assert_eq!(
            metric_from_alias("batterySOC"),
            Some(CanonicalMetric::BatterySoc)
        );
        assert_eq!(metric_from_alias("nonsense"), None);
    }
}
