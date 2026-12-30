//! Updates started in the web page on Linux with systemd.
//!
//! The hub runs as an ordinary user that must not replace its own program, so
//! it only writes a request file. A root service watches it and installs the
//! newest official release.
//!
//! Security: the request carries no data. The helper reads only its time stamp
//! and never follows a link there. Repository and version are fixed: always the
//! newest release of [`super::DEFAULT_REPO`], never an older one, and only with
//! a matching SHA-256. The checksum is published next to the file, so it does
//! not protect against a stolen GitHub account. Whoever may use the web page
//! can start the update; set `api_token` when others share the network.

use super::*;
use std::os::unix::fs::MetadataExt;

const UNITS: &str = "/etc/systemd/system";
const PATH_UNIT: &str = "solarhub-update.path";
const REQUEST_DIR: &str = "/run/solarhub";
const REQUEST: &str = "/run/solarhub/update-request";
const HANDLED: &str = "/run/solarhub-update/handled";
pub const STATUS: &str = "/run/solarhub-update/status.json";
/// How long the new version must run without a restart to count as working.
const STEADY_SECONDS: u32 = 10;

fn systemctl(args: &[&str]) -> bool {
    Command::new("systemctl")
        .args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// The web page can install updates through the root service.
pub fn ready() -> bool {
    Path::new(UNITS).join(PATH_UNIT).is_file()
        && Path::new(REQUEST_DIR).is_dir()
        && systemctl(&["is-active", "--quiet", PATH_UNIT])
}

/// This hub runs under systemd, so the helper can be turned on.
pub fn possible() -> bool {
    Path::new(UNITS).join("solarhub.service").is_file()
}

pub fn request() -> Result<()> {
    std::fs::write(REQUEST, format!("{}\n", now()))
        .context("cannot ask the update service to start")
}

/// Time stamp of the request; `None` when there is none or it is not a file.
fn request_stamp(path: &Path) -> Option<String> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    meta.is_file()
        .then(|| format!("{}.{}", meta.mtime(), meta.mtime_nsec()))
}

/// Only root may be able to change what the root service runs.
fn check_owner(exe: &Path) -> Result<()> {
    for path in exe.ancestors() {
        let meta = std::fs::metadata(path)?;
        let group = if path == exe { 0o020 } else { 0 };
        if meta.uid() != 0 || meta.mode() & (0o002 | group) != 0 {
            bail!(
                "{} can be changed by other users than root; install the hub with install.sh first",
                path.display()
            );
        }
    }
    Ok(())
}

/// `sudo solarhub update --enable-ui`: install and start the helper.
pub fn enable() -> Result<()> {
    if std::fs::metadata("/proc/self")?.uid() != 0 {
        bail!("run it once with sudo: {}", super::ENABLE_COMMAND);
    }
    if !possible() {
        bail!("the systemd service 'solarhub' is not installed; run install.sh first");
    }
    let exe = std::fs::canonicalize(std::env::current_exe()?)?;
    let text = exe.to_string_lossy().to_string();
    if !text
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "/._-".contains(c))
    {
        bail!("{text} has characters that systemd would misread");
    }
    check_owner(&exe)?;
    let dir = exe.parent().context("the program has no folder")?;
    let units = Path::new(UNITS);
    let service = include_str!("../../../deploy/systemd/solarhub-update.service")
        .replace("@EXE@", &text)
        .replace("@DIR@", &dir.to_string_lossy());
    std::fs::write(units.join("solarhub-update.service"), service)?;
    std::fs::write(
        units.join(PATH_UNIT),
        include_str!("../../../deploy/systemd/solarhub-update.path"),
    )?;
    let drop_in = units.join("solarhub.service.d");
    std::fs::create_dir_all(&drop_in)?;
    std::fs::write(
        drop_in.join("solarhub-update.conf"),
        include_str!("../../../deploy/systemd/solarhub-update.conf"),
    )?;
    for args in [
        &["daemon-reload"][..],
        &["restart", "solarhub"],
        &["enable", PATH_UNIT],
        &["restart", PATH_UNIT],
    ] {
        if !systemctl(args) {
            bail!("systemctl {} failed", args.join(" "));
        }
    }
    println!("Done. From now on the web page installs updates: Settings > Software update.");
    Ok(())
}

/// Body of the root service.
pub async fn run() -> Result<()> {
    let Some(stamp) = request_stamp(Path::new(REQUEST)) else {
        return Ok(());
    };
    // systemd also wakes us when the file appears or disappears.
    if std::fs::read_to_string(HANDLED).is_ok_and(|old| old == stamp) {
        return Ok(());
    }
    std::fs::write(HANDLED, &stamp)?;
    let status = Path::new(STATUS);
    write_status(status, "running", "");
    let result = install_latest().await;
    match &result {
        Ok(version) => write_status(status, "done", version),
        Err(error) => write_status(status, "failed", &format!("{error:#}")),
    }
    result.map(|_| ())
}

async fn install_latest() -> Result<String> {
    let release = check_latest(None, None).await?;
    if !is_newer(&release.version, current_version()) {
        return Ok(current_version().to_string());
    }
    let download = download_release(&release).await?;
    let exe = std::fs::canonicalize(std::env::current_exe()?)?;
    let previous = exe.with_extension("previous");
    std::fs::copy(&exe, &previous).context("cannot keep the current version")?;
    install_unix(&download.binary)?;
    let _ = std::fs::remove_dir_all(&download.folder);
    if systemctl(&["restart", "solarhub"]) && stays_up() {
        let _ = std::fs::remove_file(&previous);
        return Ok(release.version);
    }
    std::fs::rename(&previous, &exe)
        .context("the new version does not start and the old one could not be put back")?;
    systemctl(&["reset-failed", "solarhub"]);
    if !systemctl(&["restart", "solarhub"]) {
        bail!(
            "version {} does not start; the previous one is back, but the service did not restart",
            release.version
        );
    }
    bail!(
        "version {} does not start on this computer; the previous version is back",
        release.version
    )
}

/// The same process has to run for a while; a crash loop changes its number.
fn stays_up() -> bool {
    let mut last = String::new();
    let mut steady = 0;
    for _ in 0..60 {
        std::thread::sleep(Duration::from_secs(1));
        let state = Command::new("systemctl")
            .args(["show", "solarhub", "-p", "ActiveState", "-p", "MainPID"])
            .output()
            .map(|out| String::from_utf8_lossy(&out.stdout).to_string())
            .unwrap_or_default();
        let running = state.lines().any(|line| line == "ActiveState=active");
        steady = if running && state == last {
            steady + 1
        } else {
            0
        };
        last = state;
        if steady >= STEADY_SECONDS {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_is_not_a_request() {
        let dir = private_temp_dir("solarhub-request").unwrap();
        let file = dir.join("file");
        std::fs::write(&file, "x").unwrap();
        assert!(request_stamp(&file).is_some());
        let link = dir.join("link");
        std::os::unix::fs::symlink(&file, &link).unwrap();
        assert_eq!(request_stamp(&link), None);
        assert_eq!(request_stamp(&dir.join("missing")), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_program_of_another_user_is_refused() {
        let dir = private_temp_dir("solarhub-owner").unwrap();
        let file = dir.join("solarhub");
        std::fs::write(&file, "x").unwrap();
        let mut mode = std::fs::metadata(&file).unwrap().permissions();
        use std::os::unix::fs::PermissionsExt;
        mode.set_mode(0o777);
        std::fs::set_permissions(&file, mode).unwrap();
        assert!(check_owner(&file).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
