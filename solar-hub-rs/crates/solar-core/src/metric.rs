use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// Unit of a canonical metric. Kept deliberately small; everything the hub
/// stores is expressed in these units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MetricUnit {
    #[default]
    None,
    Watt,
    WattHour,
    KilowattHour,
    Volt,
    Ampere,
    Percent,
    Celsius,
    Hertz,
    Second,
    Enum,
    Boolean,
    Rssi,
}

impl MetricUnit {
    pub fn as_str(&self) -> &'static str {
        match self {
            MetricUnit::None => "",
            MetricUnit::Watt => "W",
            MetricUnit::WattHour => "Wh",
            MetricUnit::KilowattHour => "kWh",
            MetricUnit::Volt => "V",
            MetricUnit::Ampere => "A",
            MetricUnit::Percent => "%",
            MetricUnit::Celsius => "°C",
            MetricUnit::Hertz => "Hz",
            MetricUnit::Second => "s",
            MetricUnit::Enum => "enum",
            MetricUnit::Boolean => "bool",
            MetricUnit::Rssi => "dBm",
        }
    }
}

impl fmt::Display for MetricUnit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Vendor-neutral metric names. Connectors translate vendor values into these
/// names so that rules and clients never depend on a vendor's naming.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CanonicalMetric {
    PvPower,
    Pv1Power,
    Pv2Power,
    PvVoltage,
    Pv1Voltage,
    Pv2Voltage,
    PvCurrent,
    BatterySoc,
    BatteryPower,
    BatteryVoltage,
    BatteryCurrent,
    BatteryTemperature,
    BatteryCapacity,
    GridPower,
    GridL1Power,
    GridL2Power,
    GridL3Power,
    GridVoltage,
    GridL2Voltage,
    GridL3Voltage,
    GridFrequency,
    LoadPower,
    LoadL1Power,
    LoadL2Power,
    LoadL3Power,
    UpsPower,
    InverterTemperature,
    InverterWorkMode,
    InverterEnergyPattern,
    InverterStatus,
    InverterFirmware,
    SolarSell,
    BatteryMaxChargeCurrent,
    BatteryMaxDischargeCurrent,
    EnergyProductionToday,
    EnergyProductionTotal,
    EnergyConsumptionToday,
    EnergyConsumptionTotal,
    EnergyGridImportToday,
    EnergyGridExportToday,
    EnergyBatteryChargeToday,
    EnergyBatteryDischargeToday,
    Switch,
    Power,
    Voltage,
    Current,
    Temperature,
    Humidity,
    Rssi,
    Online,
    /// Vendor value that has no canonical equivalent yet. The original code is
    /// preserved in `Measurement::source_metric`.
    Other,
}

