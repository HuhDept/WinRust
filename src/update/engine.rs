//! Release update orchestration separated from curl.exe and system paths behind `ReleaseTransport`.
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};
use winrust_common::trf;

use super::{manifest, policy, swap};
use manifest::{Manifest, ReleasePolicy, VersionAction, sha256_hex, ver, version_action, verify, verify_policy};
use policy::{GateInput, ReleaseGate, evaluate_release_gate};
use swap::swap_all;

/// Result of probing an optional release asset (such as `policy.txt`) so genuine HTTP 404
/// is cleanly distinguished from transient network/server errors regardless of locale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OptionalFetch {
    Found,
    NotFound,
}

/// Downloads a release artifact from `url` into `dst`.
pub(crate) trait ReleaseTransport {
    fn fetch(&self, url: &str, dst: &Path) -> Result<(), String>;

    /// Fetches an optional artifact; returns `Ok(OptionalFetch::NotFound)` ONLY on genuine absence (HTTP 404).
    fn fetch_optional(&self, url: &str, dst: &Path) -> Result<OptionalFetch, String> {
        match self.fetch(url, dst) {
            Ok(()) => Ok(OptionalFetch::Found),
            Err(e) if e.contains("404") || e.contains("not found") => Ok(OptionalFetch::NotFound),
            Err(e) => Err(e),
        }
    }
}

/// Inputs for a single release check run.
pub(crate) struct ReleaseConfig<'a> {
    pub base: &'a str,
    pub work: &'a Path,
    pub home: &'a Path,
    pub running_own: Option<&'a [u64]>,
    pub approved: Option<&'a str>, // manual updates must match the version shown to the user
    pub key: &'a str,
}

/// Whether an installed target should be replaced, or (for newly bundled companions) installed alongside its host plugin.
/// First renames an interrupted swap's backup into place, returning an error if recovery fails.
/// For paths in a user's profile, call inside `launch::as_user` because this can modify files.
/// Companion checks assume `resolve_targets` places each companion in the same directory as its host exe.
/// Non-NotFound read errors are surfaced so a locked file is retried rather than silently skipped.
pub(crate) fn needs_update(name: &str, t: &Path, sha: &str) -> Result<bool, String> {
    // Stage 2 can run without a sweep. A locked backup must keep the update pending:
    // treating its missing live exe as uninstalled would advance the version and skip the retry.
    swap::recover(t).map_err(|e| format!("{}: {e}", t.display()))?;
    match fs::read(t) {
        Ok(b) => Ok(sha256_hex(&b) != sha),
        // a companion that a newer release added to an installed plugin (lives in the same folder as its host exe)
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(match name {
            "oxid-settings.exe" | "rusty-lyrics.exe" => t.parent().is_some_and(|d| d.join("topbar.exe").is_file()),
            "rs-wallpaper.exe" => t.parent().is_some_and(|d| d.join("rust-settings.exe").is_file()),
            _ => false,
        }),
        Err(e) => Err(format!("{}: {e}", t.display())),
    }
}

/// Whether any file of an installed plugin is missing, unreadable, or differs from the copy this installer carries.
/// `expected` maps a payload name to its SHA-256 hex; names absent from the payload are ignored so they cannot loop.
pub(crate) fn plugin_stale(
    files: &[(&str, PathBuf)],
    expected: &mut impl FnMut(&str) -> Option<String>,
    installed_sha: &mut impl FnMut(&Path) -> Option<String>,
) -> bool {
    files.iter().any(|(name, path)| {
        expected(name).is_some_and(|sha| installed_sha(path).as_deref() != Some(sha.as_str()))
    })
}

/// Combines Stage 1 (`check_release`) and Stage 2 (`from_self`) results without dropping either message or error.
pub(crate) fn combine_outcomes(first: Result<String, String>, second: Result<String, String>) -> Result<String, String> {
    match (first, second) {
        (Ok(a), Ok(b)) => {
            if b.is_empty() {
                Ok(a)
            } else if a.is_empty() {
                Ok(b)
            } else {
                Ok(format!("{a}; {b}"))
            }
        }
        (Err(a), Ok(b)) => Err(if b.is_empty() { a } else { format!("{a}; {b}") }),
        (Ok(a), Err(b)) => Err(if a.is_empty() { b } else { format!("{a}; {b}") }),
        (Err(a), Err(b)) => Err(format!("{a}; {b}")),
    }
}

