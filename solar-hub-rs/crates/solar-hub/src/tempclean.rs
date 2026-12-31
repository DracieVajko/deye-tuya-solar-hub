//! Remove temporary files: the hub's own temp and update leftovers, nothing else.
//!
//! Only an explicit allowlist is touched:
//! - `<system temp>/solarhub-*` (update downloads and unpacked releases),
//! - next to the program: a staged `solarhub.exe.new`, a stale `solarhub.exe.old`,
//!   an unused `apply-update.ps1` and `.solarhub.update.<pid>` partial copies.
//!
//! Never the data folder (database, energy history, config, `.env`), never
//! `solarhub.previous` (the rollback copy) and never anything a link points to:
//! symlinks and junctions are skipped, not followed.

use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const TEMP_PREFIX: &str = "solarhub-";
const INSTALL_FILES: &[&str] = &["solarhub.exe.new", "solarhub.exe.old", "apply-update.ps1"];
const INSTALL_PREFIX: &str = ".solarhub.update.";

/// Leftovers younger than this are kept by the start-up sweep.
pub const STALE_AGE: Duration = Duration::from_secs(24 * 60 * 60);
/// A manual clean still keeps very fresh entries: a command-line update in
/// another process may be using them (downloads time out after 5 minutes).
pub const FRESH_AGE: Duration = Duration::from_secs(15 * 60);

/// Where the hub keeps its temporary files.
#[derive(Debug, Clone)]
pub struct Places {
    pub temp_root: PathBuf,
    pub install_dir: Option<PathBuf>,
}

impl Places {
    pub fn system() -> Self {
        let install_dir = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf));
        Self {
            temp_root: std::env::temp_dir(),
            install_dir,
        }
    }

    /// Entries on the allowlist that exist now (not followed if they are links).
    fn entries(&self) -> Vec<PathBuf> {
        let mut found = Vec::new();
        if let Ok(read) = fs::read_dir(&self.temp_root) {
            for entry in read.flatten() {
                if entry.file_name().to_string_lossy().starts_with(TEMP_PREFIX) {
                    found.push(entry.path());
                }
            }
        }
        if let Some(dir) = &self.install_dir
            && let Ok(read) = fs::read_dir(dir)
        {
            for entry in read.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if INSTALL_FILES.contains(&name.as_str()) || name.starts_with(INSTALL_PREFIX) {
                    found.push(entry.path());
                }
            }
        }
        found
    }
}

#[derive(Debug, Default, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct Report {
    /// Bytes found (measure) or freed (clean).
    pub bytes: u64,
    /// Files found (measure) or removed (clean).
    pub files: u64,
    /// Files that could not be removed (in use, no permission) or links skipped.
    pub skipped: u64,
}

fn is_link(meta: &fs::Metadata) -> bool {
    // On Windows a junction also reports as a symlink here.
    meta.file_type().is_symlink()
}

/// Our own entries carry the process id: `solarhub-<task>-<pid>-<token>`.
fn belongs_to_this_process(path: &Path) -> bool {
    let pid = std::process::id().to_string();
    path.file_name()
        .map(|n| n.to_string_lossy().split('-').any(|part| part == pid))
        .unwrap_or(false)
}

fn old_enough(meta: &fs::Metadata, min_age: Duration) -> bool {
    if min_age.is_zero() {
        return true;
    }
    let changed = meta.modified().unwrap_or(SystemTime::now());
    SystemTime::now()
        .duration_since(changed)
        .is_ok_and(|age| age >= min_age)
}

fn walk(path: &Path, delete: bool, report: &mut Report) {
    let Ok(meta) = fs::symlink_metadata(path) else {
        report.skipped += 1;
        return;
    };
    if is_link(&meta) {
        report.skipped += 1;
        return;
    }
    if meta.is_dir() {
        if let Ok(read) = fs::read_dir(path) {
            for entry in read.flatten() {
                walk(&entry.path(), delete, report);
            }
        }
        if delete {
            // Fails harmlessly while something inside was kept.
            let _ = fs::remove_dir(path);
        }
        return;
    }
    if !delete {
        report.files += 1;
        report.bytes += meta.len();
        return;
    }
    match fs::remove_file(path) {
        Ok(()) => {
            report.files += 1;
            report.bytes += meta.len();
        }
        Err(_) => report.skipped += 1,
    }
}

fn run(places: &Places, delete: bool, min_age: Duration) -> Report {
    let mut report = Report::default();
    for path in places.entries() {
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if is_link(&meta) {
            report.skipped += 1;
            continue;
        }
        if belongs_to_this_process(&path) || !old_enough(&meta, min_age) {
            continue;
        }
        walk(&path, delete, &mut report);
    }
    report
}

/// How much a clean with this minimum age would free.
pub fn measure(places: &Places, min_age: Duration) -> Report {
    run(places, false, min_age)
}

/// Delete the hub's own temporary files older than `min_age`.
pub fn clean(places: &Places, min_age: Duration) -> Report {
    run(places, true, min_age)
}

