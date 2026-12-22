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
    use std::path::PathBuf;
    use std::process::Command;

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

    fn startup_cmd() -> Option<PathBuf> {
        std::env::var_os("APPDATA").map(|dir| {
            PathBuf::from(dir)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
                .join("Startup")
                .join("SolarHub.vbs")
        })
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
        startup_cmd().map(|p| p.exists()).unwrap_or(false)
    }

    fn write_startup() -> anyhow::Result<()> {
        let path = startup_cmd().ok_or_else(|| anyhow::anyhow!("APPDATA is not set"))?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let target = start_vbs();
        if !target.exists() {
            anyhow::bail!(
                "start script not found: {} (install Solar Hub first)",
                target.display()
            );
        }
        let content = format!(
            "Set sh = CreateObject(\"WScript.Shell\")\r\nsh.Run \"wscript.exe \"\"{}\"\"\", 0, False\r\n",
            target.display()
        );
        std::fs::write(&path, content)?;
        if let Some(legacy) = legacy_startup_cmd()
            && legacy.exists()
        {
            let _ = std::fs::remove_file(legacy);
        }
        Ok(())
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
        let target = start_vbs();
        if !target.exists() {
            anyhow::bail!(
                "start script not found: {} (run install.ps1 first)",
                target.display()
            );
        }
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
        let auto = if autostart_enabled() { "enabled" } else { "disabled" };
        let running = if is_running() { "running" } else { "stopped" };
        let tray = if is_tray_running() { "running" } else { "stopped" };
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
                println!("Auto-start enabled (Windows Startup folder).");
            }
            ServiceAction::Disable => {
                if let Some(path) = startup_cmd()
                    && path.exists()
                {
                    std::fs::remove_file(&path)?;
                }
                if let Some(legacy) = legacy_startup_cmd()
                    && legacy.exists()
                {
                    let _ = std::fs::remove_file(legacy);
                }
                stop_hub();
                println!("Auto-start disabled and Solar Hub stopped.");
            }
            ServiceAction::Toggle => {
                if autostart_enabled() {
                    if let Some(path) = startup_cmd() {
                        let _ = std::fs::remove_file(path);
                    }
                    if let Some(legacy) = legacy_startup_cmd() {
                        let _ = std::fs::remove_file(legacy);
                    }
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
            .args(["bootstrap", &format!("gui/{}", uid()), &plist.to_string_lossy()])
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
                    .args(["bootstrap", &format!("gui/{}", uid()), &plist.to_string_lossy()])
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
                    .args(["bootstrap", &format!("gui/{}", uid()), &plist.to_string_lossy()])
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
