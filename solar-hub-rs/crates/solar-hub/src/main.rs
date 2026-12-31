//! `solarhub` CLI: serve the hub, run the MCP server, scan the LAN, inspect
//! devices and manage configuration.

mod agent;
mod agent_cli;
mod ai;
mod analysis;
mod api;
mod config_api;
mod config_save;
mod engine;
mod export;
mod integrate;
mod knowledge;
mod logs;
mod mcp;
mod pv;
mod safety;
mod service;
mod setup;
mod tempclean;
mod update;

use crate::service::ServiceAction;
use clap::{Parser, Subcommand};
use solar_connectors::discovery;
use solar_connectors::registry::build;
use solar_core::config::{Config, default_config_path};
use solar_core::store::Store;
use std::path::PathBuf;
use std::time::Duration;
use tracing_subscriber::EnvFilter;

#[derive(Parser)]
#[command(
    name = "solarhub",
    version,
    about = "Deye inverter & Tuya smart device solar hub (CLI, service, REST, MCP, OpenAI API)"
)]
struct Cli {
    /// Configuration file (default: platform config dir, or SOLARHUB_CONFIG).
    #[arg(short, long, global = true, env = "SOLARHUB_CONFIG")]
    config: Option<PathBuf>,
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Run the hub (REST + WebSocket + scheduler).
    Serve {
        #[arg(long)]
        host: Option<String>,
        #[arg(long)]
        port: Option<u16>,
    },
    /// Run the MCP STDIO server (for Cindy, Claude Code, Codex, OpenCode...).
    Mcp {
        /// Base URL of a running hub (auto-detected when omitted).
        #[arg(long)]
        hub: Option<String>,
        /// Bearer token for the hub API.
        #[arg(long, env = "SOLARHUB_API_TOKEN")]
        token: Option<String>,
    },
    /// Scan the LAN for devices (TCP ports + optional Tuya broadcasts).
    Scan {
        #[arg(long)]
        subnet: Option<String>,
        #[arg(long, value_delimiter = ',')]
        ports: Option<Vec<u16>>,
        /// Seconds to listen for Tuya UDP broadcasts (0 disables).
        #[arg(long, default_value_t = 4)]
        tuya_seconds: u64,
    },
    /// List configured devices and their connector health.
    Devices,
    /// Validate configuration, open the database and probe connectors.
    Check,
    /// Write a commented example configuration.
    Init {
        #[arg(long)]
        force: bool,
    },
    /// Interactive menu: set up devices, credentials, safety and the hub.
    Setup,
    /// Create or upgrade the SQLite database.
    Migrate,
    /// Listen for Tuya UDP broadcasts and print what is found.
    TuyaDiscover {
        #[arg(long, default_value_t = 5)]
        seconds: u64,
    },
    /// Ask the hub's configured AI advisor (local LLM or API) a question.
    Ask {
        /// Question for the advisor (default: summarize state + next action).
        question: Vec<String>,
        /// Base URL of a running hub (auto-detected when omitted).
        #[arg(long)]
        hub: Option<String>,
        /// Bearer token for the hub API.
        #[arg(long, env = "SOLARHUB_API_TOKEN")]
        token: Option<String>,
    },
    /// Show a quick live energy summary from the running hub.
    Status {
        /// Base URL of a running hub (auto-detected when omitted).
        #[arg(long)]
        hub: Option<String>,
        #[arg(long, env = "SOLARHUB_API_TOKEN")]
        token: Option<String>,
    },
    /// List models available on the configured AI endpoint.
    Models {
        /// Base URL of a running hub (auto-detected when omitted).
        #[arg(long)]
        hub: Option<String>,
        #[arg(long, env = "SOLARHUB_API_TOKEN")]
        token: Option<String>,
    },
    /// Pick the AI model used by the hub advisor (see `solarhub models`).
    Model {
        model: String,
        /// Base URL of a running hub (auto-detected when omitted).
        #[arg(long)]
        hub: Option<String>,
        #[arg(long, env = "SOLARHUB_API_TOKEN")]
        token: Option<String>,
    },
    /// Manage the hub service and auto-start (status/start/stop/restart/enable/disable/toggle).
    Service {
        #[arg(value_enum)]
        action: ServiceAction,
    },
    /// Update the standalone app from GitHub releases (latest or --tag).
    Update {
        /// Only check whether a newer release exists; do not download/install.
        #[arg(long)]
        check: bool,
        /// Reinstall even when the current version is already latest.
        #[arg(long)]
        force: bool,
        /// Release tag to install (default: latest release).
        #[arg(long)]
        tag: Option<String>,
        /// Skip the interactive confirmation prompt.
        #[arg(long)]
        yes: bool,
        /// GitHub repository owner/name override.
        #[arg(long)]
        repo: Option<String>,
        /// Linux: let the web page install updates (run once with sudo).
        #[arg(long)]
        enable_ui: bool,
        /// Started by the web page.
        #[arg(long, hide = true)]
        from_ui: bool,
        /// Started by the systemd unit solarhub-update.service.
        #[arg(long, hide = true)]
        helper: bool,
    },
    /// Configure or print MCP/OpenAI integration for Claude, Codex, OpenCode, Cursor, Cindy, Hermes, Claw, ChatGPT...
    Integrate {
        /// list, all, claude-code, claude-desktop, codex, opencode, cursor, windsurf, cindy, hermes, claw, chatgpt, generic
        #[arg(default_value = "list")]
        target: String,
        /// Write/merge the config into the detected local config file (backup created first).
        #[arg(long)]
        write: bool,
        /// Hub base URL shown in snippets (defaults to the configured/detected hub).
        #[arg(long)]
        hub: Option<String>,
    },
    /// Read raw Modbus holding registers (read-only exploration/debugging).
    ModbusRead {
        host: String,
        #[arg(long, default_value_t = 502)]
        port: u16,
        #[arg(long, default_value_t = 1)]
        unit: u8,
        /// Start address in hex (0x024A) or decimal (586).
        #[arg(long)]
        start: String,
        #[arg(long, default_value_t = 10)]
        count: u16,
    },
    /// Agent entry point: doctor, setup, providers, integrate, mcp (JSON output).
    Agent {
        #[command(subcommand)]
        command: agent_cli::AgentCommand,
    },
    /// Print version and build information.
    Version,
}