/// Combines an update outcome with post-update shell health verification so a health rollback error
/// is never dropped even when Stage 2 partially failed after restarting `topbar.exe`.
pub(crate) fn combine_health_outcome(outcome: Result<String, String>, health: Result<(), String>) -> Result<String, String> {
    match (outcome, health) {
        (Ok(m), Ok(())) => Ok(m),
        (Ok(_), Err(he)) => Err(he),
        (Err(e), Ok(())) => Err(e),
        (Err(e), Err(he)) => Err(format!("{e}; {he}")),
    }
}
/// Swaps existing targets atomically and copies any newly bundled companion target that is not yet on disk.
pub(crate) fn apply_targets(tmp: &Path, targets: &[PathBuf], place_missing: &impl Fn(&Path, &Path) -> Result<(), String>) -> Result<(), String> {
    let (existing, missing): (Vec<PathBuf>, Vec<PathBuf>) = targets.iter().cloned().partition(|t| t.exists());
    if !existing.is_empty() {
        swap_all(tmp, &existing)?;
    }
    for t in &missing {
        place_missing(tmp, t)?;
    }
    Ok(())
}

/// Puts this installer's exe at `dst`, the installed copy the update watcher may be running from. The same exe is left
/// alone: this runs after every plugin, and each swap of a running copy leaves an `.old` file.
pub(crate) fn place_own(me: &Path, dst: &Path, place_missing: &impl Fn(&Path, &Path) -> Result<(), String>) -> Result<(), String> {
    if fs::read(me).ok().zip(fs::read(dst).ok()).is_some_and(|(me, dst)| me == dst) {
        return Ok(());
    }
    apply_targets(me, &[dst.to_path_buf()], place_missing)
}

fn fetch_manifest_and_policy(
    base: &str,
    work: &Path,
    key: &str,
    transport: &impl ReleaseTransport,
) -> Result<(Manifest, ReleasePolicy), String> {
    let (txt, sig_name) = winrust_common::install::stable_manifest_names().ok_or_else(winrust_common::install::no_release_for_cpu)?;
    let (mt, ms) = (work.join(txt), work.join(sig_name));
    transport.fetch(&format!("{base}/latest/download/{txt}"), &mt)?;
    transport.fetch(&format!("{base}/latest/download/{sig_name}"), &ms)?;
    let text = fs::read(&mt).map_err(|e| e.to_string())?;
    let sig = fs::read_to_string(&ms).map_err(|e| e.to_string())?;
    let m = verify(&text, &sig, key)?;
    let own = winrust_common::install::stable_installer_asset();
    if m.files.iter().any(|(_, n)| matches!(n.as_str(), "WinRust.exe" | "WinRust-arm64.exe") && Some(n.as_str()) != own) {
        return Err("manifest targets a different CPU architecture".into());
    }
    let (pt, ps) = (work.join("policy.txt"), work.join("policy.sig"));
    let pol = match transport.fetch_optional(&format!("{base}/download/{}/policy.txt", m.version), &pt)? {
        OptionalFetch::NotFound => ReleasePolicy::default_for(m.version.clone()),
        OptionalFetch::Found => {
            transport.fetch(&format!("{base}/download/{}/policy.sig", m.version), &ps)?;
            let ptext = fs::read(&pt).map_err(|e| e.to_string())?;
            let psig = fs::read_to_string(&ps).map_err(|e| e.to_string())?;
            verify_policy(&ptext, &psig, key, &m.version)?
        }
    };
    Ok((m, pol))
}

/// Policy inputs controlling gradual rollout, revocation, wait baseline, and explicit restore.
pub(crate) struct ReleaseGateConfig<'a> {
    pub allow_restore: bool,
    pub wait_baseline: Option<&'a str>,
    pub manual: bool,
    pub machine_seed: &'a str,
}

impl Default for ReleaseGateConfig<'_> {
    fn default() -> Self {
        Self { allow_restore: false, wait_baseline: None, manual: true, machine_seed: "" }
    }
}

