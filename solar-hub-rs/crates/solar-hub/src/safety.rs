//! Write safety gate: allowlist, confirmation, rate limit, deny list.

use solar_core::config::SafetyConfig;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GateDecision {
    Allow,
    /// Evaluate and audit, but never touch the device.
    DryRun(String),
    Reject(String),
}

/// Commands that are never allowed through any API, rule or MCP tool.
pub const DENIED_COMMANDS: &[&str] = &[
    "grid_protection",
    "anti_islanding",
    "firmware_update",
    "raw_modbus",
    "custom_control",
    "register_write",
];

pub struct SafetyGate {
    policy: SafetyConfig,
    recent: VecDeque<Instant>,
}

impl SafetyGate {
    pub fn new(policy: SafetyConfig) -> Self {
        Self {
            policy,
            recent: VecDeque::new(),
        }
    }

    fn matches(pattern: &str, device_id: &str, command: &str) -> bool {
        let Some((device_pattern, command_pattern)) = pattern.split_once(':') else {
            return false;
        };
        glob(device_pattern, device_id) && glob(command_pattern, command)
    }

    pub fn allowed(&self, device_id: &str, command: &str) -> bool {
        self.policy
            .allowlist
            .iter()
            .any(|pattern| Self::matches(pattern, device_id, command))
    }

    /// Decide whether a write may happen. `confirm` is the user's explicit
    /// confirmation (API field or a rule the user enabled). `is_cloud` marks
    /// commands executed through a cloud API, which is gated separately.
    #[allow(dead_code)]
    pub fn check(
        &mut self,
        device_id: &str,
        command: &str,
        confirm: bool,
        is_cloud: bool,
    ) -> GateDecision {
        self.check_with_alias(device_id, None, command, confirm, is_cloud)
    }

    /// Like [`check`], but also accepts allowlist patterns written against
    /// the owning connector id (for example `tuya-cloud:*` or `deye-main:*`)
    /// in addition to the device id itself.
    pub fn check_with_alias(
        &mut self,
        device_id: &str,
        connector_alias: Option<&str>,
        command: &str,
        confirm: bool,
        is_cloud: bool,
    ) -> GateDecision {
        if DENIED_COMMANDS.contains(&command) {
            return GateDecision::Reject(format!(
                "'{command}' is permanently denied (grid protection, firmware, raw registers)"
            ));
        }
        if !self.policy.control_enabled {
            return GateDecision::DryRun(
                "control is disabled (safety.control_enabled = false)".into(),
            );
        }
        if self.policy.dry_run {
            return GateDecision::DryRun("safety.dry_run = true".into());
        }
        if is_cloud && !self.policy.allow_cloud_control {
            return GateDecision::Reject(
                "cloud control is disabled (safety.allow_cloud_control = false)".into(),
            );
        }
        let allowed = self.allowed(device_id, command)
            || connector_alias.is_some_and(|alias| self.allowed(alias, command));
        if !allowed {
            return GateDecision::Reject(format!(
                "'{device_id}:{command}' is not in the safety allowlist"
            ));
        }
        if self.policy.require_confirmation && !confirm {
            return GateDecision::Reject(
                "explicit confirmation is required (set \"confirm\": true)".into(),
            );
        }
        let now = Instant::now();
        while let Some(front) = self.recent.front() {
            if now.duration_since(*front) > Duration::from_secs(60) {
                self.recent.pop_front();
            } else {
                break;
            }
        }
        if self.recent.len() >= self.policy.max_commands_per_minute as usize {
            return GateDecision::Reject(format!(
                "rate limit reached ({} commands/minute)",
                self.policy.max_commands_per_minute
            ));
        }
        self.recent.push_back(now);
        GateDecision::Allow
    }
}

