//! Pure developer-channel logic with no `crate::` imports so it executes as its own `[[test]]` target.
use std::{fs, path::Path};
use winrust_common::{
    dev_updates::DevBuild,
    install::{
        DevBuildIdentity, DevUpdateDecision, PendingStable, PendingStableKind, UpdateChannel,
        clear_dev_build_in, clear_pending_stable_in, compare_dev_build, dev_build_file_in,
        expected_marker_for_home, installed_dev_build_in, is_up_to_date, parse_dev_build,
        plugin_build_marker, plugins_build_file_in, plugins_refresh_pending_in,
        read_pending_stable_entry_in, read_pending_stable_in, should_offer_stable_after_wait,
        write_dev_build_in, write_pending_stable_entry_in,
    },
};

pub(crate) use winrust_common::install::plugins_refresh_pending_in as pending_in;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ManualPlacement {
    pub(crate) wrote_dev: bool,
    pub(crate) cleared_dev: bool,
    pub(crate) need_plugin_refresh: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DevProbeOutcome {
    UpToDate,
    RefreshPending(Option<DevBuildIdentity>),
    UpdateAvailable(DevBuild),
}

pub(crate) fn expected_plugin_marker(home_dir: &Path, own_ver: &str) -> String {
    expected_marker_for_home(home_dir, own_ver)
}

/// Parses compile-time embedded developer metadata (always `None` for Stable/PR/fork/local builds).
pub(crate) fn parse_embedded_dev_build(raw: Option<&str>) -> Option<DevBuildIdentity> {
    raw.and_then(parse_dev_build)
}

/// Writes `plugins.txt` and `plugins-build.txt` atomically, returning an error if either write fails.
pub(crate) fn write_plugin_markers_in(home_dir: &Path, own_ver: &str, marker: &str) -> Result<(), String> {
    fs::create_dir_all(home_dir).map_err(|e| format!("home: {e}"))?;
    let write_atomic = |tmp_name: &str, dest: std::path::PathBuf, label: &str, body: &str| -> Result<(), String> {
        let tmp = home_dir.join(tmp_name);
        fs::write(&tmp, body).map_err(|e| format!("{label}: {e}"))?;
        fs::rename(&tmp, dest).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            format!("{label}: {e}")
        })
    };
    let pid = std::process::id();
    write_atomic(&format!(".plugins-{pid}.tmp"), home_dir.join("plugins.txt"), "plugins.txt", own_ver.trim())?;
    write_atomic(&format!(".plugins-build-{pid}.tmp"), plugins_build_file_in(home_dir), "plugins-build.txt", marker.trim())
}

/// Persists or clears `dev-build.txt` only after a manual installer binary was placed at `WinRust.exe`.
/// Never touches `dev-build.txt` when installing in place (`same`) or when a newer binary is already installed.
pub(crate) fn record_manual_build_in(
    home_dir: &Path,
    same: bool,
    newer_installed: bool,
    own_ver: &str,
    embedded_dev: Option<&DevBuildIdentity>,
) -> std::io::Result<ManualPlacement> {
    if same || newer_installed {
        return Ok(ManualPlacement { wrote_dev: false, cleared_dev: false, need_plugin_refresh: false });
    }
    let had_dev = installed_dev_build_in(home_dir).is_some();
    let (wrote_dev, cleared_dev) = match embedded_dev {
        Some(id) => { write_dev_build_in(home_dir, id)?; (true, false) }
        None => { clear_dev_build_in(home_dir)?; (false, had_dev) }
    };
    let need_plugin_refresh = wrote_dev || cleared_dev || plugins_refresh_pending_in(home_dir, own_ver);
    Ok(ManualPlacement { wrote_dev, cleared_dev, need_plugin_refresh })
}

/// Evaluates whether local plugin refresh retry is pending, a newer build is available, or up to date.
/// Local plugin recovery always takes priority over `UpdateAvailable` and `UpToDate`.
pub(crate) fn evaluate_dev_probe(
    installed: Option<&DevBuildIdentity>,
    candidate: &DevBuild,
    plugins_pending: bool,
) -> DevProbeOutcome {
    if plugins_pending {
        return DevProbeOutcome::RefreshPending(installed.cloned());
    }
    match compare_dev_build(installed, candidate) {
        DevUpdateDecision::UpdateAvailable => DevProbeOutcome::UpdateAvailable(candidate.clone()),
        DevUpdateDecision::UpToDate | DevUpdateDecision::DowngradeRefused => DevProbeOutcome::UpToDate,
    }
}

/// Runs a plugin-only retry against `installed_exe` with exact args `["autoupdate", "apply"]`.
/// Never falls back to `autoupdate` (download/Stable install), and verifies markers cleared before returning `Ok`.
pub(crate) fn retry_installed_apply_in(
    current_exe: &Path,
    installed_exe: &Path,
    home_dir: &Path,
    own_ver: &str,
    mut run_apply: impl FnMut(&Path, &[&str]) -> Result<String, String>,
) -> Result<(), String> {
    let same = current_exe.canonicalize().ok().zip(installed_exe.canonicalize().ok()).is_some_and(|(a, b)| a == b);
    let target = if same { current_exe } else { installed_exe };
    if !target.is_file() {
        return Err("WinRust.exe not found".into());
    }
    run_apply(target, &["autoupdate", "apply"])?;
    if plugins_refresh_pending_in(home_dir, own_ver) {
        return Err("plugin refresh markers are still pending".into());
    }
    Ok(())
}

