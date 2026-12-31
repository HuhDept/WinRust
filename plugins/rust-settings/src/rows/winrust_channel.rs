//! Developer update channel UI state, dialogs, anonymous checks, and unelevated GCM downloads in WinRust Settings.
use super::*;
use super::winrust_apply::{ElevatedErr, run_elevated_hidden};
use super::winrust_channel_io::{GIT_DOWNLOAD_URL, ask_settings, ask_settings_from_worker, begin_channel_op, channel_op_busy, resolve_latest_stable_readonly};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use winrust_common::dev_updates::{Arch, AuthMode, DevBuild, DevError, SystemCmdRunner, WinHttpClient, discover_latest, download_and_verify, enable_dev_spec, gcm_missing_spec, gcm_signin_spec, request_token, stable_restore_spec};
use winrust_common::dialog::{BTN_PRIMARY, BTN_SECONDARY};
use winrust_common::install::{DevUpdateDecision, UpdateChannel, compare_dev_build, dev_downloads_dir, installed_dev_build, plugins_refresh_pending, read_dev_update_state, update_channel, write_dev_update_state};

#[derive(Clone, Default)]
pub(super) struct DevUiState {
    pub(super) busy: bool,
    pub(super) is_error: bool,
    pub(super) needs_git: bool,
    pub(super) signed_verified: bool,
    pub(super) available: Option<DevBuild>,
    pub(super) downloaded_zip: Option<PathBuf>,
    pub(super) prog_label: Option<String>,
    pub(super) prog_pct: u8,
    pub(super) note: String,
    pub(super) epoch: u64,
}

pub(super) static DEV_STATE: std::sync::Mutex<Option<DevUiState>> = std::sync::Mutex::new(None);
static DEV_EPOCH: AtomicU64 = AtomicU64::new(1);

pub(super) fn bump_epoch() -> u64 { DEV_EPOCH.fetch_add(1, Ordering::AcqRel) + 1 }
pub(super) fn current_epoch() -> u64 { DEV_EPOCH.load(Ordering::Acquire) }
fn now_secs() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) }

pub(super) fn current_dev_ui() -> DevUiState {
    if let Some(st) = DEV_STATE.lock().unwrap().clone() {
        return st;
    }
    let saved = read_dev_update_state();
    let note = if let Some(short) = saved.note.strip_prefix("Commit ").and_then(|s| s.strip_suffix(" available")) {
        trf!("rust_settings.available_commit", short = short)
    } else {
        winrust_common::dev_updates::progress_label(&saved.note).to_owned()
    };
    DevUiState { note, ..Default::default() }
}

pub(super) fn invalidate_dev_state() {
    bump_epoch();
    *DEV_STATE.lock().unwrap() = None;
}

/// Checks `busy` BEFORE bumping `epoch` so rapid clicks never invalidate an active worker.
fn begin_dev_check(slot: &mut Option<DevUiState>, epoch: &AtomicU64) -> Option<u64> {
    if slot.as_ref().is_some_and(|s| s.busy) { return None; }
    let ep = epoch.fetch_add(1, Ordering::AcqRel) + 1;
    *slot = Some(DevUiState { busy: true, epoch: ep, note: tr!("rust_settings.checking_for_developer_builds").into(), ..Default::default() });
    Some(ep)
}

pub(super) fn winrust_dev_channel_on() -> Option<bool> {
    winrust_common::install::self_exe().is_file().then(|| update_channel() == UpdateChannel::Developer)
}

pub(crate) fn handle_dev_notice() {
    use winrust_common::install::DevLaunchPlan;
    match winrust_common::install::resolve_dev_action(update_channel(), plugins_refresh_pending()) {
        DevLaunchPlan::OpenDevRecovery => {
            *DEV_STATE.lock().unwrap() = Some(DevUiState { is_error: true, epoch: bump_epoch(), note: super::winrust_channel_io::pending_note(), ..Default::default() });
            ping();
        }
        DevLaunchPlan::OpenDevCheck => check_dev_builds_anon(),
        DevLaunchPlan::OpenStableUpdates => note(super::winrust_channel_io::stale_notice_note()),
    }
}

pub(crate) fn check_dev_builds_anon() {
    if channel_op_busy() { return; }
    let ep = {
        let mut g = DEV_STATE.lock().unwrap();
        let Some(ep) = begin_dev_check(&mut g, &DEV_EPOCH) else { return };
        ep
    };
    ping();
    std::thread::spawn(move || {
        let Some(arch) = Arch::current() else {
            finish_dev_check(ep, Err(DevError::UnsupportedArch), None);
            return;
        };
        let res = match winrust_common::dev_updates::probe_signed_dev(arch) {
            Ok(Some(m)) => Ok((DevBuild {
                run_id: m.run_id, run_number: m.run_number, arch: m.arch, download_url: m.asset_url(),
                commit_sha: m.commit_sha, artifact_id: 0, artifact_name: m.asset_name,
                size_bytes: 0, sha256: m.sha256, expires_at: None,
            }, true)),
            Ok(None) => discover_latest(arch, &WinHttpClient).map(|b| (b, false)),
            Err(e) => Err(DevError::InvalidResponse(e)),
        };
        let installed = installed_dev_build();
        finish_dev_check(ep, res, installed);
    });
}