fn display_hub(cli: &Cli, explicit: Option<&str>) -> String {
    if let Some(hub) = explicit.map(str::trim).filter(|h| !h.is_empty()) {
        return hub.trim_end_matches('/').to_string();
    }
    if let Ok(hub) = std::env::var("SOLARHUB_HUB") {
        let hub = hub.trim();
        if !hub.is_empty() {
            return hub.trim_end_matches('/').to_string();
        }
    }
    if let Ok(config) = load_config(cli) {
        let host = match config.hub.host.as_str() {
            "" | "0.0.0.0" | "::" => "127.0.0.1",
            other => other,
        };
        return format!("http://{host}:{}", config.hub.port);
    }
    "http://127.0.0.1:8787".into()
}

fn resolve_config_path(cli: &Cli) -> PathBuf {
    if let Some(path) = &cli.config {
        return path.clone();
    }
    let default = default_config_path();
    if default.exists() {
        return default;
    }
    #[cfg(unix)]
    {
        for candidate in [
            "/home/solarhub/.config/solarhub/config.toml",
            "/etc/solarhub/config.toml",
        ] {
            let path = PathBuf::from(candidate);
            if path.exists() {
                return path;
            }
        }
    }
    default
}

fn load_config(cli: &Cli) -> anyhow::Result<Config> {
    let path = resolve_config_path(cli);
    if path.exists() || cli.config.is_some() {
        Ok(Config::load(&path)?)
    } else {
        Ok(Config::default())
    }
}

fn hub_token(explicit: Option<&str>) -> Option<String> {
    if let Some(token) = explicit.filter(|t| !t.trim().is_empty()) {
        return Some(token.trim().to_string());
    }
    std::env::var("SOLARHUB_API_TOKEN")
        .ok()
        .filter(|t| !t.trim().is_empty())
}

fn http_client(timeout_secs: u64) -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .unwrap_or_default()
}

async fn hub_reachable(base: &str) -> bool {
    let url = format!("{}/api/v1/healthz", base.trim_end_matches('/'));
    match http_client(2).get(url).send().await {
        Ok(response) => response.status().is_success(),
        Err(_) => false,
    }
}

