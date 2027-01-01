//! Harness integration helper: print or install MCP / OpenAI-compatible
//! configuration for Claude, Codex, OpenCode, Cursor, Windsurf, Cindy,
//! Hermes, Claw/OpenClaw, ChatGPT and generic clients.

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const TARGETS: &[(&str, &str, &str)] = &[
    (
        "claude-code",
        "Claude Code",
        "~/.claude.json or `claude mcp add`",
    ),
    (
        "claude-desktop",
        "Claude Desktop",
        "claude_desktop_config.json",
    ),
    ("codex", "Codex CLI", "~/.codex/config.toml"),
    ("opencode", "OpenCode", "~/.config/opencode/opencode.json"),
    ("cursor", "Cursor", "~/.cursor/mcp.json"),
    (
        "windsurf",
        "Windsurf",
        "~/.codeium/windsurf/mcp_config.json",
    ),
    ("cindy", "Cindy", "plugin solar-energy-hub / MCP"),
    ("hermes", "Hermes", "OpenAI endpoint + MCP"),
    ("claw", "Claw / OpenClaw", "OpenAI endpoint + MCP"),
    (
        "chatgpt",
        "ChatGPT (web/desktop)",
        "OpenAPI Actions / remote MCP",
    ),
    (
        "generic",
        "Generic OpenAI / MCP client",
        "base_url + MCP JSON",
    ),
];

fn home() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
    }
    #[cfg(not(target_os = "windows"))]
    {
        std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
    }
}

fn mcp_command() -> String {
    let exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.canonicalize().ok().or(Some(p)))
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| "solarhub".into());
    exe.strip_prefix(r"\\?\").unwrap_or(&exe).to_string()
}

fn run_tool(name: &str, args: &[&str]) -> Result<std::process::Output> {
    #[cfg(target_os = "windows")]
    {
        Ok(Command::new("cmd")
            .arg("/C")
            .arg(name)
            .args(args)
            .output()?)
    }
    #[cfg(not(target_os = "windows"))]
    {
        Ok(Command::new(name).args(args).output()?)
    }
}

fn toml_escape(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

#[cfg(target_os = "windows")]
fn appdata() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(PathBuf::from)
}

fn claude_desktop_path() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        appdata()
            .unwrap_or_else(|| home().join("AppData/Roaming"))
            .join("Claude")
            .join("claude_desktop_config.json")
    }
    #[cfg(target_os = "macos")]
    {
        home().join("Library/Application Support/Claude/claude_desktop_config.json")
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        home().join(".config/Claude/claude_desktop_config.json")
    }
}

fn normalize(target: &str) -> String {
    match target.trim().to_ascii_lowercase().as_str() {
        "" | "list" | "ls" => "list".into(),
        "claude" | "claude-code" | "claudecode" => "claude-code".into(),
        "claude-desktop" | "claudedesktop" => "claude-desktop".into(),
        "codex" | "codex-cli" => "codex".into(),
        "opencode" | "open-code" => "opencode".into(),
        "cursor" => "cursor".into(),
        "windsurf" => "windsurf".into(),
        "cindy" => "cindy".into(),
        "hermes" => "hermes".into(),
        "claw" | "openclaw" | "open-claw" | "clawdbot" | "moltbot" => "claw".into(),
        "chatgpt" | "gpt" | "openai-web" => "chatgpt".into(),
        "generic" | "openai" | "openai-compatible" | "all" => {
            if target.trim().eq_ignore_ascii_case("all") {
                "all".into()
            } else {
                "generic".into()
            }
        }
        other => other.into(),
    }
}