fn finish_dev_check(ep: u64, res: Result<(DevBuild, bool), DevError>, installed: Option<winrust_common::install::DevBuildIdentity>) {
    if ep != current_epoch() {
        return; // discard stale result from a previous channel
    }
    let next = match res {
        Ok((b, signed_verified)) => match compare_dev_build(installed.as_ref(), &b) {
            DevUpdateDecision::UpdateAvailable => {
                let short = b.short_sha().to_string();
                let _ = winrust_common::install::write_dev_update_state_signed(now_secs(), Some(&b), signed_verified, &format!("Commit {short} available"));
                DevUiState {
                    available: Some(b), signed_verified,
                    epoch: ep,
                    note: trf!("rust_settings.available_commit", short = short),
                    ..Default::default()
                }
            }
            DevUpdateDecision::UpToDate | DevUpdateDecision::DowngradeRefused => {
                if plugins_refresh_pending() {
                    let _ = write_dev_update_state(now_secs(), None, "Plugin refresh pending");
                    DevUiState { is_error: true, epoch: ep, note: super::winrust_channel_io::pending_note(), ..Default::default() }
                } else {
                    let _ = write_dev_update_state(now_secs(), None, "Up to date");
                    DevUiState { epoch: ep, note: tr!("rust_settings.already_on_the_latest_developer_build").into(), ..Default::default() }
                }
            }
        },
        Err(e) => {
            let msg = e.message();
            let _ = write_dev_update_state(now_secs(), None, &msg);
            DevUiState { is_error: true, needs_git: matches!(e, DevError::GitMissing | DevError::GcmMissing), epoch: ep, note: msg, ..Default::default() }
        }
    };
    *DEV_STATE.lock().unwrap() = Some(next);
    ping();
}

pub(crate) fn download_dev_build(hwnd: HWND) {
    let Some(_guard) = begin_channel_op() else { return };
    let build = {
        let mut g = DEV_STATE.lock().unwrap();
        let Some(st) = g.as_mut() else { return };
        if st.busy || st.signed_verified { return; }
        let Some(b) = st.available.clone() else { return };
        st.busy = true;
        st.is_error = false;
        st.needs_git = false;
        st.note = tr!("rust_settings.checking_github_sign_in_gcm").into();
        b
    };
    let ep = bump_epoch();
    if let Some(st) = DEV_STATE.lock().unwrap().as_mut() { st.epoch = ep; }
    ping();
    let h = hwnd as isize;
    std::thread::spawn(move || {
        let _guard = _guard;
        let runner = SystemCmdRunner;
        let tok = match request_token(AuthMode::ExistingOnly, &runner) {
            Ok(t) => Ok(t),
            Err(DevError::AuthRequired) => {
                if ask_settings_from_worker(h as HWND, gcm_signin_spec()) == BTN_PRIMARY {
                    request_token(AuthMode::AllowInteractive, &runner)
                } else {
                    Err(DevError::AuthCancelled)
                }
            }
            Err(e) => Err(e),
        };
        let next = match tok {
            Ok(token) => {
                if ep == current_epoch() {
                    if let Some(st) = DEV_STATE.lock().unwrap().as_mut() {
                        st.note = tr!("rust_settings.downloading_and_verifying_archive_sha_25").into();
                    }
                    ping();
                }
                match download_and_verify(&build, &dev_downloads_dir(), &WinHttpClient, &token) {
                    Ok(art) => DevUiState {
                        available: Some(build),
                        downloaded_zip: Some(art.zip_path),
                        epoch: ep,
                        note: tr!("rust_settings.archive_verified_sha_256_click_install_a").into(),
                        ..Default::default()
                    },
                    Err(e) => DevUiState { is_error: true, available: Some(build), epoch: ep, note: e.message(), ..Default::default() },
                }
            }
            Err(e) => {
                if matches!(e, DevError::GitMissing | DevError::GcmMissing)
                    && ask_settings_from_worker(h as HWND, gcm_missing_spec(matches!(e, DevError::GitMissing))) == BTN_PRIMARY
                {
                    super::winrust_channel_io::open_dev_url(GIT_DOWNLOAD_URL);
                }
                DevUiState {
                    is_error: !matches!(e, DevError::AuthCancelled),
                    needs_git: matches!(e, DevError::GitMissing | DevError::GcmMissing),
                    available: Some(build),
                    epoch: ep,
                    note: e.message(),
                    ..Default::default()
                }
            },
        };
        if ep == current_epoch() {
            *DEV_STATE.lock().unwrap() = Some(next);
            ping();
        }
    });
}

