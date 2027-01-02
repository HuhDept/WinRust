#[allow(dead_code)]
#[path = "../src/update/manifest.rs"]
mod manifest;
#[allow(dead_code)]
#[path = "../src/update/policy.rs"]
mod policy;
#[path = "../src/install/staging.rs"]
mod staging;
#[allow(dead_code)]
#[path = "../src/update/swap.rs"]
mod swap;
#[allow(dead_code)]
#[path = "../src/update/engine.rs"]
mod engine;

use ed25519_dalek::{Signer, SigningKey};
use engine::{ReleaseConfig, ReleaseTransport, combine_outcomes, needs_update, place_own};

fn available_version(base: &str, work: &Path, key: &str, current_ver: &str, transport: &impl ReleaseTransport) -> Result<Option<String>, String> {
    engine::available_version_with_policy(base, work, None, key, current_ver, false, true, "", transport)
}

fn check_release(
    cfg: &ReleaseConfig<'_>,
    transport: &impl ReleaseTransport,
    resolve_targets: &impl Fn(&str) -> Vec<PathBuf>,
    place_missing: &impl Fn(&Path, &Path) -> Result<(), String>,
) -> Result<String, String> {
    engine::check_release_with_restore(cfg, false, transport, resolve_targets, place_missing)
}
use manifest::{hex, sha256_hex};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

struct FakeTransport {
    files: HashMap<String, Vec<u8>>,
    errors: HashMap<String, String>,
}

impl ReleaseTransport for FakeTransport {
    fn fetch(&self, url: &str, dst: &Path) -> Result<(), String> {
        if let Some(err) = self.errors.get(url) {
            return Err(err.clone());
        }
        let bytes = self.files.get(url).ok_or_else(|| format!("missing mock url: {url}"))?;
        fs::write(dst, bytes).map_err(|e| e.to_string())
    }

    fn fetch_optional(&self, url: &str, dst: &Path) -> Result<engine::OptionalFetch, String> {
        if let Some(err) = self.errors.get(url) {
            return Err(err.clone());
        }
        match self.files.get(url) {
            Some(bytes) => {
                fs::write(dst, bytes).map_err(|e| e.to_string())?;
                Ok(engine::OptionalFetch::Found)
            }
            None => Ok(engine::OptionalFetch::NotFound),
        }
    }
}

