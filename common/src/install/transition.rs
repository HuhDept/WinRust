//! Durable marker for an in-progress Developer -> Stable Stage 2 plugin refresh.
//! Written only after a verified Stable launcher is installed, and cleared only after
//! Stage 2 writes `plugins.txt` + `plugins-build.txt` (`stable:<ver>`) successfully.
use super::{installed_dev_build_in, parse_ver, plugin_build_marker};
use std::{fs, path::{Path, PathBuf}};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PendingStableKind {
    /// Automatic wait-for-next-Stable transition (channel is already Stable with a wait baseline).
    Wait,
    /// Explicitly requested "Install latest Stable release now" (must persist `UpdateChannel = Stable`).
    Restore,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingStable {
    pub version: String,
    pub kind: PendingStableKind,
}

impl PendingStable {
    pub fn wait(version: &str) -> Self {
        Self { version: version.trim().to_string(), kind: PendingStableKind::Wait }
    }

    pub fn restore(version: &str) -> Self {
        Self { version: version.trim().to_string(), kind: PendingStableKind::Restore }
    }

    pub fn encode(&self) -> String {
        match self.kind {
            PendingStableKind::Wait => self.version.trim().to_string(),
            PendingStableKind::Restore => format!("restore:{}", self.version.trim()),
        }
    }
}

pub fn parse_pending_stable(raw: &str) -> Option<PendingStable> {
    let s = raw.trim();
    let (kind, ver) = match s.strip_prefix("restore:") {
        Some(v) => (PendingStableKind::Restore, v.trim()),
        None => (PendingStableKind::Wait, s),
    };
    parse_ver(ver).map(|_| PendingStable { version: ver.to_string(), kind })
}

pub fn pending_stable_file_in(home_dir: &Path) -> PathBuf {
    home_dir.join("pending-stable.txt")
}

pub fn read_pending_stable_entry_in(home_dir: &Path) -> Option<PendingStable> {
    fs::read_to_string(pending_stable_file_in(home_dir))
        .ok()
        .and_then(|s| parse_pending_stable(&s))
}

pub fn read_pending_stable_in(home_dir: &Path) -> Option<String> {
    read_pending_stable_entry_in(home_dir).map(|p| p.version)
}

pub fn write_pending_stable_entry_in(home_dir: &Path, entry: &PendingStable) -> Result<(), String> {
    let v = entry.version.trim();
    if parse_ver(v).is_none() {
        return Err(format!("invalid pending stable version: {v}"));
    }
    fs::create_dir_all(home_dir).map_err(|e| format!("home: {e}"))?;
    let tmp = home_dir.join(format!(".pending-stable-{}.tmp", std::process::id()));
    fs::write(&tmp, entry.encode()).map_err(|e| format!("pending-stable.txt: {e}"))?;
    fs::rename(&tmp, pending_stable_file_in(home_dir)).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("pending-stable.txt: {e}")
    })
}

pub fn write_pending_stable_in(home_dir: &Path, stable_ver: &str) -> Result<(), String> {
    write_pending_stable_entry_in(home_dir, &PendingStable::wait(stable_ver))
}

pub fn clear_pending_stable_in(home_dir: &Path) -> Result<(), String> {
    match fs::remove_file(pending_stable_file_in(home_dir)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("pending-stable.txt: {e}")),
    }
}

/// Computes the target plugin marker, honoring any durable `pending-stable.txt` transition first.
pub fn expected_marker_for_home(home_dir: &Path, own_ver: &str) -> String {
    match read_pending_stable_in(home_dir) {
        Some(ver) => plugin_build_marker(None, &ver),
        None => plugin_build_marker(installed_dev_build_in(home_dir).as_ref(), own_ver),
    }
}
