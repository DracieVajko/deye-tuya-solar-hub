//! Cross-platform service/autostart management for the `solarhub service`
//! CLI command (Windows Startup folder, Linux systemd, macOS launchd).

use clap::ValueEnum;

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum ServiceAction {
    /// Show autostart and running state.
    Status,
    /// Start the hub now.
    Start,
    /// Stop the running hub.
    Stop,
    /// Restart the running hub.
    Restart,
    /// Enable auto-start and start the hub.
    Enable,
    /// Disable auto-start and stop the hub.
    Disable,
    /// Flip auto-start: enable+start if off, disable+stop if on.
    Toggle,
}

pub fn run(action: ServiceAction) -> anyhow::Result<()> {
    #[cfg(target_os = "windows")]
    {
        windows::run(action)
    }
    #[cfg(target_os = "linux")]
    {
        linux::run(action)
    }
    #[cfg(target_os = "macos")]
    {
        macos::run(action)
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        let _ = action;
        anyhow::bail!("`solarhub service` is not supported on this operating system")
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use super::ServiceAction;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};

    const STARTUP_APPROVED_KEY: &str =
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder";
    const STARTUP_ENTRY_NAME: &str = "SolarHub.vbs";

    fn install_dir() -> PathBuf {
        match std::env::var_os("LOCALAPPDATA") {
            Some(dir) => PathBuf::from(dir).join("solarhub"),
            None => PathBuf::from("solarhub"),
        }
    }

    fn start_vbs() -> PathBuf {
        install_dir().join("solarhub-start.vbs")
    }

    fn tray_pid_file() -> PathBuf {
        install_dir().join("tray.pid")
    }

    fn tray_script() -> PathBuf {
        install_dir().join("solarhub-tray.ps1")
    }

    fn startup_cmd() -> Option<PathBuf> {
        std::env::var_os("APPDATA").map(|dir| {
            PathBuf::from(dir)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
                .join("Startup")
                .join(STARTUP_ENTRY_NAME)
        })
    }

    /// VBScript body of the Startup-folder entry: launches the hidden launcher
    /// script. Quotes are doubled for VBScript string literals, so paths with
    /// spaces (or quotes) are safe.
    fn startup_vbs_content(start_vbs: &Path) -> String {
        let target = start_vbs.display().to_string().replace('"', "\"\"");
        format!(
            "Set sh = CreateObject(\"WScript.Shell\")\r\nsh.Run \"wscript.exe \"\"{target}\"\"\", 0, False\r\n"
        )
    }

    /// VBScript body of the hidden launcher: runs the tray supervisor with
    /// PowerShell hidden so no console window flashes at logon.
    fn start_vbs_content(tray_ps1: &Path) -> String {
        let target = tray_ps1.display().to_string().replace('"', "\"\"");
        format!(
            "Set sh = CreateObject(\"WScript.Shell\")\r\nsh.Run \"powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File \"\"{target}\"\"\", 0, False\r\n"
        )
    }

    /// Parse `reg query ... REG_BINARY` output into raw bytes.
    fn parse_reg_binary(output: &str, value_name: &str) -> Option<Vec<u8>> {
        for line in output.lines() {
            let trimmed = line.trim();
            if !trimmed.starts_with(value_name) {
                continue;
            }
            let rest = trimmed[value_name.len()..].trim_start();
            let Some(hex) = rest.strip_prefix("REG_BINARY") else {
                continue;
            };
            let mut bytes = Vec::new();
            for token in hex.split_whitespace() {
                // `reg query` prints the value as contiguous hex (e.g. 03000000...);
                // accept space-separated byte pairs too.
                if token.len() % 2 != 0 || !token.chars().all(|c| c.is_ascii_hexdigit()) {
                    continue;
                }
                for pair in token.as_bytes().chunks(2) {
                    let pair = std::str::from_utf8(pair).ok()?;
                    bytes.push(u8::from_str_radix(pair, 16).ok()?);
                }
            }
            if !bytes.is_empty() {
                return Some(bytes);
            }
        }
        None
    }

    /// Windows keeps the Task Manager "Startup apps" on/off switch in
    /// StartupApproved\StartupFolder. The low bit of the first byte is 1 when
    /// the entry is disabled there (e.g. 03 00 ...), 0 when enabled (02 00 ...).
    fn startup_approved_disabled(bytes: &[u8]) -> bool {
        bytes.first().map(|b| b & 1 == 1).unwrap_or(false)
    }

    fn startup_disabled_in_windows() -> bool {
        let output = match Command::new("reg")
            .args(["query", STARTUP_APPROVED_KEY, "/v", STARTUP_ENTRY_NAME])
            .output()
        {
            Ok(output) if output.status.success() => output,
            _ => return false,
        };
        let text = String::from_utf8_lossy(&output.stdout);
        parse_reg_binary(&text, STARTUP_ENTRY_NAME)
            .map(|bytes| startup_approved_disabled(&bytes))
            .unwrap_or(false)
    }

    /// Clear the Task Manager "disabled" flag so the entry actually runs at
    /// the next logon. Deleting the value restores the enabled default.
    fn clear_startup_disabled() {
        let _ = Command::new("reg")
            .args([
                "delete",
                STARTUP_APPROVED_KEY,
                "/v",
                STARTUP_ENTRY_NAME,
                "/f",
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }

    fn scheduled_task_present() -> bool {
        Command::new("schtasks")
            .args(["/Query", "/TN", "SolarHub"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum StartupState {
        /// No Startup-folder entry.
        Missing,
        /// Entry exists, its launcher files exist and Windows has it enabled.
        Active,
        /// Entry exists but was turned off in Task Manager > Startup apps.
        DisabledInWindows,
        /// Entry exists but the launcher/tray script it points to is missing.
        Broken,
    }

    fn startup_state() -> StartupState {
        let Some(path) = startup_cmd() else {
            return StartupState::Missing;
        };
        if !path.exists() {
            return StartupState::Missing;
        }
        if startup_disabled_in_windows() {
            return StartupState::DisabledInWindows;
        }
        if !start_vbs().exists() || !tray_script().exists() {
            return StartupState::Broken;
        }
        StartupState::Active
    }

    fn legacy_startup_cmd() -> Option<PathBuf> {
        std::env::var_os("APPDATA").map(|dir| {
            PathBuf::from(dir)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
                .join("Startup")
                .join("SolarHub.cmd")
        })
    }

    fn tray_pid() -> Option<u32> {
        std::fs::read_to_string(tray_pid_file())
            .ok()
            .and_then(|text| text.trim().parse::<u32>().ok())
    }

    fn pid_alive(pid: u32) -> bool {
        Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
            .output()
            .map(|out| String::from_utf8_lossy(&out.stdout).contains(&format!("\"{pid}\"")))
            .unwrap_or(false)
    }

    fn is_tray_running() -> bool {
        tray_pid().map(pid_alive).unwrap_or(false)
    }

    fn stop_tray() {
        if let Some(pid) = tray_pid()
            && pid_alive(pid)
        {
            let _ = Command::new("taskkill")
                .args(["/F", "/PID", &pid.to_string()])
                .status();
        }
        let _ = std::fs::remove_file(tray_pid_file());
        for _ in 0..20 {
            if !is_tray_running() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }

    /// PIDs of running hub processes, excluding this CLI process itself (the
    /// CLI binary is also named `solarhub.exe`).
    fn hub_pids() -> Vec<u32> {
        let own_pid = std::process::id();
        // Only `solarhub ... serve` is a hub; `solarhub mcp` stdio children
        // spawned by AI clients share the executable name.
        let output = match Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                "Get-CimInstance Win32_Process -Filter \"Name='solarhub.exe'\" | Where-Object { $_.CommandLine -match '(^|\\s)serve(\\s|$)' } | ForEach-Object { $_.ProcessId }",
            ])
            .output()
        {
            Ok(output) => output,
            Err(_) => return Vec::new(),
        };
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter_map(|line| line.trim().parse::<u32>().ok())
            .filter(|pid| *pid != own_pid)
            .collect()
    }

    fn is_running() -> bool {
        !hub_pids().is_empty()
    }

    fn autostart_enabled() -> bool {
        startup_state() == StartupState::Active
    }

    /// Regenerate the hidden launcher so it always points at the installed
    /// tray script (self-heals older/stale installs and missing files).
    fn write_start_vbs() -> anyhow::Result<()> {
        let tray = tray_script();
        if !tray.exists() {
            anyhow::bail!(
                "tray helper not found: {} (reinstall with install.ps1 to restore the background launcher)",
                tray.display()
            );
        }
        let target = start_vbs();
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&target, start_vbs_content(&tray))?;
        Ok(())
    }

    fn write_startup() -> anyhow::Result<()> {
        let path = startup_cmd().ok_or_else(|| anyhow::anyhow!("APPDATA is not set"))?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        write_start_vbs()?;
        std::fs::write(&path, startup_vbs_content(&start_vbs()))?;
        // If the user switched the entry off in Task Manager > Startup apps,
        // the Startup-folder file alone does not run. Clear that flag.
        clear_startup_disabled();
        if let Some(legacy) = legacy_startup_cmd()
            && legacy.exists()
        {
            let _ = std::fs::remove_file(legacy);
        }
        Ok(())
    }

    fn remove_startup_entries() {
        if let Some(path) = startup_cmd()
            && path.exists()
        {
            let _ = std::fs::remove_file(&path);
        }
        if let Some(legacy) = legacy_startup_cmd()
            && legacy.exists()
        {
            let _ = std::fs::remove_file(&legacy);
        }
        clear_startup_disabled();
    }

    fn start_hub() -> anyhow::Result<()> {
        let hub_up = is_running();
        let tray_up = is_tray_running();
        if hub_up && tray_up {
            println!("Solar Hub is already running (tray/background).");
            return Ok(());
        }
        if tray_up && !hub_up {
            stop_tray();
        }
        write_start_vbs()?;
        let target = start_vbs();
        // wscript + hidden PowerShell launch the hub without any console window
        // and put the tray icon in the notification area.
        Command::new("wscript.exe")
            .arg(&target)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()?;
        for _ in 0..50 {
            if is_running() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        if is_running() {
            println!("Starting Solar Hub in the background (tray icon)...");
        } else {
            println!("Started the background launcher; hub is still doing its first poll.");
        }
        Ok(())
    }

    fn stop_hub() {
        // Stop the tray supervisor first so it does not restart the hub.
        stop_tray();
        for pid in hub_pids() {
            let _ = Command::new("taskkill")
                .args(["/F", "/PID", &pid.to_string()])
                .status();
        }
        // taskkill can return before Windows finishes tearing the process down.
        for _ in 0..30 {
            if !is_running() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(150));
        }
    }

    fn print_status() {
        let state = startup_state();
        let auto = match state {
            StartupState::Active => "enabled",
            StartupState::Missing => "disabled",
            StartupState::DisabledInWindows => {
                "disabled in Windows (Task Manager > Startup apps has it switched off; run `solarhub service enable`)"
            }
            StartupState::Broken => {
                "broken (launcher files missing; run `solarhub service enable` to repair)"
            }
        };
        let running = if is_running() { "running" } else { "stopped" };
        let tray = if is_tray_running() {
            "running"
        } else {
            "stopped"
        };
        println!("Solar Hub service (Windows tray / hidden background)");
        println!("  auto-start at logon: {auto}");
        println!("  hub process: {running}");
        println!("  tray supervisor: {tray}");
        if let Some(path) = startup_cmd() {
            if path.exists() {
                println!("  startup entry: {}", path.display());
            } else {
                println!("  startup entry: (not set)");
            }
        }
        let launcher = start_vbs();
        let tray_path = tray_script();
        println!(
            "  startup launcher: {} ({})",
            launcher.display(),
            if launcher.exists() { "ok" } else { "missing" }
        );
        println!(
            "  tray helper: {} ({})",
            tray_path.display(),
            if tray_path.exists() { "ok" } else { "missing" }
        );
        if let Some(legacy) = legacy_startup_cmd()
            && legacy.exists()
        {
            println!(
                "  legacy startup entry: {} (duplicate; removed by `solarhub service enable` or `disable`)",
                legacy.display()
            );
        }
        if scheduled_task_present() {
            println!(
                "  scheduled task: SolarHub (also starts the hub at boot; remove it with `schtasks /Delete /TN SolarHub /F` if you use this Startup entry)"
            );
        }
        println!("  hub URL: http://127.0.0.1:8787/");
        println!("  tray menu: Open dashboard, Start/Stop/Restart hub, Auto-start at login, Exit");
    }

    pub fn run(action: ServiceAction) -> anyhow::Result<()> {
        match action {
            ServiceAction::Status => print_status(),
            ServiceAction::Start => start_hub()?,
            ServiceAction::Stop => {
                stop_hub();
                println!("Solar Hub stopped.");
            }
            ServiceAction::Restart => {
                stop_hub();
                std::thread::sleep(std::time::Duration::from_millis(800));
                start_hub()?;
            }
            ServiceAction::Enable => {
                write_startup()?;
                start_hub()?;
                println!(
                    "Auto-start enabled (Windows Startup folder; Task Manager switch cleared)."
                );
            }
            ServiceAction::Disable => {
                remove_startup_entries();
                stop_hub();
                println!("Auto-start disabled and Solar Hub stopped.");
            }
            ServiceAction::Toggle => {
                if autostart_enabled() {
                    remove_startup_entries();
                    stop_hub();
                    println!("Auto-start disabled and Solar Hub stopped.");
                } else {
                    write_startup()?;
                    start_hub()?;
                    println!("Auto-start enabled and Solar Hub started.");
                }
            }
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn startup_vbs_quotes_paths_with_spaces() {
            let content = startup_vbs_content(Path::new(
                r"C:\Users\John Doe\AppData\Local\solarhub\solarhub-start.vbs",
            ));
            assert!(content.contains(r#"sh.Run "wscript.exe ""C:\Users\John Doe\AppData\Local\solarhub\solarhub-start.vbs""", 0, False"#));
        }

        #[test]
        fn start_vbs_runs_tray_hidden() {
            let content = start_vbs_content(Path::new(
                r"C:\Users\John Doe\AppData\Local\solarhub\solarhub-tray.ps1",
            ));
            assert!(content.contains("-WindowStyle Hidden -File"));
            assert!(content.contains(
                r#"-File ""C:\Users\John Doe\AppData\Local\solarhub\solarhub-tray.ps1""", 0"#
            ));
        }

        #[test]
        fn parse_reg_binary_reads_startup_approved_value() {
            let output = "HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\StartupFolder\r\n    SolarHub.vbs    REG_BINARY    03000000CAB59F9AF993DD01\r\n";
            let bytes = parse_reg_binary(output, "SolarHub.vbs").expect("bytes");
            assert_eq!(
                bytes,
                vec![3, 0, 0, 0, 0xCA, 0xB5, 0x9F, 0x9A, 0xF9, 0x93, 0xDD, 0x01]
            );
            assert!(startup_approved_disabled(&bytes));
        }

        #[test]
        fn enabled_startup_approved_is_not_disabled() {
            let output = "    SolarHub.vbs    REG_BINARY    0200000000000000\r\n";
            let bytes = parse_reg_binary(output, "SolarHub.vbs").expect("bytes");
            assert!(!startup_approved_disabled(&bytes));
        }

        #[test]
        fn parse_reg_binary_accepts_space_separated_bytes() {
            let output = "    SolarHub.vbs    REG_BINARY    03 00 00 00\r\n";
            let bytes = parse_reg_binary(output, "SolarHub.vbs").expect("bytes");
            assert_eq!(bytes, vec![3, 0, 0, 0]);
        }

        #[test]
        fn missing_reg_value_is_not_disabled() {
            assert!(
                parse_reg_binary(
                    "ERROR: The system was unable to find the specified registry key or value.",
                    "SolarHub.vbs"
                )
                .is_none()
            );
            assert!(!startup_approved_disabled(&[]));
        }
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::ServiceAction;
    use std::path::Path;
    use std::process::{Command, Stdio};

    fn is_root() -> bool {
        Command::new("id")
            .arg("-u")
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "0")
            .unwrap_or(false)
    }

    fn systemctl(args: &[&str]) -> bool {
        Command::new("systemctl")
            .args(args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    fn privileged(args: &[&str]) -> anyhow::Result<()> {
        let status = if is_root() {
            Command::new("systemctl").args(args).status()?
        } else {
            Command::new("sudo").arg("systemctl").args(args).status()?
        };
        if !status.success() {
            anyhow::bail!(
                "systemctl {} failed (exit {})",
                args.join(" "),
                status.code().unwrap_or(1)
            );
        }
        Ok(())
    }

    fn active() -> bool {
        systemctl(&["is-active", "--quiet", "solarhub"])
    }

    fn enabled() -> bool {
        systemctl(&["is-enabled", "--quiet", "solarhub"])
    }

    fn installed() -> bool {
        Path::new("/etc/systemd/system/solarhub.service").exists()
            || systemctl(&["cat", "solarhub"])
    }

    pub fn run(action: ServiceAction) -> anyhow::Result<()> {
        if !installed() {
            anyhow::bail!(
                "Solar Hub systemd service is not installed.\nInstall it first: sudo ./deploy/install.sh"
            );
        }
        match action {
            ServiceAction::Status => {
                let auto = if enabled() { "enabled" } else { "disabled" };
                let running = if active() { "running" } else { "stopped" };
                println!("Solar Hub service (systemd)");
                println!("  auto-start at boot: {auto}");
                println!("  service state: {running}");
                println!("  hub URL: http://127.0.0.1:8787/ (or the port in config.toml)");
                println!("  commands: solarhub service start|stop|restart|enable|disable|toggle");
            }
            ServiceAction::Start => {
                if active() {
                    println!("Solar Hub is already running.");
                } else {
                    privileged(&["start", "solarhub"])?;
                    println!("Solar Hub started.");
                }
            }
            ServiceAction::Stop => {
                privileged(&["stop", "solarhub"])?;
                println!("Solar Hub stopped.");
            }
            ServiceAction::Restart => {
                privileged(&["restart", "solarhub"])?;
                println!("Solar Hub restarted.");
            }
            ServiceAction::Enable => {
                privileged(&["enable", "--now", "solarhub"])?;
                println!("Auto-start enabled and Solar Hub started.");
            }
            ServiceAction::Disable => {
                privileged(&["disable", "--now", "solarhub"])?;
                println!("Auto-start disabled and Solar Hub stopped.");
            }
            ServiceAction::Toggle => {
                if enabled() || active() {
                    privileged(&["disable", "--now", "solarhub"])?;
                    println!("Auto-start disabled and Solar Hub stopped.");
                } else {
                    privileged(&["enable", "--now", "solarhub"])?;
                    println!("Auto-start enabled and Solar Hub started.");
                }
            }
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use super::ServiceAction;
    use std::path::PathBuf;
    use std::process::Command;

    const LABEL: &str = "com.solarhub";

    fn plist_path() -> Option<PathBuf> {
        std::env::var_os("HOME").map(|home| {
            PathBuf::from(home)
                .join("Library")
                .join("LaunchAgents")
                .join("com.solarhub.plist")
        })
    }

    fn uid() -> String {
        Command::new("id")
            .arg("-u")
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_else(|_| "501".into())
    }

    fn loaded() -> bool {
        Command::new("launchctl")
            .args(["print", &format!("gui/{}/{}", uid(), LABEL)])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    fn enabled() -> bool {
        plist_path().map(|p| p.exists()).unwrap_or(false)
    }

    fn disabled_path(plist: &PathBuf) -> PathBuf {
        PathBuf::from(format!("{}.disabled", plist.display()))
    }

    fn enable_with(plist: &PathBuf) -> anyhow::Result<()> {
        if !plist.exists() {
            let disabled = disabled_path(plist);
            if disabled.exists() {
                std::fs::rename(&disabled, plist)?;
            }
        }
        if !plist.exists() {
            anyhow::bail!(
                "launchd plist not found at {} (run ./install.sh first)",
                plist.display()
            );
        }
        let status = Command::new("launchctl")
            .args([
                "bootstrap",
                &format!("gui/{}", uid()),
                &plist.to_string_lossy(),
            ])
            .status()?;
        if !status.success() {
            anyhow::bail!("launchctl bootstrap failed");
        }
        Ok(())
    }

    fn disable_with(plist: &PathBuf) -> anyhow::Result<()> {
        let _ = Command::new("launchctl")
            .args(["bootout", &format!("gui/{}/{}", uid(), LABEL)])
            .status();
        if plist.exists() {
            std::fs::rename(plist, disabled_path(plist))?;
        }
        Ok(())
    }

    pub fn run(action: ServiceAction) -> anyhow::Result<()> {
        let plist = plist_path().ok_or_else(|| anyhow::anyhow!("HOME is not set"))?;
        match action {
            ServiceAction::Status => {
                println!("Solar Hub service (launchd)");
                println!(
                    "  auto-start: {}",
                    if enabled() { "enabled" } else { "disabled" }
                );
                println!(
                    "  process: {}",
                    if loaded() { "running" } else { "stopped" }
                );
            }
            ServiceAction::Start => {
                let status = Command::new("launchctl")
                    .args([
                        "bootstrap",
                        &format!("gui/{}", uid()),
                        &plist.to_string_lossy(),
                    ])
                    .status()?;
                if !status.success() {
                    anyhow::bail!("launchctl bootstrap failed");
                }
            }
            ServiceAction::Stop => {
                let status = Command::new("launchctl")
                    .args(["bootout", &format!("gui/{}/{}", uid(), LABEL)])
                    .status()?;
                if !status.success() {
                    anyhow::bail!("launchctl bootout failed");
                }
            }
            ServiceAction::Restart => {
                let _ = Command::new("launchctl")
                    .args(["bootout", &format!("gui/{}/{}", uid(), LABEL)])
                    .status();
                let status = Command::new("launchctl")
                    .args([
                        "bootstrap",
                        &format!("gui/{}", uid()),
                        &plist.to_string_lossy(),
                    ])
                    .status()?;
                if !status.success() {
                    anyhow::bail!("launchctl bootstrap failed");
                }
            }
            ServiceAction::Enable => {
                enable_with(&plist)?;
                println!("Auto-start enabled and Solar Hub started.");
            }
            ServiceAction::Disable => {
                disable_with(&plist)?;
                println!("Auto-start disabled and Solar Hub stopped.");
            }
            ServiceAction::Toggle => {
                if enabled() {
                    disable_with(&plist)?;
                    println!("Auto-start disabled and Solar Hub stopped.");
                } else {
                    enable_with(&plist)?;
                    println!("Auto-start enabled and Solar Hub started.");
                }
            }
        }
        Ok(())
    }
}