/// Minimal `*`/`?` glob matcher (no regex dependency, no backtracking blowup).
fn glob(pattern: &str, value: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let value: Vec<char> = value.chars().collect();
    let (mut p, mut v) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut star_match = 0usize;
    while v < value.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == value[v]) {
            p += 1;
            v += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some(p);
            star_match = v;
            p += 1;
        } else if let Some(star_pos) = star {
            p = star_pos + 1;
            star_match += 1;
            v = star_match;
        } else {
            return false;
        }
    }
    while p < pattern.len() && pattern[p] == '*' {
        p += 1;
    }
    p == pattern.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy() -> SafetyConfig {
        SafetyConfig {
            control_enabled: true,
            dry_run: false,
            allowlist: vec!["bojler:switch".into(), "deye-*:battery_*".into()],
            max_commands_per_minute: 2,
            require_confirmation: true,
            allow_cloud_control: false,
        }
    }

    #[test]
    fn default_is_dry_run() {
        let mut gate = SafetyGate::new(SafetyConfig::default());
        assert!(matches!(
            gate.check("x", "switch", true, false),
            GateDecision::DryRun(_)
        ));
    }

    #[test]
    fn allowlist_and_confirmation() {
        let mut gate = SafetyGate::new(policy());
        assert!(matches!(
            gate.check("bojler", "switch", false, false),
            GateDecision::Reject(_)
        ));
        assert_eq!(
            gate.check("bojler", "switch", true, false),
            GateDecision::Allow
        );
        assert!(matches!(
            gate.check("other", "switch", true, false),
            GateDecision::Reject(_)
        ));
    }

    #[test]
    fn wildcard_patterns() {
        let gate = SafetyGate::new(policy());
        assert!(gate.allowed("deye-main", "battery_max_charge_current"));
        assert!(!gate.allowed("deye-main", "work_mode"));
        assert!(glob("deye-*", "deye-main"));
        assert!(glob("battery_*", "battery_soc"));
        assert!(!glob("deye-?", "deye-main"));
        assert!(glob("*", "anything"));
    }

    #[test]
    fn denied_commands_never_pass() {
        let mut gate = SafetyGate::new(policy());
        assert!(matches!(
            gate.check("bojler", "firmware_update", true, false),
            GateDecision::Reject(_)
        ));
    }

    #[test]
    fn cloud_control_needs_separate_flag() {
        let mut gate = SafetyGate::new(policy());
        assert!(matches!(
            gate.check("bojler", "switch", true, true),
            GateDecision::Reject(_)
        ));
        let mut cloud_policy = policy();
        cloud_policy.allow_cloud_control = true;
        let mut gate = SafetyGate::new(cloud_policy);
        assert_eq!(
            gate.check("bojler", "switch", true, true),
            GateDecision::Allow
        );
    }

    #[test]
    fn rate_limit() {
        let mut gate = SafetyGate::new(policy());
        assert_eq!(
            gate.check("bojler", "switch", true, false),
            GateDecision::Allow
        );
        assert_eq!(
            gate.check("bojler", "switch", true, false),
            GateDecision::Allow
        );
        assert!(matches!(
            gate.check("bojler", "switch", true, false),
            GateDecision::Reject(_)
        ));
    }
    #[test]
    fn connector_alias_matches_allowlist() {
        let policy = SafetyConfig {
            control_enabled: true,
            dry_run: false,
            allow_cloud_control: true,
            allowlist: vec!["tuya-cloud:*".into()],
            require_confirmation: false,
            ..SafetyConfig::default()
        };
        let mut gate = SafetyGate::new(policy);
        assert!(matches!(
            gate.check_with_alias(
                "bf2c6da296d3fd9960v9n6",
                Some("tuya-cloud"),
                "Set32A",
                true,
                true
            ),
            GateDecision::Allow
        ));
        assert!(matches!(
            gate.check_with_alias(
                "bf2c6da296d3fd9960v9n6",
                Some("tuya-cloud"),
                "Set32A",
                true,
                false
            ),
            GateDecision::Allow
        ));
        assert!(matches!(
            gate.check("bf2c6da296d3fd9960v9n6", "Set32A", true, true),
            GateDecision::Reject(_)
        ));
    }
}
