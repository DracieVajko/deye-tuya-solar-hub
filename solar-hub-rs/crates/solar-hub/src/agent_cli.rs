//! `solarhub agent …`: one entry point for AI agents and harnesses.
//!
//! * `agent doctor`    – JSON system check with a `fix` command per problem.
//! * `agent setup`     – non-interactive first run (flags or an answers file).
//! * `agent providers` – AI model / cloud credentials (key never printed).
//! * `agent integrate` – alias of `solarhub integrate` (+ `--remove`, `--skill`).
//! * `agent mcp`       – MCP stdio server (same as `solarhub mcp`).
//!
//! Secrets are only taken from an environment variable (`--*-env`), a file
//! (`--*-file`) or a terminal prompt (`--ask`); never from a CLI value or the
//! answers file, and they are never printed or written to the audit log.

use crate::setup::{EnvFile, load_raw, save, upsert_device};
use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand};
use serde::Deserialize;
use serde_json::{Value, json};
use solar_core::config::{Config, DeviceConfig, TransportConfig};
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};

#[derive(Subcommand)]
pub enum AgentCommand {
    /// System check (JSON): config, database, devices, AI provider, hub service.
    Doctor {
        /// Base URL of the hub to probe (default: from agent.json / config).
        #[arg(long)]
        hub: Option<String>,
    },
    /// Non-interactive first run. Without --yes only prints the plan.
    Setup(Box<SetupArgs>),
    /// AI model providers and cloud credentials.
    Providers {
        #[command(subcommand)]
        action: ProviderAction,
    },
    /// Register the MCP server in installed harnesses (alias of `solarhub integrate`).
    Integrate {
        /// list, all, claude-code, claude-desktop, codex, opencode, cursor, windsurf, ...
        #[arg(default_value = "list")]
        target: String,
        /// Merge into the harness config (a backup is made first).
        #[arg(long)]
        write: bool,
        /// Remove the solarhub entry again (a backup is made first).
        #[arg(long, conflicts_with = "write")]
        remove: bool,
        /// Also install the agent skill for Claude Code / OpenCode.
        #[arg(long)]
        skill: bool,
        /// Hub base URL shown in snippets.
        #[arg(long)]
        hub: Option<String>,
    },
    /// MCP server on stdio (same as `solarhub mcp`).
    Mcp {
        #[arg(long)]
        hub: Option<String>,
        #[arg(long, env = "SOLARHUB_API_TOKEN")]
        token: Option<String>,
    },
}

#[derive(Args, Default, Debug)]
pub struct SetupArgs {
    /// Answers file (TOML or JSON). Flags override it. Secrets are not allowed in it.
    #[arg(long)]
    pub answers: Option<PathBuf>,
    /// minimal = write config; recommended = + database; full = + enable auto-start service.
    #[arg(long, default_value = "recommended")]
    pub profile: String,
    /// Apply the plan. Without it nothing is written.
    #[arg(long)]
    pub yes: bool,
    /// Prompt on the terminal for secrets that have no --*-env / --*-file.
    #[arg(long)]
    pub ask: bool,
    #[arg(long)]
    pub hub_host: Option<String>,
    #[arg(long)]
    pub hub_port: Option<u16>,
    /// Environment variable holding the hub API token.
    #[arg(long)]
    pub hub_token_env: Option<String>,
    #[arg(long)]
    pub hub_token_file: Option<PathBuf>,
    /// AI provider preset (see `solarhub agent providers list`).
    #[arg(long)]
    pub ai_provider: Option<String>,
    #[arg(long)]
    pub ai_base_url: Option<String>,
    #[arg(long)]
    pub ai_model: Option<String>,
    #[arg(long)]
    pub ai_key_env: Option<String>,
    #[arg(long)]
    pub ai_key_file: Option<PathBuf>,
    /// Deye inverter / logger IP (local Modbus TCP or Solarman V5).
    #[arg(long)]
    pub deye_host: Option<String>,
    /// modbus (port 502) or solarman (port 8899).
    #[arg(long)]
    pub deye_transport: Option<String>,
    #[arg(long)]
    pub deye_port: Option<u16>,
    #[arg(long)]
    pub deye_model: Option<String>,
    #[arg(long)]
    pub deye_logger_serial: Option<u32>,
    /// Tuya end-user API key (sk-...) from an environment variable.
    #[arg(long)]
    pub tuya_key_env: Option<String>,
    #[arg(long)]
    pub tuya_key_file: Option<PathBuf>,
    #[arg(long)]
    pub tuya_region: Option<String>,
}

#[derive(Subcommand)]
pub enum ProviderAction {
    /// Known providers and which one is configured (keys shown only as set/not set).
    List,
    /// Configure a provider. The key comes from --key-env, --key-file or --ask.
    Set {
        name: String,
        #[arg(long)]
        base_url: Option<String>,
        #[arg(long)]
        model: Option<String>,
        #[arg(long)]
        key_env: Option<String>,
        #[arg(long)]
        key_file: Option<PathBuf>,
        #[arg(long)]
        ask: bool,
    },
    /// Check the configured AI endpoint (GET /models). Never prints the key.
    Test,
}

