use crate::config::{RuleActionConfig, RuleConfig};
use crate::error::{CoreError, Result};
use crate::metric::CanonicalMetric;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::str::FromStr;

/// Values visible to rules, keyed by canonical metric.
pub type MetricValues = HashMap<CanonicalMetric, f64>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CmpOp {
    Gt,
    Ge,
    Lt,
    Le,
    Eq,
    Ne,
}

impl CmpOp {
    fn apply(&self, lhs: f64, rhs: f64) -> bool {
        match self {
            CmpOp::Gt => lhs > rhs,
            CmpOp::Ge => lhs >= rhs,
            CmpOp::Lt => lhs < rhs,
            CmpOp::Le => lhs <= rhs,
            CmpOp::Eq => (lhs - rhs).abs() < f64::EPSILON,
            CmpOp::Ne => (lhs - rhs).abs() >= f64::EPSILON,
        }
    }
}

/// A safe, tiny boolean expression over metrics. No `eval`, no code.
#[derive(Debug, Clone, PartialEq)]
pub enum Condition {
    Cmp {
        metric: CanonicalMetric,
        op: CmpOp,
        value: f64,
    },
    And(Box<Condition>, Box<Condition>),
    Or(Box<Condition>, Box<Condition>),
}

impl Condition {
    /// `None` means at least one referenced metric has no value.
    pub fn eval(&self, values: &MetricValues) -> Option<bool> {
        match self {
            Condition::Cmp { metric, op, value } => {
                values.get(metric).map(|v| op.apply(*v, *value))
            }
            Condition::And(a, b) => match (a.eval(values), b.eval(values)) {
                (Some(false), _) | (_, Some(false)) => Some(false),
                (Some(true), Some(true)) => Some(true),
                _ => None,
            },
            Condition::Or(a, b) => match (a.eval(values), b.eval(values)) {
                (Some(true), _) | (_, Some(true)) => Some(true),
                (Some(false), Some(false)) => Some(false),
                _ => None,
            },
        }
    }

    pub fn metrics(&self) -> Vec<CanonicalMetric> {
        let mut out = Vec::new();
        self.collect_metrics(&mut out);
        out
    }

