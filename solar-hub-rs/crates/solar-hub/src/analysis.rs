//! Energy/cost analysis, device usage breakdown and deterministic optimisation
//! recommendations used by the AI dataset, Excel export and schedule planner.

use chrono::{DateTime, Datelike, Duration, FixedOffset, Timelike, Utc};
use serde::{Deserialize, Serialize};
use solar_core::config::{Config, EnergyConfig, RuleConfig};
use solar_core::model::Device;
use solar_core::store::{EnergyOverview, HistoryPoint, Store};
use std::collections::BTreeMap;

use crate::agent::template_rule;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PriceSnapshot {
    pub currency: String,
    pub import_price_per_kwh: f64,
    pub export_price_per_kwh: f64,
    pub low_tariff_enabled: bool,
    pub low_tariff_import_price_per_kwh: f64,
    pub low_tariff_export_price_per_kwh: f64,
    pub low_tariff_start: String,
    pub low_tariff_end: String,
    pub grid_fee_per_day: f64,
    pub timezone_offset_minutes: i32,
    pub season_mode: String,
}

impl From<&EnergyConfig> for PriceSnapshot {
    fn from(config: &EnergyConfig) -> Self {
        Self {
            currency: config.currency.clone(),
            import_price_per_kwh: config.import_price_per_kwh,
            export_price_per_kwh: config.export_price_per_kwh,
            low_tariff_enabled: config.low_tariff_enabled,
            low_tariff_import_price_per_kwh: config.low_tariff_import_price_per_kwh,
            low_tariff_export_price_per_kwh: config.low_tariff_export_price_per_kwh,
            low_tariff_start: config.low_tariff_start.clone(),
            low_tariff_end: config.low_tariff_end.clone(),
            grid_fee_per_day: config.grid_fee_per_day,
            timezone_offset_minutes: config.timezone_offset_minutes.clamp(-840, 840),
            season_mode: config.season_mode.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EnergyTotals {
    pub pv_kwh: f64,
    pub load_kwh: f64,
    pub grid_import_kwh: f64,
    pub grid_export_kwh: f64,
    pub battery_charge_kwh: f64,
    pub battery_discharge_kwh: f64,
    pub self_consumed_kwh: f64,
    pub import_cost: f64,
    pub export_revenue: f64,
    pub grid_fee: f64,
    pub net_cost: f64,
    pub savings_vs_grid: f64,
    pub self_consumption_rate: f64,
    pub self_sufficiency_rate: f64,
    pub co2_avoided_kg: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DailyRow {
    pub date: String,
    pub pv_kwh: f64,
    pub load_kwh: f64,
    pub grid_import_kwh: f64,
    pub grid_export_kwh: f64,
    pub battery_charge_kwh: f64,
    pub battery_discharge_kwh: f64,
    pub import_cost: f64,
    pub export_revenue: f64,
    pub net_cost: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct HourProfile {
    pub hour: u8,
    pub pv_w: f64,
    pub load_w: f64,
    pub grid_w: f64,
    pub battery_soc_pct: f64,
    pub samples: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DeviceUsage {
    pub device_id: String,
    pub name: String,
    pub kind: String,
    pub role: Option<String>,
    pub room: Option<String>,
    pub online: bool,
    pub latest_power_w: Option<f64>,
    pub energy_total_kwh: Option<f64>,
    pub energy_today_kwh: Option<f64>,
    pub period_energy_kwh: f64,
    pub estimated_cost: f64,
    pub metrics_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Recommendation {
    pub id: String,
    pub priority: String,
    pub title: String,
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule: Option<RuleConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Analysis {
    pub from: DateTime<Utc>,
    pub to: DateTime<Utc>,
    pub hours: i64,
    pub prices: PriceSnapshot,
    pub totals: EnergyTotals,
    pub daily: Vec<DailyRow>,
    pub hourly_profile: Vec<HourProfile>,
    pub devices: Vec<DeviceUsage>,
    pub peak_pv_window: Option<String>,
    pub peak_load_window: Option<String>,
    pub cheapest_grid_window: String,
    pub recommendations: Vec<Recommendation>,
}

fn local_offset(config: &EnergyConfig) -> FixedOffset {
    FixedOffset::east_opt(config.timezone_offset_minutes.clamp(-840, 840) * 60)
        .unwrap_or_else(|| FixedOffset::east_opt(0).unwrap())
}

fn parse_hhmm(text: &str, fallback: (u32, u32)) -> (u32, u32) {
    let mut parts = text.trim().split(':');
    let hour = parts.next().and_then(|p| p.parse::<u32>().ok());
    let minute = parts.next().and_then(|p| p.parse::<u32>().ok());
    match (hour, minute) {
        (Some(h), Some(m)) if h < 24 && m < 60 => (h, m),
        _ => fallback,
    }
}

/// Returns (import_price, export_price) for a UTC timestamp.
pub fn price_at(energy: &EnergyConfig, ts: DateTime<Utc>) -> (f64, f64) {
    if !energy.low_tariff_enabled {
        return (energy.import_price_per_kwh, energy.export_price_per_kwh);
    }
    let local = ts.with_timezone(&local_offset(energy));
    let minutes = local.hour() * 60 + local.minute();
    let (sh, sm) = parse_hhmm(&energy.low_tariff_start, (22, 0));
    let (eh, em) = parse_hhmm(&energy.low_tariff_end, (6, 0));
    let start = sh * 60 + sm;
    let end = eh * 60 + em;
    let in_window = if start <= end {
        minutes >= start && minutes < end
    } else {
        minutes >= start || minutes < end
    };
    if in_window {
        (
            energy.low_tariff_import_price_per_kwh,
            energy.low_tariff_export_price_per_kwh,
        )
    } else {
        (energy.import_price_per_kwh, energy.export_price_per_kwh)
    }
}

fn priced_import_export(energy: &EnergyConfig, ts: DateTime<Utc>) -> (f64, f64) {
    price_at(energy, ts)
}

/// Integrate a power series (W) into energy (kWh), optionally grouped by local
/// day and priced with tariff windows. Gaps longer than `max_gap_secs` are
/// skipped instead of being counted as full power.
fn integrate_series(
    points: &[HistoryPoint],
    energy: &EnergyConfig,
    transform: impl Fn(f64) -> f64,
) -> (f64, BTreeMap<String, f64>) {
    let mut total_kwh = 0.0;
    let mut by_day: BTreeMap<String, f64> = BTreeMap::new();
    let tz = local_offset(energy);
    for pair in points.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        let dt_secs = (b.ts - a.ts).num_seconds();
        if dt_secs <= 0 || dt_secs > 6 * 3600 {
            continue;
        }
        let va = transform(a.value);
        let vb = transform(b.value);
        if !va.is_finite() || !vb.is_finite() {
            continue;
        }
        let kwh = (va + vb) / 2.0 * (dt_secs as f64 / 3600.0) / 1000.0;
        if kwh <= 0.0 {
            continue;
        }
        total_kwh += kwh;
        let mid = a.ts + Duration::seconds(dt_secs / 2);
        let local = mid.with_timezone(&tz);
        let day = format!(
            "{:04}-{:02}-{:02}",
            local.year(),
            local.month(),
            local.day()
        );
        *by_day.entry(day).or_insert(0.0) += kwh;
    }
    (total_kwh, by_day)
}

fn series_for(
    store: &Store,
    metric: &str,
    from: DateTime<Utc>,
) -> Result<Vec<HistoryPoint>, String> {
    store
        .history(None, metric, Some(from), None, 200_000)
        .map_err(|e| e.to_string())
}

fn hour_minutes_window(energy: &EnergyConfig) -> String {
    if energy.low_tariff_enabled {
        format!(
            "{}–{}",
            energy.low_tariff_start.trim(),
            energy.low_tariff_end.trim()
        )
    } else {
        "—".into()
    }
}

pub fn build_analysis(
    store: &Store,
    config: &Config,
    devices: &[Device],
    overview: &EnergyOverview,
    hours: i64,
) -> Result<Analysis, String> {
    let hours = hours.clamp(1, 24 * 365);
    let now = Utc::now();
    let from = now - Duration::hours(hours);
    let energy = &config.energy;
    let prices = PriceSnapshot::from(energy);

    let pv_points = series_for(store, "pv_power", from)?;
    let load_points = series_for(store, "load_power", from)?;
    let grid_points = series_for(store, "grid_power", from)?;
    let battery_points = series_for(store, "battery_power", from)?;
    let soc_points = series_for(store, "battery_soc", from)?;

    let (pv_kwh, pv_days) = integrate_series(&pv_points, energy, |v| v.max(0.0));
    let (load_kwh, load_days) = integrate_series(&load_points, energy, |v| v.max(0.0));
    let (battery_charge_kwh, charge_days) =
        integrate_series(&battery_points, energy, |v| v.max(0.0));
    let (battery_discharge_kwh, discharge_days) =
        integrate_series(&battery_points, energy, |v| (-v).max(0.0));

    let mut import_cost = 0.0;
    let mut import_cost_days: BTreeMap<String, f64> = BTreeMap::new();
    let mut grid_import_kwh = 0.0;
    let mut grid_import_days: BTreeMap<String, f64> = BTreeMap::new();
    for pair in grid_points.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        let dt_secs = (b.ts - a.ts).num_seconds();
        if dt_secs <= 0 || dt_secs > 6 * 3600 {
            continue;
        }
        let va = a.value.max(0.0);
        let vb = b.value.max(0.0);
        let kwh = (va + vb) / 2.0 * (dt_secs as f64 / 3600.0) / 1000.0;
        if kwh <= 0.0 {
            continue;
        }
        let mid = a.ts + Duration::seconds(dt_secs / 2);
        let (import_price, _) = priced_import_export(energy, mid);
        let cost = kwh * import_price;
        grid_import_kwh += kwh;
        import_cost += cost;
        let local = mid.with_timezone(&local_offset(energy));
        let day = format!(
            "{:04}-{:02}-{:02}",
            local.year(),
            local.month(),
            local.day()
        );
        *grid_import_days.entry(day.clone()).or_insert(0.0) += kwh;
        *import_cost_days.entry(day).or_insert(0.0) += cost;
    }

    let mut export_revenue = 0.0;
    let mut export_days: BTreeMap<String, f64> = BTreeMap::new();
    let mut export_revenue_days: BTreeMap<String, f64> = BTreeMap::new();
    let mut grid_export_kwh = 0.0;
    for pair in grid_points.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        let dt_secs = (b.ts - a.ts).num_seconds();
        if dt_secs <= 0 || dt_secs > 6 * 3600 {
            continue;
        }
        let va = (-a.value).max(0.0);
        let vb = (-b.value).max(0.0);
        let kwh = (va + vb) / 2.0 * (dt_secs as f64 / 3600.0) / 1000.0;
        if kwh <= 0.0 {
            continue;
        }
        let mid = a.ts + Duration::seconds(dt_secs / 2);
        let (_, export_price) = priced_import_export(energy, mid);
        let revenue = kwh * export_price;
        grid_export_kwh += kwh;
        export_revenue += revenue;
        let local = mid.with_timezone(&local_offset(energy));
        let day = format!(
            "{:04}-{:02}-{:02}",
            local.year(),
            local.month(),
            local.day()
        );
        *export_days.entry(day.clone()).or_insert(0.0) += kwh;
        *export_revenue_days.entry(day).or_insert(0.0) += revenue;
    }

    let period_days = (hours as f64 / 24.0).max(1.0);
    let grid_fee = energy.grid_fee_per_day * period_days;
    let net_cost = import_cost - export_revenue + grid_fee;
    let self_consumed = (pv_kwh - grid_export_kwh).max(0.0);
    let self_consumption_rate = if pv_kwh > 0.0 {
        (self_consumed / pv_kwh * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };
    let self_sufficiency_rate = if load_kwh > 0.0 {
        ((load_kwh - grid_import_kwh).max(0.0) / load_kwh * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };
    let avg_import_price = if grid_import_kwh > 0.0 {
        import_cost / grid_import_kwh
    } else {
        energy.import_price_per_kwh
    };
    let savings_vs_grid = (load_kwh * avg_import_price - import_cost + export_revenue).max(0.0);
    let co2_avoided_kg = (self_consumed + grid_export_kwh) * energy.co2_kg_per_kwh;

    let totals = EnergyTotals {
        pv_kwh,
        load_kwh,
        grid_import_kwh,
        grid_export_kwh,
        battery_charge_kwh,
        battery_discharge_kwh,
        self_consumed_kwh: self_consumed,
        import_cost,
        export_revenue,
        grid_fee,
        net_cost,
        savings_vs_grid,
        self_consumption_rate,
        self_sufficiency_rate,
        co2_avoided_kg,
    };

    let mut dates: Vec<String> = Vec::new();
    for map in [
        &pv_days,
        &load_days,
        &grid_import_days,
        &export_days,
        &charge_days,
        &discharge_days,
    ] {
        for key in map.keys() {
            if !dates.contains(key) {
                dates.push(key.clone());
            }
        }
    }
    dates.sort();
    let mut daily = Vec::new();
    for date in dates {
        let imp_cost = *import_cost_days.get(&date).unwrap_or(&0.0);
        let exp_rev = *export_revenue_days.get(&date).unwrap_or(&0.0);
        daily.push(DailyRow {
            pv_kwh: *pv_days.get(&date).unwrap_or(&0.0),
            load_kwh: *load_days.get(&date).unwrap_or(&0.0),
            grid_import_kwh: *grid_import_days.get(&date).unwrap_or(&0.0),
            grid_export_kwh: *export_days.get(&date).unwrap_or(&0.0),
            battery_charge_kwh: *charge_days.get(&date).unwrap_or(&0.0),
            battery_discharge_kwh: *discharge_days.get(&date).unwrap_or(&0.0),
            import_cost: imp_cost,
            export_revenue: exp_rev,
            net_cost: imp_cost - exp_rev,
            date,
        });
    }

    // Hourly average profile in local time.
    let tz = local_offset(energy);
    let mut sums: BTreeMap<u8, [f64; 8]> = BTreeMap::new();
    for hour in 0..24u8 {
        sums.insert(hour, [0.0; 8]);
    }
    for (slot, points) in [
        (0usize, &pv_points),
        (1, &load_points),
        (2, &grid_points),
        (3, &soc_points),
    ] {
        for p in points {
            let entry = sums
                .entry(p.ts.with_timezone(&tz).hour() as u8)
                .or_insert([0.0; 8]);
            entry[slot * 2] += p.value;
            entry[slot * 2 + 1] += 1.0;
        }
    }
    let mut hourly_profile = Vec::new();
    for (hour, values) in sums {
        let avg = |slot: usize| {
            if values[slot * 2 + 1] > 0.0 {
                values[slot * 2] / values[slot * 2 + 1]
            } else {
                0.0
            }
        };
        hourly_profile.push(HourProfile {
            hour,
            pv_w: avg(0),
            load_w: avg(1),
            grid_w: avg(2),
            battery_soc_pct: avg(3),
            samples: values[1] as u32,
        });
    }

    // Device usage breakdown.
    let mut device_rows: Vec<DeviceUsage> = Vec::new();
    for device in devices {
        let latest = store.latest_for_device(&device.id).unwrap_or_default();
        let find_latest = |metric: &str| -> Option<f64> {
            latest
                .iter()
                .find(|m| m.metric.as_str() == metric)
                .map(|m| m.value)
        };
        let power_points = store
            .history(Some(&device.id), "power", Some(from), None, 100_000)
            .unwrap_or_default();
        let (period_kwh, _) = integrate_series(&power_points, energy, |v| v.max(0.0));
        let latest_power = find_latest("power");
        let energy_total = find_latest("energy_consumption_total");
        let energy_today = find_latest("energy_consumption_today")
            .or_else(|| find_latest("energy_production_today"));
        device_rows.push(DeviceUsage {
            device_id: device.id.clone(),
            name: device.name.clone(),
            kind: device.kind.as_str().to_string(),
            role: device.role.clone(),
            room: device.room.clone(),
            online: device.online,
            latest_power_w: latest_power,
            energy_total_kwh: energy_total,
            energy_today_kwh: energy_today,
            period_energy_kwh: period_kwh,
            estimated_cost: period_kwh * energy.import_price_per_kwh,
            metrics_count: latest.len(),
        });
    }
    device_rows.sort_by(|a, b| {
        b.period_energy_kwh
            .partial_cmp(&a.period_energy_kwh)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    // Best PV hours / peak load hours.
    let top_hours = |pick: &dyn Fn(&HourProfile) -> f64, min: f64| -> Option<String> {
        let mut hours: Vec<&HourProfile> =
            hourly_profile.iter().filter(|p| pick(p) > min).collect();
        hours.sort_by(|a, b| {
            pick(b)
                .partial_cmp(&pick(a))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let top = hours.into_iter().take(3).collect::<Vec<_>>();
        if top.is_empty() {
            return None;
        }
        let mut hs: Vec<u8> = top.iter().map(|p| p.hour).collect();
        hs.sort_unstable();
        Some(
            hs.iter()
                .map(|h| format!("{h:02}:00"))
                .collect::<Vec<_>>()
                .join(", "),
        )
    };
    let peak_pv_window = top_hours(&|p| p.pv_w, 50.0);
    let peak_load_window = top_hours(&|p| p.load_w, 50.0);
    let cheapest_grid_window = hour_minutes_window(energy);

    let recommendations = build_recommendations(
        energy,
        &totals,
        &hourly_profile,
        &device_rows,
        peak_pv_window.as_deref(),
        peak_load_window.as_deref(),
        overview,
    );

    Ok(Analysis {
        from,
        to: now,
        hours,
        prices,
        totals,
        daily,
        hourly_profile,
        devices: device_rows,
        peak_pv_window,
        peak_load_window,
        cheapest_grid_window,
        recommendations,
    })
}

/// Battery reserve target (%) suggested by winter mode.
const WINTER_BATTERY_RESERVE_PCT: f64 = 40.0;
/// Battery SOC threshold (%) above which summer mode favours export.
const SUMMER_EXPORT_SOC_PCT: f64 = 80.0;

fn build_recommendations(
    energy: &EnergyConfig,
    totals: &EnergyTotals,
    profile: &[HourProfile],
    devices: &[DeviceUsage],
    peak_pv_window: Option<&str>,
    _peak_load_window: Option<&str>,
    overview: &EnergyOverview,
) -> Vec<Recommendation> {
    let is_winter = energy.season_mode.eq_ignore_ascii_case("winter");
    let is_summer = energy.season_mode.eq_ignore_ascii_case("summer");
    let mut out = Vec::new();
    let has_role = |role: &str| devices.iter().any(|d| d.role.as_deref() == Some(role));
    let profile_owned = profile.to_vec();
    let mut sorted_surplus: Vec<&HourProfile> = profile_owned.iter().collect();
    sorted_surplus.sort_by(|a, b| {
        (b.pv_w - b.load_w)
            .partial_cmp(&(a.pv_w - a.load_w))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let best_hours: Vec<String> = sorted_surplus
        .iter()
        .filter(|p| p.pv_w - p.load_w > 100.0)
        .take(3)
        .map(|p| format!("{:02}:00", p.hour))
        .collect();
    let surplus_window = if best_hours.is_empty() {
        peak_pv_window.map(str::to_string)
    } else {
        Some(best_hours.join(", "))
    };

    if has_role("boiler") {
        let mut rec = Recommendation {
            id: "boiler-solar-window".into(),
            priority: "high".into(),
            title: "Shift boiler heating into the PV surplus window".into(),
            detail: format!(
                "PV surplus over the analysed period was {:.1} kWh (export {:.1} kWh). Run the boiler when PV production exceeds load{} and keep it off when the battery is low.",
                totals.pv_kwh,
                totals.grid_export_kwh,
                surplus_window
                    .as_ref()
                    .map(|w| format!(" (best hours: {w})"))
                    .unwrap_or_default()
            ),
            window: surplus_window.clone(),
            template: Some("pv-surplus-boiler".into()),
            rule: template_rule("pv-surplus-boiler", false),
        };
        if !energy.low_tariff_enabled {
            rec.detail
                .push_str(" Configure cheap night tariff to compare solar vs grid heating.");
        }
        out.push(rec);
    }

    if has_role("ev_charger") {
        let surplus_avg = profile
            .iter()
            .map(|p| p.pv_w - p.load_w)
            .fold(0.0_f64, f64::max)
            .max(0.0);
        let suggested_amps = ((surplus_avg / 230.0).floor() as i64).clamp(6, 32);
        let window = if energy.low_tariff_enabled && totals.grid_export_kwh < 0.5 {
            Some(hour_minutes_window(energy))
        } else {
            surplus_window.clone()
        };
        out.push(Recommendation {
            id: "ev-smart-charge".into(),
            priority: if energy.low_tariff_enabled { "high".into() } else { "medium".into() },
            title: "Charge the EV from surplus or the cheap tariff window".into(),
            detail: format!(
                "Maximum average surplus was {:.0} W, enough for about {} A at 230 V. Prefer the {} window; stop charging below 25% battery reserve.",
                surplus_avg,
                suggested_amps,
                window.clone().unwrap_or_else(|| "solar".into())
            ),
            window,
            template: Some("ev-solar-16a".into()),
            rule: template_rule("ev-solar-16a", false),
        });
        out.push(Recommendation {
            id: "ev-low-soc".into(),
            priority: "medium".into(),
            title: "Protect battery reserve from EV charging".into(),
            detail: "Add a rule that turns the EV charger off when battery SOC drops below 25%."
                .into(),
            window: None,
            template: Some("ev-stop-low-soc".into()),
            rule: template_rule("ev-stop-low-soc", false),
        });
    }

    if has_role("smart_plug") {
        out.push(Recommendation {
            id: "smart-plug-night".into(),
            priority: "medium".into(),
            title: "Turn standby smart plugs off at night or low SOC".into(),
            detail: format!(
                "Load used {:.1} kWh; turning smart plugs off when PV is low reduces night import. Grid import cost was {:.2} {}.",
                totals.load_kwh,
                totals.import_cost,
                energy.currency
            ),
            window: if energy.low_tariff_enabled { None } else { Some("night".into()) },
            template: Some("smart-plugs-night-off".into()),
            rule: template_rule("smart-plugs-night-off", false),
        });
    }

    if totals.grid_export_kwh > 0.5 && totals.savings_vs_grid > 0.0 {
        out.push(Recommendation {
            id: "export-value".into(),
            priority: if has_role("boiler") || has_role("ev_charger") { "high".into() } else { "low".into() },
            title: "Use excess PV before exporting it".into(),
            detail: format!(
                "Export was {:.1} kWh for {:.2} {} revenue, while the same energy could avoid {:.2} {} of imports when shifted to flexible loads.",
                totals.grid_export_kwh,
                totals.export_revenue,
                energy.currency,
                totals.grid_export_kwh * energy.import_price_per_kwh,
                energy.currency
            ),
            window: surplus_window.clone(),
            template: None,
            rule: None,
        });
    }

    if energy.low_tariff_enabled {
        out.push(Recommendation {
            id: "low-tariff-shift".into(),
            priority: "medium".into(),
            title: "Use the low-tariff window for grid energy".into(),
            detail: format!(
                "Low tariff {}–{} costs {:.3} {}/kWh (vs {:.3}). Schedule flexible loads and battery grid-charge there, and keep battery days/TOU slots aligned.",
                energy.low_tariff_start,
                energy.low_tariff_end,
                energy.low_tariff_import_price_per_kwh,
                energy.currency,
                energy.import_price_per_kwh
            ),
            window: Some(hour_minutes_window(energy)),
            template: None,
            rule: None,
        });
    }

    // Season-specific recommendations.
    if is_winter {
        out.push(Recommendation {
            id: "winter-heating-priority".into(),
            priority: "high".into(),
            title: "Winter mode: prioritize heating and evening battery reserve".into(),
            detail: format!(
                "Season is winter. Give boiler / water heater priority during the day and keep battery above {WINTER_BATTERY_RESERVE_PCT:.0}% for evening backup. Shift EV charging to midday surplus only."
            ),
            window: surplus_window.clone(),
            template: Some("pv-surplus-boiler".into()),
            rule: template_rule("pv-surplus-boiler", false),
        });
        if totals.grid_import_kwh > 0.5 {
            out.push(Recommendation {
                id: "winter-grid-reserve".into(),
                priority: "medium".into(),
                title: "Winter mode: avoid deep grid imports at peak price".into(),
                detail: format!(
                    "Grid import this period was {:.1} kWh. Schedule flexible loads in the {} window and delay non-critical devices until PV is available.",
                    totals.grid_import_kwh,
                    hour_minutes_window(energy)
                ),
                window: if energy.low_tariff_enabled { Some(hour_minutes_window(energy)) } else { None },
                template: None,
                rule: None,
            });
        }
    }
    if is_summer {
        out.push(Recommendation {
            id: "summer-export-priority".into(),
            priority: "high".into(),
            title: "Summer mode: export surplus before overcharging battery".into(),
            detail: format!(
                "Season is summer. Prioritize exporting excess PV once battery is above {:.0}%; avoid charging battery from grid during expensive hours.",
                overview
                    .values
                    .get("battery_soc")
                    .map(|r| r.value)
                    .unwrap_or(SUMMER_EXPORT_SOC_PCT)
            ),
            window: surplus_window.clone(),
            template: None,
            rule: None,
        });
        if has_role("air_conditioner") {
            out.push(Recommendation {
                id: "summer-cooling-pv".into(),
                priority: "medium".into(),
                title: "Summer mode: run cooling from PV surplus".into(),
                detail: "Use PV surplus for air conditioning during the hottest hours instead of exporting at low feed-in prices.".into(),
                window: peak_pv_window.map(str::to_string),
                template: None,
                rule: None,
            });
        }
    }

    // Battery reserve / inverter mode hints based on latest overview.
    let soc = overview.values.get("battery_soc").map(|r| r.value);
    if let Some(soc) = soc
        && soc < 30.0
    {
        out.push(Recommendation {
            id: "battery-reserve".into(),
            priority: "high".into(),
            title: "Battery reserve is low — reduce evening loads or charge from grid".into(),
            detail: format!(
                "Battery SOC is {:.0}%. Keep a minimum reserve for evening backup; give EV/boiler lower priority while SOC < 30%.",
                soc
            ),
            window: None,
            template: None,
            rule: None,
        });
    }
    if let Some(mode) = overview.values.get("inverter_work_mode") {
        let _ = mode;
    }
    if out.is_empty() {
        out.push(Recommendation {
            id: "collect-more".into(),
            priority: "low".into(),
            title: "Collect more history and assign device roles".into(),
            detail: "Assign roles (boiler, EV charger, smart plug) and let the hub record a few days of telemetry so schedules can be tailored to your usage.".into(),
            window: None,
            template: None,
            rule: None,
        });
    }
    out
}

/// Compact plain-text analysis block for the AI system context.
pub fn analysis_summary(analysis: &Analysis) -> String {
    let t = &analysis.totals;
    let c = &analysis.prices.currency;
    let mut out = String::new();
    out.push_str(&format!(
        "Energy analysis (last {} h, {}): PV {:.2} kWh, load {:.2} kWh, grid import {:.2} kWh (cost {:.2} {}), grid export {:.2} kWh (revenue {:.2} {}), battery charge {:.2} / discharge {:.2} kWh, net cost {:.2} {}, savings vs grid {:.2} {}, self-consumption {:.1}%, self-sufficiency {:.1}%.\n",
        analysis.hours,
        c,
        t.pv_kwh,
        t.load_kwh,
        t.grid_import_kwh,
        t.import_cost,
        c,
        t.grid_export_kwh,
        t.export_revenue,
        c,
        t.battery_charge_kwh,
        t.battery_discharge_kwh,
        t.net_cost,
        c,
        t.savings_vs_grid,
        c,
        t.self_consumption_rate,
        t.self_sufficiency_rate
    ));
    out.push_str(&format!(
        "Tariff: import {:.3} {}/kWh, export {:.3} {}/kWh, low-tariff {} ({}–{}), grid fee {:.2} {}/day, timezone offset {} min, season mode {}.\n",
        analysis.prices.import_price_per_kwh,
        c,
        analysis.prices.export_price_per_kwh,
        c,
        if analysis.prices.low_tariff_enabled { format!("{:.3} {}/kWh", analysis.prices.low_tariff_import_price_per_kwh, c) } else { "disabled".into() },
        analysis.prices.low_tariff_start,
        analysis.prices.low_tariff_end,
        analysis.prices.grid_fee_per_day,
        c,
        analysis.prices.timezone_offset_minutes,
        analysis.prices.season_mode,
    ));
    out.push_str("Hourly average profile (local time; pv/load/grid W, SOC %):\n");
    for p in &analysis.hourly_profile {
        if p.samples > 0 {
            out.push_str(&format!(
                "- {:02}:00 PV {:.0} W, load {:.0} W, grid {:.0} W, SOC {:.0}%\n",
                p.hour, p.pv_w, p.load_w, p.grid_w, p.battery_soc_pct
            ));
        }
    }
    out.push_str("Device energy usage (role, period kWh, latest W, counter kWh):\n");
    for d in analysis
        .devices
        .iter()
        .filter(|d| {
            d.period_energy_kwh > 0.01 || d.energy_total_kwh.is_some() || d.latest_power_w.is_some()
        })
        .take(20)
    {
        out.push_str(&format!(
            "- {} [{}] role={} period {:.2} kWh latest {:.0} W counter {} {}\n",
            d.name,
            d.device_id,
            d.role.as_deref().unwrap_or("untyped"),
            d.period_energy_kwh,
            d.latest_power_w.unwrap_or(0.0),
            d.energy_total_kwh
                .map(|v| format!("{v:.2} kWh"))
                .unwrap_or_else(|| "—".into()),
            if d.online { "online" } else { "offline" }
        ));
    }
    if !analysis.daily.is_empty() {
        out.push_str("Daily totals (last days):\n");
        for d in analysis.daily.iter().rev().take(10).rev() {
            out.push_str(&format!(
                "- {}: PV {:.2} kWh, load {:.2} kWh, import {:.2} kWh, export {:.2} kWh, cost {:.2} {}\n",
                d.date, d.pv_kwh, d.load_kwh, d.grid_import_kwh, d.grid_export_kwh, d.net_cost, c
            ));
        }
    }
    out.push_str("Optimisation recommendations (proposals only — confirm before writing):\n");
    for r in &analysis.recommendations {
        out.push_str(&format!(
            "- [{}] {}: {}{}\n",
            r.priority,
            r.title,
            r.detail,
            r.window
                .as_ref()
                .map(|w| format!(" (window: {w})"))
                .unwrap_or_default()
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use solar_core::model::{Device, DeviceKind};
    use solar_core::store::HistoryPoint;

    fn point(hour: u32, value: f64) -> HistoryPoint {
        HistoryPoint {
            ts: Utc.with_ymd_and_hms(2026, 6, 1, hour, 0, 0).unwrap(),
            value,
        }
    }

    #[test]
    fn integrates_power_and_prices_tariff_windows() {
        let energy = EnergyConfig {
            import_price_per_kwh: 0.30,
            export_price_per_kwh: 0.10,
            low_tariff_enabled: true,
            low_tariff_import_price_per_kwh: 0.10,
            low_tariff_export_price_per_kwh: 0.04,
            low_tariff_start: "22:00".into(),
            low_tariff_end: "06:00".into(),
            ..Default::default()
        };
        let points = vec![point(10, 2000.0), point(11, 2000.0), point(12, 2000.0)];
        let (kwh, by_day) = integrate_series(&points, &energy, |v| v.max(0.0));
        assert!((kwh - 4.0).abs() < 0.01, "kwh={kwh}");
        assert_eq!(by_day.len(), 1);
        let (import_price, export_price) =
            price_at(&energy, Utc.with_ymd_and_hms(2026, 6, 1, 12, 0, 0).unwrap());
        assert!((import_price - 0.30).abs() < 1e-9);
        assert!((export_price - 0.10).abs() < 1e-9);
        // 23:00 UTC + 60 min = 00:00 local, inside 22:00-06:00.
        let (night_import, night_export) =
            price_at(&energy, Utc.with_ymd_and_hms(2026, 6, 1, 23, 0, 0).unwrap());
        assert!((night_import - 0.10).abs() < 1e-9);
        assert!((night_export - 0.04).abs() < 1e-9);
    }

    #[test]
    fn analysis_builds_totals_and_boiler_recommendation() {
        let store = Store::open_memory().unwrap();
        let mut config = Config::default();
        config.energy.import_price_per_kwh = 0.25;
        config.energy.export_price_per_kwh = 0.08;
        let base = Utc::now() - Duration::hours(2);
        let mut measurements = Vec::new();
        for i in 0..=16 {
            let ts = base + Duration::minutes(i * 5);
            let mut pv = solar_core::model::Measurement::new(
                "inv",
                solar_core::metric::CanonicalMetric::PvPower,
                3000.0,
                solar_core::model::SourceKind::Simulated,
            );
            pv.ts = ts;
            let mut load = solar_core::model::Measurement::new(
                "inv",
                solar_core::metric::CanonicalMetric::LoadPower,
                1000.0,
                solar_core::model::SourceKind::Simulated,
            );
            load.ts = ts;
            let mut grid = solar_core::model::Measurement::new(
                "inv",
                solar_core::metric::CanonicalMetric::GridPower,
                -2000.0,
                solar_core::model::SourceKind::Simulated,
            );
            grid.ts = ts;
            let mut soc = solar_core::model::Measurement::new(
                "inv",
                solar_core::metric::CanonicalMetric::BatterySoc,
                80.0,
                solar_core::model::SourceKind::Simulated,
            );
            soc.ts = ts;
            measurements.extend([pv, load, grid, soc]);
        }
        store.insert_measurements(&measurements).unwrap();
        let mut device = Device::new("boiler-1", "Boiler", DeviceKind::TuyaDevice);
        device.role = Some("boiler".into());
        let overview = store.overview(300).unwrap();
        let analysis = build_analysis(&store, &config, &[device], &overview, 24).unwrap();
        assert!(analysis.totals.pv_kwh > 0.05);
        assert!(analysis.totals.grid_export_kwh > 0.0);
        assert!(
            analysis
                .recommendations
                .iter()
                .any(|r| r.id == "boiler-solar-window")
        );
        let text = analysis_summary(&analysis);
        assert!(text.contains("Energy analysis"));
    }

    #[test]
    fn season_mode_switches_recommendations() {
        let store = Store::open_memory().unwrap();
        let mut config = Config::default();
        let base = Utc::now() - Duration::hours(2);
        let mut measurements = Vec::new();
        for i in 0..=16 {
            let ts = base + Duration::minutes(i * 5);
            let mut pv = solar_core::model::Measurement::new(
                "inv",
                solar_core::metric::CanonicalMetric::PvPower,
                3000.0,
                solar_core::model::SourceKind::Simulated,
            );
            pv.ts = ts;
            let mut load = solar_core::model::Measurement::new(
                "inv",
                solar_core::metric::CanonicalMetric::LoadPower,
                1000.0,
                solar_core::model::SourceKind::Simulated,
            );
            load.ts = ts;
            let mut grid = solar_core::model::Measurement::new(
                "inv",
                solar_core::metric::CanonicalMetric::GridPower,
                -2000.0,
                solar_core::model::SourceKind::Simulated,
            );
            grid.ts = ts;
            let mut soc = solar_core::model::Measurement::new(
                "inv",
                solar_core::metric::CanonicalMetric::BatterySoc,
                80.0,
                solar_core::model::SourceKind::Simulated,
            );
            soc.ts = ts;
            measurements.extend([pv, load, grid, soc]);
        }
        store.insert_measurements(&measurements).unwrap();
        let mut ac = Device::new("ac-1", "Air conditioner", DeviceKind::TuyaDevice);
        ac.role = Some("air_conditioner".into());
        let devices = [ac];
        let overview = store.overview(300).unwrap();

        config.energy.season_mode = "winter".into();
        let winter = build_analysis(&store, &config, &devices, &overview, 24).unwrap();
        assert!(
            winter
                .recommendations
                .iter()
                .any(|r| r.id == "winter-heating-priority")
        );
        assert!(
            !winter
                .recommendations
                .iter()
                .any(|r| r.id.starts_with("summer-"))
        );
        let winter_detail = winter
            .recommendations
            .iter()
            .find(|r| r.id == "winter-heating-priority")
            .map(|r| r.detail.clone())
            .unwrap_or_default();
        assert!(winter_detail.contains("40%"), "detail={winter_detail}");

        config.energy.season_mode = "summer".into();
        let summer = build_analysis(&store, &config, &devices, &overview, 24).unwrap();
        assert!(
            summer
                .recommendations
                .iter()
                .any(|r| r.id == "summer-export-priority")
        );
        assert!(
            summer
                .recommendations
                .iter()
                .any(|r| r.id == "summer-cooling-pv")
        );
        assert!(
            !summer
                .recommendations
                .iter()
                .any(|r| r.id.starts_with("winter-"))
        );
        assert!(analysis_summary(&summer).contains("season mode summer"));

        config.energy.season_mode = "off".into();
        let off = build_analysis(&store, &config, &devices, &overview, 24).unwrap();
        assert!(
            !off.recommendations
                .iter()
                .any(|r| r.id.starts_with("winter-") || r.id.starts_with("summer-"))
        );
    }

    #[test]
    fn analysis_derives_grid_import_and_export_from_signed_grid_power() {
        // H5: celkový odber a dodávka do siete sa odvodia zo znamienka grid_power
        // (kladné = import, záporné = export), takže P1/Eastron merače hlásiace
        // import a export zvlášť nie sú v prehľade ako `other`.
        let store = Store::open_memory().unwrap();
        let config = Config::default();
        let base = Utc::now() - Duration::hours(2);
        let mut measurements = Vec::new();
        // hodina importu 2000 W a hodina exportu 1500 W (každý vzorka 5 min).
        for i in 0..=12 {
            let ts = base + Duration::minutes(i * 5);
            let mut grid = solar_core::model::Measurement::new(
                "meter-1",
                solar_core::metric::CanonicalMetric::GridPower,
                if i < 6 { 2000.0 } else { -1500.0 },
                solar_core::model::SourceKind::Simulated,
            );
            grid.ts = ts;
            measurements.push(grid);
        }
        store.insert_measurements(&measurements).unwrap();
        let device = Device::new("meter-1", "Grid meter", DeviceKind::Other("meter".into()));
        let overview = store.overview(300).unwrap();
        let analysis = build_analysis(&store, &config, &[device], &overview, 24).unwrap();
        assert!(
            (analysis.totals.grid_import_kwh - 0.9167).abs() < 0.01,
            "import={}",
            analysis.totals.grid_import_kwh
        );
        assert!(
            (analysis.totals.grid_export_kwh - 0.8125).abs() < 0.01,
            "export={}",
            analysis.totals.grid_export_kwh
        );
    }
}
