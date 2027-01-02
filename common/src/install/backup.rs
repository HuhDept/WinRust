//! Shared read/write helpers for previous-version rollback snapshots, blocked versions, and local verified revocations.
use super::{
    UpdateChannel, autoupdate_enabled, dev_autoupdate_enabled, dev_notify_only_enabled, home,
    installed_dev_build_in, notify_only_enabled, parse_ver, transition::write_atomic,
    update_channel,
};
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

pub fn is_version_in_list(ver: &str, list: &[String]) -> bool {
    let Some(target) = parse_ver(ver.trim()) else { return false };
    list.iter().any(|item| parse_ver(item.trim()).as_deref() == Some(target.as_slice()))
}

fn is_plain_file(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    fs::symlink_metadata(path)
        .is_ok_and(|m| m.is_file() && m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0)
}

/// Reads the stored previous-version backup summary in `home_dir` (refusing symlinked folders/meta files
/// and refusing backups whose `from_version` is listed in `revoked.txt`), without checking whether the live
/// installation version still matches `to_version` (used by post-update pending health-check recovery).
pub fn previous_backup_info_raw_in(home_dir: &Path) -> Option<PreviousBackupInfo> {
    let dir = previous_dir_in(home_dir);
    if super::owned::plain_dir(&dir) != Ok(true) {
        return None;
    }
    let meta_path = previous_meta_file_in(home_dir);
    if !is_plain_file(&meta_path) {
        return None;
    }
    let meta = fs::read_to_string(&meta_path).ok()?;
    let info = parse_backup_info(&meta)?;
    if is_version_in_list(&info.from_version, &read_revoked_versions_in(home_dir)) {
        return None;
    }
    Some(info)
}

/// Reads the stored previous-version backup in `home_dir`, requiring that:
/// - `previous/` and `meta.txt` are plain (non-reparse) entries,
/// - `from_version` is NOT in `revoked.txt`,
/// - no developer build is currently installed (`dev-build.txt` absent), and
/// - `version.txt` (or `installed_ver` fallback) matches `to_version` so stale backups never survive unrelated upgrades.
pub fn previous_backup_info_for(home_dir: &Path, installed_ver: Option<&str>) -> Option<PreviousBackupInfo> {
    let info = previous_backup_info_raw_in(home_dir)?;
    if installed_dev_build_in(home_dir).is_some() {
        return None;
    }
    let marker = fs::read_to_string(home_dir.join("version.txt"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let cur = marker.as_deref().or(installed_ver)?;
    (parse_ver(cur) == parse_ver(&info.to_version)).then_some(info)
}

/// Reads the valid previous-version backup in `home_dir` matching `version.txt`.
pub fn previous_backup_info_in(home_dir: &Path) -> Option<PreviousBackupInfo> {
    previous_backup_info_for(home_dir, None)
}

/// Reads the valid previous-version backup under `%ProgramFiles%\WinRust\previous`.
pub fn previous_backup_info() -> Option<PreviousBackupInfo> {
    previous_backup_info_for(&home(), super::installed_version().as_deref())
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

/// Localized short summary of the current update policy for a single channel's `(auto_on, notify_only)` pair.
pub fn update_mode_summary_for(auto_on: bool, notify_only: bool) -> &'static str {
    if !auto_on {
        tr!("common_lib.update_mode_off")
    } else if notify_only {
        tr!("common_lib.update_mode_notify")
    } else {
        tr!("common_lib.update_mode_auto")
    }
}

/// Channel-aware localized summary of the update policy (Developer channel checks its own flags and signing state).
pub fn update_mode_summary_for_channel(
    channel: UpdateChannel,
    stable_auto: bool,
    stable_notify: bool,
    dev_auto: bool,
    dev_notify: bool,
    dev_signing: bool,
) -> &'static str {
    match channel {
        UpdateChannel::Stable => update_mode_summary_for(stable_auto, stable_notify),
        UpdateChannel::Developer => update_mode_summary_for(dev_auto, dev_notify || !dev_signing),
    }
}

/// Localized short summary of the live update policy for the active channel (for About pages).
pub fn update_mode_summary() -> &'static str {
    update_mode_summary_for_channel(
        update_channel(),
        autoupdate_enabled(),
        notify_only_enabled(),
        dev_autoupdate_enabled(),
        dev_notify_only_enabled(),
        crate::dev_updates::dev_signing_configured(),
    )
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
    fn update_mode_summary_distinguishes_off_notify_and_auto_across_channels() {
        let off = update_mode_summary_for(false, true);
        let notify = update_mode_summary_for(true, true);
        let auto = update_mode_summary_for(true, false);
        assert_eq!(update_mode_summary_for(false, false), off);
        assert_ne!(off, notify);
        assert_ne!(notify, auto);
        assert_ne!(off, auto);
        assert_eq!(update_mode_summary_for_channel(UpdateChannel::Stable, true, true, false, false, true), notify);
        assert_eq!(update_mode_summary_for_channel(UpdateChannel::Developer, true, false, false, false, true), off);
        assert_eq!(update_mode_summary_for_channel(UpdateChannel::Developer, false, true, true, false, false), notify);
        assert_eq!(update_mode_summary_for_channel(UpdateChannel::Developer, false, true, true, false, true), auto);
    }

    #[test]
    fn previous_backup_info_hides_revoked_dev_and_mismatched_version_snapshots() {
        let d = temp("filter");
        let prev = previous_dir_in(&d);
        fs::create_dir_all(&prev).unwrap();
        let meta = "format=1\nfrom_version=v0.9.1\nto_version=v0.9.2\nhealth=verified\nentry=0|abc|WinRust\\WinRust.exe\n";
        fs::write(previous_meta_file_in(&d), meta).unwrap();
        // Matching version.txt -> visible.
        fs::write(d.join("version.txt"), "v0.9.2").unwrap();
        assert_eq!(previous_backup_info_in(&d).unwrap().from_version, "v0.9.1");
        // Unrelated newer upgrade -> hidden.
        fs::write(d.join("version.txt"), "v0.9.5").unwrap();
        assert_eq!(previous_backup_info_in(&d), None);
        // Matching version but dev build installed -> hidden.
        fs::write(d.join("version.txt"), "v0.9.2").unwrap();
        fs::write(
            super::super::dev_build_file_in(&d),
            "commit=0123456789abcdef0123456789abcdef01234567\nrun_id=10\nrun_number=5\narch=x64\nversion=v0.9.2\n",
        ).unwrap();
        assert_eq!(previous_backup_info_in(&d), None);
        let _ = fs::remove_file(super::super::dev_build_file_in(&d));
        assert!(previous_backup_info_in(&d).is_some());
        // Revoked from_version -> hidden from both raw and UI queries.
        record_revoked_versions_in(&d, &["v0.9.1".into()]).unwrap();
        assert_eq!(previous_backup_info_raw_in(&d), None);
        assert_eq!(previous_backup_info_in(&d), None);
        let _ = fs::remove_dir_all(&d);
    }
}
