//! Persistent admin-owned previous-version backup capture and verified restore (`[[test]]` target, no `crate::` imports).
use std::{
    collections::BTreeSet,
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use winrust_common::install::{
    BackupHealth, PreviousBackupInfo, clear_dev_build_in, dev_build_file_in,
    installed_dev_build_in, is_version_in_list, owned, parse_ver, plugin_build_marker,
    plugins_build_file_in, previous_dir_in, previous_meta_file_in, read_revoked_versions_in,
    write_atomic, write_blocked_version_in, write_plugin_markers_in,
};

#[path = "snapshot_meta.rs"]
mod meta;
pub(crate) use meta::{PreUpdateSnapshotPlan, is_temp_snapshot_dir, plan_snapshot_before_update};
use meta::{
    SnapshotEntry, SnapshotRecord, check_plain_ancestors, format_snapshot_meta, is_plain_file,
    norm_ver, parse_snapshot_meta, sha256_file, validate_rel_exe_path, verify_snapshot_files,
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

/// Atomically removes `%ProgramFiles%\WinRust\previous` when present (safe no-op if absent).
pub(crate) fn clear_snapshot_in(home_dir: &Path) -> Result<(), String> {
    let live = previous_dir_in(home_dir);
    if !owned::plain_dir(&live)? {
        return Ok(());
    }
    let done = home_dir.join(format!("previous.done-{}", std::process::id()));
    let _ = fs::remove_dir_all(&done);
    if fs::rename(&live, &done).is_ok() {
        let _ = fs::remove_dir_all(&done);
    } else {
        fs::remove_dir_all(&live).map_err(|e| format!("remove previous backup: {e}"))?;
    }
    Ok(())
}

/// Captures a verified, atomically committed snapshot of all existing installed executables under `program_files`
/// before an update mutates them. Preserves an existing intact snapshot for the same `(from_version, to_version)`
/// so partial Stage 1 retries never clobber the original backup. Refuses to capture revoked versions or follow junctions.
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
    if !owned::plain_dir(home_dir)? || !owned::plain_dir(program_files)? {
        return Err(format!("{}: not a plain directory", home_dir.display()));
    }
    if is_version_in_list(&from_v, &read_revoked_versions_in(home_dir)) {
        return Err(format!("refusing to snapshot revoked version {from_v}"));
    }
    // Partial Stage 1 retry: if an intact snapshot for this exact transition already exists, keep it intact!
    let live = previous_dir_in(home_dir);
    let live_meta = previous_meta_file_in(home_dir);
    if owned::plain_dir(&live) == Ok(true)
        && is_plain_file(&live_meta) == Ok(true)
        && let Ok(raw) = fs::read_to_string(&live_meta)
        && let Ok(rec) = parse_snapshot_meta(&raw)
        && parse_ver(&rec.from_version) == parse_ver(&from_v)
        && parse_ver(&rec.to_version) == parse_ver(&to_v)
        && verify_snapshot_files(&live, &rec).is_ok()
    {
        return Ok(PreviousBackupInfo {
            from_version: rec.from_version,
            to_version: rec.to_version,
            health: rec.health,
            file_count: rec.entries.len(),
        });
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
        if let Some(parent) = path.parent()
            && !owned::plain_dir(parent)?
        {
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
    if !is_plain_file(&meta_path)? {
        return Err("backup metadata is missing or not a plain file".into());
    }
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
/// Refuses revoked `from_version`, stale backups whose installed version no longer matches, and symlinked/junctioned
/// directories. Leaves `previous/` intact on any verification or swap failure so restore can be retried.
pub(crate) fn restore_snapshot_in(
    home_dir: &Path,
    program_files: &Path,
    block_reason: &str,
    mut swap_into: impl FnMut(&Path, &Path) -> Result<(), String>,
) -> Result<RestoreReport, String> {
    let dir = previous_dir_in(home_dir);
    if !owned::plain_dir(&dir)? || !owned::plain_dir(program_files)? {
        return Err("no previous version backup is available".into());
    }
    let meta_path = previous_meta_file_in(home_dir);
    if !is_plain_file(&meta_path)? {
        return Err("backup metadata is missing or not a plain file".into());
    }
    let raw = fs::read_to_string(&meta_path).map_err(|e| format!("backup metadata: {e}"))?;
    let rec = parse_snapshot_meta(&raw)?;

    if is_version_in_list(&rec.from_version, &read_revoked_versions_in(home_dir)) {
        return Err(format!("cannot restore revoked version {}", rec.from_version));
    }
    if installed_dev_build_in(home_dir).is_some() {
        return Err("previous version backup no longer matches the installed developer build".into());
    }
    if let Ok(cur_txt) = fs::read_to_string(home_dir.join("version.txt")) {
        let cur = cur_txt.trim();
        if !cur.is_empty() {
            let matches_to = parse_ver(cur) == parse_ver(&rec.to_version);
            let pending_from = rec.health == BackupHealth::Pending && parse_ver(cur) == parse_ver(&rec.from_version);
            if !matches_to && !pending_from {
                return Err(format!("previous version backup for {} no longer matches installed {cur}", rec.to_version));
            }
        }
    }

    // Phase 1: verify every backup file and its SHA-256 before touching any live binary.
    verify_snapshot_files(&dir, &rec)?;
    let files_dir = dir.join("files");
    let mut plan = Vec::with_capacity(rec.entries.len());
    for entry in &rec.entries {
        let src = files_dir.join(format!("{}.exe", entry.idx));
        let dst = program_files.join(&entry.rel_path);
        if let Some(parent) = dst.parent()
            && parent.symlink_metadata().is_ok()
        {
            check_plain_ancestors(program_files, parent, false)?;
        }
        plan.push((src, dst));
    }
    let dev_body = match &rec.dev_build_sha {
        Some(_) => Some(fs::read_to_string(dir.join("dev-build.txt")).map_err(|e| format!("backup dev-build.txt: {e}"))?),
        None => None,
    };

    // Phase 2: swap all verified binaries back into place.
    let mut errs = Vec::new();
    for (src, dst) in &plan {
        if let Some(parent) = dst.parent()
            && let Err(e) = check_plain_ancestors(program_files, parent, true)
        {
            errs.push(e);
            continue;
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
            r"a\b\c.exe",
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
        assert!(is_temp_snapshot_dir("previous.staging-123"));
        assert!(is_temp_snapshot_dir("previous.old-42"));
        assert!(is_temp_snapshot_dir("previous.done-999"));
        for bad in ["previous", "previous.staging-0", "previous.staging-01", "previous.old-abc", "previous.other-1"] {
            assert!(!is_temp_snapshot_dir(bad), "expected false for {bad:?}");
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
        // While version.txt is still v0.9.1 (pre-completion), raw info exists; once version.txt advances, UI info appears.
        assert_eq!(winrust_common::install::previous_backup_info_raw_in(&home), Some(info.clone()));
        assert_eq!(previous_backup_info_in(&home), None);

        // Update health marker in place.
        set_snapshot_health_in(&home, BackupHealth::Verified).unwrap();
        assert_eq!(winrust_common::install::previous_backup_info_raw_in(&home).unwrap().health, BackupHealth::Verified);

        // Simulate broken v0.9.2 binaries overwriting live targets.
        fs::write(&wr, b"winrust-092-broken").unwrap();
        fs::write(&tb, b"topbar-092-broken").unwrap();
        fs::write(home.join("version.txt"), "v0.9.2").unwrap();
        write_plugin_markers_in(&home, "v0.9.2", "stable:v0.9.2").unwrap();
        assert_eq!(previous_backup_info_in(&home).unwrap().health, BackupHealth::Verified);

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

    #[test]
    fn partial_stage1_retry_preserves_intact_snapshot_and_blocks_revoked_or_stale_restores() {
        let root = temp("retry-revoked-stale");
        let (pf, home) = (root.join("pf"), root.join("pf").join("WinRust"));
        fs::create_dir_all(&home).unwrap();
        let wr = home.join("WinRust.exe");
        fs::write(&wr, b"v091-orig").unwrap();
        fs::write(home.join("version.txt"), "v0.9.1").unwrap();

        capture_snapshot_in(&home, &pf, "v0.9.1", "v0.9.2", 1, BackupHealth::Pending, std::slice::from_ref(&wr)).unwrap();
        // Simulate partial Stage 1 swapping WinRust.exe before another file failed, then retrying capture.
        fs::write(&wr, b"v092-partial").unwrap();
        capture_snapshot_in(&home, &pf, "v0.9.1", "v0.9.2", 2, BackupHealth::Pending, std::slice::from_ref(&wr)).unwrap();
        // Original v0.9.1 bytes must NOT have been clobbered by v092-partial!
        assert_eq!(fs::read(previous_dir_in(&home).join("files").join("0.exe")).unwrap(), b"v091-orig");

        // Unrelated newer version v0.9.5 must refuse stale restore.
        fs::write(home.join("version.txt"), "v0.9.5").unwrap();
        assert!(restore_snapshot_in(&home, &pf, "manual", copy_swap).is_err());

        // Revoked from_version must refuse both restore and capture.
        fs::write(home.join("version.txt"), "v0.9.2").unwrap();
        winrust_common::install::record_revoked_versions_in(&home, &["v0.9.1".into()]).unwrap();
        assert!(restore_snapshot_in(&home, &pf, "manual", copy_swap).is_err());
        assert!(capture_snapshot_in(&home, &pf, "v0.9.1", "v0.9.3", 3, BackupHealth::Pending, std::slice::from_ref(&wr)).is_err());

        clear_snapshot_in(&home).unwrap();
        assert!(!previous_dir_in(&home).exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn directory_junction_under_program_files_is_rejected_on_capture_and_restore() {
        let root = temp("junction");
        let (pf, home, real_dir) = (root.join("pf"), root.join("pf").join("WinRust"), root.join("outside"));
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&real_dir).unwrap();
        let wr = home.join("WinRust.exe");
        fs::write(&wr, b"v091").unwrap();
        fs::write(real_dir.join("topbar.exe"), b"outside-exe").unwrap();
        let junc = pf.join("topbar");
        let ok = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J", &junc.to_string_lossy(), &real_dir.to_string_lossy()])
            .status()
            .is_ok_and(|s| s.success());
        assert!(ok, "mklink /J should create a junction without admin rights");

        // Capture must fail closed on junctioned target directory.
        assert!(capture_snapshot_in(&home, &pf, "v0.9.1", "v0.9.2", 1, BackupHealth::Pending, &[junc.join("topbar.exe")]).is_err());

        // Capture plain dir, then replace target folder with a junction before restore -> restore must fail closed without writing outside!
        let _ = fs::remove_dir(&junc);
        fs::create_dir_all(&junc).unwrap();
        fs::write(junc.join("topbar.exe"), b"real-v091").unwrap();
        fs::write(home.join("version.txt"), "v0.9.1").unwrap();
        capture_snapshot_in(&home, &pf, "v0.9.1", "v0.9.2", 1, BackupHealth::Pending, &[wr.clone(), junc.join("topbar.exe")]).unwrap();
        fs::remove_dir_all(&junc).unwrap();
        assert!(std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J", &junc.to_string_lossy(), &real_dir.to_string_lossy()])
            .status()
            .is_ok_and(|s| s.success()));
        fs::write(home.join("version.txt"), "v0.9.2").unwrap();

        let mut touched = false;
        assert!(restore_snapshot_in(&home, &pf, "manual", |_, _| { touched = true; Ok(()) }).is_err());
        assert!(!touched, "junction check in Phase 1 must refuse before touching any file");
        assert_eq!(fs::read(real_dir.join("topbar.exe")).unwrap(), b"outside-exe");
        let _ = fs::remove_dir(&junc);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn plan_snapshot_blocks_mixed_revoked_signals_and_same_version_stable_noop() {
        let rev = vec!["v0.9.2".to_string()];
        // Tracked version itself revoked -> clear.
        assert_eq!(
            plan_snapshot_before_update("v0.9.2", Some("v0.9.2"), Some("v0.9.2"), "v0.9.1", false, &rev),
            PreUpdateSnapshotPlan::ClearRevoked("v0.9.2".into())
        );
        // Mixed partial Stage 2: plugins.txt (tracked) is v0.9.1 while version.txt is revoked v0.9.2 -> clear!
        assert_eq!(
            plan_snapshot_before_update("v0.9.1", Some("v0.9.2"), Some("v0.9.1"), "v0.9.3", false, &rev),
            PreUpdateSnapshotPlan::ClearRevoked("v0.9.2".into())
        );
        // Mixed partial Stage 1: version.txt is v0.9.1 while running installed WinRust.exe is revoked v0.9.2 -> clear!
        assert_eq!(
            plan_snapshot_before_update("v0.9.1", Some("v0.9.1"), Some("v0.9.2"), "v0.9.3", false, &rev),
            PreUpdateSnapshotPlan::ClearRevoked("v0.9.2".into())
        );
        // Same-version Stable repair (no dev build) skips snapshotting.
        assert_eq!(
            plan_snapshot_before_update("v0.9.1", Some("v0.9.1"), Some("v0.9.1"), "v0.9.1", false, &rev),
            PreUpdateSnapshotPlan::SkipSameVersion
        );
        // Same-semver Stable replacing an installed dev build still captures a snapshot.
        assert_eq!(
            plan_snapshot_before_update("v0.9.1", Some("v0.9.1"), Some("v0.9.1"), "v0.9.1", true, &rev),
            PreUpdateSnapshotPlan::Capture
        );
        // Normal upgrade from non-revoked v0.9.1 -> v0.9.3 captures a snapshot.
        assert_eq!(
            plan_snapshot_before_update("v0.9.1", Some("v0.9.1"), Some("v0.9.1"), "v0.9.3", false, &rev),
            PreUpdateSnapshotPlan::Capture
        );
    }
}
