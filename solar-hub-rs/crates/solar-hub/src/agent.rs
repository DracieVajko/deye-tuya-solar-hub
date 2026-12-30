//! Energy advisor agent: built-in skill/rules and a deterministic planner for
//! common device, automation and UI requests. Planning is separated from
//! execution so the API can ask for explicit confirmation before writes.

use serde_json::{Value, json};
use solar_core::config::{RuleActionConfig, RuleConfig};
use solar_core::model::{Device, DeviceKind};

#[derive(Debug, Clone, Copy)]
pub struct AgentSkill {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub content: &'static str,
}

pub const AGENT_SKILLS: &[AgentSkill] = &[
    AgentSkill {
        id: "tuya-energy-devices",
        name: "Tuya energy devices",
        description: "Read power/energy DPs and safely control Tuya smart plugs, boilers and EV chargers through the safety gate.",
        content: include_str!("../skills/tuya-energy-devices.md"),
    },
    AgentSkill {
        id: "deye-hybrid-inverter",
        name: "Deye hybrid inverter",
        description: "Interpret Deye telemetry, work modes, battery limits, grid charge and Time-of-Use settings without touching protected registers.",
        content: include_str!("../skills/deye-hybrid-inverter.md"),
    },
    AgentSkill {
        id: "solar-system-optimization",
        name: "Solar system optimization",
        description: "Optimize on-grid, off-grid and hybrid systems with PV surplus, battery reserve, tariffs and flexible loads.",
        content: include_str!("../skills/solar-system-optimization.md"),
    },
    AgentSkill {
        id: "energy-data-analysis",
        name: "Energy data analysis",
        description: "Use reports, AI analysis, datasets and Excel exports to analyze behavior, costs and device usage and build schedules.",
        content: include_str!("../skills/energy-data-analysis.md"),
    },
    AgentSkill {
        id: "pv-optimization-sources",
        name: "Solar optimization with sources",
        description: "Sourced facts about panels, optimizers, dirt, battery care, inverter modes, EV, hot water, heat pumps and smart plugs.",
        content: include_str!("../skills/pv-optimization-sources.md"),
    },
];

pub const AGENT_SKILL: &str = "Deye & Tuya Solar Hub Agent — energy advisor and safe operator.\n\
Skills (full guides are in /api/v1/ai/skills):\n\
1. tuya-energy-devices: read Tuya power/energy DPs (cur_power, cur_voltage, cur_current, add_ele/meter_ele), roles, controls and cached DPs; control switches, EV current (Set16A/Set32A/Set40A/Set50A/set80a) and settings only through the safety gate (allowlist + confirmation + audit), respecting type/range and rate limit 1199.\n\
2. deye-hybrid-inverter: read PV/grid/load/battery metrics and daily/total energy counters; understand work modes, energy pattern, TOU slots, grid charge and battery current limits; settings writes are local read-back only; grid protection, anti-islanding, firmware and raw register writes are permanently denied.\n\
3. solar-system-optimization: optimize on-grid, off-grid and hybrid systems — maximize self-consumption, keep battery reserve, shift flexible loads to PV surplus or low-tariff windows, export only surplus, propose incremental changes and dry-run rules.\n\
4. energy-data-analysis: use /api/v1/energy/report, /api/v1/ai/analysis, /api/v1/ai/dataset, /api/v1/export/xlsx, cached settings snapshots and history; compute kWh, costs, savings, self-consumption/self-sufficiency and hourly profiles; build rules from canonical metrics and confirm before saving.\n\
5. Explain live PV, grid, battery and load state, call out stale data, and answer in the user's language with units and one concrete next step.\n\
6. Diagnose errors and failures using recent hub logs, events, command audit and UI/API errors in the context; explain the error code, likely cause and next step.\n\
7. pv-optimization-sources: compare the described PV system (power, tilt, direction, optimizers yes/no, shade) and its PVGIS expected production with the measured production, and use the sourced topics (/api/v1/ai/knowledge) for physical, hardware and software improvements.";

