//! Persistent admin-owned previous-version backup capture and verified restore (`[[test]]` target, no `crate::` imports).
use std::{
    collections::BTreeSet,
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use winrust_common::install::{
    BackupHealth, PreviousBackupInfo, clear_dev_build_in, dev_build_file_in, owned, parse_ver,
    plugin_build_marker, plugins_build_file_in, previous_dir_in, previous_meta_file_in,
    write_atomic, write_blocked_version_in, write_plugin_markers_in,
};

#[path = "snapshot_meta.rs"]
mod meta;
use meta::{
    SnapshotEntry, SnapshotRecord, format_snapshot_meta, is_plain_file, norm_ver,
    parse_snapshot_meta, sha256_file, validate_rel_exe_path,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RestoreReport {
    pub restored_version: String,
    pub blocked_version: String,
    pub files_restored: usize,
}

struct StageCleanup(Option<PathBuf>);
impl Drop for StageCleanup {
    fn drop(&mut self) {
        if let Some(p) = self.0.take() {
            let _ = fs::remove_dir_all(p);
        }
    }
}

/// Captures a verified, atomically committed snapshot of all existing installed executables under `program_files`
/// before an update mutates them. Fails closed if `home_dir` or `previous` is a symlink/junction or on copy errors.
pub(crate) fn capture_snapshot_in(
    home_dir: &Path,
    program_files: &Path,
    from_version: &str,
    to_version: &str,
    created_at: u64,
    initial_health: BackupHealth,
    target_paths: &[PathBuf],
) -> Result<PreviousBackupInfo, String> {
    let from_v = norm_ver(from_version).ok_or("invalid from_version")?;
    let to_v = norm_ver(to_version).ok_or("invalid to_version")?;
    if !owned::plain_dir(home_dir)? {
        return Err(format!("{}: not a plain directory", home_dir.display()));
    }
    let stage = home_dir.join(format!("previous.staging-{}", std::process::id()));
    let _ = fs::remove_dir_all(&stage);
    let files_dir = stage.join("files");
    fs::create_dir_all(&files_dir).map_err(|e| format!("{}: {e}", files_dir.display()))?;
    let mut guard = StageCleanup(Some(stage.clone()));

    let mut seen_rel = BTreeSet::new();
    let mut entries = Vec::new();
    for path in target_paths {
        let Ok(rel) = path.strip_prefix(program_files) else { continue };
        let rel_str = rel.to_string_lossy().into_owned();
        let key = rel_str.to_ascii_lowercase();
        if !validate_rel_exe_path(&rel_str) || !seen_rel.insert(key) {
            continue;
        }
        if !is_plain_file(path)? {
            continue;
        }
        let idx = entries.len();
        let dst = files_dir.join(format!("{idx}.exe"));
        fs::copy(path, &dst).map_err(|e| format!("backup {}: {e}", path.display()))?;
        let sha = sha256_file(&dst)?;
        entries.push(SnapshotEntry { idx, sha256: sha, rel_path: rel_str });
    }
    if entries.is_empty() {
        return Err("no installed binaries found to back up".into());
    }
    let dev_src = dev_build_file_in(home_dir);
    let dev_build_sha = if is_plain_file(&dev_src)? {
        let dst = stage.join("dev-build.txt");
        fs::copy(&dev_src, &dst).map_err(|e| format!("backup dev-build.txt: {e}"))?;
        Some(sha256_file(&dst)?)
    } else {
        None
    };
    let read_trim = |p: PathBuf| fs::read_to_string(p).map(|s| s.trim().to_string()).unwrap_or_default();
    let rec = SnapshotRecord {
        from_version: from_v.clone(),
        to_version: to_v.clone(),
        from_plugins: read_trim(home_dir.join("plugins.txt")),
        from_plugins_build: read_trim(plugins_build_file_in(home_dir)),
        dev_build_sha,
        created_at,
        health: initial_health,
        entries,
    };
    let meta_body = format_snapshot_meta(&rec);
    let mut mf = fs::File::create(stage.join("meta.txt")).map_err(|e| format!("backup meta.txt: {e}"))?;
    mf.write_all(meta_body.as_bytes()).and_then(|()| mf.sync_all()).map_err(|e| format!("backup meta.txt: {e}"))?;
    drop(mf);

    let live = previous_dir_in(home_dir);
    let old = home_dir.join(format!("previous.old-{}", std::process::id()));
    let _ = fs::remove_dir_all(&old);
    let had_live = owned::plain_dir(&live)?;
    if had_live {
        fs::rename(&live, &old).map_err(|e| format!("rotate previous backup: {e}"))?;
    }
    if let Err(e) = fs::rename(&stage, &live) {
        if had_live {
            let _ = fs::rename(&old, &live);
        }
        return Err(format!("commit previous backup: {e}"));
    }
    guard.0 = None;
    if had_live {
        let _ = fs::remove_dir_all(&old);
    }
    Ok(PreviousBackupInfo {
        from_version: from_v,
        to_version: to_v,
        health: initial_health,
        file_count: rec.entries.len(),
    })
}

/// Updates the `health` state of an existing snapshot in place without touching backed-up binaries.
pub(crate) fn set_snapshot_health_in(home_dir: &Path, health: BackupHealth) -> Result<(), String> {
    let dir = previous_dir_in(home_dir);
    if !owned::plain_dir(&dir)? {
        return Err("no previous backup directory".into());
    }
    let meta_path = previous_meta_file_in(home_dir);
    let raw = fs::read_to_string(&meta_path).map_err(|e| format!("meta.txt: {e}"))?;
    let mut rec = parse_snapshot_meta(&raw)?;
    if rec.health == health {
        return Ok(());
    }
    rec.health = health;
    write_atomic(&meta_path, &format_snapshot_meta(&rec)).map_err(|e| format!("meta.txt: {e}"))
}

/// Verifies every backed-up file's SHA-256 before modifying anything on disk, swaps all binaries back,
/// restores version/plugin markers, blocks `to_version` from automatic re-install, and removes `previous/`.
/// If any verification or swap fails, leaves `previous/` intact so restore can be retried.
pub(crate) fn restore_snapshot_in(
    home_dir: &Path,
    program_files: &Path,
    block_reason: &str,
    mut swap_into: impl FnMut(&Path, &Path) -> Result<(), String>,
) -> Result<RestoreReport, String> {
    let dir = previous_dir_in(home_dir);
    if !owned::plain_dir(&dir)? {
        return Err("no previous version backup is available".into());
    }
    let raw = fs::read_to_string(previous_meta_file_in(home_dir)).map_err(|e| format!("backup metadata: {e}"))?;
    let rec = parse_snapshot_meta(&raw)?;

    // Phase 1: verify every backup file and its SHA-256 before touching any live binary.
    let files_dir = dir.join("files");
    if !owned::plain_dir(&files_dir)? {
        return Err("backup files folder is missing or invalid".into());
    }
    let mut plan = Vec::with_capacity(rec.entries.len());
    for entry in &rec.entries {
        let src = files_dir.join(format!("{}.exe", entry.idx));
        if !is_plain_file(&src)? {
            return Err(format!("backup file missing: {}", entry.rel_path));
        }
        let got = sha256_file(&src)?;
        if !got.eq_ignore_ascii_case(&entry.sha256) {
            return Err(format!("backup integrity mismatch: {}", entry.rel_path));
        }
        plan.push((src, program_files.join(&entry.rel_path)));
    }
    let dev_backup = dir.join("dev-build.txt");
    let dev_body = match &rec.dev_build_sha {
        Some(expected) => {
            if !is_plain_file(&dev_backup)? {
                return Err("backup dev-build.txt is missing".into());
            }
            if !sha256_file(&dev_backup)?.eq_ignore_ascii_case(expected) {
                return Err("backup dev-build.txt integrity mismatch".into());
            }
            Some(fs::read_to_string(&dev_backup).map_err(|e| format!("backup dev-build.txt: {e}"))?)
        }
        None => None,
    };

    // Phase 2: swap all verified binaries back into place.
    let mut errs = Vec::new();
    for (src, dst) in &plan {
        if let Some(parent) = dst.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                errs.push(format!("{}: {e}", parent.display()));
                continue;
            }
            if owned::plain_dir(parent) != Ok(true) {
                errs.push(format!("{}: not a plain directory", parent.display()));
                continue;
            }
        }
        if let Err(e) = swap_into(src, dst) {
            errs.push(e);
        }
    }
    if !errs.is_empty() {
        return Err(errs.join("; "));
    }

    // Phase 3: restore markers and record the rolled-back version as blocked for unattended watch runs.
    write_atomic(&home_dir.join("version.txt"), &rec.from_version).map_err(|e| format!("version.txt: {e}"))?;
    let plug_ver = if parse_ver(&rec.from_plugins).is_some() { rec.from_plugins.as_str() } else { rec.from_version.as_str() };
    let plug_marker = if !rec.from_plugins_build.is_empty() {
        rec.from_plugins_build.clone()
    } else {
        plugin_build_marker(None, plug_ver)
    };
    write_plugin_markers_in(home_dir, plug_ver, &plug_marker)?;
    match dev_body {
        Some(body) => write_atomic(&dev_build_file_in(home_dir), &body).map_err(|e| format!("dev-build.txt: {e}"))?,
        None => clear_dev_build_in(home_dir).map_err(|e| format!("dev-build.txt: {e}"))?,
    }
    write_blocked_version_in(home_dir, &rec.to_version, block_reason).map_err(|e| format!("blocked-version.txt: {e}"))?;

    // Retire the consumed snapshot so UI stops offering a second restore of the already-restored version.
    let done = home_dir.join(format!("previous.done-{}", std::process::id()));
    let _ = fs::remove_dir_all(&done);
    if fs::rename(&dir, &done).is_ok() {
        let _ = fs::remove_dir_all(&done);
    } else {
        let _ = fs::remove_dir_all(&dir);
    }
    Ok(RestoreReport {
        restored_version: rec.from_version,
        blocked_version: rec.to_version,
        files_restored: rec.entries.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use winrust_common::install::{previous_backup_info_in, read_blocked_version_in};

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("winrust-snap-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn copy_swap(src: &Path, dst: &Path) -> Result<(), String> {
        fs::copy(src, dst).map(|_| ()).map_err(|e| format!("{}: {e}", dst.display()))
    }

    #[test]
    fn validates_only_safe_relative_exe_paths() {
        assert!(validate_rel_exe_path(r"WinRust\WinRust.exe"));
        assert!(validate_rel_exe_path(r"topbar\topbar.exe"));
        assert!(validate_rel_exe_path(r"rtaskmgr\Task manager.exe"));
        for bad in [
            "",
            "WinRust.exe",
            r"\topbar\topbar.exe",
            r"..\topbar\topbar.exe",
            r"topbar\..\evil.exe",
            r"C:\topbar\topbar.exe",
            "topbar/topbar.exe",
            r"topbar\topbar.dll",
            r"topbar\ topbar.exe",
        ] {
            assert!(!validate_rel_exe_path(bad), "expected reject for {bad:?}");
        }
    }

    #[test]
    fn capture_update_health_and_restore_roundtrip_binaries_and_markers() {
        let root = temp("roundtrip");
        let (pf, home) = (root.join("pf"), root.join("pf").join("WinRust"));
        let bar = pf.join("topbar");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&bar).unwrap();
        let (wr, tb) = (home.join("WinRust.exe"), bar.join("topbar.exe"));
        fs::write(&wr, b"winrust-091").unwrap();
        fs::write(&tb, b"topbar-091").unwrap();
        fs::write(home.join("version.txt"), "v0.9.1").unwrap();
        write_plugin_markers_in(&home, "v0.9.1", "stable:v0.9.1").unwrap();

        let info = capture_snapshot_in(
            &home, &pf, "v0.9.1", "v0.9.2", 1_700_000_000, BackupHealth::Pending,
            &[wr.clone(), tb.clone(), bar.join("missing.exe"), root.join("outside.exe")],
        ).unwrap();
        assert_eq!(info, PreviousBackupInfo {
            from_version: "v0.9.1".into(),
            to_version: "v0.9.2".into(),
            health: BackupHealth::Pending,
            file_count: 2,
        });
        assert_eq!(previous_backup_info_in(&home), Some(info));

        // Update health marker in place.
        set_snapshot_health_in(&home, BackupHealth::Verified).unwrap();
        assert_eq!(previous_backup_info_in(&home).unwrap().health, BackupHealth::Verified);

        // Simulate broken v0.9.2 binaries overwriting live targets.
        fs::write(&wr, b"winrust-092-broken").unwrap();
        fs::write(&tb, b"topbar-092-broken").unwrap();
        fs::write(home.join("version.txt"), "v0.9.2").unwrap();
        write_plugin_markers_in(&home, "v0.9.2", "stable:v0.9.2").unwrap();

        let rep = restore_snapshot_in(&home, &pf, "health-check", copy_swap).unwrap();
        assert_eq!(rep, RestoreReport { restored_version: "v0.9.1".into(), blocked_version: "v0.9.2".into(), files_restored: 2 });
        assert_eq!(fs::read(&wr).unwrap(), b"winrust-091");
        assert_eq!(fs::read(&tb).unwrap(), b"topbar-091");
        assert_eq!(fs::read_to_string(home.join("version.txt")).unwrap(), "v0.9.1");
        assert_eq!(fs::read_to_string(home.join("plugins.txt")).unwrap(), "v0.9.1");
        assert_eq!(fs::read_to_string(plugins_build_file_in(&home)).unwrap(), "stable:v0.9.1");
        assert_eq!(read_blocked_version_in(&home).unwrap().version, "v0.9.2");
        assert_eq!(previous_backup_info_in(&home), None);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn corrupt_backup_refuses_restore_before_touching_any_live_file() {
        let root = temp("corrupt");
        let (pf, home) = (root.join("pf"), root.join("pf").join("WinRust"));
        fs::create_dir_all(&home).unwrap();
        let wr = home.join("WinRust.exe");
        fs::write(&wr, b"v091").unwrap();
        capture_snapshot_in(&home, &pf, "v0.9.1", "v0.9.2", 1, BackupHealth::Pending, std::slice::from_ref(&wr)).unwrap();
        fs::write(&wr, b"v092").unwrap();
        fs::write(previous_dir_in(&home).join("files").join("0.exe"), b"corrupted").unwrap();

        let mut called = false;
        let err = restore_snapshot_in(&home, &pf, "manual", |_, _| { called = true; Ok(()) }).unwrap_err();
        assert!(err.contains("integrity mismatch"), "{err}");
        assert!(!called, "must not touch live files when backup hash fails");
        assert_eq!(fs::read(&wr).unwrap(), b"v092");
        assert!(previous_dir_in(&home).is_dir(), "backup stays intact on failed restore");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn failed_swap_keeps_snapshot_and_markers_for_retry() {
        let root = temp("retry");
        let (pf, home) = (root.join("pf"), root.join("pf").join("WinRust"));
        fs::create_dir_all(&home).unwrap();
        let wr = home.join("WinRust.exe");
        fs::write(&wr, b"v091").unwrap();
        fs::write(home.join("version.txt"), "v0.9.1").unwrap();
        capture_snapshot_in(&home, &pf, "v0.9.1", "v0.9.2", 1, BackupHealth::Pending, std::slice::from_ref(&wr)).unwrap();
        fs::write(&wr, b"v092").unwrap();
        fs::write(home.join("version.txt"), "v0.9.2").unwrap();

        assert!(restore_snapshot_in(&home, &pf, "manual", |_, _| Err("locked".into())).is_err());
        assert_eq!(fs::read_to_string(home.join("version.txt")).unwrap(), "v0.9.2");
        assert!(previous_backup_info_in(&home).is_some());
        assert_eq!(read_blocked_version_in(&home), None);

        // Retry succeeds cleanly.
        restore_snapshot_in(&home, &pf, "manual", copy_swap).unwrap();
        assert_eq!(fs::read(&wr).unwrap(), b"v091");
        assert_eq!(fs::read_to_string(home.join("version.txt")).unwrap(), "v0.9.1");
        let _ = fs::remove_dir_all(&root);
    }
}