async fn resolve_hub(cli: &Cli, explicit: Option<&str>) -> String {
    if let Some(hub) = explicit.map(str::trim).filter(|h| !h.is_empty()) {
        return hub.trim_end_matches('/').to_string();
    }
    if let Ok(hub) = std::env::var("SOLARHUB_HUB") {
        let hub = hub.trim();
        if !hub.is_empty() {
            return hub.trim_end_matches('/').to_string();
        }
    }
    let mut candidates: Vec<String> = Vec::new();
    let config_path = resolve_config_path(cli);
    if let Some(found) = agent_cli::discovered_base(&agent_cli::data_dir_for(&config_path)) {
        candidates.push(found);
    }
    if let Ok(config) = load_config(cli) {
        let host = match config.hub.host.as_str() {
            "" | "0.0.0.0" | "::" => "127.0.0.1",
            other => other,
        };
        candidates.push(format!("http://{host}:{}", config.hub.port));
    }
    for port in [8787u16, 8788u16] {
        let url = format!("http://127.0.0.1:{port}");
        if !candidates.contains(&url) {
            candidates.push(url);
        }
    }
    for candidate in &candidates {
        if hub_reachable(candidate).await {
            return candidate.clone();
        }
    }
    candidates
        .into_iter()
        .next()
        .unwrap_or_else(|| "http://127.0.0.1:8787".into())
}

async fn run_mcp(cli: &Cli, hub: Option<&str>, token: Option<String>) -> anyhow::Result<()> {
    init_tracing("warn");
    let base = resolve_hub(cli, hub).await;
    let token = token.unwrap_or_else(|| {
        load_config(cli)
            .map(|c| c.hub.api_token)
            .unwrap_or_default()
    });
    let config_path = resolve_config_path(cli);
    mcp::McpServer::new(&base, &token)
        .with_local(agent_cli::data_dir_for(&config_path))
        .run_stdio()
        .await
}

async fn hub_json(
    method: reqwest::Method,
    url: &str,
    token: Option<&str>,
    body: Option<serde_json::Value>,
) -> anyhow::Result<serde_json::Value> {
    let client = http_client(310);
    let mut request = client.request(method, url);
    if let Some(token) = hub_token(token) {
        request = request.bearer_auth(token);
    }
    if let Some(body) = body {
        request = request.json(&body);
    }
    let response = request
        .send()
        .await
        .map_err(|e| anyhow::anyhow!("cannot reach hub at {url}: {e}"))?;
    let status = response.status();
    let text = response.text().await.unwrap_or_default();
    let value: serde_json::Value =
        serde_json::from_str(&text).unwrap_or_else(|_| serde_json::json!({"raw": text}));
    if !status.is_success() {
        let message = value
            .get("error")
            .map(|error| {
                error
                    .as_str()
                    .map(str::to_string)
                    .or_else(|| {
                        error
                            .get("message")
                            .and_then(|m| m.as_str())
                            .map(str::to_string)
                    })
                    .unwrap_or_else(|| error.to_string())
            })
            .unwrap_or_else(|| value.to_string());
        anyhow::bail!("hub returned HTTP {status}: {message}");
    }
    Ok(value)
}

fn fmt_reading(reading: &serde_json::Value) -> String {
    let unit = reading.get("unit").and_then(|u| u.as_str()).unwrap_or("");
    let value = reading.get("value");
    match value {
        Some(serde_json::Value::Number(number)) => {
            if unit.is_empty() {
                format!("{number}")
            } else {
                format!("{number} {unit}")
            }
        }
        Some(other) => other.to_string(),
        None => "?".into(),
    }
}

fn init_tracing(level: &str) {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(level));
    use tracing_subscriber::prelude::*;
    let _ = tracing_subscriber::registry()
        .with(filter)
        .with(
            tracing_subscriber::fmt::layer()
                .with_writer(std::io::stderr)
                .with_target(false),
        )
        .with(logs::RingLayer)
        .try_init();
}