pub const AGENT_RULES: &[&str] = &[
    "Never invent device ids, commands, DP codes, numbers or automation results.",
    "Reads and advice are free; write actions and rule changes need explicit user confirmation (UI shows Confirm & run).",
    "Permanent denials stay denied: grid protection, anti-islanding, firmware update, raw Modbus/register writes, custom control.",
    "Cloud/Tuya writes also require safety.allow_cloud_control=true and a matching allowlist entry.",
    "Ask a short follow-up question when the target device, setpoint or rule is ambiguous, then act.",
    "Prefer templates and explain what will happen before/after executing an action.",
    "Keep answers concise, concrete and grounded in the supplied telemetry, tool results and analysis.",
    "Never expose secrets, tokens, passwords or raw .env contents.",
    "When diagnosing an error, quote its code/start, explain the likely cause and fix, and mention the raw detail is available for copying if needed.",
    "When proposing schedules or optimization, base them on measured history, electricity prices, device usage and inverter settings; state assumptions and expected savings, respect battery reserve/SOC and device limits, and dry-run first when uncertain.",
    "Distinguish on-grid, off-grid and hybrid modes: off-grid prioritizes battery reserve and critical loads; on-grid hybrid prioritizes self-consumption and export value; confirm before changing TOU/work mode/battery limits.",
    "Judge PV production only against the PVGIS estimate in the context and only from full days; without an estimate say what is missing. Name the source of every general number you use.",
    "Work on a roof, on DC cables or inside the inverter and battery belongs to a qualified installer; never describe it as a do-it-yourself step.",
    "Inspect cached Deye/Tuya settings snapshots and current controls before recommending setpoints; prefer small incremental changes (e.g. EV current in steps) and mention the verification step.",
];

/// Whether an agent-mode message asks for optimization, savings analysis or a schedule.
pub fn wants_optimization(message: &str) -> bool {
    let msg = normalize(message);
    has_any(
        &msg,
        &[
            "optimaliz",
            "optimal",
            "schedule",
            "plan",
            "rozvrh",
            "naplanuj",
            "planuj",
            "usetr",
            "saving",
            "savings",
            "znizit",
            "zniz",
            "tarif",
            "price",
            "cena",
            "cost",
            "naklad",
            "analyza",
            "analyze",
            "analysis",
            "odporuc",
            "recommend",
            "co mam robit",
            "co robit",
            "navrh",
            "propose",
            "inteligent",
            "smart plan",
        ],
    )
}

pub fn system_prompt(base: &str) -> String {
    format!(
        "{base}\n\n{AGENT_SKILL}\n\nRules the agent must follow:\n{}",
        AGENT_RULES
            .iter()
            .map(|r| format!("- {r}"))
            .collect::<Vec<_>>()
            .join("\n")
    )
}

#[derive(Debug, Clone)]
pub enum Intent {
    Command {
        device_id: String,
        device_name: String,
        command: String,
        value: Value,
        reason: String,
    },
    SaveRule {
        rule: RuleConfig,
        reason: String,
    },
    Ui {
        action: String,
        device_id: Option<String>,
        device_name: Option<String>,
        value: Option<String>,
        reason: String,
    },
}

pub fn normalize(text: &str) -> String {
    let lowered = text.to_lowercase();
    lowered
        .chars()
        .map(|c| match c {
            'á' | 'ä' | 'â' | 'à' => 'a',
            'č' => 'c',
            'ď' => 'd',
            'é' | 'ě' | 'è' | 'ê' => 'e',
            'í' | 'ì' | 'î' => 'i',
            'ľ' | 'ĺ' | 'ł' => 'l',
            'ň' => 'n',
            'ó' | 'ô' | 'ö' | 'ò' => 'o',
            'ŕ' | 'ř' => 'r',
            'š' => 's',
            'ť' | 'ţ' => 't',
            'ú' | 'ů' | 'ü' | 'ù' => 'u',
            'ý' | 'ÿ' => 'y',
            'ž' => 'z',
            _ => c,
        })
        .collect()
}

fn has_any(text: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| text.contains(needle))
}

fn tokens(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect()
}

fn find_named_devices(message: &str, devices: &[Device]) -> Vec<Device> {
    let mut matches: Vec<(usize, Device)> = devices
        .iter()
        .filter_map(|device| {
            let name = normalize(&device.name);
            let id = normalize(&device.id);
            let hit = (!name.is_empty() && message.contains(&name))
                || (!id.is_empty() && id.len() > 4 && message.contains(&id));
            hit.then(|| (name.len().max(id.len()), device.clone()))
        })
        .collect();
    matches.sort_by_key(|b| std::cmp::Reverse(b.0));
    if let Some((best_len, _)) = matches.first() {
        let best = *best_len;
        matches.retain(|(len, _)| *len == best);
    }
    matches.into_iter().map(|(_, d)| d).collect()
}