fn command_available(name: &str) -> bool {
    #[cfg(target_os = "windows")]
    {
        Command::new("where")
            .arg(name)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
    #[cfg(not(target_os = "windows"))]
    {
        Command::new("which")
            .arg(name)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
}

fn backup(path: &Path) -> Result<()> {
    if path.exists() {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let backup = PathBuf::from(format!("{}.bak-solarhub-{ts}", path.display()));
        fs::copy(path, &backup).with_context(|| format!("cannot back up {}", path.display()))?;
        println!("  backup: {}", backup.display());
    }
    Ok(())
}

fn write_text(path: &Path, content: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    backup(path)?;
    fs::write(path, content).with_context(|| format!("cannot write {}", path.display()))?;
    Ok(())
}

fn mcp_json_snippet() -> String {
    serde_json::to_string_pretty(&json!({
        "mcpServers": {
            "solarhub": {
                "command": "solarhub",
                "args": ["mcp"]
            }
        }
    }))
    .unwrap_or_default()
}

fn openai_base(hub: &str) -> String {
    let trimmed = hub.trim_end_matches('/');
    if trimmed.ends_with("/v1") {
        trimmed.to_string()
    } else {
        format!("{trimmed}/v1")
    }
}

fn openai_snippet(hub: &str) -> String {
    let base = openai_base(hub);
    format!(
        "OpenAI-compatible endpoint : {base}\n\
         Model                      : solar-energy-advisor (or the configured upstream model)\n\
         API key                    : any non-empty placeholder, or the hub bearer token if one is set\n\
         Chat endpoint              : {base}/chat/completions (non-streaming)\n\
         Models endpoint            : {base}/models\n\n\
         Example:\n\
         curl -s {base}/chat/completions \\\n\
           -H 'Content-Type: application/json' \\\n\
           -d '{{\"model\":\"solar-energy-advisor\",\"messages\":[{{\"role\":\"user\",\"content\":\"Mám teraz dobíjať batériu?\"}}]}}'"
    )
}

fn show(target: &str, hub: &str) {
    match target {
        "claude-code" => {
            println!("Claude Code");
            println!("  command: claude mcp add --scope user solarhub -- solarhub mcp");
            println!("  project .mcp.json (or user scope):\n");
            println!("{}", mcp_json_snippet());
            println!("\n  local file: {}", home().join(".claude.json").display());
        }
        "claude-desktop" => {
            println!("Claude Desktop");
            println!("  config file: {}", claude_desktop_path().display());
            println!("\n{}", mcp_json_snippet());
            println!("\n  Restart Claude Desktop after saving; allow the MCP server if asked.");
        }
        "codex" => {
            println!("Codex CLI");
            println!(
                "  config file: {}",
                home().join(".codex/config.toml").display()
            );
            println!("\n[mcp_servers.solarhub]\ncommand = \"solarhub\"\nargs = [\"mcp\"]");
        }
        "opencode" => {
            println!("OpenCode");
            println!("  command: opencode mcp add --global solarhub -- solarhub mcp");
            println!("  or merge into ~/.config/opencode/opencode.json:\n");
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "mcp": {
                        "servers": {
                            "solarhub": {
                                "type": "local",
                                "command": ["solarhub", "mcp"]
                            }
                        }
                    }
                }))
                .unwrap_or_default()
            );
        }
        "cursor" => {
            println!("Cursor");
            println!(
                "  config file: {}",
                home().join(".cursor/mcp.json").display()
            );
            println!("\n{}", mcp_json_snippet());
        }
        "windsurf" => {
            println!("Windsurf");
            println!(
                "  config file: {}",
                home().join(".codeium/windsurf/mcp_config.json").display()
            );
            println!("\n{}", mcp_json_snippet());
        }
        "cindy" => {
            println!("Cindy");
            println!(
                "  recommended: install the bundled plugin `solar-energy-hub` (Energy panel + settings + tools)."
            );
            println!(
                "  alternative MCP server: add a local MCP server with command `solarhub`, args `mcp`."
            );
            println!(
                "  plugin settings: Hub URL http://127.0.0.1:8787 (or localhost:8787); credentials stay on the hub."
            );
        }
        "hermes" => {
            println!("Hermes");
            println!(
                "  Option A - OpenAI-compatible provider/model:\n{}\n",
                openai_snippet(hub)
            );
            println!(
                "  Option B - MCP server (if Hermes supports MCP stdio):\n{}",
                mcp_json_snippet()
            );
        }
        "claw" => {
            println!("Claw / OpenClaw");
            println!(
                "  Option A - OpenAI-compatible provider/model:\n{}\n",
                openai_snippet(hub)
            );
            println!("  Option B - MCP server (stdio or HTTP):");
            println!("    stdio: command `solarhub`, args `[\"mcp\"]`");
            println!(
                "    HTTP : {}/mcp (POST JSON-RPC; add bearer token header if configured)",
                hub.trim_end_matches('/')
            );
            println!(
                "\n  Skill/instructions file you can point an agent at: solar-agent-pack/SKILL.md"
            );
        }
        "chatgpt" => {
            println!("ChatGPT (web / desktop custom GPT)");
            println!("  ChatGPT cannot reach 127.0.0.1 directly. Expose the hub over HTTPS first,");
            println!(
                "  e.g. `cloudflared tunnel --url http://127.0.0.1:8787` or Tailscale Funnel."
            );
            println!("  Then import this OpenAPI spec in the GPT Actions editor:");
            println!("    {}/openapi.json", hub.trim_end_matches('/'));
            println!(
                "  or add the HTTPS `/mcp` URL as a remote MCP connector if your ChatGPT plan supports it."
            );
            println!(
                "  Use bearer authentication when the hub has an API token. Read/advice endpoints are"
            );
            println!("  sufficient for ChatGPT; do not expose command endpoints without a token.");
            println!(
                "\n  OpenAI-compatible endpoint for API-style clients:\n{}",
                openai_snippet(hub)
            );
        }
        "generic" => {
            println!("Generic OpenAI-compatible client / agent harness");
            println!("{}\n", openai_snippet(hub));
            println!("Generic MCP stdio client:\n{}", mcp_json_snippet());
            println!("\nHTTP MCP endpoint: {}/mcp", hub.trim_end_matches('/'));
        }
        other => println!("Unknown target `{other}`. Run `solarhub integrate list`."),
    }
}

