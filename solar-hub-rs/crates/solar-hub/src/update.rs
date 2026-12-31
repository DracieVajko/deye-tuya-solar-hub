//! Self-update from GitHub releases for the standalone `solarhub` app.

use anyhow::{Context, Result, anyhow, bail};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

#[cfg(target_os = "linux")]
#[path = "update_helper.rs"]
pub mod helper;

pub const DEFAULT_REPO: &str = "DracieVajko/deye-tuya-solar-hub";
pub const RELEASES_URL: &str = "https://github.com/DracieVajko/deye-tuya-solar-hub/releases";

#[derive(Debug, Clone)]
pub struct ReleaseInfo {
    pub tag: String,
    pub version: String,
    pub notes: String,
    pub html_url: String,
    pub assets: HashMap<String, String>,
}

pub struct UpdateOptions {
    pub check: bool,
    pub force: bool,
    pub tag: Option<String>,
    pub yes: bool,
    pub repo: Option<String>,
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn parse_version(text: &str) -> Vec<u64> {
    let trimmed = text
        .trim()
        .trim_start_matches("solarhub-v")
        .trim_start_matches('v');
    trimmed
        .split(|c: char| !c.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .filter_map(|part| part.parse::<u64>().ok())
        .collect()
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    let a = parse_version(latest);
    let b = parse_version(current);
    let len = a.len().max(b.len());
    for i in 0..len {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    false
}

pub fn platform_asset_name() -> Option<String> {
    let os = if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else {
        return None;
    };
    let arch = if cfg!(target_arch = "x86_64") {
        "x86_64"
    } else if cfg!(target_arch = "aarch64") {
        "aarch64"
    } else {
        return None;
    };
    let ext = if cfg!(target_os = "windows") {
        "zip"
    } else {
        "tar.gz"
    };
    Some(format!("solarhub-{os}-{arch}.{ext}"))
}

fn github_client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent(format!("solarhub-updater/{}", current_version()))
        .timeout(Duration::from_secs(30))
        .https_only(true)
        .build()
        .context("cannot build HTTP client")
}

pub async fn check_latest(repo: Option<&str>, tag: Option<&str>) -> Result<ReleaseInfo> {
    let repo = repo.unwrap_or(DEFAULT_REPO);
    let url = match tag {
        Some(tag) => format!("https://api.github.com/repos/{repo}/releases/tags/{tag}"),
        None => format!("https://api.github.com/repos/{repo}/releases/latest"),
    };
    let client = github_client()?;
    let response = client
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| anyhow!("cannot reach GitHub ({url}): {e}"))?;
    let mut status = response.status();
    let mut text = response.text().await.unwrap_or_default();
    // Only `deploy/test-update.sh` builds with this: anonymous questions from
    // GitHub's shared machines are sometimes over the limit.
    if let (403 | 429, Some(prepared)) = (status.as_u16(), option_env!("SOLARHUB_TEST_RELEASE")) {
        tracing::warn!("GitHub's limit is used up; the prepared release description is used");
        status = reqwest::StatusCode::OK;
        text = prepared.to_string();
    }
    if !status.is_success() {
        if status.as_u16() == 404 {
            bail!(
                "no GitHub release found at {url}. Publish a release tag `solarhub-v*` with platform assets (e.g. solarhub-windows-x86_64.zip, solarhub-linux-aarch64.tar.gz)."
            );
        }
        bail!(
            "GitHub API returned HTTP {status}: {}",
            text.chars().take(220).collect::<String>()
        );
    }
    let value: Value = serde_json::from_str(&text).context("GitHub API returned invalid JSON")?;
    let tag = value
        .get("tag_name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let version = tag
        .trim_start_matches("solarhub-v")
        .trim_start_matches('v')
        .to_string();
    let notes = value
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let html_url = value
        .get("html_url")
        .and_then(Value::as_str)
        .unwrap_or(RELEASES_URL)
        .to_string();
    let mut assets = HashMap::new();
    if let Some(list) = value.get("assets").and_then(Value::as_array) {
        for asset in list {
            if let (Some(name), Some(download)) = (
                asset.get("name").and_then(Value::as_str),
                asset.get("browser_download_url").and_then(Value::as_str),
            ) {
                assets.insert(name.to_string(), download.to_string());
            }
        }
    }
    Ok(ReleaseInfo {
        tag,
        version,
        notes,
        html_url,
        assets,
    })
}

/// Turns on updates from the web page on Linux; needed once.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub const ENABLE_COMMAND: &str = "sudo solarhub update --enable-ui";

/// How the web page can install an update on this computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// The hub may replace its own program.
    Direct,
    /// A root service does it (Linux with systemd).
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Helper,
    Manual,
}

pub fn method() -> Method {
    #[cfg(target_os = "linux")]
    if helper::ready() {
        return Method::Helper;
    }
    if can_self_update() {
        Method::Direct
    } else {
        Method::Manual
    }
}

/// Command that lets the web page install updates, when one is needed.
pub fn enable_command() -> Option<&'static str> {
    #[cfg(target_os = "linux")]
    if method() == Method::Manual && helper::possible() {
        return Some(ENABLE_COMMAND);
    }
    None
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

fn status_path() -> PathBuf {
    #[cfg(target_os = "linux")]
    if helper::ready() {
        return PathBuf::from(helper::STATUS);
    }
    solar_core::config::data_dir().join("update-status.json")
}

/// `state` is running, done or failed; `message` is the version or the error.
fn write_status(path: &Path, state: &str, message: &str) {
    let text = serde_json::json!({"state": state, "message": message, "at": now()}).to_string();
    let part = path.with_extension("part");
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if std::fs::write(&part, text).is_ok() {
        let _ = std::fs::rename(&part, path);
    }
}

/// Last update started from the web page.
pub fn status() -> Value {
    let last: Value = std::fs::read(status_path())
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_else(|| serde_json::json!({"state": "none"}));
    // On Windows the file is swapped after the updater ends, so the new
    // version itself is the proof.
    if cfg!(windows) && last["state"] == "running" && last["message"] != current_version() {
        return serde_json::json!({"state": "done", "message": current_version()});
    }
    last
}

/// Start the update asked for in the web page.
pub fn start() -> Result<()> {
    let last = status();
    let age = now().saturating_sub(last["at"].as_u64().unwrap_or(0));
    if last["state"] == "running" && age < 30 * 60 {
        bail!("an update is already running");
    }
    match method() {
        #[cfg(target_os = "linux")]
        Method::Helper => helper::request(),
        Method::Direct => {
            write_status(&status_path(), "running", current_version());
            let mut command = Command::new(std::env::current_exe()?);
            command.args(["update", "--from-ui"]);
            // Restarting the hub must not stop the updater as well.
            #[cfg(unix)]
            {
                use std::os::unix::process::CommandExt;
                command.process_group(0);
            }
            command
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .context("cannot start the updater")?;
            Ok(())
        }
        _ => match enable_command() {
            Some(command) => bail!("run once in a terminal: {command}"),
            None => bail!("this installation is updated with `solarhub update` in a terminal"),
        },
    }
}

/// `solarhub update --from-ui`: the updater started by [`start`].
pub async fn run_from_ui() -> Result<()> {
    let options = UpdateOptions {
        check: false,
        force: false,
        tag: None,
        yes: true,
        repo: None,
    };
    let result = run(options).await;
    match &result {
        // On Windows a helper swaps the file after this process ends.
        Ok(()) if cfg!(windows) => {}
        Ok(()) => write_status(&status_path(), "done", ""),
        Err(error) => write_status(&status_path(), "failed", &format!("{error:#}")),
    }
    result
}

/// Whether this installation can replace its own binary and restart in place.
pub fn can_self_update() -> bool {
    #[cfg(target_os = "windows")]
    {
        true
    }
    #[cfg(unix)]
    {
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        let exe = std::fs::canonicalize(&exe).unwrap_or(exe);
        let Some(dir) = exe.parent() else {
            return false;
        };
        let probe = dir.join(format!(".solarhub-write-test-{}", std::process::id()));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&probe)
        {
            Ok(_) => {
                let _ = std::fs::remove_file(&probe);
                true
            }
            Err(_) => false,
        }
    }
    #[cfg(not(any(target_os = "windows", unix)))]
    {
        false
    }
}