/// Start-up sweep: leftovers older than 24 hours.
pub fn sweep_stale() {
    let report = clean(&Places::system(), STALE_AGE);
    if report.files > 0 {
        tracing::info!(
            files = report.files,
            bytes = report.bytes,
            "removed old temporary files"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Root(PathBuf);
    impl Drop for Root {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn root(name: &str) -> Root {
        use rand::RngCore;
        let dir = std::env::temp_dir().join(format!(
            "tempclean-test-{name}-{:016x}",
            rand::thread_rng().next_u64()
        ));
        fs::create_dir_all(dir.join("temp")).unwrap();
        fs::create_dir_all(dir.join("install")).unwrap();
        Root(dir)
    }
    fn places(r: &Root) -> Places {
        Places {
            temp_root: r.0.join("temp"),
            install_dir: Some(r.0.join("install")),
        }
    }

    #[test]
    fn removes_own_temp_and_keeps_everything_else() {
        let r = root("own");
        let t = r.0.join("temp");
        let i = r.0.join("install");
        fs::create_dir_all(t.join("solarhub-update-1-ab/extracted")).unwrap();
        fs::write(t.join("solarhub-update-1-ab/extracted/solarhub"), b"12345").unwrap();
        fs::write(t.join("solarhub-download-1-cd"), b"123").unwrap();
        fs::write(t.join("other-app.tmp"), b"keep").unwrap();
        fs::write(i.join("solarhub.exe.new"), b"12").unwrap();
        fs::write(i.join(".solarhub.update.77"), b"1").unwrap();
        for keep in [
            "solarhub.exe",
            "solarhub.previous",
            "solarhub.db",
            "config.toml",
            ".env",
        ] {
            fs::write(i.join(keep), b"user").unwrap();
        }
        let p = places(&r);
        let before = measure(&p, Duration::ZERO);
        assert_eq!(before.files, 4);
        assert_eq!(before.bytes, 11);
        let done = clean(&p, Duration::ZERO);
        assert_eq!(done, before);
        assert!(!t.join("solarhub-update-1-ab").exists());
        assert!(!t.join("solarhub-download-1-cd").exists());
        assert!(t.join("other-app.tmp").exists());
        for keep in [
            "solarhub.exe",
            "solarhub.previous",
            "solarhub.db",
            "config.toml",
            ".env",
        ] {
            assert!(i.join(keep).exists(), "{keep} was removed");
        }
        assert_eq!(measure(&p, Duration::ZERO).files, 0);
    }

    #[test]
    fn keeps_fresh_entries_and_this_process_entries() {
        let r = root("fresh");
        let t = r.0.join("temp");
        fs::write(t.join("solarhub-download-9-aa"), b"x").unwrap();
        fs::write(
            t.join(format!("solarhub-update-{}-bb", std::process::id())),
            b"x",
        )
        .unwrap();
        let p = places(&r);
        assert_eq!(clean(&p, STALE_AGE).files, 0);
        assert!(t.join("solarhub-download-9-aa").exists());
        assert_eq!(clean(&p, Duration::ZERO).files, 1);
        assert!(
            t.join(format!("solarhub-update-{}-bb", std::process::id()))
                .exists()
        );
    }

    #[test]
    fn a_file_in_use_does_not_stop_the_clean() {
        let r = root("busy");
        let t = r.0.join("temp");
        fs::create_dir_all(t.join("solarhub-update-1-x")).unwrap();
        let busy = t.join("solarhub-update-1-x/busy.bin");
        fs::write(&busy, b"busy").unwrap();
        fs::write(t.join("solarhub-update-1-x/free.bin"), b"free").unwrap();
        // Windows refuses to delete a file opened without FILE_SHARE_DELETE.
        #[cfg(windows)]
        let _lock = {
            use std::os::windows::fs::OpenOptionsExt;
            fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(&busy)
                .unwrap()
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(
                t.join("solarhub-update-1-x"),
                fs::Permissions::from_mode(0o500),
            )
            .unwrap();
        }
        let report = clean(&places(&r), Duration::ZERO);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(
                t.join("solarhub-update-1-x"),
                fs::Permissions::from_mode(0o700),
            )
            .unwrap();
        }
        assert!(report.skipped >= 1, "{report:?}");
        assert!(busy.exists());
    }

    #[test]
    fn links_are_skipped_not_followed() {
        let r = root("links");
        let t = r.0.join("temp");
        let outside = r.0.join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("precious.txt"), b"user data").unwrap();
        fs::create_dir_all(t.join("solarhub-update-1-y")).unwrap();
        let link_top = t.join("solarhub-link");
        let link_inner = t.join("solarhub-update-1-y").join("inner");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&outside, &link_top).unwrap();
            std::os::unix::fs::symlink(&outside, &link_inner).unwrap();
        }
        #[cfg(windows)]
        for link in [&link_top, &link_inner] {
            let out = std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(link)
                .arg(&outside)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "cannot create a junction: {} {}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
        }
        let report = clean(&places(&r), Duration::ZERO);
        assert!(report.skipped >= 2, "{report:?}");
        assert!(outside.join("precious.txt").exists());
        // Remove the links themselves before the root is cleaned up.
        #[cfg(windows)]
        for link in [&link_top, &link_inner] {
            let _ = fs::remove_dir(link);
        }
        #[cfg(unix)]
        for link in [&link_top, &link_inner] {
            let _ = fs::remove_file(link);
        }
        assert!(outside.join("precious.txt").exists());
    }
}