/// Fetches and verifies the latest signed manifest, returning its version string when eligible and newer
/// than `current_ver` (or equal when `allow_equal` is true for wait-for-next-Stable over an equal-semver dev build).
pub(crate) fn available_version_with_policy(
    base: &str,
    work: &Path,
    home: Option<&Path>,
    key: &str,
    current_ver: &str,
    allow_equal: bool,
    manual: bool,
    machine_seed: &str,
    transport: &impl ReleaseTransport,
) -> Result<Option<String>, String> {
    let (m, pol) = fetch_manifest_and_policy(base, work, key, transport)?;
    let local_revoked = match home {
        Some(h) => winrust_common::install::record_revoked_versions_in(h, &pol.revoked).unwrap_or_else(|_| winrust_common::install::read_revoked_versions_in(h)),
        None => Vec::new(),
    };
    let blocked = home.and_then(winrust_common::install::read_blocked_version_in);
    let gate = evaluate_release_gate(&GateInput {
        candidate: &m.version,
        rollout: pol.rollout,
        manifest_revoked: &pol.revoked,
        local_revoked: &local_revoked,
        installed: Some(current_ver),
        blocked_version: blocked.as_ref().map(|b| b.version.as_str()),
        manual,
        machine_seed,
    });
    match gate {
        ReleaseGate::Halted | ReleaseGate::AlreadyRevokedLocally | ReleaseGate::BlockedAfterFailure | ReleaseGate::DeferredRollout { .. } => {
            return Ok(None);
        }
        ReleaseGate::AllowRevokedDowngrade => return Ok(Some(m.version)),
        ReleaseGate::Allow => {}
    }
    let parse = |v: &str| ver(v).ok_or_else(|| trf!("installer.invalid_version", v = v));
    let (mv, cv) = (parse(&m.version)?, parse(current_ver)?);
    let ok = if allow_equal { mv >= cv } else { mv > cv };
    Ok(ok.then_some(m.version))
}

/// The read-only probe has no handle to the installer. Only an explicit Yes may enter the apply stage.
pub(crate) fn manual_update(
    probe: Result<Option<String>, String>,
    confirm: impl FnOnce(&str) -> bool,
    apply: impl FnOnce(&str) -> Result<String, String>,
) -> Result<Option<String>, String> {
    match probe? {
        Some(v) if confirm(&v) => apply(&v).map(Some),
        _ => Ok(None),
    }
}

/// Runs one signed-manifest release check and applies any outdated or companion targets;
/// `allow_restore` permits rollback/same-version ONLY for an explicitly approved Stable restore.
/// Ed25519 signature verification and per-file SHA-256 checks remain mandatory in all cases.
pub(crate) fn check_release_with_restore(
    cfg: &ReleaseConfig<'_>,
    allow_restore: bool,
    transport: &impl ReleaseTransport,
    resolve_targets: &impl Fn(&str) -> Vec<PathBuf>,
    place_missing: &impl Fn(&Path, &Path) -> Result<(), String>,
) -> Result<String, String> {
    check_release_with_policy(cfg, allow_restore, None, transport, resolve_targets, place_missing)
}

/// Same as `check_release_with_restore`, plus optional `wait_baseline` so an equal-semver Stable release can replace
/// an installed developer build once `wait_baseline` advances (without allowing downgrades).
pub(crate) fn check_release_with_policy(
    cfg: &ReleaseConfig<'_>,
    allow_restore: bool,
    wait_baseline: Option<&str>,
    transport: &impl ReleaseTransport,
    resolve_targets: &impl Fn(&str) -> Vec<PathBuf>,
    place_missing: &impl Fn(&Path, &Path) -> Result<(), String>,
) -> Result<String, String> {
    let gate = ReleaseGateConfig { allow_restore, wait_baseline, manual: true, machine_seed: "" };
    check_release_with_gate(cfg, &gate, transport, resolve_targets, place_missing, &mut |_| Ok(()))
}