fn private_temp_dir(prefix: &str) -> Result<PathBuf> {
    use rand::RngCore;
    let mut rng = rand::thread_rng();
    for _ in 0..8 {
        let token = rng.next_u64();
        let dir =
            std::env::temp_dir().join(format!("{prefix}-{}-{token:016x}", std::process::id()));
        #[allow(unused_mut)]
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        match builder.create(&dir) {
            Ok(()) => return Ok(dir),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => bail!("cannot create private temp directory: {error}"),
        }
    }
    bail!("cannot create a unique private temp directory")
}

async fn download_bytes(client: &reqwest::Client, url: &str) -> Result<Vec<u8>> {
    if !url.starts_with("https://") {
        bail!("refusing a release download that is not HTTPS: {url}");
    }
    // Prefer the system curl when available: it handles GitHub's redirect to
    // the CDN and system proxies consistently on Windows/macOS/Linux/Pi.
    let temp_dir = private_temp_dir("solarhub-download")?;
    let temp = temp_dir.join("asset.tmp");
    let temp_s = temp.to_string_lossy().to_string();
    let curl = Command::new("curl")
        .args([
            "-fsSL",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--retry",
            "2",
            "--connect-timeout",
            "20",
            "--max-time",
            "300",
            "-o",
            &temp_s,
            url,
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    if let Ok(status) = curl
        && status.success()
        && let Ok(bytes) = std::fs::read(&temp)
    {
        let _ = std::fs::remove_dir_all(&temp_dir);
        if bytes.len() > 200 * 1024 * 1024 {
            bail!(
                "release asset is unexpectedly large ({} bytes)",
                bytes.len()
            );
        }
        return Ok(bytes);
    }
    let _ = std::fs::remove_dir_all(&temp_dir);
    // Fallback: built-in HTTP client.
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|e| anyhow!("download failed ({url}): {e}"))?;
    let status = response.status();
    if !status.is_success() {
        bail!("download failed HTTP {status}: {url}");
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|e| anyhow!("download read failed: {e}"))?;
    if bytes.len() > 200 * 1024 * 1024 {
        bail!(
            "release asset is unexpectedly large ({} bytes)",
            bytes.len()
        );
    }
    Ok(bytes.to_vec())
}

fn verify_checksum(bytes: &[u8], checksum_text: &str) -> Result<()> {
    let expected = checksum_text
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if expected.len() != 64 || !expected.chars().all(|c| c.is_ascii_hexdigit()) {
        bail!("invalid checksum file from the release");
    }
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let actual = hex::encode(hasher.finalize());
    if actual != expected {
        bail!("checksum mismatch: expected {expected}, downloaded {actual}; refusing to install");
    }
    Ok(())
}

fn find_extracted_binary(dir: &Path, exe_name: &str) -> Option<PathBuf> {
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.file_name().and_then(|n| n.to_str()) == Some(exe_name) {
                return Some(path);
            }
        }
    }
    None
}

