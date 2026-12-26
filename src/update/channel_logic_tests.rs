use super::*;
use winrust_common::{dev_updates::Arch, install::{should_offer_stable_after_wait, should_refresh_plugins}};

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("winrust-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn dev_cand(id: &DevBuildIdentity) -> DevBuild {
    DevBuild {
        commit_sha: id.commit_sha.clone(), run_id: id.run_id, run_number: id.run_number,
        arch: id.arch, artifact_id: 1, artifact_name: "WinRust".into(), size_bytes: 1,
        sha256: "0".repeat(64), download_url: "https://example.invalid".into(), expires_at: None,
    }
}

#[test]
fn should_refresh_plugins_detects_same_semver_commit_and_restore_changes() {
    assert!(should_refresh_plugins("v0.8.9", "v0.8.9", "v0.8.9", "dev:1:aaaa", "dev:2:bbbb"));
    assert!(should_refresh_plugins("v0.8.9", "v0.8.9", "v0.8.9", "dev:1:aaaa", "stable:v0.8.9"));
    assert!(should_refresh_plugins("v0.8.9", "v0.8.9", "v0.8.9", "", "dev:1:aaaa"));
    assert!(!should_refresh_plugins("v0.8.9", "v0.8.9", "v0.8.9", "dev:2:bbbb", "dev:2:bbbb"));
    assert!(!should_refresh_plugins("v0.8.8", "v0.8.9", "v0.8.8", "dev:1:aaaa", "dev:2:bbbb"));
    assert!(!should_refresh_plugins("v0.8.9", "v0.8.9", "v0.8.9", "", "stable:v0.8.9"));
    assert!(should_refresh_plugins("v0.8.9", "v0.8.9", "v0.8.8", "", "stable:v0.8.9"));
}