/// Full signed-manifest release check with gradual rollout, signed stop/revocation, post-rollback blocking,
/// and a `before_first_swap` hook that runs once right before the first verified binary is swapped on disk.
pub(crate) fn check_release_with_gate(
    cfg: &ReleaseConfig<'_>,
    gate_cfg: &ReleaseGateConfig<'_>,
    transport: &impl ReleaseTransport,
    resolve_targets: &impl Fn(&str) -> Vec<PathBuf>,
    place_missing: &impl Fn(&Path, &Path) -> Result<(), String>,
    before_first_swap: &mut impl FnMut(&str) -> Result<(), String>,
) -> Result<String, String> {
    let (m, pol) = fetch_manifest_and_policy(cfg.base, cfg.work, cfg.key, transport)?;
    if cfg.approved.is_some_and(|v| v != m.version) {
        return Err(winrust_common::tr!("installer.release_changed_check_again").into());
    }
    let new_v = ver(&m.version).ok_or("manifest version is not like v1.2.3")?;
    let vfile = cfg.home.join("version.txt");
    let recorded_text = fs::read_to_string(&vfile).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let recorded = recorded_text.as_deref().and_then(ver);
    // Floor revocation checks on max(recorded, running_own) so a stale version.txt never authorizes downgrading
    // a newer non-revoked WinRust.exe.
    let max_installed = recorded.as_deref().max(cfg.running_own);
    let installed_text = max_installed.map(|parts| format!("v{}", parts.iter().map(u64::to_string).collect::<Vec<_>>().join(".")));
    let installed_ref = installed_text.as_deref();
    let local_revoked = winrust_common::install::record_revoked_versions_in(cfg.home, &pol.revoked)
        .unwrap_or_else(|_| winrust_common::install::read_revoked_versions_in(cfg.home));
    let blocked = winrust_common::install::read_blocked_version_in(cfg.home);
    let explicit_restore = gate_cfg.allow_restore && cfg.approved.is_some_and(|v| v == m.version);
    // Always enforce Halted / AlreadyRevokedLocally, even on explicit Stable restores.
    let revoked_downgrade = match evaluate_release_gate(&GateInput {
        candidate: &m.version,
        rollout: pol.rollout,
        manifest_revoked: &pol.revoked,
        local_revoked: &local_revoked,
        installed: installed_ref,
        blocked_version: blocked.as_ref().map(|b| b.version.as_str()),
        manual: gate_cfg.manual || cfg.approved.is_some() || explicit_restore,
        machine_seed: gate_cfg.machine_seed,
    }) {
        ReleaseGate::Halted | ReleaseGate::AlreadyRevokedLocally => {
            if cfg.approved.is_some() || explicit_restore {
                return Err(trf!("installer.release_paused_or_revoked", v = m.version));
            }
            return Ok(String::new());
        }
        ReleaseGate::BlockedAfterFailure | ReleaseGate::DeferredRollout { .. } => {
            return Ok(String::new());
        }
        ReleaseGate::AllowRevokedDowngrade => true,
        ReleaseGate::Allow => false,
    };
    if !explicit_restore && !revoked_downgrade {
        match version_action(&new_v, recorded.as_deref(), cfg.running_own) {
            VersionAction::Rollback => {
                return Err(trf!("installer.older_than_the_installed_release_refused", m.version));
            }
            VersionAction::UpToDate => {
                let wait_replaces_dev = gate_cfg.wait_baseline.is_some_and(|b| {
                    winrust_common::install::installed_dev_build_in(cfg.home).is_some()
                        && winrust_common::install::should_offer_stable_after_wait(b, &m.version)
                }) && recorded.as_deref().is_none_or(|r| new_v.as_slice() >= r)
                    && cfg.running_own.is_none_or(|r| new_v.as_slice() >= r);
                if !wait_replaces_dev {
                    return Ok(winrust_common::install::up_to_date(&m.version));
                }
            }
            VersionAction::Proceed => {}
        }
    }
    let (mut done, mut errs, mut snapshotted) = (vec![], vec![], false);
    for (sha, name) in &m.files {
        let mut stale = vec![];
        let mut read_err = false;
        for t in resolve_targets(name) {
            match needs_update(name, &t, sha) {
                Ok(true) => stale.push(t),
                Ok(false) => {}
                Err(e) => {
                    errs.push(e);
                    read_err = true;
                }
            }
        }
        if read_err || stale.is_empty() {
            continue; // failed to read an installed target, not installed, or already this version
        }
        let tmp = cfg.work.join(name);
        // GitHub turns spaces in asset names into dots
        let got = transport.fetch(&format!("{}/download/{}/{}", cfg.base, m.version, name.replace(' ', ".")), &tmp).and_then(|_| {
            let b = fs::read(&tmp).map_err(|e| e.to_string())?;
            if sha256_hex(&b) == *sha { Ok(()) } else { Err(trf!("installer.hash_does_not_match_the_manifest", name = name)) }
        });
        let applied = got.and_then(|_| {
            if !snapshotted {
                before_first_swap(&m.version)?;
                snapshotted = true;
            }
            apply_targets(&tmp, &stale, place_missing)
        });
        match applied {
            Ok(()) => done.push(name.as_str()),
            Err(e) => errs.push(e),
        }
    }
    if done.is_empty() && !errs.is_empty() {
        return Err(format!("{}: {}", m.version, errs.join("; ")));
    }
    let msg = if done.is_empty() { winrust_common::install::up_to_date(&m.version) } else { trf!("installer.updated_3", m.version, done.join(", ")) };
    if errs.is_empty() {
        // Record the previous release in plugins.txt before advancing version.txt so an interrupted first Stage 2
        // does not leave plugins.txt missing and make installed_version() report the new launcher version (#3314).
        let pfile = cfg.home.join("plugins.txt");
        if fs::read_to_string(&pfile).ok().is_none_or(|s| s.trim().is_empty())
            && let (Some(prev), Some(prev_v)) = (recorded_text.as_deref(), recorded.as_deref())
                && prev_v < new_v.as_slice() {
                    fs::write(&pfile, prev).map_err(|e| format!("{msg}; plugins.txt: {e}"))?;
                }
        fs::write(&vfile, &m.version).map_err(|e| format!("{msg}; version.txt: {e}"))?; // failed files are retried: the version is recorded only when all went through
        Ok(msg)
    } else {
        Err(format!("{msg}; {}", errs.join("; ")))
    }
}