/// Names of everything in the archive; refuses paths that lead out of it.
fn validate_archive_entries(archive: &Path, is_tar_gz: bool) -> Result<Vec<String>> {
    let list_flag = if is_tar_gz { "-tzf" } else { "-tf" };
    let output = Command::new("tar")
        .arg(list_flag)
        .arg(archive)
        .output()
        .map_err(|e| anyhow!("cannot list release archive entries: {e}"))?;
    if !output.status.success() {
        bail!("cannot list release archive entries (tar failed)");
    }
    let mut entries = Vec::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let entry = line.trim();
        if entry.is_empty() {
            continue;
        }
        if !is_safe_archive_entry(entry) {
            bail!("release archive contains an unsafe path: {entry}");
        }
        entries.push(entry.to_string());
    }
    Ok(entries)
}

/// Writes only the program out of the archive. tar must not create the files
/// itself: in the update service (`RestrictSUIDSGID`) newer versions of tar
/// cannot create anything inside a subfolder.
fn extract_program(archive: &Path, entry: &str, target: &Path) -> Result<()> {
    let file = std::fs::File::create(target)?;
    let status = Command::new("tar")
        .arg("-xzOf")
        .arg(archive)
        .arg("--")
        .arg(entry)
        .stdout(file)
        .status()
        .map_err(|e| anyhow!("cannot start tar: {e}"))?;
    if !status.success() {
        bail!("cannot extract release archive {}", archive.display());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(target, std::fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

fn is_safe_archive_entry(entry: &str) -> bool {
    let normalized = entry.replace('\\', "/");
    !(normalized.starts_with('/')
        || normalized.contains(':')
        || normalized.split('/').any(|part| part == ".."))
}

#[cfg(windows)]
fn ps_quote(path: &Path) -> String {
    path.to_string_lossy().replace('\'', "''")
}

fn extract_archive(archive: &Path, out_dir: &Path, exe_name: &str) -> Result<PathBuf> {
    std::fs::create_dir_all(out_dir)?;
    let is_tar_gz = archive
        .to_string_lossy()
        .to_ascii_lowercase()
        .ends_with(".tar.gz");
    let entries = validate_archive_entries(archive, is_tar_gz)?;
    if is_tar_gz {
        let entry = entries
            .iter()
            .find(|entry| entry.rsplit('/').next() == Some(exe_name))
            .ok_or_else(|| anyhow!("release archive did not contain {exe_name}"))?;
        let target = out_dir.join(exe_name);
        extract_program(archive, entry, &target)?;
        return Ok(target);
    }
    let ok = Command::new("tar")
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(out_dir)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    #[cfg(target_os = "windows")]
    let ok = ok
        || Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                &format!(
                    "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
                    ps_quote(archive),
                    ps_quote(out_dir)
                ),
            ])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
    if !ok {
        bail!("cannot extract release archive {}", archive.display());
    }
    find_extracted_binary(out_dir, exe_name)
        .ok_or_else(|| anyhow!("release archive did not contain {exe_name}"))
}

#[cfg(unix)]
fn run_privileged(command: &str, args: &[&str]) -> Result<()> {
    let is_root = Command::new("id")
        .arg("-u")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "0")
        .unwrap_or(false);
    let status = if is_root {
        Command::new(command).args(args).status()?
    } else {
        Command::new("sudo").arg(command).args(args).status()?
    };
    if !status.success() {
        bail!(
            "{command} {} failed (exit {:?})",
            args.join(" "),
            status.code()
        );
    }
    Ok(())
}