#[test]
fn incomplete_refresh_reports_pending_and_retries_without_redownloading() {
    let dir = temp_dir("refresh-retry");
    fs::write(dir.join("version.txt"), "v0.8.9").unwrap();
    fs::write(dir.join("plugins.txt"), "v0.8.9").unwrap();
    let a = parse_embedded_dev_build(Some("commit=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\nrun_id=501\nrun_number=4306\narch=x64\nversion=v0.8.9\n")).unwrap();
    let b = parse_embedded_dev_build(Some("commit=bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\nrun_id=502\nrun_number=4307\narch=x64\nversion=v0.8.9\n")).unwrap();
    assert_eq!(parse_embedded_dev_build(None), None);

    // Launcher B placed over A, plugins not yet refreshed (simulating run_self_apply failure).
    write_dev_build_in(&dir, &a).unwrap();
    write_plugin_markers_in(&dir, "v0.8.9", &a.plugin_marker()).unwrap();
    let pl = record_manual_build_in(&dir, false, false, "v0.8.9", Some(&b)).unwrap();
    assert!(pl.wrote_dev && pl.need_plugin_refresh);
    assert_eq!(installed_dev_build_in(&dir), Some(b.clone()));
    assert!(pending_in(&dir, "v0.8.9"));
    // Probe must prioritize RefreshPending over BOTH UpToDate and a newer UpdateAvailable build C.
    let c = parse_embedded_dev_build(Some("commit=cccccccccccccccccccccccccccccccccccccccc\nrun_id=503\nrun_number=4308\narch=x64\nversion=v0.8.9\n")).unwrap();
    assert_eq!(evaluate_dev_probe(Some(&b), &dev_cand(&b), true), DevProbeOutcome::RefreshPending(Some(b.clone())));
    assert_eq!(evaluate_dev_probe(Some(&b), &dev_cand(&c), true), DevProbeOutcome::RefreshPending(Some(b.clone())));
    assert_eq!(evaluate_dev_probe(None, &dev_cand(&c), true), DevProbeOutcome::RefreshPending(None));
    // Retry succeeds locally without downloading the same build.
    write_plugin_markers_in(&dir, "v0.8.9", &expected_plugin_marker(&dir, "v0.8.9")).unwrap();
    assert!(!pending_in(&dir, "v0.8.9"));
    assert_eq!(evaluate_dev_probe(Some(&b), &dev_cand(&b), false), DevProbeOutcome::UpToDate);
    // Same/newer guards leave identity untouched.
    assert!(!record_manual_build_in(&dir, true, false, "v0.8.9", None).unwrap().need_plugin_refresh);
    assert!(!record_manual_build_in(&dir, false, true, "v0.8.9", Some(&a)).unwrap().need_plugin_refresh);
    assert_eq!(installed_dev_build_in(&dir), Some(b));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn updater_retry_invokes_installed_exe_with_apply_only_and_verifies_markers() {
    let dir = temp_dir("updater-retry");
    let updater = dir.join("WinRust Updater.exe");
    let installed = dir.join("WinRust.exe");
    fs::write(&updater, b"u").unwrap();
    fs::write(&installed, b"w").unwrap();
    fs::write(dir.join("version.txt"), "v0.8.9").unwrap();
    let b = parse_embedded_dev_build(Some("commit=bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\nrun_id=502\nrun_number=4307\narch=x64\nversion=v0.8.9\n")).unwrap();
    write_dev_build_in(&dir, &b).unwrap();

    // Failed child leaves markers pending.
    let mut seen = Vec::new();
    let err = retry_installed_apply_in(&updater, &installed, &dir, "v0.8.9", |exe, args| {
        seen.push((exe.to_path_buf(), args.iter().map(|s| (*s).to_string()).collect::<Vec<_>>()));
        Err("exit 1".into())
    });
    assert!(err.is_err());
    assert_eq!(seen, vec![(installed.clone(), vec!["autoupdate".into(), "apply".into()])]);
    assert!(pending_in(&dir, "v0.8.9"));

    // Child returning Ok without updating markers must NOT report success.
    let stale = retry_installed_apply_in(&updater, &installed, &dir, "v0.8.9", |_exe, _args| Ok(String::new()));
    assert!(stale.is_err());
    assert!(pending_in(&dir, "v0.8.9"));

    // Child invoking installed WinRust.exe autoupdate apply updates markers and succeeds with zero downloads.
    let ok = retry_installed_apply_in(&updater, &installed, &dir, "v0.8.9", |exe, args| {
        assert_eq!(exe, installed);
        assert_eq!(args, &["autoupdate", "apply"]);
        write_plugin_markers_in(&dir, "v0.8.9", &expected_plugin_marker(&dir, "v0.8.9"))?;
        Ok("refreshed".into())
    });
    assert!(ok.is_ok());
    assert!(!pending_in(&dir, "v0.8.9"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn marker_write_failure_and_manual_same_semver_stable_restore_stay_pending_until_applied() {
    let dir = temp_dir("marker-fail");
    fs::write(dir.join("version.txt"), "v0.8.9").unwrap();
    let b = parse_embedded_dev_build(Some("commit=bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\nrun_id=502\nrun_number=4307\narch=x64\nversion=v0.8.9\n")).unwrap();
    write_dev_build_in(&dir, &b).unwrap();
    // Block plugins-build.txt with a directory to force marker write failure.
    fs::create_dir_all(plugins_build_file_in(&dir)).unwrap();
    assert!(write_plugin_markers_in(&dir, "v0.8.9", &b.plugin_marker()).is_err());
    assert_eq!(installed_dev_build_in(&dir), Some(b.clone()));
    assert!(pending_in(&dir, "v0.8.9"));
    fs::remove_dir_all(plugins_build_file_in(&dir)).unwrap();
    write_plugin_markers_in(&dir, "v0.8.9", &b.plugin_marker()).unwrap();
    assert!(!pending_in(&dir, "v0.8.9"));

    // Manual same-semver Stable installer over dev build B must trigger plugin refresh.
    let stable_pl = record_manual_build_in(&dir, false, false, "v0.8.9", None).unwrap();
    assert!(stable_pl.cleared_dev && stable_pl.need_plugin_refresh);
    assert_eq!(installed_dev_build_in(&dir), None);
    assert!(pending_in(&dir, "v0.8.9"));
    write_plugin_markers_in(&dir, "v0.8.9", &expected_plugin_marker(&dir, "v0.8.9")).unwrap();
    assert!(!pending_in(&dir, "v0.8.9"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn finalize_restore_preserves_previous_identity_on_failure_and_clears_on_success() {
    let dir = temp_dir("restore");
    let id = DevBuildIdentity {
        commit_sha: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
        run_id: 500, run_number: 4306, arch: Arch::X64, version: "v0.8.9".into(),
    };
    write_dev_build_in(&dir, &id).unwrap();
    let mut reg_called = false;
    assert!(finalize_restore_in(&dir, "v0.8.9", Err("sig failed".into()), || { reg_called = true; Ok(()) }).is_err());
    assert!(!reg_called);
    assert_eq!(installed_dev_build_in(&dir), Some(id));
    assert!(finalize_restore_in(&dir, "v0.8.9", Ok("v0.8.9: updated".into()), || { reg_called = true; Ok(()) }).is_ok());
    assert!(reg_called);
    assert_eq!(installed_dev_build_in(&dir), None);
    assert_eq!(fs::read_to_string(plugins_build_file_in(&dir)).unwrap(), "stable:v0.8.9");
    assert_eq!(fs::read_to_string(dir.join("plugins.txt")).unwrap(), "v0.8.9");
    assert!(!should_offer_stable_after_wait("v0.8.9", "v0.8.9"));
    assert!(should_offer_stable_after_wait("v0.8.9", "v0.8.10"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn wait_noop_never_clears_dev_identity_and_stage2_uses_stable_marker() {
    // No-op, up-to-date, empty, already-on-target, Developer mode, and no-baseline cases must all return false.
    assert!(!did_apply_newer_stable(UpdateChannel::Stable, Some("v0.8.9"), "v0.8.9", "v0.8.9", false, Some("v0.8.9: up to date")));
    assert!(!did_apply_newer_stable(UpdateChannel::Stable, Some("v0.8.9"), "v0.8.9", "v0.8.9", false, Some("")));
    assert!(!did_apply_newer_stable(UpdateChannel::Stable, Some("v0.8.9"), "v0.8.9", "v0.8.9", false, None));
    assert!(!did_apply_newer_stable(UpdateChannel::Stable, Some("v0.8.9"), "v0.8.9", "v0.8.9", true, Some("v0.8.9: updated WinRust.exe")));
    assert!(!did_apply_newer_stable(UpdateChannel::Stable, Some("v0.8.9"), "v0.8.10", "v0.8.10", false, Some("v0.8.10: updated topbar.exe")));
    assert!(!did_apply_newer_stable(UpdateChannel::Developer, Some("v0.8.9"), "v0.8.9", "v0.8.10", true, Some("v0.8.10: updated WinRust.exe")));
    assert!(!did_apply_newer_stable(UpdateChannel::Stable, None, "v0.8.9", "v0.8.10", true, Some("v0.8.10: updated WinRust.exe")));
    assert!(did_apply_newer_stable(UpdateChannel::Stable, Some("v0.8.9"), "v0.8.9", "v0.8.10", true, Some("v0.8.10: updated WinRust.exe")));
}

#[test]
fn failed_stable_stage2_recovers_after_restart_without_forcing_hide_dev() {
    let dir = temp_dir("wait-stage2");
    let id = DevBuildIdentity {
        commit_sha: "dddddddddddddddddddddddddddddddddddddddd".into(),
        run_id: 504, run_number: 4309, arch: Arch::X64, version: "v0.8.9".into(),
    };
    write_dev_build_in(&dir, &id).unwrap();
    fs::write(dir.join("version.txt"), "v0.8.10").unwrap();
    fs::write(dir.join("plugins.txt"), "v0.8.9").unwrap();
    fs::write(plugins_build_file_in(&dir), id.plugin_marker()).unwrap();

    // Attempt 1: Stable v0.8.10 launcher placed, Stage 2 fails -> dev-build restored, pending-stable kept.
    let mut wait_cleared = false;
    let wait_target = PendingStable::wait("v0.8.10");
    let fail = run_stage2_with_dev_backup_in(&dir, Some(&wait_target), || {
        assert_eq!(installed_dev_build_in(&dir), None);
        assert_eq!(expected_plugin_marker(&dir, "v0.8.10"), "stable:v0.8.10");
        Err("plugin locked".into())
    }, || panic!("Wait must not force channel reg write"));
    assert!(fail.is_err());
    clear_wait_after_stage2_in(&dir, true, UpdateChannel::Stable, true, || wait_cleared = true);
    assert!(!wait_cleared, "wait baseline must remain while pending-stable.txt exists");
    assert_eq!(installed_dev_build_in(&dir), Some(id.clone()));
    assert_eq!(read_pending_stable_entry_in(&dir), Some(wait_target));
    assert!(pending_in(&dir, "v0.8.10"));

    // Fresh process retry (target_stable = None, no forced hide_dev): reads pending-stable.txt from disk.
    let ok = run_stage2_with_dev_backup_in(&dir, None, || {
        let marker = expected_plugin_marker(&dir, "v0.8.10");
        assert_eq!(marker, "stable:v0.8.10");
        write_plugin_markers_in(&dir, "v0.8.10", &marker)?;
        Ok("v0.8.10: updated".into())
    }, || panic!("Wait must not force channel reg write"));
    assert!(ok.is_ok());
    clear_wait_after_stage2_in(&dir, true, UpdateChannel::Stable, true, || wait_cleared = true);
    assert!(wait_cleared, "wait baseline must clear once pending-stable.txt is cleared");
    assert_eq!(installed_dev_build_in(&dir), None);
    assert_eq!(read_pending_stable_in(&dir), None);
    assert!(!dir.join(".dev-build.restore-bak").exists());
    assert_eq!(fs::read_to_string(plugins_build_file_in(&dir)).unwrap(), "stable:v0.8.10");
    assert!(!pending_in(&dir, "v0.8.10"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn explicit_restore_retry_persists_stable_preserves_on_reg_failure_and_is_idempotent() {
    let dir = temp_dir("explicit-restore");
    let id = DevBuildIdentity {
        commit_sha: "ffffffffffffffffffffffffffffffffffffffff".into(),
        run_id: 506, run_number: 4311, arch: Arch::X64, version: "v0.8.9".into(),
    };
    write_dev_build_in(&dir, &id).unwrap();
    fs::write(dir.join("version.txt"), "v0.8.10").unwrap();
    let restore = PendingStable::restore("v0.8.10");
    let mut channel = UpdateChannel::Developer;
    // Attempt 1: Stage 2 fails -> dev-build restored, restore:v0.8.10 kept, channel stays Developer.
    assert!(run_stage2_with_dev_backup_in(&dir, Some(&restore), || Err("locked".into()), || { channel = UpdateChannel::Stable; Ok(()) }).is_err());
    assert_eq!(channel, UpdateChannel::Developer);
    assert_eq!(installed_dev_build_in(&dir), Some(id.clone()));
    assert_eq!(read_pending_stable_entry_in(&dir), Some(restore.clone()));
    assert!(pending_in(&dir, "v0.8.10"));
    // Attempt 2 (after restart): Stage 2 writes stable marker, registry persist fails -> recovery state preserved.
    let reg_err = run_stage2_with_dev_backup_in(&dir, None, || {
        write_plugin_markers_in(&dir, "v0.8.10", &expected_plugin_marker(&dir, "v0.8.10"))?;
        Ok("ok".into())
    }, || Err("access denied".into()));
    assert!(reg_err.unwrap_err().contains("persist stable channel:"));
    assert_eq!(channel, UpdateChannel::Developer);
    assert_eq!(installed_dev_build_in(&dir), Some(id));
    assert_eq!(read_pending_stable_entry_in(&dir), Some(restore));
    assert!(pending_in(&dir, "v0.8.10"));
    // Attempt 3 (retry): persists Stable, clears dev-build and pending-stable, keeps stable:v0.8.10 marker.
    assert!(run_stage2_with_dev_backup_in(&dir, None, || Ok(String::new()), || { channel = UpdateChannel::Stable; Ok(()) }).is_ok());
    assert_eq!(channel, UpdateChannel::Stable);
    assert_eq!(installed_dev_build_in(&dir), None);
    assert_eq!(read_pending_stable_in(&dir), None);
    assert_eq!(fs::read_to_string(plugins_build_file_in(&dir)).unwrap(), "stable:v0.8.10");
    assert!(!pending_in(&dir, "v0.8.10"));
    // Attempt 4 (repeated retry): idempotent no-op, never invokes registry callback or mutates state.
    assert!(run_stage2_with_dev_backup_in(&dir, None, || Ok(String::new()), || panic!("already finalized")).is_ok());
    assert_eq!(channel, UpdateChannel::Stable);
    assert_eq!(installed_dev_build_in(&dir), None);
    assert_eq!(read_pending_stable_in(&dir), None);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn backup_rename_failure_and_interrupted_transition_fail_explicitly_and_recover() {
    let dir = temp_dir("bak-fail");
    let id = DevBuildIdentity {
        commit_sha: "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee".into(),
        run_id: 505, run_number: 4310, arch: Arch::X64, version: "v0.8.9".into(),
    };
    write_dev_build_in(&dir, &id).unwrap();
    fs::write(dir.join("version.txt"), "v0.8.10").unwrap();
    // Block .dev-build.restore-bak with a directory to force backup rename failure.
    let bak = dir.join(".dev-build.restore-bak");
    fs::create_dir_all(&bak).unwrap();
    let mut ran = false;
    let wait = PendingStable::wait("v0.8.10");
    let err = run_stage2_with_dev_backup_in(&dir, Some(&wait), || { ran = true; Ok(String::new()) }, || Ok(()));
    assert!(err.is_err() && !ran, "must fail explicitly without running Stage 2");
    assert_eq!(installed_dev_build_in(&dir), Some(id.clone()));
    fs::remove_dir_all(&bak).unwrap();

    // Force restore rename failure by creating a directory at dev-build.txt while backup exists.
    let restore_err = run_stage2_with_dev_backup_in(&dir, Some(&wait), || {
        fs::create_dir_all(dev_build_file_in(&dir)).unwrap();
        Err("stage2 failed".into())
    }, || Ok(()));
    assert!(restore_err.unwrap_err().contains("restore dev-build.txt:"));
    fs::remove_dir_all(dev_build_file_in(&dir)).unwrap();

    // Simulate crash mid-Stage-2: dev-build.txt already moved to .dev-build.restore-bak, pending-stable.txt on disk.
    assert!(pending_in(&dir, "v0.8.10"));
    let ok_no_marker = run_stage2_with_dev_backup_in(&dir, None, || Ok(String::new()), || Ok(()));
    assert!(ok_no_marker.is_err(), "Ok without writing stable marker must fail and restore backup");
    assert_eq!(installed_dev_build_in(&dir), Some(id));
    assert!(pending_in(&dir, "v0.8.10"));
    let ok = run_stage2_with_dev_backup_in(&dir, None, || {
        let m = expected_plugin_marker(&dir, "v0.8.10");
        write_plugin_markers_in(&dir, "v0.8.10", &m)?;
        Ok("recovered".into())
    }, || Ok(()));
    assert!(ok.is_ok());
    assert_eq!(installed_dev_build_in(&dir), None);
    assert_eq!(read_pending_stable_in(&dir), None);
    assert!(!pending_in(&dir, "v0.8.10"));
    let _ = fs::remove_dir_all(&dir);
}