fn find_role_devices(message: &str, devices: &[Device]) -> Vec<Device> {
    let wanted: Vec<&str> = if has_any(message, &["bojler", "boiler", "ohrievac", "water heater"]) {
        vec!["boiler", "water_heater"]
    } else if has_any(message, &["nabij", "charger", "ev ", "ev-", "auto "]) {
        vec!["ev_charger"]
    } else if has_any(message, &["zastrck", "smart plug", "plug", "zasuvk"]) {
        vec!["smart_plug"]
    } else if has_any(message, &["kamera", "camera"]) {
        vec!["camera"]
    } else if has_any(message, &["svetlo", "light"]) {
        vec!["lighting"]
    } else if has_any(message, &["cerpadlo", "pump"]) {
        vec!["pool_pump", "irrigation"]
    } else if has_any(message, &["klima", "air condition"]) {
        vec!["air_conditioner"]
    } else {
        vec![]
    };
    if wanted.is_empty() {
        return vec![];
    }
    devices
        .iter()
        .filter(|d| d.role.as_deref().is_some_and(|r| wanted.contains(&r)))
        .cloned()
        .collect()
}

fn switch_command(device: &Device) -> String {
    let controls = device
        .controls
        .iter()
        .filter(|c| c.writable && c.code.starts_with("switch"));
    let codes: Vec<&str> = controls.map(|c| c.code.as_str()).collect();
    if codes.contains(&"switch_1") {
        "switch_1".into()
    } else {
        "switch".into()
    }
}

fn ev_current_command(device: &Device, amps: f64) -> String {
    let mut candidates: Vec<&str> = device
        .controls
        .iter()
        .filter(|c| {
            c.writable
                && c.code.to_ascii_lowercase().starts_with("set")
                && c.code.to_ascii_lowercase().ends_with('a')
        })
        .map(|c| c.code.as_str())
        .collect();
    if !candidates.is_empty() {
        let fitting: Vec<&str> = candidates
            .iter()
            .copied()
            .filter(|code| {
                let control = device.controls.iter().find(|c| c.code == *code);
                control.is_some_and(|c| {
                    c.min.is_none_or(|m| amps >= m) && c.max.is_none_or(|m| amps <= m)
                })
            })
            .collect();
        if fitting.iter().any(|c| c.eq_ignore_ascii_case("Set32A")) {
            return "Set32A".into();
        }
        if let Some(code) = fitting.first() {
            return (*code).to_string();
        }
        candidates.sort();
        if let Some(code) = candidates.first() {
            return (*code).to_string();
        }
    }
    if amps <= 16.0 {
        "Set16A".into()
    } else if amps <= 32.0 {
        "Set32A".into()
    } else if amps <= 40.0 {
        "Set40A".into()
    } else if amps <= 50.0 {
        "Set50A".into()
    } else {
        "set80a".into()
    }
}

fn extract_amps(message: &str) -> Option<f64> {
    let lower = normalize(message);
    if !has_any(
        &lower,
        &[
            "nastav", "set", "daj", "zmen", "uprav", "prud", "current", "amp", "a ", "limit",
            "obmedz",
        ],
    ) {
        return None;
    }
    let toks = tokens(&lower);
    let mut numbers: Vec<f64> = Vec::new();
    for (i, tok) in toks.iter().enumerate() {
        let numeric = tok.parse::<f64>().ok().or_else(|| {
            let prefix: String = tok
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            let suffix = &tok[prefix.len()..];
            if !prefix.is_empty() && matches!(suffix, "a" | "amp" | "amps" | "amper" | "ampery") {
                prefix.parse::<f64>().ok()
            } else {
                None
            }
        });
        if let Some(value) = numeric
            && value.is_finite()
            && (0.0..=125.0).contains(&value)
        {
            let next = toks.get(i + 1).map(String::as_str).unwrap_or("");
            let next_is_amp = next.starts_with("amp") || next == "a";
            let prev = toks
                .get(i.wrapping_sub(1))
                .map(String::as_str)
                .unwrap_or("");
            let prev_is_set = has_any(prev, &["na", "to", "at", "set", "prud", "current"]);
            if next_is_amp || prev_is_set || numbers.is_empty() {
                numbers.push(value);
            }
        }
    }
    numbers.last().copied()
}