/// Load `.env` next to the config file first, then `.env` from the working
/// directory as a fallback. Real environment variables always win.
fn load_dotenv(cli: &Cli) {
    let config = resolve_config_path(cli);
    if let Some(parent) = config.parent() {
        let path = parent.join(".env");
        if path.exists() {
            let _ = dotenvy::from_path(&path);
        }
    }
    let _ = dotenvy::dotenv();
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    load_dotenv(&cli);
    match &cli.command {
        Commands::Ask {
            question,
            hub,
            token,
        } => {
            let question = question.join(" ");
            let base = resolve_hub(&cli, hub.as_deref()).await;
            let value = hub_json(
                reqwest::Method::POST,
                &format!("{base}/api/v1/ai/ask"),
                token.as_deref(),
                Some(serde_json::json!({
                    "question": if question.is_empty() { None } else { Some(question) }
                })),
            )
            .await?;
            println!(
                "{}",
                value
                    .get("answer")
                    .and_then(|v| v.as_str())
                    .unwrap_or("(no answer)")
            );
        }
        Commands::Status { hub, token } => {
            let base = resolve_hub(&cli, hub.as_deref()).await;
            let overview = hub_json(
                reqwest::Method::GET,
                &format!("{base}/api/v1/energy/overview"),
                token.as_deref(),
                None,
            )
            .await?;
            println!("Solar Hub: {base}");
            let values = overview.get("values").and_then(|v| v.as_object());
            if let Some(values) = values {
                let line: Vec<String> = [
                    ("pv_power", "PV"),
                    ("grid_power", "Grid"),
                    ("load_power", "Load"),
                    ("battery_soc", "Battery"),
                    ("battery_power", "Bat. power"),
                ]
                .iter()
                .filter_map(|(key, label)| {
                    values
                        .get(*key)
                        .map(|reading| format!("{label} {}", fmt_reading(reading)))
                })
                .collect();
                if line.is_empty() {
                    println!("  no readings yet");
                } else {
                    println!("  {}", line.join(" | "));
                }
                if let Some(reading) = values.get("battery_voltage") {
                    println!("  battery voltage: {}", fmt_reading(reading));
                }
            }
            if let Some(stale) = overview.get("stale_metrics").and_then(|s| s.as_array())
                && !stale.is_empty()
            {
                let names: Vec<&str> = stale.iter().filter_map(|v| v.as_str()).collect();
                println!("  stale: {}", names.join(", "));
            }
            if let Some(updated) = overview.get("updated_at").and_then(|v| v.as_str()) {
                println!("  updated: {updated}");
            }
        }
        Commands::Models { hub, token } => {
            let base = resolve_hub(&cli, hub.as_deref()).await;
            let value = hub_json(
                reqwest::Method::GET,
                &format!("{base}/api/v1/ai/models"),
                token.as_deref(),
                None,
            )
            .await?;
            let current = value
                .get("current_model")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            println!(
                "AI endpoint: {}",
                value
                    .get("base_url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("?")
            );
            println!(
                "Current model: {}",
                if current.is_empty() {
                    "(none)"
                } else {
                    current
                }
            );
            if let Some(error) = value.get("error").and_then(|v| v.as_str()) {
                println!("warning: {error}");
            }
            let models = value
                .get("models")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            if models.is_empty() {
                println!("No models returned. Check the AI endpoint URL and API key.");
            }
            for model in models {
                let id = model.as_str().unwrap_or_default();
                println!("{} {}", if id == current { "*" } else { " " }, id);
            }
        }
        Commands::Model { model, hub, token } => {
            let base = resolve_hub(&cli, hub.as_deref()).await;
            let value = hub_json(
                reqwest::Method::PUT,
                &format!("{base}/api/v1/config/ai"),
                token.as_deref(),
                Some(serde_json::json!({"model": model})),
            )
            .await?;
            let chosen = value
                .pointer("/ai/model")
                .and_then(|v| v.as_str())
                .unwrap_or(model);
            println!("AI model set to {chosen}");
        }
        Commands::Service { action } => {
            service::run(*action)?;
        }
        Commands::Integrate { target, write, hub } => {
            let hub = display_hub(&cli, hub.as_deref());
            integrate::run(target, *write, &hub)?;
        }
        Commands::Agent { command } => {
            let config_path = resolve_config_path(&cli);
            let print = |value: serde_json::Value| {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&value).unwrap_or_default()
                )
            };
            match command {
                agent_cli::AgentCommand::Doctor { hub } => {
                    let report = agent_cli::doctor(&config_path, hub.as_deref()).await;
                    let ok = report["ok"] == true;
                    print(report);
                    if !ok {
                        std::process::exit(2);
                    }
                }
                agent_cli::AgentCommand::Setup(args) => {
                    print(agent_cli::setup(&config_path, args).await?);
                }
                agent_cli::AgentCommand::Providers { action } => match action {
                    agent_cli::ProviderAction::List => {
                        print(agent_cli::providers_list(&config_path))
                    }
                    agent_cli::ProviderAction::Set {
                        name,
                        base_url,
                        model,
                        key_env,
                        key_file,
                        ask,
                    } => print(agent_cli::providers_set(
                        &config_path,
                        name,
                        base_url.as_deref(),
                        model.as_deref(),
                        agent_cli::SecretSource::pick(key_env.as_ref(), key_file.as_ref(), *ask),
                    )?),
                    agent_cli::ProviderAction::Test => {
                        print(agent_cli::providers_test(&config_path).await)
                    }
                },
                agent_cli::AgentCommand::Integrate {
                    target,
                    write,
                    remove,
                    skill,
                    hub,
                } => {
                    let hub = display_hub(&cli, hub.as_deref());
                    if *remove {
                        integrate::remove(target)?;
                    } else {
                        integrate::run(target, *write, &hub)?;
                    }
                    if *skill {
                        integrate::install_skill(target)?;
                    }
                }
                agent_cli::AgentCommand::Mcp { hub, token } => {
                    run_mcp(&cli, hub.as_deref(), token.clone()).await?;
                }
            }
        }
        Commands::Update {
            check,
            force,
            tag,
            yes,
            repo,
            enable_ui,
            from_ui,
            helper,
        } => {
            if *from_ui {
                return update::run_from_ui().await;
            }
            if *enable_ui || *helper {
                #[cfg(target_os = "linux")]
                return if *helper {
                    update::helper::run().await
                } else {
                    update::helper::enable()
                };
                #[cfg(not(target_os = "linux"))]
                anyhow::bail!(
                    "only needed on Linux; here the web page can already install updates"
                );
            }
            update::run(update::UpdateOptions {
                check: *check,
                force: *force,
                tag: tag.clone(),
                yes: *yes,
                repo: repo.clone(),
            })
            .await?;
        }
        Commands::ModbusRead {
            host,
            port,
            unit,
            start,
            count,
        } => {
            let parse_addr = |text: &str| -> anyhow::Result<u16> {
                let trimmed = text.trim();
                if let Some(hex) = trimmed
                    .strip_prefix("0x")
                    .or_else(|| trimmed.strip_prefix("0X"))
                {
                    Ok(u16::from_str_radix(hex, 16)?)
                } else {
                    Ok(trimmed.parse::<u16>()?)
                }
            };
            let address = parse_addr(start)?;
            let client = solar_connectors::modbus::ModbusTcp::new(
                host,
                *port,
                *unit,
                std::time::Duration::from_secs(8),
            );
            let words = client.read_holding(address, *count).await?;
            for (offset, word) in words.iter().enumerate() {
                let signed = *word as i16;
                println!(
                    "0x{:04X} {:6} signed={}",
                    address + offset as u16,
                    word,
                    signed
                );
            }
        }
        Commands::Version => {
            println!("solarhub {}", env!("CARGO_PKG_VERSION"));
            println!("target: {}", std::env::consts::OS);
            println!("config: {}", resolve_config_path(&cli).display());
        }
        Commands::Init { force } => {
            let path = cli.config.clone().unwrap_or_else(default_config_path);
            if path.exists() && !force {
                anyhow::bail!(
                    "{} already exists (use --force to overwrite)",
                    path.display()
                );
            }
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&path, Config::example_toml())?;
            println!("wrote {}", path.display());
            println!("next: edit it, then run `solarhub check` and `solarhub serve`");
        }
        Commands::Setup => {
            let path = cli.config.clone().unwrap_or_else(default_config_path);
            setup::run(&path)?;
        }
        Commands::Serve { host, port } => {
            let mut config = load_config(&cli)?;
            if let Some(host) = host {
                config.hub.host = host.clone();
            }
            if let Some(port) = port {
                config.hub.port = *port;
            }
            init_tracing(&config.hub.log_level);
            let host = config.hub.host.clone();
            let port = config.hub.port;
            let loopback = matches!(host.as_str(), "127.0.0.1" | "localhost" | "::1");
            if !loopback && config.hub.api_token.trim().is_empty() {
                eprintln!(
                    "WARNING: binding to {host}:{port} without an API token.\n\
                     Anyone who can reach this port can read devices and send commands.\n\
                     Set hub.api_token (or SOLARHUB_API_TOKEN), or bind to 127.0.0.1."
                );
            }
            let config_path = resolve_config_path(&cli);
            let runtime = engine::HubRuntime::new(config, Some(config_path)).await?;
            runtime.refresh_devices().await;
            let initial = runtime.poll_once().await;
            tracing::info!(
                connectors = initial.connectors,
                measurements = initial.measurements,
                errors = ?initial.errors,
                "initial poll finished"
            );
            tokio::task::spawn_blocking(tempclean::sweep_stale);
            runtime.spawn_scheduler();
            runtime.spawn_watcher();
            pv::spawn_refresher(runtime.clone());
            let router = api::router(runtime.clone());
            let listener = tokio::net::TcpListener::bind((host.as_str(), port)).await?;
            let data_dir = agent_cli::data_dir_for(&resolve_config_path(&cli));
            let token_set = !runtime
                .config_snapshot()
                .await
                .hub
                .api_token
                .trim()
                .is_empty();
            if let Err(error) = agent_cli::write_discovery(&data_dir, &host, port, token_set) {
                tracing::warn!(%error, "cannot write agent.json");
            }
            println!("Solar Hub listening on http://{host}:{port}");
            println!("  API docs:  http://{host}:{port}/api/v1/healthz");
            println!("  WebSocket: ws://{host}:{port}/api/v1/ws/telemetry");
            axum::serve(listener, router)
                .with_graceful_shutdown(async {
                    let _ = tokio::signal::ctrl_c().await;
                })
                .await?;
            agent_cli::remove_discovery(&data_dir);
        }
        Commands::Mcp { hub, token } => {
            run_mcp(&cli, hub.as_deref(), token.clone()).await?;
        }
        Commands::Scan {
            subnet,
            ports,
            tuya_seconds,
        } => {
            let config = load_config(&cli).unwrap_or_default();
            let subnet = match subnet.clone() {
                Some(subnet) => subnet,
                None if !config.network.subnet.is_empty() => config.network.subnet.clone(),
                None => discovery::local_subnet()
                    .await
                    .ok_or_else(|| anyhow::anyhow!("cannot detect local subnet; pass --subnet"))?,
            };
            let ports = ports
                .clone()
                .unwrap_or_else(|| config.network.scan_ports.clone());
            println!(
                "scanning {subnet} ports {ports:?} (timeout {} ms)...",
                config.network.scan_timeout_ms
            );
            let report = discovery::scan(
                &subnet,
                &ports,
                Duration::from_millis(config.network.scan_timeout_ms.max(100)),
                128,
                *tuya_seconds > 0,
            )
            .await
            .map_err(|e| anyhow::anyhow!(e))?;
            for host in &report.hosts {
                println!(
                    "{}  ports={:?}  {}",
                    host.host,
                    host.open_ports,
                    host.hints.join("; ")
                );
            }
            if report.hosts.is_empty() {
                println!("no hosts with open ports found");
            }
            for device in &report.tuya {
                println!(
                    "tuya broadcast: {} at {} (v{}, product {})",
                    device.device_id,
                    device.ip,
                    device.version,
                    device.product_key.as_deref().unwrap_or("?")
                );
            }
            println!(
                "done in {} ms ({} hosts x {} ports)",
                report.duration_ms,
                report.scanned_hosts,
                report.scanned_ports.len()
            );
        }
        Commands::Devices => {
            let base = resolve_hub(&cli, None).await;
            if let Ok(devices) = hub_json(
                reqwest::Method::GET,
                &format!("{base}/api/v1/devices"),
                None,
                None,
            )
            .await
            {
                println!("Solar Hub: {base}");
                if let Ok(health) = hub_json(
                    reqwest::Method::GET,
                    &format!("{base}/api/v1/sources/health"),
                    None,
                    None,
                )
                .await
                    && let Some(sources) = health.get("sources").and_then(|s| s.as_array())
                {
                    for source in sources {
                        let id = source.get("id").and_then(|v| v.as_str()).unwrap_or("?");
                        let kind = source.get("kind").and_then(|v| v.as_str()).unwrap_or("?");
                        let state = source
                            .pointer("/health/state")
                            .and_then(|v| v.as_str())
                            .unwrap_or("unknown");
                        let message = source
                            .pointer("/health/message")
                            .and_then(|v| v.as_str())
                            .unwrap_or("");
                        println!("[{id}] {kind} health={state} {message}");
                    }
                }
                if let Some(list) = devices.as_array() {
                    for device in list {
                        let id = device.get("id").and_then(|v| v.as_str()).unwrap_or("?");
                        let name = device.get("name").and_then(|v| v.as_str()).unwrap_or("?");
                        let kind = device.get("kind").and_then(|v| v.as_str()).unwrap_or("?");
                        let online = device
                            .get("online")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false);
                        println!("    - {id}  {name}  ({kind})  online={online}");
                    }
                }
            } else {
                let config = load_config(&cli)?;
                init_tracing("warn");
                let registry = build(&config);
                for warning in &registry.warnings {
                    eprintln!("warning: {warning}");
                }
                if registry.connectors.is_empty() {
                    println!("no devices configured (run `solarhub init` and edit the file)");
                }
                for connector in &registry.connectors {
                    let health = connector.health().await;
                    println!(
                        "[{}] {} ({}) source={} health={:?} {}",
                        connector.id(),
                        connector.name(),
                        connector.kind(),
                        connector.source().as_str(),
                        health.state,
                        health.message
                    );
                    match connector.devices().await {
                        Ok(devices) => {
                            for device in devices {
                                println!(
                                    "    - {}  {}  online={}",
                                    device.id, device.name, device.online
                                );
                            }
                        }
                        Err(e) => println!("    ! cannot list devices: {e}"),
                    }
                }
            }
        }
        Commands::Check => {
            let config = load_config(&cli)?;
            init_tracing("warn");
            println!("config OK");
            println!("  database: {}", config.storage.db_path);
            println!(
                "  safety: control_enabled={} dry_run={} allowlist={:?}",
                config.safety.control_enabled, config.safety.dry_run, config.safety.allowlist
            );
            let store = Store::open(std::path::Path::new(&config.storage.db_path))?;
            println!(
                "  sqlite: OK ({} devices stored)",
                store.list_devices()?.len()
            );
            let registry = build(&config);
            for warning in &registry.warnings {
                println!("  warning: {warning}");
            }
            println!("  connectors: {}", registry.connectors.len());
            for connector in &registry.connectors {
                let health = connector.health().await;
                println!(
                    "    [{}] {}: {:?} ({})",
                    connector.id(),
                    connector.kind(),
                    health.state,
                    health.message
                );
            }
        }
        Commands::Migrate => {
            let config = load_config(&cli)?;
            let store = Store::open(std::path::Path::new(&config.storage.db_path))?;
            store.migrate()?;
            println!("database ready at {}", config.storage.db_path);
        }
        Commands::TuyaDiscover { seconds } => {
            let found =
                solar_connectors::tuya::discover_tuya(Duration::from_secs(*seconds)).await?;
            if found.is_empty() {
                println!(
                    "no Tuya broadcasts in {seconds}s (device may be on another subnet or silent)"
                );
            }
            for device in found {
                println!(
                    "{}  ip={}  version={}  product={}  encrypted={}",
                    device.device_id,
                    device.ip,
                    device.version,
                    device.product_key.as_deref().unwrap_or("?"),
                    device.encrypted
                );
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fmt_reading_numbers_and_units() {
        assert_eq!(
            fmt_reading(&serde_json::json!({"value": 3.2, "unit": "kW"})),
            "3.2 kW"
        );
        assert_eq!(fmt_reading(&serde_json::json!({"value": 42})), "42");
    }

    #[test]
    fn fmt_reading_handles_text_and_missing_values() {
        assert_eq!(fmt_reading(&serde_json::json!({"value": true})), "true");
        assert_eq!(fmt_reading(&serde_json::json!({})), "?");
    }

    #[test]
    fn cli_parses_version_independent_subcommands() {
        let cli = Cli::try_parse_from(["solarhub", "status"]).expect("status parses");
        assert!(matches!(cli.command, Commands::Status { .. }));
        let cli = Cli::try_parse_from(["solarhub", "model", "local-model"]).expect("model parses");
        assert!(matches!(cli.command, Commands::Model { .. }));
    }
}
