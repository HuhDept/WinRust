//! Shared read/write helpers for previous-version rollback snapshots, blocked versions, and local verified revocations.
use super::{autoupdate_enabled, home, notify_only_enabled, parse_ver, transition::write_atomic};
use crate::tr;
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackupHealth {
    Pending,
    Verified,
}

impl BackupHealth {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Verified => "verified",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim() {
            "pending" => Some(Self::Pending),
            "verified" => Some(Self::Verified),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreviousBackupInfo {
    pub from_version: String,
    pub to_version: String,
    pub health: BackupHealth,
    pub file_count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockedVersion {
    pub version: String,
    pub reason: String,
}

pub fn previous_dir_in(home_dir: &Path) -> PathBuf {
    home_dir.join("previous")
}

pub fn previous_meta_file_in(home_dir: &Path) -> PathBuf {
    previous_dir_in(home_dir).join("meta.txt")
}

pub fn blocked_version_file_in(home_dir: &Path) -> PathBuf {
    home_dir.join("blocked-version.txt")
}

pub fn revoked_versions_file_in(home_dir: &Path) -> PathBuf {
    home_dir.join("revoked.txt")
}

fn norm_ver(s: &str) -> Option<String> {
    let t = s.trim();
    parse_ver(t)?;
    Some(match t.strip_prefix(['v', 'V']) {
        Some(rest) => format!("v{rest}"),
        None => format!("v{t}"),
    })
}

/// Parses `previous/meta.txt` into a lightweight UI/status summary. Requires `format=1`, valid versions,
/// valid health state, and at least one file entry.
pub fn parse_backup_info(text: &str) -> Option<PreviousBackupInfo> {
    let (mut format_ok, mut from_v, mut to_v, mut health, mut files) = (false, None, None, None, 0usize);
    for line in text.lines() {
        let l = line.trim();
        if l.is_empty() {
            continue;
        }
        if l == "format=1" {
            format_ok = true;
        } else if let Some(v) = l.strip_prefix("from_version=") {
            from_v = norm_ver(v);
        } else if let Some(v) = l.strip_prefix("to_version=") {
            to_v = norm_ver(v);
        } else if let Some(v) = l.strip_prefix("health=") {
            health = BackupHealth::parse(v);
        } else if l.starts_with("entry=") {
            files += 1;
        }
    }
    if !format_ok || files == 0 {
        return None;
    }
    Some(PreviousBackupInfo {
        from_version: from_v?,
        to_version: to_v?,
        health: health?,
        file_count: files,
    })
}

/// Reads the summary of the stored previous-version backup in `home_dir` (refusing symlinked folders).
pub fn previous_backup_info_in(home_dir: &Path) -> Option<PreviousBackupInfo> {
    let dir = previous_dir_in(home_dir);
    if super::owned::plain_dir(&dir) != Ok(true) {
        return None;
    }
    let meta = fs::read_to_string(previous_meta_file_in(home_dir)).ok()?;
    parse_backup_info(&meta)
}

/// Reads the summary of the stored previous-version backup under `%ProgramFiles%\WinRust\previous`.
pub fn previous_backup_info() -> Option<PreviousBackupInfo> {
    previous_backup_info_in(&home())
}

pub fn parse_blocked_version(text: &str) -> Option<BlockedVersion> {
    let (mut ver, mut reason) = (None, String::new());
    for line in text.lines() {
        let l = line.trim();
        if let Some(v) = l.strip_prefix("version=") {
            ver = norm_ver(v);
        } else if let Some(r) = l.strip_prefix("reason=") {
            reason = r.trim().to_string();
        }
    }
    Some(BlockedVersion { version: ver?, reason })
}

pub fn read_blocked_version_in(home_dir: &Path) -> Option<BlockedVersion> {
    fs::read_to_string(blocked_version_file_in(home_dir)).ok().and_then(|s| parse_blocked_version(&s))
}

pub fn read_blocked_version() -> Option<BlockedVersion> {
    read_blocked_version_in(&home())
}

pub fn write_blocked_version_in(home_dir: &Path, version: &str, reason: &str) -> std::io::Result<()> {
    let Some(ver) = norm_ver(version) else {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "invalid blocked version"));
    };
    let clean_reason = reason.replace(['\r', '\n'], " ");
    let body = format!("version={ver}\nreason={clean_reason}\n");
    write_atomic(&blocked_version_file_in(home_dir), &body)
}

pub fn clear_blocked_version_in(home_dir: &Path) -> std::io::Result<()> {
    match fs::remove_file(blocked_version_file_in(home_dir)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

pub fn parse_revoked_versions(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        if let Some(v) = norm_ver(line) && !out.contains(&v) {
            out.push(v);
        }
    }
    out
}

pub fn read_revoked_versions_in(home_dir: &Path) -> Vec<String> {
    fs::read_to_string(revoked_versions_file_in(home_dir))
        .map(|s| parse_revoked_versions(&s))
        .unwrap_or_default()
}

pub fn read_revoked_versions() -> Vec<String> {
    read_revoked_versions_in(&home())
}

/// Merges verified revoked versions into `%ProgramFiles%\WinRust\revoked.txt` atomically.
pub fn record_revoked_versions_in(home_dir: &Path, versions: &[String]) -> std::io::Result<Vec<String>> {
    let mut merged = read_revoked_versions_in(home_dir);
    let before = merged.len();
    for v in versions {
        if let Some(norm) = norm_ver(v) && !merged.contains(&norm) {
            merged.push(norm);
        }
    }
    if merged.len() != before {
        let mut body = merged.join("\n");
        body.push('\n');
        write_atomic(&revoked_versions_file_in(home_dir), &body)?;
    }
    Ok(merged)
}

/// Localized short summary of the current Stable update policy (for About pages).
pub fn update_mode_summary_for(auto_on: bool, notify_only: bool) -> &'static str {
    if !auto_on {
        tr!("common_lib.update_mode_off")
    } else if notify_only {
        tr!("common_lib.update_mode_notify")
    } else {
        tr!("common_lib.update_mode_auto")
    }
}

/// Localized short summary of the live Stable update policy.
pub fn update_mode_summary() -> &'static str {
    update_mode_summary_for(autoupdate_enabled(), notify_only_enabled())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("winrust-backup-meta-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn parses_backup_meta_and_rejects_incomplete_or_invalid_records() {
        let good = "format=1\nfrom_version=v0.9.1\nto_version=v0.9.2\nhealth=pending\nentry=0|abc|WinRust\\WinRust.exe\nentry=1|def|topbar\\topbar.exe\n";
        assert_eq!(
            parse_backup_info(good),
            Some(PreviousBackupInfo {
                from_version: "v0.9.1".into(),
                to_version: "v0.9.2".into(),
                health: BackupHealth::Pending,
                file_count: 2,
            })
        );
        // Missing format, entries, bad version, or unknown health are rejected.
        assert_eq!(parse_backup_info("from_version=v0.9.1\nto_version=v0.9.2\nhealth=verified\nentry=0|a|b\n"), None);
        assert_eq!(parse_backup_info("format=1\nfrom_version=v0.9.1\nto_version=v0.9.2\nhealth=verified\n"), None);
        assert_eq!(parse_backup_info("format=1\nfrom_version=bad\nto_version=v0.9.2\nhealth=verified\nentry=0|a|b\n"), None);
        assert_eq!(parse_backup_info("format=1\nfrom_version=v0.9.1\nto_version=v0.9.2\nhealth=unknown\nentry=0|a|b\n"), None);
    }