    fn collect_metrics(&self, out: &mut Vec<CanonicalMetric>) {
        match self {
            Condition::Cmp { metric, .. } => out.push(*metric),
            Condition::And(a, b) | Condition::Or(a, b) => {
                a.collect_metrics(out);
                b.collect_metrics(out);
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Ident(String),
    Number(f64),
    Op(CmpOp),
    LParen,
    RParen,
    And,
    Or,
}

fn tokenize(input: &str) -> Result<Vec<Token>> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c == '(' {
            tokens.push(Token::LParen);
            i += 1;
        } else if c == ')' {
            tokens.push(Token::RParen);
            i += 1;
        } else if c == '&' {
            if chars.get(i + 1) == Some(&'&') {
                tokens.push(Token::And);
                i += 2;
            } else {
                return Err(CoreError::Rule("expected '&&'".into()));
            }
        } else if c == '|' {
            if chars.get(i + 1) == Some(&'|') {
                tokens.push(Token::Or);
                i += 2;
            } else {
                return Err(CoreError::Rule("expected '||'".into()));
            }
        } else if c == '>' || c == '<' || c == '=' || c == '!' {
            let next = chars.get(i + 1).copied();
            let op = match (c, next) {
                ('>', Some('=')) => {
                    i += 1;
                    CmpOp::Ge
                }
                ('>', _) => CmpOp::Gt,
                ('<', Some('=')) => {
                    i += 1;
                    CmpOp::Le
                }
                ('<', _) => CmpOp::Lt,
                ('=', Some('=')) => {
                    i += 1;
                    CmpOp::Eq
                }
                ('!', Some('=')) => {
                    i += 1;
                    CmpOp::Ne
                }
                _ => {
                    return Err(CoreError::Rule(format!(
                        "invalid operator starting with '{c}'"
                    )));
                }
            };
            tokens.push(Token::Op(op));
            i += 1;
        } else if c.is_ascii_digit() || c == '-' || c == '+' || c == '.' {
            let start = i;
            if c == '-' || c == '+' {
                i += 1;
            }
            while i < chars.len()
                && (chars[i].is_ascii_digit()
                    || chars[i] == '.'
                    || chars[i] == 'e'
                    || chars[i] == 'E')
            {
                i += 1;
            }
            let raw: String = chars[start..i].iter().collect();
            let value: f64 = raw
                .parse()
                .map_err(|_| CoreError::Rule(format!("invalid number '{raw}'")))?;
            tokens.push(Token::Number(value));
        } else if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len()
                && (chars[i].is_alphanumeric() || chars[i] == '_' || chars[i] == '.')
            {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            match word.to_ascii_uppercase().as_str() {
                "AND" => tokens.push(Token::And),
                "OR" => tokens.push(Token::Or),
                _ => tokens.push(Token::Ident(word)),
            }
        } else {
            return Err(CoreError::Rule(format!("unexpected character '{c}'")));
        }
    }
    Ok(tokens)
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.pos).cloned();
        if token.is_some() {
            self.pos += 1;
        }
        token
    }

    fn parse_or(&mut self) -> Result<Condition> {
        let mut left = self.parse_and()?;
        while matches!(self.peek(), Some(Token::Or)) {
            self.next();
            let right = self.parse_and()?;
            left = Condition::Or(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Condition> {
        let mut left = self.parse_primary()?;
        while matches!(self.peek(), Some(Token::And)) {
            self.next();
            let right = self.parse_primary()?;
            left = Condition::And(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_primary(&mut self) -> Result<Condition> {
        match self.next() {
            Some(Token::LParen) => {
                let inner = self.parse_or()?;
                match self.next() {
                    Some(Token::RParen) => Ok(inner),
                    _ => Err(CoreError::Rule("missing closing ')'".into())),
                }
            }
            Some(Token::Ident(name)) => {
                let metric = CanonicalMetric::from_str(&name).map_err(|_| {
                    CoreError::Rule(format!("unknown metric '{name}' in rule condition"))
                })?;
                let op = match self.next() {
                    Some(Token::Op(op)) => op,
                    _ => {
                        return Err(CoreError::Rule(format!(
                            "expected comparison after metric '{name}'"
                        )));
                    }
                };
                let value = match self.next() {
                    Some(Token::Number(v)) => v,
                    _ => {
                        return Err(CoreError::Rule(format!(
                            "expected number after metric '{name}'"
                        )));
                    }
                };
                Ok(Condition::Cmp { metric, op, value })
            }
            other => Err(CoreError::Rule(format!(
                "unexpected token {other:?} in rule condition"
            ))),
        }
    }
}

pub fn parse_condition(input: &str) -> Result<Condition> {
    if input.trim().is_empty() {
        return Err(CoreError::Rule("empty rule condition".into()));
    }
    let tokens = tokenize(input)?;
    let mut parser = Parser { tokens, pos: 0 };
    let condition = parser.parse_or()?;
    if parser.pos != parser.tokens.len() {
        return Err(CoreError::Rule("trailing tokens in rule condition".into()));
    }
    Ok(condition)
}

#[derive(Debug, Clone, Default)]
struct RuleState {
    true_since: Option<DateTime<Utc>>,
    last_fired: Option<DateTime<Utc>>,
    last_value: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleTrigger {
    pub rule_id: String,
    pub name: String,
    pub dry_run: bool,
    pub action: RuleActionConfig,
    pub reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleDecision {
    Fired,
    Pending,
    Idle,
    MissingData,
    Disabled,
    Cooldown,
}

/// Stateful deterministic evaluator: `for_seconds` debounces flapping and
/// `cooldown_seconds` prevents command storms.
#[derive(Debug, Default)]
pub struct RuleEngine {
    rules: Vec<RuleConfig>,
    conditions: HashMap<String, Condition>,
    state: HashMap<String, RuleState>,
}

impl RuleEngine {
    pub fn new(rules: Vec<RuleConfig>) -> Result<Self> {
        let mut conditions = HashMap::new();
        for rule in &rules {
            let condition = parse_condition(&rule.when)?;
            conditions.insert(rule.id.clone(), condition);
        }
        Ok(Self {
            rules,
            conditions,
            state: HashMap::new(),
        })
    }

    pub fn rules(&self) -> &[RuleConfig] {
        &self.rules
    }

    /// Enable or disable a rule at runtime. Returns false if it does not exist.
    pub fn set_enabled(&mut self, rule_id: &str, enabled: bool) -> bool {
        match self.rules.iter_mut().find(|r| r.id == rule_id) {
            Some(rule) => {
                rule.enabled = enabled;
                true
            }
            None => false,
        }
    }

    pub fn decision(
        &mut self,
        rule_id: &str,
        values: &MetricValues,
        now: DateTime<Utc>,
    ) -> RuleDecision {
        let Some(rule) = self.rules.iter().find(|r| r.id == rule_id).cloned() else {
            return RuleDecision::Idle;
        };
        if !rule.enabled {
            return RuleDecision::Disabled;
        }
        let Some(condition) = self.conditions.get(&rule.id) else {
            return RuleDecision::Idle;
        };
        match condition.eval(values) {
            None => {
                self.state.entry(rule.id.clone()).or_default().true_since = None;
                RuleDecision::MissingData
            }
            Some(false) => {
                let state = self.state.entry(rule.id.clone()).or_default();
                state.true_since = None;
                state.last_value = Some(false);
                RuleDecision::Idle
            }
            Some(true) => {
                let state = self.state.entry(rule.id.clone()).or_default();
                if state.true_since.is_none() {
                    state.true_since = Some(now);
                }
                let held =
                    (now - state.true_since.unwrap()).num_seconds() >= rule.for_seconds as i64;
                if !held {
                    return RuleDecision::Pending;
                }
                if let Some(last) = state.last_fired
                    && (now - last).num_seconds() < rule.cooldown_seconds as i64
                {
                    return RuleDecision::Cooldown;
                }
                state.last_fired = Some(now);
                RuleDecision::Fired
            }
        }
    }

    /// Evaluate every rule and return the ones that fired.
    pub fn evaluate(&mut self, values: &MetricValues, now: DateTime<Utc>) -> Vec<RuleTrigger> {
        let mut triggers = Vec::new();
        let rules = self.rules.clone();
        for rule in rules {
            if self.decision(&rule.id, values, now) == RuleDecision::Fired {
                triggers.push(RuleTrigger {
                    rule_id: rule.id.clone(),
                    name: rule.name.clone(),
                    dry_run: rule.dry_run,
                    action: rule.action.clone(),
                    reason: format!("condition held: {}", rule.when),
                });
            }
        }
        triggers
    }

    /// Forget debounce state (used when rules are reloaded).
    pub fn reset(&mut self) {
        self.state.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(pairs: &[(CanonicalMetric, f64)]) -> MetricValues {
        pairs.iter().copied().collect()
    }

    #[test]
    fn parses_and_evaluates() {
        let cond = parse_condition("grid_power < -1500 AND battery_soc >= 70").unwrap();
        let v = values(&[
            (CanonicalMetric::GridPower, -2000.0),
            (CanonicalMetric::BatterySoc, 80.0),
        ]);
        assert_eq!(cond.eval(&v), Some(true));
        let v = values(&[
            (CanonicalMetric::GridPower, -2000.0),
            (CanonicalMetric::BatterySoc, 50.0),
        ]);
        assert_eq!(cond.eval(&v), Some(false));
    }

    #[test]
    fn missing_metric_is_unknown() {
        let cond = parse_condition("grid_power < 0").unwrap();
        assert_eq!(cond.eval(&MetricValues::new()), None);
    }

    #[test]
    fn parentheses_and_or() {
        let cond = parse_condition("(a OR b)").unwrap_err();
        assert!(cond.to_string().contains("unknown metric"));
        let cond = parse_condition("(grid_power > 1 OR pv_power > 1) AND battery_soc > 1").unwrap();
        let v = values(&[
            (CanonicalMetric::GridPower, 0.0),
            (CanonicalMetric::PvPower, 2.0),
            (CanonicalMetric::BatterySoc, 2.0),
        ]);
        assert_eq!(cond.eval(&v), Some(true));
    }

    #[test]
    fn debounce_and_cooldown() {
        let rules = vec![RuleConfig {
            id: "r1".into(),
            enabled: true,
            when: "battery_soc > 50".into(),
            for_seconds: 60,
            cooldown_seconds: 300,
            ..RuleConfig::default()
        }];
        let mut engine = RuleEngine::new(rules).unwrap();
        let v = values(&[(CanonicalMetric::BatterySoc, 60.0)]);
        let t0 = Utc::now();
        assert_eq!(engine.decision("r1", &v, t0), RuleDecision::Pending);
        assert_eq!(
            engine.decision("r1", &v, t0 + chrono::Duration::seconds(61)),
            RuleDecision::Fired
        );
        assert_eq!(
            engine.decision("r1", &v, t0 + chrono::Duration::seconds(62)),
            RuleDecision::Cooldown
        );
    }
}