fn insert_json_server(path: &Path, family: &str) -> Result<bool> {
    let exe = mcp_command();
    let mut root: Value = if path.exists() {
        let text = fs::read_to_string(path)?;
        serde_json::from_str(&text)
            .with_context(|| format!("{} is not valid JSON; not modifying it", path.display()))?
    } else {
        json!({})
    };
    let obj = root
        .as_object_mut()
        .context("top-level JSON config is not an object")?;
    let servers = obj
        .entry("mcpServers")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .context("mcpServers is not an object")?;
    let desired = json!({"command": exe, "args": ["mcp"]});
    if servers.get("solarhub") == Some(&desired) {
        println!("  {} already has mcpServers.solarhub", path.display());
        return Ok(false);
    }
    if servers.contains_key("solarhub") {
        println!(
            "  updating mcpServers.solarhub in {} (absolute binary path)",
            path.display()
        );
    }
    servers.insert("solarhub".into(), desired);
    let text = serde_json::to_string_pretty(&root)? + "\n";
    println!("  writing {} ({family})", path.display());
    write_text(path, &text)?;
    Ok(true)
}

fn insert_opencode_json(path: &Path) -> Result<bool> {
    let exe = mcp_command();
    let mut root: Value = if path.exists() {
        let text = fs::read_to_string(path)?;
        serde_json::from_str(&text)
            .with_context(|| format!("{} is not valid JSON; not modifying it", path.display()))?
    } else {
        json!({})
    };
    let obj = root
        .as_object_mut()
        .context("top-level JSON config is not an object")?;
    let mcp = obj
        .entry("mcp")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .context("mcp is not an object")?;
    let servers = mcp
        .entry("servers")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .context("mcp.servers is not an object")?;
    let desired = json!({"type": "local", "command": [exe, "mcp"]});
    if servers.get("solarhub") == Some(&desired) {
        println!("  {} already has mcp.servers.solarhub", path.display());
        return Ok(false);
    }
    if servers.contains_key("solarhub") {
        println!(
            "  updating mcp.servers.solarhub in {} (absolute binary path)",
            path.display()
        );
    }
    servers.insert("solarhub".into(), desired);
    let text = serde_json::to_string_pretty(&root)? + "\n";
    println!("  writing {}", path.display());
    write_text(path, &text)?;
    Ok(true)
}

