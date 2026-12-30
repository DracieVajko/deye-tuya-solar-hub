pub mod cloud;
pub mod local;

pub use cloud::TuyaCloudConnector;
pub use local::{DiscoveredTuya, TuyaLocalConnector, discover_tuya};

use solar_core::metric::CanonicalMetric;

/// Heuristic DP code mapping shared by the Tuya cloud and LAN connectors.
/// Unknown codes become `Other` and keep their vendor code.
pub fn metric_from_dp(code: &str) -> CanonicalMetric {
    use CanonicalMetric::*;
    match code {
        "switch" | "switch_1" | "switch_led" | "switch_1_1" | "switch_usb1" => Switch,
        "cur_power" | "power" | "phase_a_power" | "phase_b_power" | "phase_c_power" => Power,
        "cur_voltage" | "voltage" | "phase_a_voltage" | "phase_b_voltage" | "phase_c_voltage" => {
            Voltage
        }
        "cur_current" | "current" | "phase_a_current" | "phase_b_current" | "phase_c_current"
        | "charge_current" | "charge_cur" => Current,
        "temp_current" | "temperature" => Temperature,
        "humidity_value" | "humidity" => Humidity,
        "add_ele" | "meter_ele" | "total_ele" => EnergyConsumptionTotal,
        "rssi" => Rssi,
        _ => Other,
    }
}