fn temp_root(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("winrust-engine-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn build_release(base: &str, version: &str, assets: &[(&str, &[u8])]) -> (FakeTransport, String) {
    build_release_with_directives(base, version, None, &[], assets)
}

fn build_release_with_directives(
    base: &str,
    version: &str,
    rollout: Option<u8>,
    revoked: &[&str],
    assets: &[(&str, &[u8])],
) -> (FakeTransport, String) {
    let key = SigningKey::from_bytes(&[11; 32]);
    let mut manifest_text = format!("winrust-manifest 1\nversion {version}\n");
    let mut files = HashMap::new();
    for &(name, body) in assets {
        manifest_text.push_str(&format!("{} {name}\n", sha256_hex(body)));
        files.insert(format!("{base}/download/{version}/{}", name.replace(' ', ".")), body.to_vec());
    }
    let sig = hex(&key.sign(manifest_text.as_bytes()).to_bytes());
    let (manifest_name, sig_name) = winrust_common::install::stable_manifest_names().unwrap();
    files.insert(format!("{base}/latest/download/{manifest_name}"), manifest_text.into_bytes());
    files.insert(format!("{base}/latest/download/{sig_name}"), sig.into_bytes());
    if rollout.is_some() || !revoked.is_empty() {
        let mut policy_text = format!("winrust-policy 1\nversion {version}\n");
        if let Some(pct) = rollout {
            policy_text.push_str(&format!("rollout {pct}\n"));
        }
        for rv in revoked {
            policy_text.push_str(&format!("revoke {rv}\n"));
        }
        let psig = hex(&key.sign(policy_text.as_bytes()).to_bytes());
        files.insert(format!("{base}/download/{version}/policy.txt"), policy_text.into_bytes());
        files.insert(format!("{base}/download/{version}/policy.sig"), psig.into_bytes());
    }
    (FakeTransport { files, errors: HashMap::new() }, hex(key.verifying_key().as_bytes()))
}

fn copy_place(src: &Path, dst: &Path) -> Result<(), String> {
    fs::copy(src, dst).map(|_| ()).map_err(|e| e.to_string())
}

#[test]
fn swaps_outdated_exe_installs_companion_and_records_version() {
    let root = temp_root("ok");
    let (work, home, bar) = (root.join("work"), root.join("home"), root.join("topbar"));
    fs::create_dir_all(&work).unwrap();
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&bar).unwrap();
    fs::write(home.join("version.txt"), "v0.8.6").unwrap();
    fs::write(bar.join("topbar.exe"), b"old-topbar").unwrap();

    let base = "https://example.test/releases";
    let (transport, pubkey) = build_release(base, "v0.8.7", &[
        ("topbar.exe", b"new-topbar"),
        ("oxid-settings.exe", b"new-oxid"),
        ("rusty-lyrics.exe", b"new-lyrics"),
        ("purge.exe", b"not-installed"),
    ]);
    let resolve = |name: &str| match name {
        "topbar.exe" | "oxid-settings.exe" | "rusty-lyrics.exe" => vec![bar.join(name)],
        "purge.exe" => vec![root.join("purge").join(name)],
        _ => vec![],
    };

    let cfg = ReleaseConfig { base, work: &work, home: &home, running_own: None, key: &pubkey, approved: None };
    let msg = check_release(&cfg, &transport, &resolve, &copy_place).unwrap();
    assert!(msg.contains("topbar.exe") && msg.contains("oxid-settings.exe"));
    assert!(!msg.contains("purge.exe"));
    assert_eq!(fs::read(bar.join("topbar.exe")).unwrap(), b"new-topbar");
    assert_eq!(fs::read(bar.join("oxid-settings.exe")).unwrap(), b"new-oxid");
    assert_eq!(fs::read(bar.join("rusty-lyrics.exe")).unwrap(), b"new-lyrics");
    assert!(!root.join("purge").join("purge.exe").exists());
    assert_eq!(fs::read_to_string(home.join("version.txt")).unwrap(), "v0.8.7");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn the_installed_copy_is_replaced_while_it_runs() {
    let root = temp_root("running");
    let (new, dst) = (root.join("new.exe"), root.join("WinRust.exe"));
    let old_bytes = fs::read(r"C:\Windows\System32\ping.exe").unwrap();
    let new_bytes = [&old_bytes[..], b"new"].concat();
    fs::write(&dst, &old_bytes).unwrap();
    fs::write(&new, &new_bytes).unwrap();
    let null = std::process::Stdio::null;
    let mut watcher = std::process::Command::new(&dst).args(["-n", "60", "127.0.0.1"]).stdin(null()).stdout(null()).stderr(null()).spawn().unwrap();
    let copied = copy_place(&new, &dst);
    let placed = place_own(&new, &dst, &copy_place);
    let again = place_own(&new, &dst, &copy_place); // the next plugin of the same run
    let runs = watcher.try_wait().unwrap().is_none();
    watcher.kill().unwrap();
    watcher.wait().unwrap();
    assert!(runs, "the program still ran while its exe was replaced");
    assert!(copied.is_err(), "Windows does not let a plain copy overwrite a running exe");
    assert_eq!((placed, again), (Ok(()), Ok(())));
    assert!(fs::read(&dst).unwrap() == new_bytes);
    assert!(fs::read(root.join("WinRust.exe.old")).unwrap() == old_bytes);
    assert_eq!(fs::read_dir(&root).unwrap().count(), 3, "the second call leaves no further copy behind");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_missing_installed_copy_is_put_in_place() {
    let root = temp_root("first");
    let (new, dst) = (root.join("new.exe"), root.join("WinRust.exe"));
    fs::write(&new, b"new").unwrap();
    place_own(&new, &dst, &copy_place).unwrap();
    assert_eq!(fs::read(&dst).unwrap(), b"new");
    let _ = fs::remove_dir_all(&root);
}

/// An antivirus took WinRust.exe and an older installer put its own copy there: the next check has to bring the newer
/// release back, also for the plugins that installer has put in.
#[test]
fn an_older_installer_in_place_of_a_missing_exe_is_updated_again() {
    use winrust_common::install::{plugins_refresh_pending_in, record_own_release_in, write_plugin_markers_in};
    let root = temp_root("older-installer");
    let (work, home) = (root.join("work"), root.join("home"));
    fs::create_dir_all(&work).unwrap();
    fs::create_dir_all(&home).unwrap();
    fs::write(home.join("version.txt"), "v0.9.1").unwrap();
    write_plugin_markers_in(&home, "v0.9.1", "stable:v0.9.1").unwrap();
    let (installer, exe) = (root.join("installer.exe"), home.join("WinRust.exe"));
    fs::write(&installer, b"0.9.0").unwrap();
    place_own(&installer, &exe, &copy_place).unwrap();
    record_own_release_in(&home, "v0.9.0").unwrap();
    assert!(!plugins_refresh_pending_in(&home, "v0.9.0"), "the older installer must not put its plugins over newer ones");

    let base = "https://example.test/releases";
    let asset = winrust_common::install::stable_installer_asset().unwrap();
    let (transport, pubkey) = build_release(base, "v0.9.1", &[(asset, b"0.9.1")]);
    let resolve = |name: &str| if name == asset { vec![exe.clone()] } else { vec![] };
    let cfg = ReleaseConfig { base, work: &work, home: &home, running_own: Some(&[0, 9, 0]), key: &pubkey, approved: None };
    check_release(&cfg, &transport, &resolve, &copy_place).unwrap();
    assert_eq!(fs::read(&exe).unwrap(), b"0.9.1");
    assert_eq!(fs::read_to_string(home.join("version.txt")).unwrap(), "v0.9.1");
    assert!(plugins_refresh_pending_in(&home, "v0.9.1"), "the plugins are looked at again");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn refuses_rollback_and_hash_mismatch_without_advancing_version_marker() {
    let root = temp_root("guards");
    let (work, home, bar) = (root.join("work"), root.join("home"), root.join("topbar"));
    fs::create_dir_all(&work).unwrap();
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&bar).unwrap();
    fs::write(home.join("version.txt"), "v0.8.7").unwrap();
    fs::write(bar.join("topbar.exe"), b"current").unwrap();

    let base = "https://example.test/releases";
    let (old_transport, pubkey) = build_release(base, "v0.8.6", &[("topbar.exe", b"downgrade")]);
    let resolve = |name: &str| if name == "topbar.exe" { vec![bar.join(name)] } else { vec![] };
    let cfg = ReleaseConfig { base, work: &work, home: &home, running_own: None, key: &pubkey, approved: None };
    assert!(check_release(&cfg, &old_transport, &resolve, &copy_place).is_err());
    assert_eq!(fs::read(bar.join("topbar.exe")).unwrap(), b"current");

    // Tampered asset fails SHA-256 check and must not advance version.txt
    let (mut bad_transport, pubkey) = build_release(base, "v0.8.8", &[("topbar.exe", b"good")]);
    bad_transport.files.insert(format!("{base}/download/v0.8.8/topbar.exe"), b"tampered".to_vec());
    let cfg = ReleaseConfig { base, work: &work, home: &home, running_own: None, key: &pubkey, approved: None };
    assert!(check_release(&cfg, &bad_transport, &resolve, &copy_place).is_err());
    assert_eq!(fs::read(bar.join("topbar.exe")).unwrap(), b"current");
    assert_eq!(fs::read_to_string(home.join("version.txt")).unwrap(), "v0.8.7");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn available_version_only_reports_strictly_newer_releases() {
    let root = temp_root("vercheck");
    let base = "https://example.test/releases";
    let (transport, pubkey) = build_release(base, "v0.8.8", &[]);
    assert_eq!(available_version(base, &root, &pubkey, "v0.8.7", &transport).unwrap().as_deref(), Some("v0.8.8"));
    assert_eq!(available_version(base, &root, &pubkey, "v0.8.8", &transport).unwrap(), None);
    assert_eq!(available_version(base, &root, &pubkey, "v0.8.9", &transport).unwrap(), None);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn stage_two_checks_the_restored_exe_even_without_a_sweep() {
    use std::os::windows::fs::OpenOptionsExt;
    let root = temp_root("direct-recovery");
    let target = root.join("rs-shell.exe");
    let sha = sha256_hex(b"new");
    assert!(!needs_update("rs-shell.exe", &target, &sha).unwrap());
    let backup = root.join("rs-shell.exe.old");
    fs::write(&backup, b"old").unwrap();
    let busy = fs::OpenOptions::new().read(true).share_mode(1).open(&backup).unwrap();
    assert!(needs_update("rs-shell.exe", &target, &sha).is_err());
    drop(busy);
    assert!(needs_update("rs-shell.exe", &target, &sha).unwrap());
    assert_eq!(fs::read(&target).unwrap(), b"old");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn stage_two_keeps_both_plugin_markers_pending_until_recovery() {
    use std::os::windows::fs::OpenOptionsExt;
    use winrust_common::install::{expected_marker_for_home, write_plugin_markers_in};

    let root = temp_root("plugin-recovery");
    let work = root.join("work");
    fs::create_dir(&work).unwrap();
    let old = expected_marker_for_home(&root, "v0.8.7");
    let new = expected_marker_for_home(&root, "v0.8.8");
    write_plugin_markers_in(&root, "v0.8.7", &old).unwrap();
    let apply = || engine::apply_embedded(
        &work, "v0.8.8", &[("rs-shell.exe", b"new")], |name| vec![root.join(name)], &copy_place,
        || Some(Ok(false)), || write_plugin_markers_in(&root, "v0.8.8", &new),
    );
    let backup = root.join("rs-shell.exe.old");
    fs::write(&backup, b"old").unwrap();
    let busy = fs::OpenOptions::new().read(true).share_mode(1).open(&backup).unwrap();
    let err = apply().unwrap_err();
    assert!(err.starts_with("v0.8.8: ") && err.contains("rs-shell.exe"), "{err}");
    assert_eq!(fs::read_to_string(root.join("plugins.txt")).unwrap(), "v0.8.7");
    assert_eq!(fs::read_to_string(root.join("plugins-build.txt")).unwrap(), old);
    drop(busy);
    apply().unwrap();
    assert_eq!(fs::read(root.join("rs-shell.exe")).unwrap(), b"new");
    assert_eq!(fs::read_to_string(root.join("plugins.txt")).unwrap(), "v0.8.8");
    assert_eq!(fs::read_to_string(root.join("plugins-build.txt")).unwrap(), new);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn locked_swap_backup_keeps_release_pending_until_recovery() {
    use std::os::windows::fs::OpenOptionsExt;
    let root = temp_root("pending-recovery");
    let work = root.join("work");
    fs::create_dir(&work).unwrap();
    let target = root.join("rs-shell.exe");
    let backup = root.join("rs-shell.exe.old42");
    let marker = root.join("version.txt");
    fs::write(&marker, "v0.8.7").unwrap();
    fs::write(&backup, b"old").unwrap();
    fs::write(root.join("rs-shell.exe.new"), b"staged").unwrap();
    let busy = fs::OpenOptions::new().read(true).share_mode(1).open(&backup).unwrap();
    swap::sweep_target(&target, true);
    assert!(!target.exists() && backup.exists());
    assert_eq!(fs::read(root.join("rs-shell.exe.new")).unwrap(), b"staged");

    let base = "https://example.test/releases";
    let (transport, key) = build_release(base, "v0.8.8", &[("rs-shell.exe", b"new")]);
    let cfg = ReleaseConfig { base, work: &work, home: &root, running_own: None, key: &key, approved: None };
    let resolve = |name: &str| vec![root.join(name)];
    let result = check_release(&cfg, &transport, &resolve, &copy_place);
    let recorded = fs::read_to_string(&marker).unwrap();
    drop(busy);
    swap::sweep_target(&target, true);
    check_release(&cfg, &transport, &resolve, &copy_place).unwrap();
    let installed = fs::read(&target).unwrap();
    let _ = fs::remove_dir_all(&root);
    let err = result.unwrap_err();
    assert!(err.starts_with("v0.8.8: "), "{err}");
    assert!(err.contains("rs-shell.exe"));
    assert!(!err.contains(&winrust_common::install::up_to_date("v0.8.8")));
    assert_eq!(recorded, "v0.8.7");
    assert_eq!(installed, b"new");
}

#[test]
fn unreadable_target_returns_error_and_does_not_advance_version_marker() {
    let root = temp_root("readerr");
    let (work, home, bar) = (root.join("work"), root.join("home"), root.join("topbar"));
    fs::create_dir_all(&work).unwrap();
    fs::create_dir_all(&home).unwrap();
    // A directory at the target path triggers a non-NotFound read error in fs::read
    fs::create_dir_all(bar.join("topbar.exe")).unwrap();
    fs::write(home.join("version.txt"), "v0.8.7").unwrap();

    assert!(needs_update("topbar.exe", &bar.join("topbar.exe"), &sha256_hex(b"new")).is_err());

    let base = "https://example.test/releases";
    let (transport, pubkey) = build_release(base, "v0.8.8", &[("topbar.exe", b"new")]);
    let resolve = |name: &str| if name == "topbar.exe" { vec![bar.join(name)] } else { vec![] };
    let cfg = ReleaseConfig { base, work: &work, home: &home, running_own: None, key: &pubkey, approved: None };
    assert!(check_release(&cfg, &transport, &resolve, &copy_place).is_err());
    assert_eq!(fs::read_to_string(home.join("version.txt")).unwrap(), "v0.8.7");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn combine_outcomes_preserves_stage1_message_and_surfaces_stage2_errors() {
    assert_eq!(combine_outcomes(Ok("v0.8.8: updated WinRust.exe".into()), Ok(String::new())), Ok("v0.8.8: updated WinRust.exe".into()));
    assert_eq!(combine_outcomes(Ok("v0.8.8: updated WinRust.exe".into()), Ok("v0.8.8: updated topbar.exe".into())), Ok("v0.8.8: updated WinRust.exe; v0.8.8: updated topbar.exe".into()));
    assert_eq!(combine_outcomes(Ok(String::new()), Ok("v0.8.8: updated topbar.exe".into())), Ok("v0.8.8: updated topbar.exe".into()));
    assert_eq!(combine_outcomes(Ok("v0.8.8: updated WinRust.exe".into()), Err("topbar.exe: busy".into())), Err("v0.8.8: updated WinRust.exe; topbar.exe: busy".into()));
    assert_eq!(combine_outcomes(Err("curl failed".into()), Ok(String::new())), Err("curl failed".into()));
}

#[test]
fn manual_check_requires_consent_and_pins_the_version() {
    let work = temp_root("manual");
    let base = "https://example.test/releases";
    let (transport, key) = build_release(base, "v0.8.8", &[]);
    let check = |current| available_version(base, &work, &key, current, &transport);
    let never = |_: &str| -> Result<String, String> { panic!("unexpected installation") };
    assert!(engine::manual_update(check("v0.8.7"), |_| false, never).unwrap().is_none());
    assert!(engine::manual_update(check("v0.8.8"), |_| panic!(), never).unwrap().is_none());
    assert!(engine::manual_update(Err("offline".into()), |_| panic!(), never).is_err());
    assert_eq!(engine::manual_update(check("v0.8.7"), |_| true, |v| Ok(v.into())).unwrap().as_deref(), Some("v0.8.8"));
    let cfg = ReleaseConfig { base, work: &work, home: &work, running_own: None, key: &key, approved: Some("v0.8.9") };
    assert!(check_release(&cfg, &transport, &|_| panic!(), &copy_place).is_err());
    assert!(!work.join("version.txt").exists());
    fs::remove_dir_all(work).unwrap();
}

#[test]
fn plugin_staleness_compares_installed_files_with_the_installer_payload() {
    let root = temp_root("plugin-stale");
    let (installed, gone) = (root.join("topbar.exe"), root.join("oxid-settings.exe"));
    let mut expected = |n: &str| match n {
        "topbar.exe" | "oxid-settings.exe" => Some(sha256_hex(b"new")),
        _ => None,
    };
    let mut on_disk = |p: &Path| fs::read(p).ok().map(|b| sha256_hex(&b));
    // same bytes as the payload: nothing to update, so a finished update is not offered again (#1411)
    fs::write(&installed, b"new").unwrap();
    assert!(!engine::plugin_stale(&[("topbar.exe", installed.clone())], &mut expected, &mut on_disk));
    // a missing companion next to its host is stale
    assert!(engine::plugin_stale(&[("topbar.exe", installed.clone()), ("oxid-settings.exe", gone.clone())], &mut expected, &mut on_disk));
    // an older installed copy is stale
    fs::write(&installed, b"old").unwrap();
    assert!(engine::plugin_stale(&[("topbar.exe", installed.clone())], &mut expected, &mut on_disk));
    // missing primary binary for an installed plugin (e.g. legacy wiztree or IFEO-only rtaskmgr) is stale so Update repairs/migrates it
    let other = root.join("elsewhere");
    fs::create_dir_all(&other).unwrap();
    assert!(engine::plugin_stale(&[("topbar.exe", other.join("topbar.exe"))], &mut expected, &mut on_disk));
    // a file absent from the installer payload is ignored so it cannot loop forever
    assert!(!engine::plugin_stale(&[("absent.exe", other.join("absent.exe"))], &mut expected, &mut on_disk));
    // a file that cannot be read is offered for repair
    fs::create_dir_all(root.join("locked.exe")).unwrap();
    assert!(engine::plugin_stale(&[("topbar.exe", root.join("locked.exe"))], &mut expected, &mut on_disk));
    // an older installer must not offer its payload as an update (#836)
    assert!(manifest::marker_outdated("v0.8.8", "v0.8.9"));
    assert!(!manifest::marker_outdated("v0.8.9", "v0.8.9"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn first_upgrade_seeds_plugins_marker_before_advancing_version_txt() {
    let root = temp_root("plugins-seed");
    let (work, home, bar) = (root.join("work"), root.join("home"), root.join("topbar"));
    fs::create_dir_all(&work).unwrap();
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&bar).unwrap();
    fs::write(home.join("version.txt"), "v0.8.9\r\n").unwrap();
    fs::write(bar.join("WinRust.exe"), b"old-self").unwrap();

    let base = "https://example.test/releases";
    let asset = winrust_common::install::stable_installer_asset().unwrap();
    let (transport, pubkey) = build_release(base, "v0.9.0", &[(asset, b"new-self")]);
    let resolve = |name: &str| if name == asset { vec![bar.join("WinRust.exe")] } else { vec![] };
    let cfg = ReleaseConfig { base, work: &work, home: &home, running_own: None, key: &pubkey, approved: None };
    check_release(&cfg, &transport, &resolve, &copy_place).unwrap();
    assert_eq!(fs::read_to_string(home.join("version.txt")).unwrap(), "v0.9.0");
    assert_eq!(fs::read_to_string(home.join("plugins.txt")).unwrap(), "v0.8.9");
    // Probe against the seeded plugin marker still offers v0.9.0 for retry.
    assert_eq!(available_version(base, &work, &pubkey, &fs::read_to_string(home.join("plugins.txt")).unwrap(), &transport).unwrap().as_deref(), Some("v0.9.0"));

    // Existing plugins.txt must never be overwritten.
    fs::write(home.join("version.txt"), "v0.8.9").unwrap();
    fs::write(home.join("plugins.txt"), "v0.8.8").unwrap();
    check_release(&cfg, &transport, &resolve, &copy_place).unwrap();
    assert_eq!(fs::read_to_string(home.join("plugins.txt")).unwrap(), "v0.8.8");

    // Failed target copy must not seed plugins.txt when version.txt does not advance.
    let (fail_transport, fail_key) = build_release(base, "v0.9.1", &[(asset, b"expected")]);
    let mut bad = FakeTransport { files: fail_transport.files, errors: HashMap::new() };
    bad.files.insert(format!("{base}/download/v0.9.1/{asset}"), b"tampered".to_vec());
    fs::write(home.join("version.txt"), "v0.9.0").unwrap();
    let _ = fs::remove_file(home.join("plugins.txt"));
    let cfg = ReleaseConfig { base, work: &work, home: &home, running_own: None, key: &fail_key, approved: None };
    assert!(check_release(&cfg, &bad, &resolve, &copy_place).is_err());
    assert_eq!(fs::read_to_string(home.join("version.txt")).unwrap(), "v0.9.0");
    assert!(!home.join("plugins.txt").exists());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn explicit_stable_restore_keeps_ed25519_mandatory() {
    let root = temp_root("restore");
    let (work, home) = (root.join("work"), root.join("home"));
    fs::create_dir_all(&work).unwrap();
    fs::create_dir_all(&home).unwrap();
    fs::write(home.join("version.txt"), "v0.8.9").unwrap();
    let target = root.join("WinRust.exe");
    fs::write(&target, b"dev-bytes").unwrap();
    let base = "https://example.test/releases";
    let asset = winrust_common::install::stable_installer_asset().unwrap();
    let (transport, key) = build_release(base, "v0.8.9", &[(asset, b"stable-bytes")]);
    let cfg = ReleaseConfig { base, work: &work, home: &home, running_own: None, key: &key, approved: Some("v0.8.9") };

    // Normal Stable check treats same version as up to date.
    let res_normal = check_release(&cfg, &transport, &|_| vec![target.clone()], &copy_place).unwrap();
    assert!(winrust_common::install::is_up_to_date(&res_normal));
    assert_eq!(fs::read(&target).unwrap(), b"dev-bytes");

    // Explicit restore with a wrong signing key is strictly refused.
    let bad_key = "0".repeat(64);
    let bad_cfg = ReleaseConfig { key: &bad_key, ..cfg };
    assert!(engine::check_release_with_restore(&bad_cfg, true, &transport, &|_| vec![target.clone()], &copy_place).is_err());
    assert_eq!(fs::read(&target).unwrap(), b"dev-bytes");

    // Explicit restore with matching owner signature and exact approved version restores Stable.
    assert!(engine::check_release_with_restore(&cfg, true, &transport, &|_| vec![target.clone()], &copy_place).is_ok());
    assert_eq!(fs::read(&target).unwrap(), b"stable-bytes");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn wait_for_next_stable_allows_equal_semver_over_dev_build_but_refuses_downgrade() {
    let root = temp_root("wait-equal");
    let (work, home) = (root.join("work"), root.join("home"));
    fs::create_dir_all(&work).unwrap();
    fs::create_dir_all(&home).unwrap();
    fs::write(home.join("version.txt"), "v0.9.0").unwrap();
    let dev = winrust_common::install::DevBuildIdentity {
        commit_sha: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
        run_id: 700, run_number: 4500, arch: winrust_common::dev_updates::Arch::X64, version: "v0.9.0".into(),
    };
    winrust_common::install::write_dev_build_in(&home, &dev).unwrap();
    let target = root.join("WinRust.exe");
    fs::write(&target, b"dev-090").unwrap();
    let base = "https://example.test/releases";
    let asset = winrust_common::install::stable_installer_asset().unwrap();
    let (transport, key) = build_release(base, "v0.9.0", &[(asset, b"stable-090")]);

    // Probe allows equal semver only when allow_equal = true.
    assert_eq!(engine::available_version_with_policy(base, &work, None, &key, "v0.9.0", false, true, "", &transport).unwrap(), None);
    assert_eq!(engine::available_version_with_policy(base, &work, None, &key, "v0.9.0", true, true, "", &transport).unwrap().as_deref(), Some("v0.9.0"));

    // Baseline v0.9.0 suppresses v0.9.0; baseline v0.8.10 allows replacing dev v0.9.0 with Stable v0.9.0.
    let cfg = ReleaseConfig { base, work: &work, home: &home, running_own: None, key: &key, approved: None };
    let skipped = engine::check_release_with_policy(&cfg, false, Some("v0.9.0"), &transport, &|_| vec![target.clone()], &copy_place).unwrap();
    assert!(winrust_common::install::is_up_to_date(&skipped));
    assert_eq!(fs::read(&target).unwrap(), b"dev-090");

    let replaced = engine::check_release_with_policy(&cfg, false, Some("v0.8.10"), &transport, &|_| vec![target.clone()], &copy_place).unwrap();
    assert!(replaced.contains(asset));
    assert_eq!(fs::read(&target).unwrap(), b"stable-090");

    // Older Stable v0.8.9 is still refused as Rollback even with a wait baseline of v0.8.8.
    let (old_transport, old_key) = build_release(base, "v0.8.9", &[(asset, b"old-089")]);
    let old_cfg = ReleaseConfig { key: &old_key, ..cfg };
    assert!(engine::check_release_with_policy(&old_cfg, false, Some("v0.8.8"), &old_transport, &|_| vec![target.clone()], &copy_place).is_err());
    assert_eq!(fs::read(&target).unwrap(), b"stable-090");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn cross_arch_manifest_is_rejected_without_advancing_version() {
    let root = temp_root("cross-arch");
    let (work, home) = (root.join("work"), root.join("home"));
    fs::create_dir_all(&work).unwrap();
    fs::create_dir_all(&home).unwrap();
    fs::write(home.join("version.txt"), "v0.9.1").unwrap();

    let other_asset = if winrust_common::install::stable_installer_asset() == Some("WinRust.exe") {
        "WinRust-arm64.exe"
    } else {
        "WinRust.exe"
    };
    let base = "https://example.test/releases";
    let (transport, key) = build_release(base, "v0.9.2", &[(other_asset, b"wrong-arch")]);
    let cfg = ReleaseConfig { base, work: &work, home: &home, running_own: None, key: &key, approved: None };
    assert!(available_version(base, &work, &key, "v0.9.1", &transport).is_err());
    assert!(check_release(&cfg, &transport, &|_| vec![], &copy_place).is_err());
    assert_eq!(fs::read_to_string(home.join("version.txt")).unwrap(), "v0.9.1");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn rollout_halt_revocation_and_snapshot_hook_control_updates_end_to_end() {
    let root = temp_root("rollout-halt-revoke");
    let (work, home, bar) = (root.join("work"), root.join("home"), root.join("topbar"));
    fs::create_dir_all(&work).unwrap();
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&bar).unwrap();
    fs::write(home.join("version.txt"), "v0.9.1").unwrap();
    fs::write(bar.join("topbar.exe"), b"v091").unwrap();

    let base = "https://example.test/releases";
    let resolve = |name: &str| if name == "topbar.exe" { vec![bar.join(name)] } else { vec![] };

    // 1. Halted release (rollout 0) is skipped in background and refused on explicit approval.
    let (halted_t, key) = build_release_with_directives(base, "v0.9.2", Some(0), &[], &[("topbar.exe", b"v092-bad")]);
    let cfg_bg = ReleaseConfig { base, work: &work, home: &home, running_own: None, key: &key, approved: None };
    let gate_bg = engine::ReleaseGateConfig { allow_restore: false, wait_baseline: None, manual: false, machine_seed: "pc-1" };
    let mut snap_calls = 0usize;
    assert_eq!(engine::available_version_with_policy(base, &work, Some(&home), &key, "v0.9.1", false, false, "pc-1", &halted_t).unwrap(), None);
    assert_eq!(engine::check_release_with_gate(&cfg_bg, &gate_bg, &halted_t, &resolve, &copy_place, &mut |_| { snap_calls += 1; Ok(()) }).unwrap(), "");
    assert_eq!(snap_calls, 0);
    assert_eq!(fs::read(bar.join("topbar.exe")).unwrap(), b"v091");
    let cfg_manual = ReleaseConfig { approved: Some("v0.9.2"), ..cfg_bg };
    let gate_manual = engine::ReleaseGateConfig { manual: true, ..gate_bg };
    assert!(engine::check_release_with_gate(&cfg_manual, &gate_manual, &halted_t, &resolve, &copy_place, &mut |_| Ok(())).is_err());

    // 2. Staged rollout gates background checks when bucket >= rollout, while allowing once rollout expands or manually checked.
    let seed = "pc-staged";
    let bucket = policy::rollout_bucket(seed, "v0.9.2");
    if bucket > 0 {
        let (staged_t, key) = build_release_with_directives(base, "v0.9.2", Some(bucket), &[], &[("topbar.exe", b"v092")]);
        let cfg = ReleaseConfig { base, work: &work, home: &home, running_own: None, key: &key, approved: None };
        let gate = engine::ReleaseGateConfig { allow_restore: false, wait_baseline: None, manual: false, machine_seed: seed };
        assert_eq!(engine::available_version_with_policy(base, &work, Some(&home), &key, "v0.9.1", false, false, seed, &staged_t).unwrap(), None);
        assert_eq!(engine::check_release_with_gate(&cfg, &gate, &staged_t, &resolve, &copy_place, &mut |_| { snap_calls += 1; Ok(()) }).unwrap(), "");
        assert_eq!(snap_calls, 0);
        assert_eq!(fs::read(bar.join("topbar.exe")).unwrap(), b"v091");
    }

    // 3. Eligible rollout invokes before_first_swap ONCE right before swapping the first binary.
    let (elig_t, key) = build_release_with_directives(base, "v0.9.2", Some(100), &[], &[("topbar.exe", b"v092")]);
    let cfg = ReleaseConfig { base, work: &work, home: &home, running_own: None, key: &key, approved: None };
    let gate = engine::ReleaseGateConfig { allow_restore: false, wait_baseline: None, manual: false, machine_seed: seed };
    engine::check_release_with_gate(&cfg, &gate, &elig_t, &resolve, &copy_place, &mut |to_v| {
        assert_eq!(to_v, "v0.9.2");
        assert_eq!(fs::read(bar.join("topbar.exe")).unwrap(), b"v091", "snapshot must run before live binary is overwritten");
        snap_calls += 1;
        Ok(())
    }).unwrap();
    assert_eq!(snap_calls, 1);
    assert_eq!(fs::read(bar.join("topbar.exe")).unwrap(), b"v092");
    assert_eq!(fs::read_to_string(home.join("version.txt")).unwrap(), "v0.9.2");

    // 4. Signed revocation of v0.9.2 on a v0.9.1 manifest authorizes moving from v0.9.2 -> v0.9.1 and persists revoked.txt.
    let (rev_t, key) = build_release_with_directives(base, "v0.9.1", Some(100), &["v0.9.2"], &[("topbar.exe", b"v091-restored")]);
    let cfg = ReleaseConfig { base, work: &work, home: &home, running_own: None, key: &key, approved: None };
    let gate = engine::ReleaseGateConfig { allow_restore: false, wait_baseline: None, manual: false, machine_seed: seed };
    assert_eq!(engine::available_version_with_policy(base, &work, Some(&home), &key, "v0.9.2", false, false, seed, &rev_t).unwrap().as_deref(), Some("v0.9.1"));
    engine::check_release_with_gate(&cfg, &gate, &rev_t, &resolve, &copy_place, &mut |_| Ok(())).unwrap();
    assert_eq!(fs::read(bar.join("topbar.exe")).unwrap(), b"v091-restored");
    assert_eq!(fs::read_to_string(home.join("version.txt")).unwrap(), "v0.9.1");
    assert_eq!(winrust_common::install::read_revoked_versions_in(&home), vec!["v0.9.2"]);

    // 5. Replaying the old unrevoked v0.9.2 manifest is now refused because v0.9.2 is recorded in local revoked.txt.
    let cfg_replay = ReleaseConfig { base, work: &work, home: &home, running_own: None, key: &key, approved: Some("v0.9.2") };
    assert!(engine::check_release_with_gate(&cfg_replay, &gate_manual, &elig_t, &resolve, &copy_place, &mut |_| Ok(())).is_err());
    assert_eq!(fs::read(bar.join("topbar.exe")).unwrap(), b"v091-restored");

    // 6. Explicit Stable restore MUST still refuse halted or locally revoked releases.
    let restore_gate = engine::ReleaseGateConfig { allow_restore: true, wait_baseline: None, manual: true, machine_seed: seed };
    assert!(engine::check_release_with_gate(&cfg_replay, &restore_gate, &elig_t, &resolve, &copy_place, &mut |_| Ok(())).is_err());
    let cfg_halted_restore = ReleaseConfig { base, work: &work, home: &home, running_own: None, key: &key, approved: Some("v0.9.2") };
    assert!(engine::check_release_with_gate(&cfg_halted_restore, &restore_gate, &halted_t, &resolve, &copy_place, &mut |_| Ok(())).is_err());

    // 7. Revocation floor uses max(recorded, running_own): stale revoked version.txt=v0.9.2 with newer
    //    non-revoked running_own=v0.9.3 MUST NOT authorize downgrading to v0.9.1.
    fs::write(home.join("version.txt"), "v0.9.2").unwrap();
    let own_v93 = [0u64, 9, 3];
    let cfg_own = ReleaseConfig { base, work: &work, home: &home, running_own: Some(&own_v93), key: &key, approved: None };
    assert!(engine::check_release_with_gate(&cfg_own, &gate_manual, &rev_t, &resolve, &copy_place, &mut |_| Ok(())).is_err());

    // 8. Policy fail-closed invariants: missing policy.sig, bad signature, or transient policy.txt error all fail closed.
    let (mut no_sig, key) = build_release_with_directives(base, "v0.9.3", Some(25), &[], &[("topbar.exe", b"v093")]);
    no_sig.files.remove(&format!("{base}/download/v0.9.3/policy.sig"));
    assert!(engine::available_version_with_policy(base, &work, Some(&home), &key, "v0.9.1", false, true, seed, &no_sig).is_err());

    let (mut bad_sig, key) = build_release_with_directives(base, "v0.9.3", Some(25), &[], &[("topbar.exe", b"v093")]);
    bad_sig.files.insert(format!("{base}/download/v0.9.3/policy.sig"), "00".repeat(64).into_bytes());
    assert!(engine::available_version_with_policy(base, &work, Some(&home), &key, "v0.9.1", false, true, seed, &bad_sig).is_err());

    let (mut net_err, key) = build_release(base, "v0.9.3", &[("topbar.exe", b"v093")]);
    net_err.errors.insert(format!("{base}/download/v0.9.3/policy.txt"), "HTTP 503".into());
    assert!(engine::available_version_with_policy(base, &work, Some(&home), &key, "v0.9.1", false, true, seed, &net_err).is_err());

    // 9. combine_health_outcome keeps both Stage 2 error and health-check rollback error.
    assert_eq!(engine::combine_health_outcome(Ok("ok".into()), Ok(())), Ok("ok".into()));
    assert_eq!(engine::combine_health_outcome(Ok("ok".into()), Err("restored".into())), Err("restored".into()));
    assert_eq!(engine::combine_health_outcome(Err("stage2".into()), Ok(())), Err("stage2".into()));
    assert_eq!(engine::combine_health_outcome(Err("stage2".into()), Err("restored".into())), Err("stage2; restored".into()));
    let _ = fs::remove_dir_all(&root);
}