fn install(target: &str, hub: &str) -> Result<()> {
    match target {
        "claude-code" => {
            let exe = mcp_command();
            if command_available("claude") {
                let output = run_tool(
                    "claude",
                    &[
                        "mcp", "add", "--scope", "user", "solarhub", "--", &exe, "mcp",
                    ],
                )?;
                if output.status.success() {
                    println!("Claude Code: MCP server `solarhub` added (user scope).");
                    return Ok(());
                }
            }
            insert_json_server(&home().join(".claude.json"), "Claude Code")?;
        }
        "claude-desktop" => {
            insert_json_server(&claude_desktop_path(), "Claude Desktop")?;
        }
        "codex" => {
            let path = home().join(".codex/config.toml");
            let text = fs::read_to_string(&path).unwrap_or_default();
            if text.contains("[mcp_servers.solarhub]") {
                println!("  {} already has [mcp_servers.solarhub]", path.display());
            } else {
                let mut out = text;
                if !out.is_empty() && !out.ends_with('\n') {
                    out.push('\n');
                }
                let exe = toml_escape(&mcp_command());
                out.push_str(&format!(
                    "\n[mcp_servers.solarhub]\ncommand = \"{exe}\"\nargs = [\"mcp\"]\n"
                ));
                println!("  writing {}", path.display());
                write_text(&path, &out)?;
            }
        }
        "opencode" => {
            let path = home().join(".config/opencode/opencode.json");
            let exe = mcp_command();
            if command_available("opencode") {
                let output = run_tool(
                    "opencode",
                    &["mcp", "add", "--global", "solarhub", "--", &exe, "mcp"],
                )?;
                if output.status.success() {
                    println!("OpenCode: MCP server `solarhub` added (global config).");
                    return Ok(());
                }
                let stderr = String::from_utf8_lossy(&output.stderr);
                let stdout = String::from_utf8_lossy(&output.stdout);
                let detail = format!("{}{}", stdout.trim(), stderr.trim());
                if !detail.is_empty() {
                    println!(
                        "  opencode CLI add reported: {}; merging config directly",
                        detail.chars().take(160).collect::<String>()
                    );
                }
            }
            insert_opencode_json(&path)?;
        }
        "cursor" => {
            insert_json_server(&home().join(".cursor/mcp.json"), "Cursor")?;
        }
        "windsurf" => {
            insert_json_server(
                &home().join(".codeium/windsurf/mcp_config.json"),
                "Windsurf",
            )?;
        }
        "cindy" => {
            println!(
                "Cindy: install the bundled plugin directory `solar-agent-pack/cindy` as `solar-energy-hub` via Cindy Forge, or add MCP server `solarhub mcp` in Cindy settings."
            );
        }
        "hermes" | "claw" | "chatgpt" | "generic" => {
            println!("Automatic config files for `{target}` vary by version; use this snippet:\n");
            show(target, hub);
        }
        other => bail!("unknown target `{other}` (use `solarhub integrate list`)"),
    }
    Ok(())
}