// ---------------------------------------------------------------------------
// Answers file

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Answers {
    pub profile: Option<String>,
    pub hub: Option<HubAnswers>,
    pub ai: Option<AiAnswers>,
    pub deye: Option<DeyeAnswers>,
    pub tuya: Option<TuyaAnswers>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HubAnswers {
    pub host: Option<String>,
    pub port: Option<u16>,
    pub poll_interval_secs: Option<u64>,
    pub api_token_env: Option<String>,
    pub api_token_file: Option<PathBuf>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AiAnswers {
    pub enabled: Option<bool>,
    pub provider: Option<String>,
    pub base_url: Option<String>,
    pub model: Option<String>,
    pub api_key_env: Option<String>,
    pub api_key_file: Option<PathBuf>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeyeAnswers {
    pub id: Option<String>,
    pub name: Option<String>,
    pub model: Option<String>,
    pub slave_id: Option<u8>,
    pub transport: Option<String>,
    pub host: Option<String>,
    pub port: Option<u16>,
    pub logger_serial: Option<u32>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TuyaAnswers {
    pub id: Option<String>,
    pub name: Option<String>,
    pub region: Option<String>,
    pub api_key_env: Option<String>,
    pub api_key_file: Option<PathBuf>,
}

pub fn parse_answers(path: &Path) -> Result<Answers> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    let is_json = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        || text.trim_start().starts_with('{');
    if is_json {
        serde_json::from_str(&text).with_context(|| {
            format!(
                "{}: invalid answers (secrets are not allowed here; use *_env / *_file)",
                path.display()
            )
        })
    } else {
        toml::from_str(&text).with_context(|| {
            format!(
                "{}: invalid answers (secrets are not allowed here; use *_env / *_file)",
                path.display()
            )
        })
    }
}

/// Merge flags over the answers file.
pub fn merge(mut answers: Answers, args: &SetupArgs) -> Answers {
    if args.hub_host.is_some()
        || args.hub_port.is_some()
        || args.hub_token_env.is_some()
        || args.hub_token_file.is_some()
    {
        let hub = answers.hub.get_or_insert_with(Default::default);
        if args.hub_host.is_some() {
            hub.host = args.hub_host.clone();
        }
        if args.hub_port.is_some() {
            hub.port = args.hub_port;
        }
        if args.hub_token_env.is_some() {
            hub.api_token_env = args.hub_token_env.clone();
        }
        if args.hub_token_file.is_some() {
            hub.api_token_file = args.hub_token_file.clone();
        }
    }
    if args.ai_provider.is_some()
        || args.ai_base_url.is_some()
        || args.ai_model.is_some()
        || args.ai_key_env.is_some()
        || args.ai_key_file.is_some()
    {
        let ai = answers.ai.get_or_insert_with(Default::default);
        if args.ai_provider.is_some() {
            ai.provider = args.ai_provider.clone();
        }
        if args.ai_base_url.is_some() {
            ai.base_url = args.ai_base_url.clone();
        }
        if args.ai_model.is_some() {
            ai.model = args.ai_model.clone();
        }
        if args.ai_key_env.is_some() {
            ai.api_key_env = args.ai_key_env.clone();
        }
        if args.ai_key_file.is_some() {
            ai.api_key_file = args.ai_key_file.clone();
        }
    }
    if args.deye_host.is_some()
        || args.deye_transport.is_some()
        || args.deye_port.is_some()
        || args.deye_model.is_some()
        || args.deye_logger_serial.is_some()
    {
        let deye = answers.deye.get_or_insert_with(Default::default);
        if args.deye_host.is_some() {
            deye.host = args.deye_host.clone();
        }
        if args.deye_transport.is_some() {
            deye.transport = args.deye_transport.clone();
        }
        if args.deye_port.is_some() {
            deye.port = args.deye_port;
        }
        if args.deye_model.is_some() {
            deye.model = args.deye_model.clone();
        }
        if args.deye_logger_serial.is_some() {
            deye.logger_serial = args.deye_logger_serial;
        }
    }
    if args.tuya_key_env.is_some() || args.tuya_key_file.is_some() || args.tuya_region.is_some() {
        let tuya = answers.tuya.get_or_insert_with(Default::default);
        if args.tuya_key_env.is_some() {
            tuya.api_key_env = args.tuya_key_env.clone();
        }
        if args.tuya_key_file.is_some() {
            tuya.api_key_file = args.tuya_key_file.clone();
        }
        if args.tuya_region.is_some() {
            tuya.region = args.tuya_region.clone();
        }
    }
    answers
}

// ---------------------------------------------------------------------------
// Secrets

/// Where a secret comes from. The value itself is only read when applying.
#[derive(Debug, Clone, PartialEq)]
pub enum SecretSource {
    Env(String),
    File(PathBuf),
    Ask,
}

impl SecretSource {
    pub fn pick(env: Option<&String>, file: Option<&PathBuf>, ask: bool) -> Option<Self> {
        if let Some(var) = env.filter(|v| !v.trim().is_empty()) {
            return Some(Self::Env(var.trim().to_string()));
        }
        if let Some(path) = file {
            return Some(Self::File(path.clone()));
        }
        ask.then_some(Self::Ask)
    }

    /// Description without the value (safe to print).
    pub fn describe(&self) -> String {
        match self {
            Self::Env(var) => format!("environment variable {var}"),
            Self::File(path) => format!("file {}", path.display()),
            Self::Ask => "terminal prompt".into(),
        }
    }

    pub fn read(&self, label: &str) -> Result<String> {
        let value = match self {
            Self::Env(var) => std::env::var(var)
                .map_err(|_| anyhow::anyhow!("environment variable {var} is not set"))?,
            Self::File(path) => std::fs::read_to_string(path)
                .with_context(|| format!("cannot read {}", path.display()))?,
            Self::Ask => prompt_secret(label)?,
        };
        let value = value.trim().to_string();
        if value.is_empty() {
            bail!("{label}: the {} is empty", self.describe());
        }
        if value.contains('\n') || value.contains('\r') {
            bail!("{label}: the value must be a single line");
        }
        Ok(value)
    }
}

/// Ask on the controlling terminal. Refuses when stdin is not a terminal, so
/// an agent cannot feed a key through a pipe into a visible transcript.
fn prompt_secret(label: &str) -> Result<String> {
    prompt_secret_if(std::io::stdin().is_terminal(), label)
}

/// Hidden input (no echo) via `rpassword`; refused when stdin is not a terminal.
pub(crate) fn prompt_secret_if(is_terminal: bool, label: &str) -> Result<String> {
    if !is_terminal {
        bail!(
            "{label}: --ask needs an interactive terminal (stdin is not a terminal); put the key in an environment variable or file and use --*-env / --*-file instead"
        );
    }
    rpassword::prompt_password(format!("{label} (hidden input): "))
        .context("cannot read the key from the terminal")
}

// ---------------------------------------------------------------------------
// Providers

pub struct Provider {
    pub id: &'static str,
    pub name: &'static str,
    pub base_url: &'static str,
    pub needs_key: bool,
    /// `.env` key the secret is stored under.
    pub env_key: &'static str,
}

pub const PROVIDERS: &[Provider] = &[
    Provider {
        id: "lmstudio",
        name: "LM Studio (local)",
        base_url: "http://127.0.0.1:1234/v1",
        needs_key: false,
        env_key: "LLM_API_KEY",
    },
    Provider {
        id: "ollama",
        name: "Ollama (local)",
        base_url: "http://127.0.0.1:11434/v1",
        needs_key: false,
        env_key: "LLM_API_KEY",
    },
    Provider {
        id: "llamacpp",
        name: "llama.cpp server (local)",
        base_url: "http://127.0.0.1:8080/v1",
        needs_key: false,
        env_key: "LLM_API_KEY",
    },
    Provider {
        id: "openai",
        name: "OpenAI API",
        base_url: "https://api.openai.com/v1",
        needs_key: true,
        env_key: "LLM_API_KEY",
    },
    Provider {
        id: "openrouter",
        name: "OpenRouter",
        base_url: "https://openrouter.ai/api/v1",
        needs_key: true,
        env_key: "LLM_API_KEY",
    },
    Provider {
        id: "custom",
        name: "Any OpenAI-compatible endpoint (--base-url)",
        base_url: "",
        needs_key: false,
        env_key: "LLM_API_KEY",
    },
    Provider {
        id: "tuya",
        name: "Tuya cloud end-user API key (sk-...)",
        base_url: "",
        needs_key: true,
        env_key: "TUYA_API_KEY",
    },
];

pub fn provider(id: &str) -> Option<&'static Provider> {
    let id = id.trim().to_ascii_lowercase();
    let id = match id.as_str() {
        "lm-studio" => "lmstudio",
        "llama.cpp" | "llama-cpp" => "llamacpp",
        other => other,
    }
    .to_string();
    PROVIDERS.iter().find(|p| p.id == id)
}

fn env_path_for(config_path: &Path) -> PathBuf {
    config_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .join(".env")
}

pub fn data_dir_for(config_path: &Path) -> PathBuf {
    config_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn is_local_url(url: &str) -> bool {
    let rest = url
        .trim()
        .trim_start_matches("http://")
        .trim_start_matches("https://");
    rest.starts_with("127.0.0.1")
        || rest.starts_with("localhost")
        || rest.starts_with("[::1]")
        || rest.is_empty()
}

pub fn providers_list(config_path: &Path) -> Value {
    let config = load_raw(config_path).unwrap_or_default();
    let env = EnvFile::load(&env_path_for(config_path)).ok();
    let key_set = |key: &str| env.as_ref().map(|e| e.has_nonempty(key)).unwrap_or(false);
    let current = PROVIDERS
        .iter()
        .filter(|p| !p.base_url.is_empty())
        .find(|p| p.base_url == config.ai.base_url.trim_end_matches('/'))
        .map(|p| p.id)
        .unwrap_or("custom");
    json!({
        "ok": true,
        "ai": {
            "enabled": config.ai.enabled,
            "provider": current,
            "base_url": config.ai.base_url,
            "model": config.ai.model,
            "api_key_set": key_set("LLM_API_KEY")
                || (!config.ai.api_key.trim().is_empty() && !config.ai.api_key.contains("${")),
        },
        "providers": PROVIDERS.iter().map(|p| json!({
            "id": p.id,
            "name": p.name,
            "base_url": p.base_url,
            "needs_key": p.needs_key,
            "key_set": key_set(p.env_key),
            "set_example": if p.needs_key {
                format!("solarhub agent providers set {} --key-env MY_KEY_VAR", p.id)
            } else if p.id == "custom" {
                "solarhub agent providers set custom --base-url http://host:port/v1 --model NAME".to_string()
            } else {
                format!("solarhub agent providers set {} --model NAME", p.id)
            },
        })).collect::<Vec<_>>(),
    })
}

pub fn providers_set(
    config_path: &Path,
    name: &str,
    base_url: Option<&str>,
    model: Option<&str>,
    key: Option<SecretSource>,
) -> Result<Value> {
    let preset = provider(name).with_context(|| {
        format!("unknown provider `{name}` (see `solarhub agent providers list`)")
    })?;
    if preset.needs_key && key.is_none() {
        // A key may already be stored; only demand one when none is set.
        let env = EnvFile::load(&env_path_for(config_path))?;
        if !env.has_nonempty(preset.env_key) {
            bail!(
                "{} needs a key: add --key-env VAR, --key-file PATH or --ask",
                preset.name
            );
        }
    }
    let secret = match &key {
        Some(source) => Some(source.read(&format!("{} key", preset.name))?),
        None => None,
    };
    let mut config = load_raw(config_path)?;
    let mut env = EnvFile::load(&env_path_for(config_path))?;
    let mut changed = Vec::new();
    if preset.id == "tuya" {
        if let Some(secret) = &secret {
            env.set("TUYA_API_KEY", secret)?;
            changed.push("TUYA_API_KEY (in .env)".to_string());
        }
    } else {
        let url = base_url
            .map(str::to_string)
            .unwrap_or_else(|| preset.base_url.to_string());
        if url.trim().is_empty() {
            bail!("provider `custom` needs --base-url");
        }
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            bail!("--base-url must start with http:// or https://");
        }
        config.ai.enabled = true;
        config.ai.base_url = url.trim_end_matches('/').to_string();
        changed.push("ai.enabled".into());
        changed.push("ai.base_url".into());
        if let Some(model) = model.filter(|m| !m.trim().is_empty()) {
            config.ai.model = model.trim().to_string();
            changed.push("ai.model".into());
        }
        if let Some(secret) = &secret {
            env.set("LLM_API_KEY", secret)?;
            changed.push("LLM_API_KEY (in .env)".into());
        }
        if env.has_nonempty("LLM_API_KEY") || secret.is_some() {
            config.ai.api_key = "${LLM_API_KEY}".into();
        }
    }
    save(config_path, &config)?;
    env.save(&env_path_for(config_path))?;
    let result = json!({
        "ok": true,
        "provider": preset.id,
        "changed": changed,
        "key_source": key.as_ref().map(SecretSource::describe),
        "next": "solarhub agent providers test (restart the hub if it is running: solarhub service restart)",
    });
    audit(
        &data_dir_for(config_path),
        "cli:providers.set",
        &json!({"provider": preset.id, "base_url": base_url, "model": model,
                "key_source": key.as_ref().map(SecretSource::describe)}),
        "ok",
    );
    Ok(result)
}

pub async fn providers_test(config_path: &Path) -> Value {
    let config = match Config::load_from_files(config_path, Some(&env_path_for(config_path))) {
        Ok(config) => config,
        Err(e) => {
            return json!({"ok": false, "error": e.to_string(),
                          "fix": "solarhub agent setup --yes"});
        }
    };
    let url = format!("{}/models", config.ai.base_url.trim_end_matches('/'));
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .unwrap_or_default();
    let mut request = client.get(&url);
    if !config.ai.api_key.trim().is_empty() {
        request = request.bearer_auth(config.ai.api_key.trim());
    }
    match request.send().await {
        Ok(response) if response.status().is_success() => {
            let body: Value = response.json().await.unwrap_or_default();
            let models: Vec<Value> = body
                .get("data")
                .and_then(Value::as_array)
                .map(|list| list.iter().filter_map(|m| m.get("id").cloned()).collect())
                .unwrap_or_default();
            let configured = models
                .iter()
                .any(|m| m.as_str() == Some(config.ai.model.as_str()));
            json!({"ok": true, "base_url": config.ai.base_url, "model": config.ai.model,
                   "model_available": configured, "models": models})
        }
        Ok(response) => {
            let status = response.status().as_u16();
            json!({"ok": false, "base_url": config.ai.base_url, "http_status": status,
                   "fix": if status == 401 || status == 403 {
                       "solarhub agent providers set <provider> --key-env VAR"
                   } else { "check the base URL: solarhub agent providers set <provider> --base-url URL" }})
        }
        Err(e) => json!({"ok": false, "base_url": config.ai.base_url,
                         "error": redact_text(&e.to_string(), &config.ai.api_key),
                         "fix": if is_local_url(&config.ai.base_url) {
                             "start the local model server (LM Studio / Ollama / llama.cpp)"
                         } else { "check the network and the base URL" }}),
    }
}

// ---------------------------------------------------------------------------
// Setup

pub fn normalize_profile(profile: &str) -> Result<&'static str> {
    match profile.trim().to_ascii_lowercase().as_str() {
        "minimal" | "min" => Ok("minimal"),
        "" | "recommended" | "default" => Ok("recommended"),
        "full" => Ok("full"),
        other => bail!("unknown profile `{other}` (minimal, recommended, full)"),
    }
}

struct Plan {
    config: Config,
    secrets: Vec<(&'static str, &'static str, SecretSource)>,
    steps: Vec<String>,
}

fn build_plan(config_path: &Path, answers: &Answers, ask: bool) -> Result<Plan> {
    let mut config = load_raw(config_path)?;
    let mut secrets = Vec::new();
    let mut steps = vec![format!("write {}", config_path.display())];
    if let Some(hub) = &answers.hub {
        if let Some(host) = &hub.host {
            config.hub.host = host.trim().to_string();
            steps.push(format!("hub.host = {}", config.hub.host));
        }
        if let Some(port) = hub.port {
            config.hub.port = port;
            steps.push(format!("hub.port = {port}"));
        }
        if let Some(interval) = hub.poll_interval_secs {
            config.hub.poll_interval_secs = interval.max(5);
        }
        if let Some(source) = SecretSource::pick(
            hub.api_token_env.as_ref(),
            hub.api_token_file.as_ref(),
            false,
        ) {
            secrets.push(("SOLARHUB_API_TOKEN", "hub API token", source));
        }
    }
    let loopback = matches!(config.hub.host.as_str(), "127.0.0.1" | "localhost" | "::1");
    let token_planned = secrets.iter().any(|(k, _, _)| *k == "SOLARHUB_API_TOKEN");
    if !loopback && !token_planned && config.hub.api_token.trim().is_empty() {
        bail!(
            "hub.host {} is not loopback: give an API token with --hub-token-env VAR or --hub-token-file PATH",
            config.hub.host
        );
    }
    if let Some(ai) = &answers.ai {
        let preset = match &ai.provider {
            Some(name) => {
                Some(provider(name).with_context(|| format!("unknown AI provider `{name}`"))?)
            }
            None => None,
        };
        if preset.is_some_and(|p| p.id == "tuya") {
            bail!("`tuya` is not an AI provider; use --tuya-key-env");
        }
        let base_url = ai.base_url.clone().or_else(|| {
            preset
                .map(|p| p.base_url.to_string())
                .filter(|u| !u.is_empty())
        });
        config.ai.enabled = ai.enabled.unwrap_or(true);
        if let Some(url) = base_url {
            if !(url.starts_with("http://") || url.starts_with("https://")) {
                bail!("AI base URL must start with http:// or https://");
            }
            config.ai.base_url = url.trim_end_matches('/').to_string();
        }
        if let Some(model) = ai.model.as_ref().filter(|m| !m.trim().is_empty()) {
            config.ai.model = model.trim().to_string();
        }
        let needs_key = preset.map(|p| p.needs_key).unwrap_or(false);
        match SecretSource::pick(
            ai.api_key_env.as_ref(),
            ai.api_key_file.as_ref(),
            ask && needs_key,
        ) {
            Some(source) => {
                config.ai.api_key = "${LLM_API_KEY}".into();
                secrets.push(("LLM_API_KEY", "AI API key", source));
            }
            None if needs_key
                && !EnvFile::load(&env_path_for(config_path))?.has_nonempty("LLM_API_KEY") =>
            {
                bail!("AI provider needs a key: add --ai-key-env VAR, --ai-key-file PATH or --ask");
            }
            None => {}
        }
        steps.push(format!(
            "AI advisor: {} model {}",
            config.ai.base_url, config.ai.model
        ));
    }
    if let Some(deye) = &answers.deye {
        let host = deye
            .host
            .clone()
            .filter(|h| !h.trim().is_empty())
            .context("deye.host (or --deye-host) is required for a Deye inverter")?;
        let transport = deye
            .transport
            .as_deref()
            .unwrap_or("modbus")
            .to_ascii_lowercase();
        let model = deye.model.clone().unwrap_or_else(|| "SG05LP3".into());
        let slave_id = deye.slave_id.unwrap_or(1);
        let transport = match transport.as_str() {
            "modbus" | "modbus-tcp" | "tcp" => TransportConfig::DeyeModbus {
                host: host.clone(),
                port: deye.port.unwrap_or(502),
                slave_id,
                model,
            },
            "solarman" | "solarman-v5" | "v5" => TransportConfig::DeyeSolarman {
                host: host.clone(),
                port: deye.port.unwrap_or(8899),
                slave_id,
                model,
                logger_serial: deye.logger_serial.unwrap_or(0),
            },
            other => bail!("deye transport `{other}`: use modbus or solarman"),
        };
        let id = deye.id.clone().unwrap_or_else(|| "deye-main".into());
        steps.push(format!("device {id}: Deye at {host}"));
        upsert_device(
            &mut config,
            DeviceConfig {
                id,
                name: deye.name.clone().unwrap_or_else(|| "Deye inverter".into()),
                poll_interval_secs: 0,
                transport,
            },
        );
    }
    if let Some(tuya) = &answers.tuya {
        let source = SecretSource::pick(tuya.api_key_env.as_ref(), tuya.api_key_file.as_ref(), ask)
            .context("Tuya needs an API key: --tuya-key-env VAR, --tuya-key-file PATH or --ask")?;
        secrets.push(("TUYA_API_KEY", "Tuya API key", source));
        let id = tuya.id.clone().unwrap_or_else(|| "tuya-cloud".into());
        steps.push(format!("device {id}: Tuya cloud"));
        upsert_device(
            &mut config,
            DeviceConfig {
                id,
                name: tuya.name.clone().unwrap_or_else(|| "Tuya account".into()),
                poll_interval_secs: 0,
                transport: TransportConfig::TuyaCloud {
                    access_id: String::new(),
                    access_secret: String::new(),
                    uid: String::new(),
                    region: tuya.region.clone().unwrap_or_else(|| "eu".into()),
                    base_url: String::new(),
                    api_key: "${TUYA_API_KEY}".into(),
                },
            },
        );
    }
    config
        .validate()
        .map_err(|e| anyhow::anyhow!("the resulting configuration is invalid: {e}"))?;
    Ok(Plan {
        config,
        secrets,
        steps,
    })
}

/// Run `agent setup`. Returns the JSON report; writes nothing without `yes`.
pub async fn setup(config_path: &Path, args: &SetupArgs) -> Result<Value> {
    let answers = match &args.answers {
        Some(path) => parse_answers(path)?,
        None => Answers::default(),
    };
    let profile_text = answers
        .profile
        .clone()
        .filter(|_| args.profile == "recommended")
        .unwrap_or_else(|| args.profile.clone());
    let profile = normalize_profile(&profile_text)?;
    let answers = merge(answers, args);
    let mut plan = build_plan(config_path, &answers, args.ask)?;
    let env_path = env_path_for(config_path);
    if profile != "minimal" {
        plan.steps.push("create/upgrade the SQLite database".into());
    }
    if profile == "full" {
        plan.steps
            .push("enable auto-start and start the hub (solarhub service enable)".into());
    }
    plan.steps.push("run `solarhub agent doctor`".into());
    let secrets_desc: Vec<Value> = plan
        .secrets
        .iter()
        .map(|(key, label, source)| json!({"key": key, "label": label, "from": source.describe()}))
        .collect();
    if !args.yes {
        return Ok(json!({
            "ok": true,
            "applied": false,
            "profile": profile,
            "config": config_path.display().to_string(),
            "env_file": env_path.display().to_string(),
            "plan": plan.steps,
            "secrets": secrets_desc,
            "download_bytes": 0,
            "safety": "device control stays off (read-only); enable it yourself in Settings -> Safety",
            "next": "run again with --yes to apply",
        }));
    }
    // Read every secret before writing anything.
    let mut values = Vec::new();
    for (key, label, source) in &plan.secrets {
        values.push((*key, source.read(label)?));
    }
    let mut env = EnvFile::load(&env_path)?;
    for (key, value) in &values {
        env.set(key, value)?;
    }
    save(config_path, &plan.config)?;
    env.save(&env_path)?;
    let mut done = vec![format!("wrote {}", config_path.display())];
    if !values.is_empty() {
        done.push(format!(
            "wrote {} key(s) to {}",
            values.len(),
            env_path.display()
        ));
    }
    if profile != "minimal" {
        let loaded = Config::load_from_files(config_path, Some(&env_path))?;
        let store = solar_core::store::Store::open(Path::new(&loaded.storage.db_path))?;
        store.migrate()?;
        done.push(format!("database ready at {}", loaded.storage.db_path));
    }
    if profile == "full" {
        let output = std::process::Command::new(std::env::current_exe()?)
            .args(["service", "enable"])
            .env("SOLARHUB_CONFIG", config_path)
            .output()
            .context("cannot run `solarhub service enable`")?;
        if output.status.success() {
            done.push("auto-start enabled and hub started".into());
        } else {
            done.push(format!(
                "service enable failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
    }
    audit(
        &data_dir_for(config_path),
        "cli:setup",
        &json!({"profile": profile, "steps": plan.steps, "secrets": secrets_desc}),
        "ok",
    );
    let doctor = doctor(config_path, None).await;
    Ok(json!({
        "ok": doctor["ok"],
        "applied": true,
        "profile": profile,
        "done": done,
        "doctor": doctor,
    }))
}

// ---------------------------------------------------------------------------
// Doctor

fn problem(id: &str, message: impl Into<String>, fix: impl Into<String>) -> Value {
    json!({"id": id, "message": message.into(), "fix": fix.into()})
}

/// Discovery file the running hub writes (see [`write_discovery`]).
pub fn discovery_path(data_dir: &Path) -> PathBuf {
    data_dir.join("agent.json")
}

pub fn read_discovery(data_dir: &Path) -> Option<Value> {
    let bytes = std::fs::read(discovery_path(data_dir)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Base URL from agent.json when the pid in it is plausible.
pub fn discovered_base(data_dir: &Path) -> Option<String> {
    let found = read_discovery(data_dir)?;
    let port = found.get("port")?.as_u64()?;
    let host = found
        .get("host")
        .and_then(Value::as_str)
        .unwrap_or("127.0.0.1");
    let host = match host {
        "" | "0.0.0.0" | "::" => "127.0.0.1",
        other => other,
    };
    Some(format!("http://{host}:{port}"))
}

/// Write `<data>/agent.json`. Holds no secret: only the path of the file that
/// holds the token. Readable only by the user on Unix.
pub fn write_discovery(data_dir: &Path, host: &str, port: u16, token_set: bool) -> Result<PathBuf> {
    std::fs::create_dir_all(data_dir)?;
    let path = discovery_path(data_dir);
    let body = json!({
        "app": "solarhub",
        "version": env!("CARGO_PKG_VERSION"),
        "pid": std::process::id(),
        "host": host,
        "port": port,
        "base_url": format!("http://{}:{port}", match host { "" | "0.0.0.0" | "::" => "127.0.0.1", h => h }),
        "token_file": if token_set { Some(data_dir.join(".env").display().to_string()) } else { None },
        "token_key": if token_set { Some("SOLARHUB_API_TOKEN") } else { None },
        "mcp": {"stdio": "solarhub agent mcp", "http": format!("http://127.0.0.1:{port}/mcp")},
    });
    std::fs::write(&path, serde_json::to_string_pretty(&body)? + "\n")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(path)
}

pub fn remove_discovery(data_dir: &Path) {
    // Only remove our own file, not one written by a newer process.
    if let Some(found) = read_discovery(data_dir)
        && found.get("pid").and_then(Value::as_u64) == Some(std::process::id() as u64)
    {
        let _ = std::fs::remove_file(discovery_path(data_dir));
    }
}

pub async fn doctor(config_path: &Path, hub: Option<&str>) -> Value {
    let data_dir = data_dir_for(config_path);
    let env_path = env_path_for(config_path);
    let mut problems = Vec::new();
    let mut checks = serde_json::Map::new();
    checks.insert(
        "system".into(),
        json!({
            "os": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
            "version": env!("CARGO_PKG_VERSION"),
            "config": config_path.display().to_string(),
            "data_dir": data_dir.display().to_string(),
            "gpu_ram_models": "not needed: AI runs on an external OpenAI-compatible endpoint",
        }),
    );
    let mut config_ok = None;
    if !config_path.exists() {
        problems.push(problem(
            "config_missing",
            format!("no configuration at {}", config_path.display()),
            "solarhub agent setup --yes",
        ));
    } else {
        match Config::load_from_files(config_path, Some(&env_path)) {
            Ok(config) => match config.validate() {
                Ok(()) => config_ok = Some(config),
                Err(e) => problems.push(problem(
                    "config_invalid",
                    e.to_string(),
                    "solarhub setup (interactive) or fix config.toml",
                )),
            },
            Err(e) => problems.push(problem(
                "config_unreadable",
                e.to_string(),
                "solarhub setup (interactive) or fix config.toml",
            )),
        }
    }
    let mut base = hub.map(|h| h.trim_end_matches('/').to_string());
    if let Some(config) = &config_ok {
        checks.insert(
            "devices".into(),
            json!(
                config
                    .devices
                    .iter()
                    .map(|d| json!({"id": d.id, "name": d.name}))
                    .collect::<Vec<_>>()
            ),
        );
        if config.devices.is_empty() {
            problems.push(problem(
                "no_devices",
                "no devices configured",
                "solarhub scan, then solarhub agent setup --deye-host <ip> --yes (or --tuya-key-env VAR)",
            ));
        }
        match solar_core::store::Store::open(Path::new(&config.storage.db_path)) {
            Ok(_) => {
                checks.insert(
                    "database".into(),
                    json!({"ok": true, "path": config.storage.db_path}),
                );
            }
            Err(e) => problems.push(problem("database", e.to_string(), "solarhub migrate")),
        }
        let ai_key_set = !config.ai.api_key.trim().is_empty();
        checks.insert(
            "ai".into(),
            json!({"enabled": config.ai.enabled, "base_url": config.ai.base_url,
                   "model": config.ai.model, "api_key_set": ai_key_set}),
        );
        if config.ai.enabled && !is_local_url(&config.ai.base_url) && !ai_key_set {
            problems.push(problem(
                "ai_key_missing",
                "the AI advisor uses a hosted API but no key is set",
                "solarhub agent providers set <provider> --key-env VAR",
            ));
        }
        checks.insert(
            "safety".into(),
            json!({"control_enabled": config.safety.control_enabled,
                   "dry_run": config.safety.dry_run,
                   "allowlist_entries": config.safety.allowlist.len(),
                   "mcp_control_env": std::env::var("SOLARHUB_MCP_CONTROL_ENABLED").map(|v| matches!(v.as_str(), "1"|"true"|"yes")).unwrap_or(false)}),
        );
        if base.is_none() {
            let host = match config.hub.host.as_str() {
                "" | "0.0.0.0" | "::" => "127.0.0.1",
                other => other,
            };
            base = Some(format!("http://{host}:{}", config.hub.port));
        }
    }
    if hub.is_none()
        && let Some(found) = discovered_base(&data_dir)
    {
        base = Some(found);
    }
    let discovery = read_discovery(&data_dir);
    if let Some(base) = &base {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_millis(1500))
            .build()
            .unwrap_or_default();
        let reachable = client
            .get(format!("{base}/api/v1/healthz"))
            .send()
            .await
            .map(|r| r.status().is_success())
            .unwrap_or(false);
        checks.insert(
            "service".into(),
            json!({"base_url": base, "running": reachable, "agent_json": discovery.is_some()}),
        );
        if !reachable && config_ok.is_some() {
            problems.push(problem(
                "hub_not_running",
                format!("the hub does not answer at {base}"),
                "solarhub service start (or: solarhub serve)",
            ));
        }
    }
    json!({
        "ok": problems.is_empty(),
        "problems": problems,
        "checks": checks,
        "next": if problems.is_empty() {
            "solarhub agent integrate all --write"
        } else { "run the fix command of each problem, then solarhub agent doctor" },
    })
}

// ---------------------------------------------------------------------------
// Audit and redaction

const SECRET_WORDS: &[&str] = &["key", "token", "secret", "password", "passwd", "credential"];

pub fn is_secret_field(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with("_set")
        || lower.ends_with("_env")
        || lower.ends_with("_file")
        || lower == "key_source"
    {
        return false;
    }
    SECRET_WORDS.iter().any(|w| lower.contains(w))
}

/// Copy of `value` with every secret-looking field replaced.
pub fn redact(value: &Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| {
                    if is_secret_field(k) && !v.is_null() && !v.is_boolean() {
                        (k.clone(), json!("[redacted]"))
                    } else {
                        (k.clone(), redact(v))
                    }
                })
                .collect(),
        ),
        Value::Array(list) => Value::Array(list.iter().map(redact).collect()),
        other => other.clone(),
    }
}

fn redact_text(text: &str, secret: &str) -> String {
    if secret.trim().len() >= 4 {
        text.replace(secret.trim(), "[redacted]")
    } else {
        text.to_string()
    }
}

/// Append one line to `<data>/agent-audit.log`. Never fails the caller.
pub fn audit(data_dir: &Path, tool: &str, args: &Value, result: &str) {
    let line = json!({
        "time": chrono::Utc::now().to_rfc3339(),
        "tool": tool,
        "args": redact(args),
        "result": result.chars().take(300).collect::<String>(),
    });
    let _ = std::fs::create_dir_all(data_dir);
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(data_dir.join("agent-audit.log"))
    {
        let _ = writeln!(file, "{line}");
    }
}

#[cfg(test)]
#[path = "agent_cli_tests.rs"]
pub(crate) mod tests;
