//! Metadata parsing, formatting, and relative-path validation for previous-version snapshots.
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, fs, path::Path};
use winrust_common::install::{BackupHealth, parse_ver};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SnapshotEntry {
    pub idx: usize,
    pub sha256: String,
    pub rel_path: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SnapshotRecord {
    pub from_version: String,
    pub to_version: String,
    pub from_plugins: String,
    pub from_plugins_build: String,
    pub dev_build_sha: Option<String>,
    pub created_at: u64,
    pub health: BackupHealth,
    pub entries: Vec<SnapshotEntry>,
}

pub(super) fn sha256_file(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect())
}

pub(super) fn is_plain_file(path: &Path) -> Result<bool, String> {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_file() && m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0 => Ok(true),
        Ok(_) => Ok(false),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Strict relative `.exe` path under Program Files (`<folder>\<file>.exe`), rejecting traversal, drive letters, and slashes.
pub(crate) fn validate_rel_exe_path(rel: &str) -> bool {
    if rel.is_empty() || rel != rel.trim() || rel.contains(['/', ':', '\r', '\n', '\0']) || rel.starts_with('\\') {
        return false;
    }
    let parts: Vec<&str> = rel.split('\\').collect();
    if parts.len() < 2 {
        return false;
    }
    for part in &parts {
        if part.is_empty() || *part == "." || *part == ".." || part.starts_with(' ') || part.ends_with(' ') {
            return false;
        }
        if !part.chars().all(|c| c.is_ascii_alphanumeric() || " ._-".contains(c)) {
            return false;
        }
    }
    parts.last().is_some_and(|n| n.to_ascii_lowercase().ends_with(".exe"))
}

fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

pub(super) fn norm_ver(v: &str) -> Option<String> {
    let t = v.trim();
    parse_ver(t)?;
    Some(match t.strip_prefix(['v', 'V']) {
        Some(rest) => format!("v{rest}"),
        None => format!("v{t}"),
    })
}

pub(crate) fn format_snapshot_meta(rec: &SnapshotRecord) -> String {
    let mut out = format!(
        "format=1\nfrom_version={}\nto_version={}\nfrom_plugins={}\nfrom_plugins_build={}\ndev_build_sha={}\ncreated_at={}\nhealth={}\n",
        rec.from_version,
        rec.to_version,
        rec.from_plugins,
        rec.from_plugins_build,
        rec.dev_build_sha.as_deref().unwrap_or(""),
        rec.created_at,
        rec.health.as_str(),
    );
    for e in &rec.entries {
        out.push_str(&format!("entry={}|{}|{}\n", e.idx, e.sha256, e.rel_path));
    }
    out
}

pub(crate) fn parse_snapshot_meta(text: &str) -> Result<SnapshotRecord, String> {
    let (mut fmt, mut from_v, mut to_v, mut from_p, mut from_pb, mut dev_sha, mut created, mut health) =
        (false, None, None, String::new(), String::new(), None, 0u64, None);
    let mut entries = Vec::new();
    let mut seen_idx = BTreeSet::new();
    for line in text.lines() {
        let l = line.trim();
        if l.is_empty() {
            continue;
        }
        if l == "format=1" {
            fmt = true;
        } else if let Some(v) = l.strip_prefix("from_version=") {
            from_v = norm_ver(v);
        } else if let Some(v) = l.strip_prefix("to_version=") {
            to_v = norm_ver(v);
        } else if let Some(v) = l.strip_prefix("from_plugins=") {
            from_p = v.trim().to_string();
        } else if let Some(v) = l.strip_prefix("from_plugins_build=") {
            from_pb = v.trim().to_string();
        } else if let Some(v) = l.strip_prefix("dev_build_sha=") {
            let v = v.trim();
            if !v.is_empty() {
                if !is_sha256_hex(v) {
                    return Err("invalid dev_build_sha in snapshot metadata".into());
                }
                dev_sha = Some(v.to_ascii_lowercase());
            }
        } else if let Some(v) = l.strip_prefix("created_at=") {
            created = v.trim().parse::<u64>().map_err(|_| "invalid created_at in snapshot metadata")?;
        } else if let Some(v) = l.strip_prefix("health=") {
            health = BackupHealth::parse(v);
        } else if let Some(rest) = l.strip_prefix("entry=") {
            let mut parts = rest.splitn(3, '|');
            let idx = parts.next().and_then(|s| s.parse::<usize>().ok()).ok_or("bad entry index")?;
            let sha = parts.next().filter(|s| is_sha256_hex(s)).ok_or("bad entry sha256")?.to_ascii_lowercase();
            let rel = parts.next().filter(|s| validate_rel_exe_path(s)).ok_or("bad entry relative path")?;
            if !seen_idx.insert(idx) {
                return Err("duplicate entry index in snapshot metadata".into());
            }
            entries.push(SnapshotEntry { idx, sha256: sha, rel_path: rel.to_string() });
        }
    }
    if !fmt || entries.is_empty() {
        return Err("incomplete snapshot metadata".into());
    }
    Ok(SnapshotRecord {
        from_version: from_v.ok_or("missing from_version")?,
        to_version: to_v.ok_or("missing to_version")?,
        from_plugins: from_p,
        from_plugins_build: from_pb,
        dev_build_sha: dev_sha,
        created_at: created,
        health: health.ok_or("missing health state")?,
        entries,
    })
}