pub fn run(target: &str, write: bool, hub: &str) -> Result<()> {
    let target = normalize(target);
    if target == "list" {
        println!("Supported harnesses (use `solarhub integrate <name>` or add `--write`):");
        for (id, name, where_) in TARGETS {
            println!("  {id:<15} {name:<28} {where_}");
        }
        println!("\nMCP stdio command: solarhub mcp");
        println!("HTTP MCP endpoint: {}/mcp", hub.trim_end_matches('/'));
        println!("OpenAI endpoint  : {}", openai_base(hub));
        println!(
            "OpenAPI spec     : {}/openapi.json",
            hub.trim_end_matches('/')
        );
        return Ok(());
    }
    if target == "all" {
        let writable = [
            "claude-code",
            "claude-desktop",
            "codex",
            "opencode",
            "cursor",
            "windsurf",
        ];
        for id in writable {
            if write {
                println!("== {id} ==");
                let _ = install(id, hub);
            } else {
                println!("== {id} ==");
                show(id, hub);
                println!();
            }
        }
        for id in ["cindy", "hermes", "claw", "chatgpt", "generic"] {
            println!("== {id} ==");
            show(id, hub);
            println!();
        }
        return Ok(());
    }
    if write {
        install(&target, hub)
    } else {
        show(&target, hub);
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Removal and skill install (`solarhub agent integrate --remove / --skill`).

const SKILL: &str = include_str!("../../../../skills/solarhub/SKILL.md");

/// Remove `solarhub` from a JSON object found at `keys` (e.g. ["mcpServers"]).
/// Backs the file up first; other entries stay untouched.
pub(crate) fn remove_json_entry(path: &Path, keys: &[&str]) -> Result<bool> {
    if !path.exists() {
        return Ok(false);
    }
    let text = fs::read_to_string(path)?;
    let mut root: Value = serde_json::from_str(&text)
        .with_context(|| format!("{} is not valid JSON; not modifying it", path.display()))?;
    let mut node = &mut root;
    for key in keys {
        match node.get_mut(*key) {
            Some(next) => node = next,
            None => return Ok(false),
        }
    }
    let removed = node
        .as_object_mut()
        .map(|map| map.remove("solarhub").is_some())
        .unwrap_or(false);
    if removed {
        println!("  removing solarhub from {}", path.display());
        write_text(path, &(serde_json::to_string_pretty(&root)? + "\n"))?;
    }
    Ok(removed)
}

/// Remove the `[mcp_servers.solarhub]` table from a Codex config.
pub(crate) fn remove_codex_entry(path: &Path) -> Result<bool> {
    let Ok(text) = fs::read_to_string(path) else {
        return Ok(false);
    };
    let mut out = Vec::new();
    let mut skipping = false;
    let mut removed = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            skipping = trimmed == "[mcp_servers.solarhub]"
                || trimmed.starts_with("[mcp_servers.solarhub.");
            removed |= skipping;
        }
        if !skipping {
            out.push(line);
        }
    }
    if removed {
        println!("  removing [mcp_servers.solarhub] from {}", path.display());
        let mut body = out.join("\n");
        while body.ends_with("\n\n") {
            body.pop();
        }
        if !body.ends_with('\n') {
            body.push('\n');
        }
        write_text(path, &body)?;
    }
    Ok(removed)
}

fn remove_one(target: &str) -> Result<bool> {
    match target {
        "claude-code" => remove_json_entry(&home().join(".claude.json"), &["mcpServers"]),
        "claude-desktop" => remove_json_entry(&claude_desktop_path(), &["mcpServers"]),
        "codex" => remove_codex_entry(&home().join(".codex/config.toml")),
        "opencode" => remove_json_entry(
            &home().join(".config/opencode/opencode.json"),
            &["mcp", "servers"],
        ),
        "cursor" => remove_json_entry(&home().join(".cursor/mcp.json"), &["mcpServers"]),
        "windsurf" => remove_json_entry(
            &home().join(".codeium/windsurf/mcp_config.json"),
            &["mcpServers"],
        ),
        other => bail!("`{other}` has no config file solarhub writes; nothing to remove"),
    }
}

pub fn remove(target: &str) -> Result<()> {
    let target = normalize(target);
    let targets: Vec<&str> = if target == "all" {
        vec![
            "claude-code",
            "claude-desktop",
            "codex",
            "opencode",
            "cursor",
            "windsurf",
        ]
    } else {
        vec![target.as_str()]
    };
    for id in targets {
        let removed = remove_one(id)?;
        println!(
            "{id}: {}",
            if removed {
                "removed"
            } else {
                "no solarhub entry"
            }
        );
    }
    Ok(())
}

/// Folder the agent skill goes into for a harness, if it supports skills.
pub(crate) fn skill_dir(target: &str, home: &Path) -> Option<PathBuf> {
    match target {
        "claude-code" | "claude-desktop" => Some(home.join(".claude/skills/solarhub")),
        "opencode" => Some(home.join(".config/opencode/skills/solarhub")),
        _ => None,
    }
}