pub(crate) fn toggle_dev_channel(hwnd: HWND) {
    let exe = winrust_common::install::self_exe();
    if !exe.is_file() { return; }
    let Some(guard) = begin_channel_op() else { return };
    if update_channel() != UpdateChannel::Developer {
        if ask_settings(hwnd, &enable_dev_spec()) != BTN_PRIMARY { return; }
        super::winrust_updates::clear_wr_check();
        invalidate_dev_state();
        std::thread::spawn(move || {
            let ok = matches!(run_elevated_hidden(&exe, "autoupdate channel dev"), Ok(0));
            drop(guard);
            if ok { check_dev_builds_anon(); }
            ping();
        });
        return;
    }
    if installed_dev_build().is_none() {
        super::winrust_updates::clear_wr_check();
        invalidate_dev_state();
        std::thread::spawn(move || { let _guard = guard; let _ = run_elevated_hidden(&exe, "autoupdate channel stable"); ping(); });
        return;
    }
    let h = hwnd as isize;
    std::thread::spawn(move || {
        let _guard = guard;
        let stable_ver = match resolve_latest_stable_readonly() {
            Ok(v) => v,
            Err(e) => { *DEV_STATE.lock().unwrap() = Some(DevUiState { is_error: true, epoch: current_epoch(), note: e, ..Default::default() }); ping(); return; }
        };
        let args = match ask_settings_from_worker(h as HWND, stable_restore_spec(&stable_ver)) {
            BTN_PRIMARY => format!("autoupdate return-stable {stable_ver}"),
            BTN_SECONDARY => format!("autoupdate channel wait-stable {stable_ver}"),
            _ => return,
        };
        super::winrust_updates::clear_wr_check();
        let ep = bump_epoch();
        *DEV_STATE.lock().unwrap() = Some(DevUiState { busy: true, epoch: ep, note: tr!("rust_settings.switching_channel").into(), ..Default::default() });
        ping();
        let res = run_elevated_hidden(&exe, &args);
        let next = match res {
            Ok(0) => DevUiState { epoch: ep, note: tr!("rust_settings.channel_updated").into(), ..Default::default() },
            Err(ElevatedErr::Canceled) => DevUiState { epoch: ep, note: tr!("rust_settings.channel_change_canceled").into(), ..Default::default() },
            _ => DevUiState { is_error: true, epoch: ep, note: tr!("rust_settings.could_not_switch_update_channel").into(), ..Default::default() },
        };
        *DEV_STATE.lock().unwrap() = Some(next);
        ping();
    });
}

pub(crate) fn retry_dev_plugin_refresh() {
    let exe = winrust_common::install::self_exe();
    if !exe.is_file() { return; }
    let Some(guard) = begin_channel_op() else { return };
    if DEV_STATE.lock().unwrap().as_ref().is_some_and(|s| s.busy) { return; }
    let has_pending_stable = winrust_common::install::read_pending_stable_entry_in(&winrust_common::install::home()).is_some();
    let me = std::env::current_exe().ok();
    let ep = bump_epoch();
    *DEV_STATE.lock().unwrap() = Some(DevUiState { busy: true, epoch: ep, note: tr!("rust_settings.retrying_plugin_refresh").into(), ..Default::default() });
    ping();
    std::thread::spawn(move || {
        let _guard = guard;
        let res = match me.as_deref() {
            Some(cur) => {
                let (target, args) = super::winrust_channel_io::retry_elevation_target(&exe, cur, has_pending_stable);
                run_elevated_hidden(target, args)
            }
            None if !has_pending_stable => run_elevated_hidden(&exe, "autoupdate apply"),
            None => Err(ElevatedErr::Failed),
        };
        let next = match (res, plugins_refresh_pending()) {
            (Ok(0), false) => {
                let _ = write_dev_update_state(now_secs(), None, "Up to date");
                DevUiState { epoch: ep, note: tr!("rust_settings.plugins_refreshed").into(), ..Default::default() }
            }
            (Err(ElevatedErr::Canceled), _) => DevUiState { is_error: true, epoch: ep, note: tr!("rust_settings.retry_canceled_plugin_refresh_is_still_i").into(), ..Default::default() },
            _ => DevUiState { is_error: true, epoch: ep, note: tr!("rust_settings.plugin_refresh_is_still_incomplete_retry").into(), ..Default::default() },
        };
        if ep == current_epoch() { *DEV_STATE.lock().unwrap() = Some(next); ping(); }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rapid_repeated_dev_checks_do_not_invalidate_active_worker() {
        let mut slot = None;
        let epoch = AtomicU64::new(1);
        let ep1 = begin_dev_check(&mut slot, &epoch).expect("first starts");
        assert_eq!(begin_dev_check(&mut slot, &epoch), None, "second ignored while busy");
        assert_eq!(epoch.load(Ordering::Acquire), ep1, "epoch must not advance while busy");
        assert_eq!(slot.as_ref().map(|s| (s.busy, s.epoch)), Some((true, ep1)));
    }
}