/// Returns true only when a Stable apply actually installed a release strictly newer than `wait_baseline`.
/// No-op, up-to-date, waiting, unsupported-CPU, and failed runs always return `false`.
pub(crate) fn did_apply_newer_stable(
    channel: UpdateChannel,
    wait_baseline: Option<&str>,
    version_before: &str,
    version_after: &str,
    swapped_self: bool,
    stage1_msg: Option<&str>,
) -> bool {
    if channel != UpdateChannel::Stable {
        return false;
    }
    let Some(baseline) = wait_baseline else {
        return false;
    };
    let Some(msg) = stage1_msg.map(str::trim).filter(|m| !m.is_empty() && !is_up_to_date(m)) else {
        return false;
    };
    let _ = msg;
    let advanced = swapped_self || version_after.trim() != version_before.trim();
    advanced && should_offer_stable_after_wait(baseline, version_after)
}

/// Runs Stage 2 for a Developer -> Stable transition using durable `pending-stable.txt` state.
/// Reads `pending-stable.txt` automatically on retries/restarts when `target_stable` is `None`.
/// Fails explicitly if `dev-build.txt` cannot be backed up or restored, persists Stable for explicit
/// `Restore` transitions before removing recovery metadata, and never clears pending state until
/// `plugins-build.txt` matches `stable:<ver>`.
pub(crate) fn run_stage2_with_dev_backup_in(
    home_dir: &Path,
    target_stable: Option<&PendingStable>,
    run_stage2: impl FnOnce() -> Result<String, String>,
    mut persist_stable_reg: impl FnMut() -> Result<(), String>,
) -> Result<String, String> {
    let Some(pending) = target_stable.cloned().or_else(|| read_pending_stable_entry_in(home_dir)) else {
        return run_stage2();
    };
    write_pending_stable_entry_in(home_dir, &pending)?;
    let dev_f = dev_build_file_in(home_dir);
    let bak_f = home_dir.join(".dev-build.restore-bak");
    let had_backup = if dev_f.is_file() {
        fs::rename(&dev_f, &bak_f).map_err(|e| format!("backup dev-build.txt: {e}"))?;
        true
    } else {
        bak_f.is_file()
    };
    let restore_if_needed = |err: String| -> String {
        if had_backup && bak_f.is_file() && !dev_f.is_file() {
            if let Err(re) = fs::rename(&bak_f, &dev_f) {
                return format!("{err}; restore dev-build.txt: {re}");
            }
        }
        err
    };
    let out = match run_stage2() {
        Ok(m) => m,
        Err(e) => return Err(restore_if_needed(e)),
    };
    let want_marker = plugin_build_marker(None, &pending.version);
    let got_marker = fs::read_to_string(plugins_build_file_in(home_dir)).map(|s| s.trim().to_string()).unwrap_or_default();
    if got_marker != want_marker {
        return Err(restore_if_needed(format!("plugins-build.txt did not reach {want_marker}")));
    }
    if pending.kind == PendingStableKind::Restore {
        if let Err(e) = persist_stable_reg() {
            return Err(restore_if_needed(format!("persist stable channel: {e}")));
        }
    }
    if bak_f.is_file() {
        fs::remove_file(&bak_f).map_err(|e| format!("remove dev backup: {e}"))?;
    }
    clear_dev_build_in(home_dir).map_err(|e| format!("dev-build.txt: {e}"))?;
    clear_pending_stable_in(home_dir)?;
    Ok(out)
}

/// Clears `dev-build.txt` and `DevWaitBaseline` only after a Stable transition actually completes.
pub(crate) fn clear_wait_after_stage2_in(
    home_dir: &Path,
    applied_stable: bool,
    channel: UpdateChannel,
    has_wait_baseline: bool,
    mut clear_wait_reg: impl FnMut(),
) {
    if applied_stable && channel == UpdateChannel::Stable && has_wait_baseline && read_pending_stable_in(home_dir).is_none() {
        let _ = clear_dev_build_in(home_dir);
        clear_wait_reg();
    }
}

/// Clears developer identity and wait baseline only after a verified Stable restore succeeds.
pub(crate) fn finalize_restore_in(
    home_dir: &Path,
    stable_ver: &str,
    combined: Result<String, String>,
    mut set_stable_reg: impl FnMut() -> Result<(), String>,
) -> Result<String, String> {
    let msg = combined?;
    let marker = format!("stable:{}", stable_ver.trim());
    write_plugin_markers_in(home_dir, stable_ver, &marker)?;
    set_stable_reg()?;
    clear_dev_build_in(home_dir).map_err(|e| format!("dev-build.txt: {e}"))?;
    clear_pending_stable_in(home_dir)?;
    Ok(msg)
}

#[cfg(test)]
#[path = "channel_logic_tests.rs"]
mod tests;