    #[test]
    fn blocked_version_and_revoked_versions_roundtrip_and_deduplicate() {
        let d = temp("roundtrip");
        assert_eq!(read_blocked_version_in(&d), None);
        write_blocked_version_in(&d, "0.9.2", "health-check").unwrap();
        assert_eq!(
            read_blocked_version_in(&d),
            Some(BlockedVersion { version: "v0.9.2".into(), reason: "health-check".into() })
        );
        assert!(write_blocked_version_in(&d, "not-a-ver", "x").is_err());
        clear_blocked_version_in(&d).unwrap();
        assert_eq!(read_blocked_version_in(&d), None);
        clear_blocked_version_in(&d).unwrap(); // idempotent

        let merged = record_revoked_versions_in(&d, &["v0.9.2".into(), "0.9.2".into(), "bad".into(), "v0.9.3".into()]).unwrap();
        assert_eq!(merged, vec!["v0.9.2", "v0.9.3"]);
        let merged2 = record_revoked_versions_in(&d, &["v0.9.3".into(), "v0.9.4".into()]).unwrap();
        assert_eq!(merged2, vec!["v0.9.2", "v0.9.3", "v0.9.4"]);
        assert_eq!(read_revoked_versions_in(&d), vec!["v0.9.2", "v0.9.3", "v0.9.4"]);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn update_mode_summary_distinguishes_off_notify_and_auto() {
        let off = update_mode_summary_for(false, true);
        let notify = update_mode_summary_for(true, true);
        let auto = update_mode_summary_for(true, false);
        assert_eq!(update_mode_summary_for(false, false), off);
        assert_ne!(off, notify);
        assert_ne!(notify, auto);
        assert_ne!(off, auto);
    }
}