impl CanonicalMetric {
    pub fn as_str(&self) -> &'static str {
        match self {
            CanonicalMetric::PvPower => "pv_power",
            CanonicalMetric::Pv1Power => "pv1_power",
            CanonicalMetric::Pv2Power => "pv2_power",
            CanonicalMetric::PvVoltage => "pv_voltage",
            CanonicalMetric::Pv1Voltage => "pv1_voltage",
            CanonicalMetric::Pv2Voltage => "pv2_voltage",
            CanonicalMetric::PvCurrent => "pv_current",
            CanonicalMetric::BatterySoc => "battery_soc",
            CanonicalMetric::BatteryPower => "battery_power",
            CanonicalMetric::BatteryVoltage => "battery_voltage",
            CanonicalMetric::BatteryCurrent => "battery_current",
            CanonicalMetric::BatteryTemperature => "battery_temperature",
            CanonicalMetric::BatteryCapacity => "battery_capacity",
            CanonicalMetric::GridPower => "grid_power",
            CanonicalMetric::GridL1Power => "grid_l1_power",
            CanonicalMetric::GridL2Power => "grid_l2_power",
            CanonicalMetric::GridL3Power => "grid_l3_power",
            CanonicalMetric::GridVoltage => "grid_voltage",
            CanonicalMetric::GridL2Voltage => "grid_l2_voltage",
            CanonicalMetric::GridL3Voltage => "grid_l3_voltage",
            CanonicalMetric::GridFrequency => "grid_frequency",
            CanonicalMetric::LoadPower => "load_power",
            CanonicalMetric::LoadL1Power => "load_l1_power",
            CanonicalMetric::LoadL2Power => "load_l2_power",
            CanonicalMetric::LoadL3Power => "load_l3_power",
            CanonicalMetric::UpsPower => "ups_power",
            CanonicalMetric::InverterTemperature => "inverter_temperature",
            CanonicalMetric::InverterWorkMode => "inverter_work_mode",
            CanonicalMetric::InverterEnergyPattern => "inverter_energy_pattern",
            CanonicalMetric::InverterStatus => "inverter_status",
            CanonicalMetric::InverterFirmware => "inverter_firmware",
            CanonicalMetric::SolarSell => "solar_sell",
            CanonicalMetric::BatteryMaxChargeCurrent => "battery_max_charge_current",
            CanonicalMetric::BatteryMaxDischargeCurrent => "battery_max_discharge_current",
            CanonicalMetric::EnergyProductionToday => "energy_production_today",
            CanonicalMetric::EnergyProductionTotal => "energy_production_total",
            CanonicalMetric::EnergyConsumptionToday => "energy_consumption_today",
            CanonicalMetric::EnergyConsumptionTotal => "energy_consumption_total",
            CanonicalMetric::EnergyGridImportToday => "energy_grid_import_today",
            CanonicalMetric::EnergyGridExportToday => "energy_grid_export_today",
            CanonicalMetric::EnergyBatteryChargeToday => "energy_battery_charge_today",
            CanonicalMetric::EnergyBatteryDischargeToday => "energy_battery_discharge_today",
            CanonicalMetric::Switch => "switch",
            CanonicalMetric::Power => "power",
            CanonicalMetric::Voltage => "voltage",
            CanonicalMetric::Current => "current",
            CanonicalMetric::Temperature => "temperature",
            CanonicalMetric::Humidity => "humidity",
            CanonicalMetric::Rssi => "rssi",
            CanonicalMetric::Online => "online",
            CanonicalMetric::Other => "other",
        }
    }

    pub fn unit(&self) -> MetricUnit {
        use CanonicalMetric::*;
        match self {
            PvPower | Pv1Power | Pv2Power | BatteryPower | GridPower | GridL1Power
            | GridL2Power | GridL3Power | LoadPower | LoadL1Power | LoadL2Power | LoadL3Power
            | UpsPower | Power => MetricUnit::Watt,
            PvVoltage | Pv1Voltage | Pv2Voltage | BatteryVoltage | GridVoltage | GridL2Voltage
            | GridL3Voltage | Voltage => MetricUnit::Volt,
            PvCurrent
            | BatteryCurrent
            | Current
            | BatteryMaxChargeCurrent
            | BatteryMaxDischargeCurrent => MetricUnit::Ampere,
            BatterySoc | BatteryCapacity | Humidity => MetricUnit::Percent,
            BatteryTemperature | InverterTemperature | Temperature => MetricUnit::Celsius,
            GridFrequency => MetricUnit::Hertz,
            EnergyProductionToday
            | EnergyConsumptionToday
            | EnergyGridImportToday
            | EnergyGridExportToday
            | EnergyBatteryChargeToday
            | EnergyBatteryDischargeToday => MetricUnit::KilowattHour,
            EnergyProductionTotal | EnergyConsumptionTotal => MetricUnit::KilowattHour,
            InverterWorkMode | InverterEnergyPattern | InverterStatus => MetricUnit::Enum,
            InverterFirmware => MetricUnit::None,
            Switch | Online | SolarSell => MetricUnit::Boolean,
            Rssi => MetricUnit::Rssi,
            Other => MetricUnit::None,
        }
    }
}

