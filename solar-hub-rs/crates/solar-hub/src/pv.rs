//! The described PV system, its expected production from PVGIS and the
//! comparison with the measured production.
//!
//! PVGIS is the free calculator of the European Commission's Joint Research
//! Centre. It is asked only when the owner turned it on, and it gets nothing
//! but the rounded position and the panel data. It must be called from a
//! server: the service does not allow calls from a web page.

use chrono::{DateTime, Datelike, Duration, NaiveDate, Timelike, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use solar_core::config::{Config, EnergyConfig, PvArrayConfig, PvSystemConfig};
use solar_core::store::{HistoryPoint, Store};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::engine::HubRuntime;

const PVGIS_URL: &str = "https://re.jrc.ec.europa.eu/api/v5_3/PVcalc";
pub const MAX_ARRAYS: usize = 8;
/// Long-term averages do not change; a month only picks up a new release.
const CACHE_DAYS: i64 = 30;
/// Fewer full days say more about the weather than about the panels.
pub const MIN_COMPARE_DAYS: usize = 14;
const COMPARE_HOURS: u32 = 24 * 31;

/// Average production of one array, as PVGIS returns it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArrayEstimate {
    pub name: String,
    /// Average kWh per day, January first.
    pub daily_kwh: Vec<f64>,
    pub monthly_kwh: Vec<f64>,
    pub yearly_kwh: f64,
    pub radiation_db: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Estimate {
    /// The questions the answers belong to; other values need a new estimate.
    pub inputs: Vec<String>,
    pub fetched_at: DateTime<Utc>,
    pub arrays: Vec<ArrayEstimate>,
}

impl Estimate {
    pub fn yearly(&self) -> f64 {
        self.arrays.iter().map(|a| a.yearly_kwh).sum()
    }

    fn month(&self, values: impl Fn(&ArrayEstimate) -> &Vec<f64>, month: u32) -> f64 {
        self.arrays
            .iter()
            .filter_map(|a| values(a).get(month as usize - 1))
            .sum()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Comparison {
    /// Days with a measurement in every daylight hour.
    pub days: usize,
    pub min_days: usize,
    pub measured_kwh: f64,
    pub expected_kwh: f64,
    /// Measured share of the long-term average; missing with too few days.
    pub percent: Option<f64>,
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

/// The PVGIS questions for this system, or what is still missing.
pub fn queries(pv: &PvSystemConfig) -> Result<Vec<String>, String> {
    let (Some(lat), Some(lon)) = (pv.latitude, pv.longitude) else {
        return Err("position is missing".into());
    };
    if pv.arrays.is_empty() {
        return Err("no panels are described".into());
    }
    Ok(pv
        .arrays
        .iter()
        .map(|a| {
            format!(
                "lat={:.2}&lon={:.2}&peakpower={}&loss={}&angle={}&aspect={}&mountingplace={}&pvtechchoice=crystSi&usehorizon=1&outputformat=json",
                lat, lon, a.peak_kwp, pv.loss_percent, a.tilt, a.azimuth, a.mounting
            )
        })
        .collect())
}

fn number(value: &Value) -> Option<f64> {
    // PVGIS writes a few of its numbers as text.
    value
        .as_f64()
        .or_else(|| value.as_str()?.trim().parse().ok())
        .filter(|n| n.is_finite())
}

pub fn parse_answer(name: &str, answer: &Value) -> Result<ArrayEstimate, String> {
    let rows = answer["outputs"]["monthly"]["fixed"]
        .as_array()
        .filter(|rows| rows.len() == 12)
        .ok_or("PVGIS sent an answer without monthly values")?;
    let mut daily_kwh = vec![0.0; 12];
    let mut monthly_kwh = vec![0.0; 12];
    for row in rows {
        let month = row["month"]
            .as_u64()
            .filter(|m| (1..=12).contains(m))
            .ok_or("PVGIS sent an unknown month")? as usize;
        daily_kwh[month - 1] = number(&row["E_d"]).ok_or("PVGIS sent no daily value")?;
        monthly_kwh[month - 1] = number(&row["E_m"]).ok_or("PVGIS sent no monthly value")?;
    }
    Ok(ArrayEstimate {
        name: name.to_string(),
        daily_kwh,
        monthly_kwh,
        yearly_kwh: number(&answer["outputs"]["totals"]["fixed"]["E_y"])
            .ok_or("PVGIS sent no yearly value")?,
        radiation_db: answer["inputs"]["meteo_data"]["radiation_db"]
            .as_str()
            .unwrap_or_default()
            .to_string(),
    })
}

/// Why there is no estimate. The page translates `code`; `detail` is for logs.
#[derive(Debug, Clone, Serialize)]
pub struct PvgisError {
    pub code: &'static str,
    pub detail: String,
}

fn failed(code: &'static str, detail: impl Into<String>) -> PvgisError {
    PvgisError {
        code,
        detail: detail.into(),
    }
}

async fn ask(client: &reqwest::Client, query: &str) -> Result<Value, PvgisError> {
    let response = client
        .get(format!("{PVGIS_URL}?{query}"))
        .send()
        .await
        .map_err(|e| failed("unavailable", e.without_url().to_string()))?;
    let status = response.status();
    // During maintenance the service redirects to a notice page.
    if status.is_redirection() || status.is_server_error() || matches!(status.as_u16(), 429 | 529) {
        return Err(failed("unavailable", format!("PVGIS answered {status}")));
    }
    let body: Value = response
        .json()
        .await
        .map_err(|_| failed("unavailable", "PVGIS did not send data"))?;
    if !status.is_success() {
        let message: String = body["message"]
            .as_str()
            .unwrap_or("unknown reason")
            .chars()
            .take(200)
            .collect();
        return Err(failed("rejected", message));
    }
    Ok(body)
}

fn cache_file(runtime: &HubRuntime) -> Option<PathBuf> {
    Some(runtime.config_path()?.parent()?.join("pvgis-cache.json"))
}

fn read_cache(path: &Path) -> Option<Estimate> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// The saved estimate, when it belongs to the present description.
pub async fn estimate(runtime: &HubRuntime) -> Option<Estimate> {
    let wanted = queries(&runtime.config_snapshot().await.pv_system).ok()?;
    read_cache(&cache_file(runtime)?).filter(|saved| saved.inputs == wanted)
}

/// Ask PVGIS and save the answer.
pub async fn refresh(runtime: &HubRuntime) -> Result<Estimate, PvgisError> {
    let config = runtime.config_snapshot().await;
    let pv = &config.pv_system;
    if !pv.pvgis_enabled {
        return Err(failed("disabled", "PVGIS is turned off in the settings"));
    }
    let inputs = queries(pv).map_err(|detail| failed("incomplete", detail))?;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none())
        .https_only(true)
        .user_agent(concat!("solarhub/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| failed("unavailable", e.to_string()))?;
    let mut arrays = Vec::new();
    for (array, query) in pv.arrays.iter().zip(&inputs) {
        let answer = ask(&client, query).await?;
        arrays.push(
            parse_answer(&array.name, &answer).map_err(|detail| failed("unavailable", detail))?,
        );
    }
    let result = Estimate {
        inputs,
        fetched_at: Utc::now(),
        arrays,
    };
    if let Some(path) = cache_file(runtime) {
        let text = serde_json::to_vec_pretty(&result).unwrap_or_default();
        if let Err(error) = std::fs::write(&path, text) {
            tracing::warn!(%error, "the PVGIS estimate could not be saved");
        }
    }
    Ok(result)
}

/// Fetch a missing or old estimate; an outage is simply tried again later.
pub fn spawn_refresher(runtime: std::sync::Arc<HubRuntime>) {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(6 * 3600)).await;
            let pv = runtime.config_snapshot().await.pv_system.clone();
            let fresh = estimate(&runtime)
                .await
                .is_some_and(|e| Utc::now() - e.fetched_at < Duration::days(CACHE_DAYS));
            if pv.pvgis_enabled
                && !fresh
                && let Err(error) = refresh(&runtime).await
            {
                tracing::info!(code = error.code, detail = %error.detail, "no PVGIS estimate yet");
            }
        }
    });
}

/// Measured kWh of every day that has a value in each daylight hour.
///
/// The hourly averages come from the store, so an outage of the hub removes
/// the day instead of making the panels look weak.
fn full_days(
    points: &[HistoryPoint],
    energy: &EnergyConfig,
    today: NaiveDate,
) -> BTreeMap<NaiveDate, f64> {
    let offset = Duration::minutes(energy.timezone_offset_minutes as i64);
    let mut days: BTreeMap<NaiveDate, (f64, BTreeSet<u32>)> = BTreeMap::new();
    for point in points.iter().filter(|p| p.value.is_finite()) {
        let local = (point.ts + offset).naive_utc();
        let day = days.entry(local.date()).or_default();
        day.0 += point.value.max(0.0) / 1000.0;
        day.1.insert(local.hour());
    }
    days.into_iter()
        .filter(|(date, (_, hours))| *date < today && (7..=19).all(|h| hours.contains(&h)))
        .map(|(date, (kwh, _))| (date, kwh))
        .collect()
}

pub fn compare(
    points: &[HistoryPoint],
    energy: &EnergyConfig,
    estimate: &Estimate,
    now: DateTime<Utc>,
) -> Comparison {
    let today = (now + Duration::minutes(energy.timezone_offset_minutes as i64)).date_naive();
    let days = full_days(points, energy, today);
    let measured: f64 = days.values().sum();
    let expected: f64 = days
        .keys()
        .map(|date| estimate.month(|a| &a.daily_kwh, date.month()))
        .sum();
    Comparison {
        days: days.len(),
        min_days: MIN_COMPARE_DAYS,
        measured_kwh: round2(measured),
        expected_kwh: round2(expected),
        percent: (days.len() >= MIN_COMPARE_DAYS && expected > 0.0)
            .then(|| (measured / expected * 100.0).round()),
    }
}

fn total_kwp(pv: &PvSystemConfig) -> f64 {
    pv.arrays.iter().map(|a| a.peak_kwp).sum()
}

/// What the description itself says, for the AI agents.
pub fn findings(pv: &PvSystemConfig, comparison: Option<&Comparison>) -> Vec<String> {
    let mut out = Vec::new();
    if pv.arrays.is_empty() {
        out.push("The panels are not described yet (Settings, Solar panels). Ask for power, tilt, direction and optimizers before judging production.".into());
        return out;
    }
    if pv.optimizers == "unknown" {
        out.push("It is not known whether the panels have optimizers. Ask before advising on shade or string layout.".into());
    }
    let mut inputs: BTreeMap<u8, Vec<&PvArrayConfig>> = BTreeMap::new();
    for array in pv.arrays.iter().filter(|a| a.mppt > 0) {
        inputs.entry(array.mppt).or_default().push(array);
    }
    for (mppt, arrays) in inputs {
        let mixed = arrays.iter().any(|a| {
            (a.azimuth - arrays[0].azimuth).abs() > 15.0 || (a.tilt - arrays[0].tilt).abs() > 15.0
        });
        if mixed && pv.optimizers != "yes" {
            out.push(format!("Panels with different directions share inverter input {mppt} without full optimizers. Have an installer check whether they are one series string; that would limit the current of the better part."));
        }
    }
    if matches!(pv.shading.as_str(), "light" | "strong") && pv.optimizers == "no" {
        out.push("Part of the day is shaded and there are no optimizers. First compare both inverter inputs hour by hour and remove the cause of the shade; optimizers are worth pricing only for a repeated loss.".into());
    }
    if let Some(kw) = pv.inverter_kw.filter(|kw| *kw > 0.0) {
        let ratio = total_kwp(pv) / kw;
        if ratio > 1.5 {
            out.push(format!("The panels have {ratio:.1} times the inverter's output. Sunny middays may be cut off; look for a flat top in pv_power."));
        }
    }
    if let Some(percent) = comparison.and_then(|c| c.percent).filter(|p| *p < 70.0) {
        out.push(format!("Measured production is {percent:.0} % of the long-term average. This can be weather, snow, shade, dirt, a full battery with export turned off, or a fault. Check them in this order before suggesting a repair."));
    }
    out
}

/// Everything about the PV system, for the page, the agents and MCP.
pub async fn status(runtime: &HubRuntime) -> Value {
    let config = runtime.config_snapshot().await;
    let pv = &config.pv_system;
    let saved = estimate(runtime).await;
    let comparison = saved
        .as_ref()
        .and_then(|e| measured(&runtime.store, &config, e));
    let month =
        (Utc::now() + Duration::minutes(config.energy.timezone_offset_minutes as i64)).month();
    // The position stays in the settings; agents may run in a cloud.
    json!({
        "described": !pv.arrays.is_empty(),
        "total_kwp": round2(total_kwp(pv)),
        "arrays": pv.arrays,
        "optimizers": pv.optimizers,
        "shading": pv.shading,
        "inverter_kw": pv.inverter_kw,
        "battery_kwh": pv.battery_kwh,
        "loss_percent": pv.loss_percent,
        "pvgis": {
            "enabled": pv.pvgis_enabled,
            "ready": saved.is_some(),
            "source": "PVGIS 5.3, European Commission, Joint Research Centre",
            "fetched_at": saved.as_ref().map(|e| e.fetched_at),
            "yearly_kwh": saved.as_ref().map(|e| e.yearly().round()),
            "yearly_kwh_per_kwp": saved.as_ref().map(|e| (e.yearly() / total_kwp(pv)).round()),
            "monthly_kwh": saved.as_ref().map(|e| (1..=12).map(|m| e.month(|a| &a.monthly_kwh, m).round()).collect::<Vec<_>>()),
            "this_month_kwh": saved.as_ref().map(|e| e.month(|a| &a.monthly_kwh, month).round()),
            "average_day_this_month_kwh": saved.as_ref().map(|e| round2(e.month(|a| &a.daily_kwh, month))),
        },
        "comparison": comparison,
        "findings": findings(pv, comparison.as_ref()),
    })
}

fn measured(store: &Store, config: &Config, estimate: &Estimate) -> Option<Comparison> {
    let points = store.history_hourly("pv_power", COMPARE_HOURS).ok()?;
    Some(compare(&points, &config.energy, estimate, Utc::now()))
}

/// The same facts as text for a language model.
pub async fn context(runtime: &HubRuntime) -> String {
    let status = status(runtime).await;
    let mut out = String::from("\nPV system described by the owner (null = not filled in):\n");
    for key in [
        "total_kwp",
        "optimizers",
        "shading",
        "inverter_kw",
        "battery_kwh",
    ] {
        out.push_str(&format!("- {key}: {}\n", status[key]));
    }
    for array in status["arrays"].as_array().into_iter().flatten() {
        out.push_str(&format!(
            "- array {}: {} kWp, tilt {}°, azimuth {}° (0 = south, -90 = east, 90 = west), inverter input {}\n",
            array["name"], array["peak_kwp"], array["tilt"], array["azimuth"], array["mppt"]
        ));
    }
    let pvgis = &status["pvgis"];
    if pvgis["ready"] == true {
        out.push_str(&format!(
            "- PVGIS long-term average: {} kWh a year, {} kWh this month, {} kWh on an average day of this month\n",
            pvgis["yearly_kwh"], pvgis["this_month_kwh"], pvgis["average_day_this_month_kwh"]
        ));
    } else {
        out.push_str("- PVGIS: no estimate available; do not invent an expected production\n");
    }
    if let Some(c) = status["comparison"].as_object() {
        out.push_str(&format!(
            "- measured {} kWh of {} kWh expected in {} full days (a share needs {} days): {} %\n",
            c["measured_kwh"], c["expected_kwh"], c["days"], c["min_days"], c["percent"]
        ));
    }
    for finding in status["findings"].as_array().into_iter().flatten() {
        out.push_str(&format!(
            "- finding: {}\n",
            finding.as_str().unwrap_or_default()
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn system() -> PvSystemConfig {
        PvSystemConfig {
            latitude: Some(48.148_598),
            longitude: Some(17.107_748),
            arrays: vec![PvArrayConfig {
                name: "Roof".into(),
                peak_kwp: 5.0,
                tilt: 35.0,
                azimuth: 0.0,
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    /// The shape of a real PVGIS 5.3 answer, including a number sent as text.
    fn answer() -> Value {
        let rows: Vec<Value> = (1..=12)
            .map(|m| json!({"month": m, "E_d": m as f64, "E_m": m as f64 * 30.0, "H(i)_d": 1.78, "H(i)_m": 55.3, "SD_m": 5.41}))
            .collect();
        json!({
            "inputs": {"meteo_data": {"radiation_db": "PVGIS-SARAH3"}},
            "outputs": {"monthly": {"fixed": rows}, "totals": {"fixed": {"E_y": 2340.0, "l_spec": "0.68", "l_total": -22.58}}}
        })
    }

    fn estimate() -> Estimate {
        Estimate {
            inputs: vec![],
            fetched_at: Utc::now(),
            arrays: vec![parse_answer("Roof", &answer()).unwrap()],
        }
    }

    #[test]
    fn only_a_rounded_position_is_sent() {
        let query = queries(&system()).unwrap().remove(0);
        assert!(query.starts_with("lat=48.15&lon=17.11&peakpower=5&loss=14&angle=35&aspect=0&"));
        assert!(!query.contains("48.148"));
        let mut empty = system();
        empty.arrays.clear();
        assert!(queries(&empty).is_err());
        assert!(queries(&PvSystemConfig::default()).is_err());
    }

    #[test]
    fn answers_are_read_and_damaged_ones_refused() {
        let array = parse_answer("Roof", &answer()).unwrap();
        assert_eq!(array.daily_kwh[11], 12.0);
        assert_eq!(array.yearly_kwh, 2340.0);
        assert_eq!(array.radiation_db, "PVGIS-SARAH3");
        assert_eq!(number(&json!("0.68")), Some(0.68));
        assert!(parse_answer("Roof", &json!({"message": "x"})).is_err());
        let mut broken = answer();
        broken["outputs"]["monthly"]["fixed"][3]["E_d"] = Value::Null;
        assert!(parse_answer("Roof", &broken).is_err());
    }

    #[test]
    fn only_full_days_are_compared() {
        let energy = EnergyConfig::default();
        let now = Utc.with_ymd_and_hms(2026, 6, 20, 12, 0, 0).unwrap();
        let mut points = Vec::new();
        for day in 1..=20 {
            for hour in 0..24 {
                // The hub was off for one afternoon.
                if day == 5 && hour > 12 {
                    continue;
                }
                points.push(HistoryPoint {
                    ts: Utc.with_ymd_and_hms(2026, 6, day, hour, 0, 0).unwrap(),
                    value: 125.0,
                });
            }
        }
        let result = compare(&points, &energy, &estimate(), now);
        // 1 to 19 June without the 5th; today is not over yet.
        assert_eq!(result.days, 18);
        assert_eq!(result.expected_kwh, 18.0 * 6.0);
        assert_eq!(result.percent, Some(50.0));
        let short = compare(&points[..48], &energy, &estimate(), now);
        assert_eq!(short.percent, None);
    }

    #[test]
    fn findings_follow_the_description() {
        assert!(findings(&PvSystemConfig::default(), None)[0].contains("not described"));
        let mut pv = system();
        pv.optimizers = "no".into();
        pv.arrays[0].mppt = 1;
        assert!(findings(&pv, None).is_empty());
        pv.arrays.push(PvArrayConfig {
            name: "East".into(),
            azimuth: -90.0,
            peak_kwp: 5.0,
            mppt: 1,
            ..Default::default()
        });
        pv.inverter_kw = Some(5.0);
        pv.shading = "light".into();
        assert_eq!(findings(&pv, None).len(), 3);
        pv.optimizers = "yes".into();
        assert_eq!(findings(&pv, None).len(), 1);
    }
}