pub fn template_rule(id: &str, dry_run: bool) -> Option<RuleConfig> {
    let mut rule = RuleConfig {
        id: id.to_string(),
        enabled: true,
        dry_run,
        ..Default::default()
    };
    match id {
        "pv-surplus-boiler" => {
            rule.name = "PV surplus → boiler on".into();
            rule.when = "grid_power < -1500 AND battery_soc > 85".into();
            rule.for_seconds = 60;
            rule.cooldown_seconds = 300;
            rule.action = RuleActionConfig::CommandRole {
                role: "boiler".into(),
                command: "switch_1".into(),
                value: json!(true),
            };
        }
        "boiler-off-no-surplus" => {
            rule.name = "Boiler off without PV surplus".into();
            rule.when = "grid_power > 200 AND battery_soc < 70".into();
            rule.for_seconds = 120;
            rule.cooldown_seconds = 300;
            rule.action = RuleActionConfig::CommandRole {
                role: "boiler".into(),
                command: "switch_1".into(),
                value: json!(false),
            };
        }
        "ev-solar-16a" => {
            rule.name = "EV charger current 16 A on surplus".into();
            rule.when = "pv_power > 2000 AND battery_soc > 70".into();
            rule.for_seconds = 120;
            rule.cooldown_seconds = 600;
            rule.action = RuleActionConfig::CommandRole {
                role: "ev_charger".into(),
                command: "Set32A".into(),
                value: json!(16),
            };
        }
        "ev-stop-low-soc" => {
            rule.name = "EV charger off when battery low".into();
            rule.when = "battery_soc < 25".into();
            rule.for_seconds = 30;
            rule.cooldown_seconds = 300;
            rule.action = RuleActionConfig::CommandRole {
                role: "ev_charger".into(),
                command: "switch_1".into(),
                value: json!(false),
            };
        }
        "smart-plugs-night-off" => {
            rule.name = "Smart plugs off at night / low battery".into();
            rule.when = "pv_power < 50 AND battery_soc < 40".into();
            rule.for_seconds = 120;
            rule.cooldown_seconds = 600;
            rule.action = RuleActionConfig::CommandRole {
                role: "smart_plug".into(),
                command: "switch_1".into(),
                value: json!(false),
            };
        }
        "notify-surplus" => {
            rule.name = "Notify when PV surplus is high".into();
            rule.when = "grid_power < -2500 AND battery_soc > 90".into();
            rule.for_seconds = 120;
            rule.cooldown_seconds = 900;
            rule.action = RuleActionConfig::Notify {
                message: "High PV surplus: consider boiler or EV charging".into(),
            };
        }
        _ => return None,
    }
    Some(rule)
}

fn plan_rule(message: &str) -> Option<RuleConfig> {
    if !has_any(
        message,
        &[
            "rule",
            "pravidlo",
            "politik",
            "policy",
            "automat",
            "automatizac",
        ],
    ) || !has_any(
        message,
        &[
            "vytvor", "pridaj", "uloz", "nastav", "create", "add", "save", "make",
        ],
    ) {
        return None;
    }
    let dry_run = has_any(message, &["dry", "dry-run", "test", "skus", "simul"]);
    let template = if has_any(message, &["ev ", "ev-", "auto ", "nabij", "charger"]) {
        if has_any(message, &["stop", "vypni", "off", "low", "niz", "mal"]) {
            "ev-stop-low-soc"
        } else {
            "ev-solar-16a"
        }
    } else if has_any(message, &["bojler", "boiler", "ohrievac"]) {
        if has_any(message, &["vypni", "off", "bez prebytku", "no surplus"]) {
            "boiler-off-no-surplus"
        } else {
            "pv-surplus-boiler"
        }
    } else if has_any(message, &["smart plug", "zastrck", "plug", "zasuvk"]) {
        "smart-plugs-night-off"
    } else if has_any(message, &["notif", "upozorn", "notify"]) {
        "notify-surplus"
    } else if has_any(message, &["prebytok", "surplus"]) {
        "pv-surplus-boiler"
    } else {
        return None;
    };
    template_rule(template, dry_run)
}