impl fmt::Display for CanonicalMetric {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for CanonicalMetric {
    type Err = ();

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        let normalized = s.trim().to_ascii_lowercase().replace('-', "_");
        let metric = match normalized.as_str() {
            "pv_power" | "pvpower" => CanonicalMetric::PvPower,
            "pv1_power" => CanonicalMetric::Pv1Power,
            "pv2_power" => CanonicalMetric::Pv2Power,
            "pv_voltage" => CanonicalMetric::PvVoltage,
            "pv1_voltage" => CanonicalMetric::Pv1Voltage,
            "pv2_voltage" => CanonicalMetric::Pv2Voltage,
            "pv_current" => CanonicalMetric::PvCurrent,
            "battery_soc" | "soc" => CanonicalMetric::BatterySoc,
            "battery_power" => CanonicalMetric::BatteryPower,
            "battery_voltage" => CanonicalMetric::BatteryVoltage,
            "battery_current" => CanonicalMetric::BatteryCurrent,
            "battery_temperature" => CanonicalMetric::BatteryTemperature,
            "battery_capacity" => CanonicalMetric::BatteryCapacity,
            "grid_power" => CanonicalMetric::GridPower,
            "grid_l1_power" => CanonicalMetric::GridL1Power,
            "grid_l2_power" => CanonicalMetric::GridL2Power,
            "grid_l3_power" => CanonicalMetric::GridL3Power,
            "grid_voltage" => CanonicalMetric::GridVoltage,
            "grid_l2_voltage" => CanonicalMetric::GridL2Voltage,
            "grid_l3_voltage" => CanonicalMetric::GridL3Voltage,
            "grid_frequency" => CanonicalMetric::GridFrequency,
            "load_power" => CanonicalMetric::LoadPower,
            "load_l1_power" => CanonicalMetric::LoadL1Power,
            "load_l2_power" => CanonicalMetric::LoadL2Power,
            "load_l3_power" => CanonicalMetric::LoadL3Power,
            "ups_power" => CanonicalMetric::UpsPower,
            "inverter_temperature" => CanonicalMetric::InverterTemperature,
            "inverter_work_mode" | "work_mode" => CanonicalMetric::InverterWorkMode,
            "inverter_energy_pattern" | "energy_pattern" => CanonicalMetric::InverterEnergyPattern,
            "solar_sell" => CanonicalMetric::SolarSell,
            "battery_max_charge_current" => CanonicalMetric::BatteryMaxChargeCurrent,
            "battery_max_discharge_current" => CanonicalMetric::BatteryMaxDischargeCurrent,
            "inverter_status" => CanonicalMetric::InverterStatus,
            "inverter_firmware" => CanonicalMetric::InverterFirmware,
            "energy_production_today" => CanonicalMetric::EnergyProductionToday,
            "energy_production_total" => CanonicalMetric::EnergyProductionTotal,
            "energy_consumption_today" => CanonicalMetric::EnergyConsumptionToday,
            "energy_consumption_total" => CanonicalMetric::EnergyConsumptionTotal,
            "energy_grid_import_today" => CanonicalMetric::EnergyGridImportToday,
            "energy_grid_export_today" => CanonicalMetric::EnergyGridExportToday,
            "energy_battery_charge_today" => CanonicalMetric::EnergyBatteryChargeToday,
            "energy_battery_discharge_today" => CanonicalMetric::EnergyBatteryDischargeToday,
            "switch" | "switch_1" | "switch_led" => CanonicalMetric::Switch,
            "power" | "cur_power" => CanonicalMetric::Power,
            "voltage" | "cur_voltage" => CanonicalMetric::Voltage,
            "current" | "cur_current" => CanonicalMetric::Current,
            "temperature" | "temp_current" => CanonicalMetric::Temperature,
            "humidity" | "humidity_value" => CanonicalMetric::Humidity,
            "rssi" => CanonicalMetric::Rssi,
            "online" => CanonicalMetric::Online,
            _ => return Err(()),
        };
        Ok(metric)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_names() {
        for metric in [
            CanonicalMetric::PvPower,
            CanonicalMetric::BatterySoc,
            CanonicalMetric::GridPower,
        ] {
            assert_eq!(CanonicalMetric::from_str(metric.as_str()), Ok(metric));
        }
    }

    #[test]
    fn units_are_stable() {
        assert_eq!(CanonicalMetric::PvPower.unit(), MetricUnit::Watt);
        assert_eq!(CanonicalMetric::BatterySoc.unit(), MetricUnit::Percent);
    }
}