#[cfg(unix)]
fn install_unix(new_bin: &Path) -> Result<PathBuf> {
    let exe = std::env::current_exe().context("cannot locate current executable")?;
    let target = std::fs::canonicalize(&exe).unwrap_or(exe);
    let parent = target
        .parent()
        .ok_or_else(|| anyhow!("executable has no parent directory"))?;
    let tmp = parent.join(format!(".solarhub.update.{}", std::process::id()));
    let mut replaced = false;
    if let Ok(()) = (|| -> std::io::Result<()> {
        std::fs::copy(new_bin, &tmp)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))?;
        }
        std::fs::rename(&tmp, &target)?;
        Ok(())
    })() {
        replaced = true;
    } else {
        let _ = std::fs::remove_file(&tmp);
    }
    if !replaced {
        run_privileged(
            "install",
            &[
                "-m",
                "755",
                &new_bin.to_string_lossy(),
                &target.to_string_lossy(),
            ],
        )
        .with_context(|| {
            format!(
                "cannot replace {}; rerun with `sudo solarhub update`",
                target.display()
            )
        })?;
    }
    #[cfg(target_os = "macos")]
    resign_app_bundle(&target);
    Ok(target)
}

/// Replacing the program inside "Solar Hub.app" breaks the bundle's ad-hoc
/// signature, and Apple Silicon refuses to start a program with a broken
/// signature. Sign the bundle again after the update.
#[cfg(target_os = "macos")]
fn resign_app_bundle(program: &Path) {
    let Some(app) = program
        .ancestors()
        .find(|p| p.extension().is_some_and(|e| e == "app"))
    else {
        return;
    };
    let signed = Command::new("codesign")
        .args(["--force", "--deep", "--sign", "-"])
        .arg(app)
        .status()
        .is_ok_and(|s| s.success());
    if !signed {
        eprintln!(
            "warning: could not sign {} again; run `codesign --force --deep -s -` on it",
            app.display()
        );
    }
}