/// Plan actionable intents from a user message. Pure function (no I/O).
pub fn plan(message: &str, devices: &[Device], existing_rules: &[RuleConfig]) -> Vec<Intent> {
    let msg = normalize(message.trim());
    if msg.is_empty() {
        return Vec::new();
    }
    let mut intents = Vec::new();

    // UI customization intents (executed by the Web UI).
    if has_any(&msg, &["skry", "hide"]) && !has_any(&msg, &["zobraz", "show hidden", "odkry"]) {
        let targets = named_or_role(&msg, devices);
        for device in targets {
            intents.push(Intent::Ui {
                action: "hide_device".into(),
                device_id: Some(device.id.clone()),
                device_name: Some(device.name.clone()),
                value: None,
                reason: format!("hide device {}", device.name),
            });
        }
        if !intents.is_empty() {
            return intents;
        }
    }
    if has_any(
        &msg,
        &[
            "zobraz skryte",
            "show hidden",
            "zobraz skryt",
            "odkry skryte",
        ],
    ) {
        intents.push(Intent::Ui {
            action: "show_hidden".into(),
            device_id: None,
            device_name: None,
            value: Some("true".into()),
            reason: "show hidden devices".into(),
        });
        return intents;
    }
    if has_any(&msg, &["zorad", "usporiadaj", "sort", "order"]) {
        let value = if has_any(&msg, &["miestnost", "room", "izb", "miestnost"]) {
            Some("room")
        } else if has_any(&msg, &["offline", "online"]) {
            Some("online")
        } else if has_any(&msg, &["nazov", "name", "abc"]) {
            Some("name")
        } else if has_any(&msg, &["typ", "type", "role"]) {
            Some("type")
        } else {
            None
        };
        if let Some(sort) = value {
            intents.push(Intent::Ui {
                action: "sort_devices".into(),
                device_id: None,
                device_name: None,
                value: Some(sort.into()),
                reason: format!("sort devices by {sort}"),
            });
            return intents;
        }
    }
    if has_any(&msg, &["reset", "obnov"])
        && has_any(
            &msg,
            &["ui", "rozlozenie", "layout", "dashboard", "nastenu"],
        )
    {
        intents.push(Intent::Ui {
            action: "reset_ui".into(),
            device_id: None,
            device_name: None,
            value: None,
            reason: "reset UI layout".into(),
        });
        return intents;
    }

    // Automation policy creation.
    if let Some(rule) = plan_rule(&msg) {
        let exists = existing_rules.iter().any(|r| r.id == rule.id);
        let reason = if exists {
            format!("update automation rule {}", rule.id)
        } else {
            format!("create automation rule {}", rule.id)
        };
        intents.push(Intent::SaveRule { rule, reason });
        return intents;
    }

    // EV current setpoint.
    if has_any(
        &msg,
        &[
            "ev ", "ev-", "nabij", "charger", "auto ", "set32", "set16", "prud", "current",
        ],
    ) && let Some(amps) = extract_amps(&msg)
    {
        let target = devices
            .iter()
            .find(|d| d.role.as_deref() == Some("ev_charger"))
            .or_else(|| devices.iter().find(|d| normalize(&d.name).contains("ev")))
            .or_else(|| {
                devices
                    .iter()
                    .find(|d| normalize(&d.name).contains("nabij"))
            });
        if let Some(device) = target {
            if amps <= 0.0 {
                intents.push(Intent::Command {
                    device_id: device.id.clone(),
                    device_name: device.name.clone(),
                    command: switch_command(device),
                    value: json!(false),
                    reason: "EV current 0 A → switch off".into(),
                });
            } else {
                let code = ev_current_command(device, amps);
                intents.push(Intent::Command {
                    device_id: device.id.clone(),
                    device_name: device.name.clone(),
                    command: code,
                    value: json!(amps),
                    reason: format!("set {} current to {amps} A", device.name),
                });
            }
            return intents;
        }
    }

    // On / off commands.
    let turn_on = has_any(
        &msg,
        &[
            "zapni",
            "zapnut",
            "zapni ",
            "turn on",
            "switch on",
            "enable",
            "on ",
        ],
    );
    let turn_off = has_any(
        &msg,
        &[
            "vypni",
            "vypnut",
            "vypni ",
            "turn off",
            "switch off",
            "disable",
        ],
    );
    if turn_on != turn_off {
        let targets = named_or_role(&msg, devices);
        for device in targets {
            if matches!(device.kind, DeviceKind::DeyeInverter) {
                continue;
            }
            intents.push(Intent::Command {
                device_id: device.id.clone(),
                device_name: device.name.clone(),
                command: switch_command(&device),
                value: json!(turn_on),
                reason: format!(
                    "turn {} {}",
                    device.name,
                    if turn_on { "on" } else { "off" }
                ),
            });
        }
    }
    intents
}