/// Stage 2 after from_self has checked the launcher and version. Only record completion
/// when all file updates succeeded and the user-owned widget could be checked.
pub(crate) fn apply_embedded(
    work: &Path,
    own: &str,
    payload: &[(&str, &[u8])],
    targets: impl Fn(&str) -> Vec<PathBuf>,
    place_missing: &impl Fn(&Path, &Path) -> Result<(), String>,
    update_widget: impl FnOnce() -> Option<Result<bool, String>>,
    write_markers: impl FnOnce() -> Result<(), String>,
) -> Result<String, String> {
    let (mut done, mut errs) = (vec![], vec![]);
    for (name, bytes) in payload {
        let sha = sha256_hex(bytes);
        let mut stale = vec![];
        let mut read_err = false;
        for t in targets(name) {
            match needs_update(name, &t, &sha) {
                Ok(true) => stale.push(t),
                Ok(false) => {}
                Err(e) => {
                    errs.push(e);
                    read_err = true;
                }
            }
        }
        if read_err || stale.is_empty() {
            continue;
        }
        let tmp = work.join(name);
        match fs::write(&tmp, bytes).map_err(|e| format!("{name}: {e}")).and_then(|_| apply_targets(&tmp, &stale, place_missing)) {
            Ok(()) => done.push(*name),
            Err(e) => errs.push(e),
        }
    }
    let widget = update_widget();
    match &widget {
        Some(Ok(true)) => done.push("view-bar-spotify.exe"),
        Some(Err(e)) => errs.push(e.clone()),
        _ => {}
    }
    let msg = if done.is_empty() { String::new() } else { trf!("installer.updated_4", done.join(", "), own = own) };
    if errs.is_empty() {
        if widget.is_some() { // else the next run looks again
            if let Err(e) = write_markers() {
                return Err(if msg.is_empty() { e } else { format!("{msg}; {e}") });
            }
        }
        Ok(msg)
    } else if msg.is_empty() {
        Err(format!("{own}: {}", errs.join("; ")))
    } else {
        Err(format!("{msg}; {}", errs.join("; ")))
    }
}