#[cfg(target_os = "macos")]
fn restart_unix() -> Result<()> {
    let Ok(home) = std::env::var("HOME") else {
        return Ok(());
    };
    let plist = PathBuf::from(home).join("Library/LaunchAgents/com.solarhub.plist");
    if !plist.exists() {
        println!("LaunchAgent not found; start the hub manually or run install.sh.");
        return Ok(());
    }
    let uid = Command::new("id")
        .arg("-u")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|_| "501".into());
    // One step, so the hub comes back even if this updater is stopped with it.
    let restarted = Command::new("launchctl")
        .args(["kickstart", "-k", &format!("gui/{uid}/com.solarhub")])
        .status()
        .is_ok_and(|status| status.success());
    if restarted {
        println!("LaunchAgent restarted with the new version.");
        return Ok(());
    }
    let _ = Command::new("launchctl")
        .args(["bootout", &format!("gui/{uid}/com.solarhub")])
        .status();
    let status = Command::new("launchctl")
        .args(["bootstrap", &format!("gui/{uid}"), &plist.to_string_lossy()])
        .status()?;
    if !status.success() {
        bail!("launchctl bootstrap failed; restart the hub manually");
    }
    println!("LaunchAgent restarted with the new version.");
    Ok(())
}

#[cfg(target_os = "linux")]
fn restart_unix() -> Result<()> {
    // The .deb installs a per-user unit; restart that one when it runs.
    let user_active = Command::new("systemctl")
        .args(["--user", "is-active", "--quiet", "solarhub"])
        .status()
        .is_ok_and(|s| s.success());
    if user_active {
        let ok = Command::new("systemctl")
            .args(["--user", "restart", "solarhub"])
            .status()
            .is_ok_and(|s| s.success());
        if !ok {
            bail!("binary updated, but restart failed; run `systemctl --user restart solarhub`");
        }
        println!("user service 'solarhub' restarted with the new version.");
        return Ok(());
    }
    let unit = Path::new("/etc/systemd/system/solarhub.service");
    let active = Command::new("systemctl")
        .args(["is-active", "--quiet", "solarhub"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if unit.exists() || active {
        run_privileged("systemctl", &["restart", "solarhub"]).context(
            "binary updated, but systemd restart failed; run `sudo systemctl restart solarhub`",
        )?;
        println!("systemd service 'solarhub' restarted with the new version.");
    } else {
        println!("No systemd service detected; start `solarhub serve` to use the new version.");
    }
    Ok(())
}

#[cfg(all(unix, not(any(target_os = "linux", target_os = "macos"))))]
fn restart_unix() -> Result<()> {
    Ok(())
}

#[cfg(target_os = "windows")]
fn win_path(path: &Path) -> String {
    let text = path.to_string_lossy().to_string();
    text.strip_prefix(r"\\?\").unwrap_or(&text).to_string()
}

#[cfg(target_os = "windows")]
fn install_windows(new_bin: &Path) -> Result<()> {
    let exe = std::env::current_exe().context("cannot locate current executable")?;
    let target = std::fs::canonicalize(&exe).unwrap_or(exe);
    let dir = target
        .parent()
        .ok_or_else(|| anyhow!("executable has no parent directory"))?;
    let dir = PathBuf::from(win_path(dir));
    let target = PathBuf::from(win_path(&target));
    let staged = dir.join("solarhub.exe.new");
    std::fs::copy(new_bin, &staged)
        .with_context(|| format!("cannot stage new binary at {}", staged.display()))?;
    let script = dir.join("apply-update.ps1");
    let content = r#"$ErrorActionPreference = 'SilentlyContinue'
$waitPid = [int]$args[0]
$newExe = $args[1]
$target = $args[2]
$dir = Split-Path -Parent $target
$log = Join-Path $dir 'update.log'
function Log($m) { try { Add-Content -Path $log -Value ("{0} {1}" -f (Get-Date -Format s), $m) } catch { } }
Log "helper started waitPid=$waitPid new=$newExe target=$target"
for ($i = 0; $i -lt 240; $i++) {
    if (-not (Get-Process -Id $waitPid -ErrorAction SilentlyContinue)) { break }
    Start-Sleep -Milliseconds 250
}
# A running program can be renamed, but not replaced. Renaming first also
# works when a service manager starts the hub again at once.
$old = "$target.old"
Remove-Item -Force -Path $old -ErrorAction SilentlyContinue
$moved = $false
try {
    Move-Item -Force -Path $target -Destination $old -ErrorAction Stop
    try {
        Move-Item -Force -Path $newExe -Destination $target -ErrorAction Stop
        $moved = $true
        Log "replaced binary"
    } catch {
        Log "move failed: $_"
        Move-Item -Force -Path $old -Destination $target
    }
} catch { Log "rename failed: $_" }
Log "stopping tray/hub"
$trayPidFile = Join-Path $dir 'tray.pid'
if (Test-Path $trayPidFile) {
    try {
        $tp = (Get-Content -Path $trayPidFile -Raw).Trim()
        if ($tp) { Stop-Process -Id ([int]$tp) -Force -ErrorAction SilentlyContinue }
    } catch { }
}
try {
    Get-CimInstance Win32_Process -Filter "Name='powershell.exe'" -ErrorAction SilentlyContinue |
        Where-Object { $_.CommandLine -and $_.CommandLine -like '*solarhub-tray.ps1*' } |
        ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
} catch { }
Get-Process -Name 'solarhub' -ErrorAction SilentlyContinue |
    ForEach-Object { Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue }
Start-Sleep -Milliseconds 900
Remove-Item -Force -Path $old -ErrorAction SilentlyContinue
if (-not $moved) {
    try {
        Copy-Item -Force -Path $newExe -Destination $target -ErrorAction Stop
        Remove-Item -Force -Path $newExe -ErrorAction SilentlyContinue
        $moved = $true
        Log "copied binary"
    } catch { Log "copy failed: $_" }
}
if ($moved) { Log ("installed size=" + (Get-Item -Path $target).Length) }
$startVbs = Join-Path $dir 'solarhub-start.vbs'
if (Test-Path $startVbs) {
    try {
        Start-Process -FilePath 'wscript.exe' -ArgumentList @("`"$startVbs`"") -WindowStyle Hidden -ErrorAction Stop
        Log "started tray via $startVbs"
    } catch { Log "start failed: $_" }
} else { Log "start script missing: $startVbs" }
Log "helper done"
Remove-Item -Force $PSCommandPath -ErrorAction SilentlyContinue
"#;
    std::fs::write(&script, content)
        .with_context(|| format!("cannot write update helper {}", script.display()))?;
    let script_s = win_path(&script);
    let staged_s = win_path(&staged);
    let target_s = win_path(&target);
    Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-File",
            &script_s,
            &std::process::id().to_string(),
            &staged_s,
            &target_s,
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .context("cannot launch Windows update helper")?;
    println!(
        "Update staged. The background helper will replace {} and restart the tray/hub after this process exits.",
        target.display()
    );
    Ok(())
}

/// A downloaded, checked and unpacked release.
struct Download {
    folder: PathBuf,
    binary: PathBuf,
}

/// The temp folder goes away when the download is dropped, also on error.
impl Drop for Download {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// The new program has to start here before it replaces the old one.
fn check_runs(binary: &Path, version: &str) -> Result<()> {
    let output = Command::new(binary)
        .arg("--version")
        .output()
        .context("the new version cannot run on this computer")?;
    let text = String::from_utf8_lossy(&output.stdout);
    if !output.status.success() || text.split_whitespace().last() != Some(version) {
        bail!(
            "the new version cannot run on this computer: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(())
}

async fn download_release(release: &ReleaseInfo) -> Result<Download> {
    let asset = platform_asset_name()
        .ok_or_else(|| anyhow!("automatic update is not supported for this OS/architecture"))?;
    let asset_url = release
        .assets
        .get(&asset)
        .ok_or_else(|| anyhow!("release {} has no {asset}", release.tag))?;
    let client = github_client()?;
    let bytes = download_bytes(&client, asset_url).await?;
    let checksum_name = format!("{asset}.sha256");
    let checksum_url = release.assets.get(&checksum_name).ok_or_else(|| {
        anyhow::anyhow!("release has no {checksum_name}; refusing to install an unverified update")
    })?;
    let checksum_bytes = download_bytes(&client, checksum_url).await?;
    let checksum_text = String::from_utf8_lossy(&checksum_bytes);
    verify_checksum(&bytes, &checksum_text)?;
    let mut download = Download {
        folder: private_temp_dir("solarhub-update")?,
        binary: PathBuf::new(),
    };
    let archive = download.folder.join(&asset);
    std::fs::write(&archive, &bytes)?;
    let extract_dir = download.folder.join("extracted");
    let exe_name = if cfg!(target_os = "windows") {
        "solarhub.exe"
    } else {
        "solarhub"
    };
    let new_bin = extract_archive(&archive, &extract_dir, exe_name)?;
    check_runs(&new_bin, &release.version)?;
    download.binary = new_bin;
    Ok(download)
}

pub async fn run(options: UpdateOptions) -> Result<()> {
    let current = current_version();
    println!("Current Solar Hub version: {current}");
    if options.check {
        println!("Checking GitHub releases...");
    }
    let release = check_latest(options.repo.as_deref(), options.tag.as_deref()).await?;
    let newer = is_newer(&release.version, current);
    println!("Latest release: {} ({})", release.tag, release.html_url);
    if !release.notes.trim().is_empty() {
        let notes: String = release.notes.chars().take(1200).collect();
        println!("Release notes:\n{}", notes.trim());
    }
    if !newer && !options.force {
        println!("Already up to date ({current}).");
        return Ok(());
    }
    let asset = platform_asset_name()
        .ok_or_else(|| anyhow!("automatic update is not supported for this OS/architecture"))?;
    if !release.assets.contains_key(&asset) {
        let mut names: Vec<&String> = release.assets.keys().collect();
        names.sort();
        bail!(
            "release {} has no asset '{asset}' for this platform. Available assets: {}",
            release.tag,
            if names.is_empty() {
                "(none)".to_string()
            } else {
                names
                    .iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        );
    }
    if options.check {
        if newer {
            println!(
                "Update available: {current} -> {} ({asset})",
                release.version
            );
            println!("Run `solarhub update` to install it.");
        } else {
            println!(
                "Already up to date ({current}); newest release is {}.",
                release.version
            );
        }
        return Ok(());
    }
    if newer {
        println!(
            "Update available: {current} -> {} ({asset})",
            release.version
        );
    } else {
        println!(
            "Reinstalling latest version {} ({asset})...",
            release.version
        );
    }
    if !options.yes {
        if !std::io::stdin().is_terminal() {
            bail!("update needs confirmation; rerun with `solarhub update --yes`");
        }
        print!("Install this update now? [y/N] ");
        let _ = std::io::stdout().flush();
        let mut answer = String::new();
        std::io::stdin().read_line(&mut answer)?;
        if !matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
            println!("Update cancelled.");
            return Ok(());
        }
    }
    println!("Downloading {asset}...");
    let download = download_release(&release).await?;
    let new_bin = download.binary.clone();
    println!("Checksum verified (SHA-256).");
    #[cfg(target_os = "windows")]
    {
        install_windows(&new_bin)?;
        drop(download);
        println!("Update to {} staged; restarting shortly.", release.version);
    }
    #[cfg(unix)]
    {
        let installed = install_unix(&new_bin)?;
        println!("Updated binary: {}", installed.display());
        drop(download);
        restart_unix()?;
        println!("Update to {} complete.", release.version);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_release_versions() {
        assert!(is_newer("0.2.0", "0.1.0"));
        assert!(is_newer("solarhub-v1.3.0", "1.2.9"));
        assert!(!is_newer("0.2.0", "0.2.0"));
        assert!(!is_newer("0.1.9", "0.2.0"));
    }

    #[test]
    fn rejects_archive_path_traversal() {
        assert!(is_safe_archive_entry("solarhub"));
        assert!(is_safe_archive_entry("bin/solarhub"));
        assert!(is_safe_archive_entry("install.sh"));
        assert!(!is_safe_archive_entry("../evil"));
        assert!(!is_safe_archive_entry("a/../../evil"));
        assert!(!is_safe_archive_entry("/etc/passwd"));
        assert!(!is_safe_archive_entry("C:\\Windows\\evil"));
        assert!(!is_safe_archive_entry("a\\..\\evil"));
    }

    #[cfg(unix)]
    #[test]
    fn takes_only_the_program_from_an_archive() {
        let dir = private_temp_dir("solarhub-test").unwrap();
        let input = dir.join("in");
        std::fs::create_dir_all(input.join("deploy/systemd")).unwrap();
        std::fs::write(input.join("solarhub"), b"program").unwrap();
        std::fs::write(input.join("deploy/systemd/solarhub.service"), b"unit").unwrap();
        let archive = dir.join("a.tar.gz");
        let packed = Command::new("tar")
            .arg("-czf")
            .arg(&archive)
            .arg("-C")
            .arg(&input)
            .args(["solarhub", "deploy"])
            .status()
            .unwrap();
        assert!(packed.success());
        let out = dir.join("out");
        let program = extract_archive(&archive, &out, "solarhub").unwrap();
        assert_eq!(std::fs::read(&program).unwrap(), b"program");
        assert_eq!(std::fs::read_dir(&out).unwrap().count(), 1);
        assert!(extract_archive(&archive, &out, "missing").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn refuses_plain_http_downloads() {
        let client = github_client().unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let error = runtime
            .block_on(download_bytes(&client, "http://127.0.0.1:9/asset.zip"))
            .unwrap_err();
        assert!(error.to_string().contains("not HTTPS"));
    }

    #[test]
    fn checksum_verification_accepts_matching_and_rejects_mismatch() {
        let bytes = b"release archive bytes";
        let digest = {
            let mut hasher = Sha256::new();
            hasher.update(bytes);
            hex::encode(hasher.finalize())
        };
        assert!(verify_checksum(bytes, &format!("{digest} *solarhub.tar.gz")).is_ok());
        assert!(verify_checksum(bytes, &format!("{digest} solarhub.tar.gz")).is_ok());
        let wrong = "0".repeat(64);
        assert!(verify_checksum(bytes, &format!("{wrong} *solarhub.tar.gz")).is_err());
        assert!(verify_checksum(bytes, "not-a-checksum").is_err());
    }

    #[test]
    fn platform_asset_has_expected_shape() {
        let asset = platform_asset_name().expect("supported test platform");
        assert!(asset.starts_with("solarhub-"));
        assert!(asset.ends_with(".zip") || asset.ends_with(".tar.gz"));
    }
}