pub(crate) fn write_skill(dir: &Path) -> Result<PathBuf> {
    let path = dir.join("SKILL.md");
    write_text(&path, SKILL)?;
    Ok(path)
}

pub fn install_skill(target: &str) -> Result<()> {
    let target = normalize(target);
    let targets: Vec<&str> = if target == "all" {
        vec!["claude-code", "opencode"]
    } else {
        vec![target.as_str()]
    };
    for id in targets {
        match skill_dir(id, &home()) {
            Some(dir) => println!("{id}: skill written to {}", write_skill(&dir)?.display()),
            None => println!("{id}: no skill folder for this harness; see AGENTS.md"),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "solarhub-integrate-{tag}-{}-{}",
            std::process::id(),
            rand::random::<u32>()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn backups(dir: &Path) -> usize {
        fs::read_dir(dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".bak-solarhub-"))
            .count()
    }

    #[test]
    fn json_merge_keeps_other_servers_and_remove_undoes_it() {
        let home = temp("json");
        let path = home.join(".claude.json");
        fs::write(
            &path,
            r#"{"theme":"dark","mcpServers":{"other":{"command":"x"}}}"#,
        )
        .unwrap();
        assert!(insert_json_server(&path, "test").unwrap());
        let merged: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(merged["theme"], "dark");
        assert_eq!(merged["mcpServers"]["other"]["command"], "x");
        assert_eq!(merged["mcpServers"]["solarhub"]["args"][0], "mcp");
        assert_eq!(backups(&home), 1);
        // Second run changes nothing.
        assert!(!insert_json_server(&path, "test").unwrap());
        assert!(remove_json_entry(&path, &["mcpServers"]).unwrap());
        let after: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert!(after["mcpServers"].get("solarhub").is_none());
        assert_eq!(after["mcpServers"]["other"]["command"], "x");
        assert!(!remove_json_entry(&path, &["mcpServers"]).unwrap());
    }

    #[test]
    fn invalid_json_is_never_overwritten() {
        let home = temp("bad");
        let path = home.join("mcp.json");
        fs::write(&path, "{not json").unwrap();
        assert!(insert_json_server(&path, "test").is_err());
        assert!(remove_json_entry(&path, &["mcpServers"]).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{not json");
    }

    #[test]
    fn opencode_merge_and_remove() {
        let home = temp("oc");
        let path = home.join("opencode.json");
        fs::write(&path, r#"{"mcp":{"servers":{"keep":{"type":"local"}}}}"#).unwrap();
        assert!(insert_opencode_json(&path).unwrap());
        assert!(remove_json_entry(&path, &["mcp", "servers"]).unwrap());
        let after: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert!(after["mcp"]["servers"]["keep"].is_object());
        assert!(after["mcp"]["servers"].get("solarhub").is_none());
    }

    #[test]
    fn codex_remove_keeps_other_tables() {
        let home = temp("codex");
        let path = home.join("config.toml");
        fs::write(
            &path,
            "model = \"x\"\n\n[mcp_servers.solarhub]\ncommand = \"s\"\nargs = [\"mcp\"]\n\n[mcp_servers.other]\ncommand = \"o\"\n",
        )
        .unwrap();
        assert!(remove_codex_entry(&path).unwrap());
        let text = fs::read_to_string(&path).unwrap();
        assert!(!text.contains("solarhub"));
        assert!(text.contains("[mcp_servers.other]"));
        assert!(text.contains("model = \"x\""));
        assert_eq!(backups(&home), 1);
    }

    #[test]
    fn skill_goes_into_fake_home() {
        let home = temp("skill");
        let dir = skill_dir("claude-code", &home).unwrap();
        let path = write_skill(&dir).unwrap();
        assert!(path.starts_with(&home));
        assert!(fs::read_to_string(path).unwrap().contains("solarhub agent"));
        assert!(skill_dir("cursor", &home).is_none());
    }
}