fn named_or_role(msg: &str, devices: &[Device]) -> Vec<Device> {
    let named = find_named_devices(msg, devices);
    if !named.is_empty() {
        return named;
    }
    find_role_devices(msg, devices)
}

#[cfg(test)]
mod tests {
    use super::*;
    use solar_core::metric::CanonicalMetric;
    use solar_core::model::{Capability, DeviceControl};

    fn tuya(id: &str, name: &str, role: Option<&str>, controls: Vec<DeviceControl>) -> Device {
        let mut d = Device::new(id, name, DeviceKind::TuyaDevice);
        d.role = role.map(str::to_string);
        d.online = true;
        d.capabilities = vec![Capability::read(CanonicalMetric::Switch)];
        d.controls = controls;
        d
    }

    fn switch_control() -> DeviceControl {
        DeviceControl {
            code: "switch_1".into(),
            kind: "Boolean".into(),
            writable: true,
            min: None,
            max: None,
            choices: vec![],
            metric: Some("switch".into()),
            unit: None,
        }
    }

    #[test]
    fn plans_on_off_by_device_name_and_role() {
        let devices = vec![
            tuya("b33", "Bojler 33", Some("boiler"), vec![switch_control()]),
            tuya("ev1", "EV 32A", Some("ev_charger"), vec![switch_control()]),
        ];
        let intents = plan("Zapni bojler 33", &devices, &[]);
        assert_eq!(intents.len(), 1);
        match &intents[0] {
            Intent::Command {
                device_id,
                command,
                value,
                ..
            } => {
                assert_eq!(device_id, "b33");
                assert_eq!(command, "switch_1");
                assert_eq!(value, &json!(true));
            }
            other => panic!("unexpected {other:?}"),
        }
        let intents = plan("vypni všetky bojlery", &devices, &[]);
        assert_eq!(intents.len(), 1);
        assert!(matches!(&intents[0], Intent::Command { value, .. } if value == &json!(false)));
    }

    #[test]
    fn plans_ev_current_with_fitting_dp() {
        let mut set32 = switch_control();
        set32.code = "Set32A".into();
        set32.kind = "Float".into();
        set32.min = Some(8.0);
        set32.max = Some(32.0);
        let devices = vec![tuya(
            "ev1",
            "EV 32A",
            Some("ev_charger"),
            vec![switch_control(), set32.clone()],
        )];
        let intents = plan("nastav EV prúd na 16A", &devices, &[]);
        assert_eq!(intents.len(), 1);
        match &intents[0] {
            Intent::Command {
                device_id,
                command,
                value,
                ..
            } => {
                assert_eq!(device_id, "ev1");
                assert_eq!(command, "Set32A");
                assert_eq!(value, &json!(16.0));
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn plans_rule_and_ui_intents() {
        let devices = vec![tuya(
            "b33",
            "Bojler 33",
            Some("boiler"),
            vec![switch_control()],
        )];
        let intents = plan("vytvor pravidlo pre bojler z PV prebytku", &devices, &[]);
        assert!(
            matches!(&intents[0], Intent::SaveRule { rule, .. } if rule.id == "pv-surplus-boiler")
        );
        let intents = plan("skry bojler 33", &devices, &[]);
        assert!(
            matches!(&intents[0], Intent::Ui { action, device_id: Some(id), .. } if action == "hide_device" && id == "b33")
        );
        let intents = plan("zoraď zariadenia podľa miestností", &devices, &[]);
        assert!(
            matches!(&intents[0], Intent::Ui { action, value: Some(v), .. } if action == "sort_devices" && v == "room")
        );
    }
}
