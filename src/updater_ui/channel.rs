//! Developer update channel row, confirmation dialogs, and anonymous checks in standalone WinRust Updater.
use super::layout::*;
use crate::*;
use i18n::dev_updates::{enable_dev_spec, is_valid_commit_sha, stable_restore_spec};
use i18n::dialog::{BTN_PRIMARY, BTN_SECONDARY, ask};
use i18n::install::{UpdateChannel, installed_dev_build, update_channel};
use std::sync::{Arc, Mutex};

pub(super) fn row_dev() -> Box4 { [24.0, 232.0, UW_W - 24.0, 276.0] }
#[path = "channel_header.rs"]
mod header;
pub(super) use header::{header_ver_box, set_header_ver_box};

pub(super) fn is_allowed_url(url: &str) -> bool {
    url == "https://git-scm.com/download/win"
        || url.strip_prefix("https://github.com/HuhDept/WinRust/commit/").is_some_and(is_valid_commit_sha)
        || url.strip_prefix("https://github.com/HuhDept/WinRust/actions/runs/").is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit()))
}

pub(super) fn open_allowed_url(url: &str) {
    if is_allowed_url(url) {
        let _ = winrust_common::launch::url(url);
    }
}

pub(super) fn installed_label() -> String {
    match installed_dev_build() {
        Some(dev) => dev.display_label(),
        None => update::tracked_version(),
    }
}

pub(super) fn open_installed_commit() {
    if let Some(dev) = installed_dev_build() {
        open_allowed_url(&dev.commit_url());
    }
}

pub(super) fn retry_label() -> &'static str {
    tr!("installer.retry_refresh")
}

pub(super) fn pending_status(dev: Option<&i18n::install::DevBuildIdentity>) -> String {
    match dev {
        Some(id) => {
            let short = id.short_sha();
            trf!("installer.plugin_refresh_incomplete_for_commit_cli", short = short)
        }
        None => tr!("installer.plugin_refresh_incomplete_click_retry_re").into(),
    }
}

pub(super) fn spawn_dev_check(hwnd: HWND, st: Arc<Mutex<State>>) {
    let ep = {
        let mut s = st.lock().unwrap();
        if s.busy { return; }
        s.busy = true;
        s.has_error = false;
        s.prog_active = false;
        s.epoch = s.epoch.wrapping_add(1);
        s.status = tr!("installer.checking_for_developer_builds").into();
        s.epoch
    };
    let h = hwnd as isize;
    unsafe { InvalidateRect(hwnd, null(), 0) };
    thread::spawn(move || {
        let res = update::probe_dev_outcome();
        let saved = i18n::install::read_dev_update_state();
        let mut s = st.lock().unwrap();
        if s.epoch != ep { return; }
        s.busy = false;
        s.checked = saved.checked;
        match res {
            Ok(update::DevProbeOutcome::SignedAvailable(m)) => {
                let short = m.short_sha().to_string();
                s.dev_manifest = Some(m);
                s.dev_build = None;
                s.dev_zip = None;
                s.retry_refresh = false;
                s.latest = Some(format!("Commit {short}"));
                s.has_error = false;
                s.status = trf!("installer.signed_build_available_commit_ed25519_cl", short = short);
            }
            Ok(update::DevProbeOutcome::UpdateAvailable(b)) => {
                let short = b.short_sha().to_string();
                let zip = super::dev_panel::find_existing_zip(&b);
                s.dev_manifest = None;
                s.dev_build = Some(b);
                s.dev_zip = zip;
                s.retry_refresh = false;
                s.latest = Some(format!("Commit {short}"));
                s.has_error = false;
                s.status = trf!("installer.available_commit_unsigned_click_download", short = short);
            }
            Ok(update::DevProbeOutcome::RefreshPending(id)) => {
                s.dev_manifest = None;
                s.dev_build = None;
                s.dev_zip = None;
                s.retry_refresh = true;
                s.latest = Some(retry_label().into());
                s.has_error = true;
                s.status = pending_status(id.as_ref());
            }
            Ok(update::DevProbeOutcome::UpToDate) => {
                s.dev_manifest = None;
                s.dev_build = None;
                s.dev_zip = None;
                s.retry_refresh = false;
                s.latest = None;
                s.has_error = false;
                s.status = tr!("installer.already_on_the_latest_developer_build").into();
            }
            Err(e) => {
                let pending = i18n::install::plugins_refresh_pending();
                s.retry_refresh = pending;
                s.latest = pending.then(|| retry_label().into());
                s.has_error = true;
                s.status = if pending {
                    format!("{} ({})", pending_status(installed_dev_build().as_ref()), e.message())
                } else {
                    e.message()
                };
            }
        }
        drop(s);
        super::workers::post(h);
    });
}

pub(super) fn spawn_retry_refresh(hwnd: HWND, st: Arc<Mutex<State>>) {
    let ep = {
        let mut s = st.lock().unwrap();
        if s.busy { return; }
        s.busy = true;
        s.mutating = true;
        s.has_error = false;
        s.epoch = s.epoch.wrapping_add(1);
        s.status = tr!("installer.retrying_plugin_refresh").into();
        s.epoch
    };
    let h = hwnd as isize;
    unsafe { InvalidateRect(hwnd, null(), 0) };
    thread::spawn(move || {
        let res = update::retry_plugin_refresh();
        let pending = i18n::install::plugins_refresh_pending();
        let mut s = st.lock().unwrap();
        if s.epoch != ep { s.mutating = false; return; }
        s.busy = false;
        s.mutating = false;
        s.prev_backup = i18n::install::previous_backup_info();
        if res.is_ok() && !pending {
            s.retry_refresh = false;
            s.latest = None;
            s.has_error = false;
            s.status = tr!("installer.plugins_refreshed").into();
        } else {
            s.retry_refresh = true;
            s.latest = Some(retry_label().into());
            s.has_error = true;
            s.status = res.err().map(|e| i18n::install::friendly_update_error(&e)).unwrap_or_else(|| tr!("installer.plugin_refresh_is_still_incomplete").into());
        }
        drop(s);
        super::workers::post(h);
    });
}

fn reset_channel_state(s: &mut State, r: Result<String, String>) -> bool {
    s.epoch = s.epoch.wrapping_add(1);
    s.dev_on = update_channel() == UpdateChannel::Developer;
    s.dev_auto_on = i18n::install::dev_autoupdate_enabled();
    s.dev_notify_on = !i18n::dev_updates::dev_signing_configured() || i18n::install::dev_notify_only_enabled();
    s.dev_build = None;
    s.dev_manifest = None;
    s.dev_zip = None;
    s.prev_backup = i18n::install::previous_backup_info();
    let pending = i18n::install::plugins_refresh_pending();
    s.retry_refresh = pending;
    if pending {
        s.latest = Some(retry_label().into());
        s.has_error = true;
        s.status = match r {
            Ok(_) => pending_status(installed_dev_build().as_ref()),
            Err(e) => format!("{} ({})", pending_status(installed_dev_build().as_ref()), i18n::install::friendly_update_error(&e)),
        };
    } else {
        s.latest = None;
        s.has_error = r.is_err();
        s.status = match r { Ok(m) => m, Err(e) => i18n::install::friendly_update_error(&e) };
    }
    pending
}

fn try_begin_channel_op(busy: &mut bool, epoch: &mut u64) -> Option<u64> {
    if *busy { return None; }
    *busy = true;
    *epoch = epoch.wrapping_add(1);
    Some(*epoch)
}

pub(super) fn handle_dev_toggle(hwnd: HWND, st: Arc<Mutex<State>>) {
    if st.lock().unwrap().busy { return; }
    let currently_dev = update_channel() == UpdateChannel::Developer;
    if !currently_dev {
        if ask(hwnd, &enable_dev_spec()) != BTN_PRIMARY { return; }
        let r = update::set_channel(UpdateChannel::Developer);
        let mut s = st.lock().unwrap();
        let pending = reset_channel_state(&mut s, r);
        let ok = s.dev_on;
        drop(s);
        unsafe { InvalidateRect(hwnd, null(), 0) };
        if ok && !pending { spawn_dev_check(hwnd, st); }
        return;
    }
    if installed_dev_build().is_none() {
        let r = update::set_channel(UpdateChannel::Stable);
        let mut s = st.lock().unwrap();
        reset_channel_state(&mut s, r);
        drop(s);
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return;
    }
    let (ep, prev_status, prev_err) = {
        let mut guard = st.lock().unwrap();
        let s = &mut *guard;
        let Some(ep) = try_begin_channel_op(&mut s.busy, &mut s.epoch) else { return };
        let prev = (s.status.clone(), s.has_error);
        s.has_error = false;
        s.prog_active = false;
        s.status = tr!("installer.resolving_latest_stable_release").into();
        (ep, prev.0, prev.1)
    };
    let h = hwnd as isize;
    unsafe { InvalidateRect(hwnd, null(), 0) };
    thread::spawn(move || {
        let stable_ver = match update::probe_stable_version_readonly() {
            Ok(v) => v,
            Err(e) => {
                let mut s = st.lock().unwrap();
                if s.epoch == ep {
                    s.busy = false;
                    s.has_error = true;
                    s.status = e;
                }
                drop(s);
                super::workers::post(h);
                return;
            }
        };
        let res = match ask_on_ui(h as HWND, stable_restore_spec(&stable_ver)) {
            BTN_PRIMARY => {
                {
                    let mut s = st.lock().unwrap();
                    if s.epoch == ep {
                        s.mutating = true;
                        s.prog_active = true;
                        s.prog_pct = 15;
                        s.prog_label = trf!("installer.restoring_stable", stable_ver = stable_ver);
                        s.status = s.prog_label.clone();
                    }
                }
                super::workers::post(h);
                update::return_to_stable(&stable_ver)
            }
            BTN_SECONDARY => {
                { let mut s = st.lock().unwrap(); if s.epoch == ep { s.mutating = true; } }
                update::wait_for_next_stable(&stable_ver)
            }
            _ => {
                let mut s = st.lock().unwrap();
                if s.epoch == ep {
                    s.busy = false;
                    s.mutating = false;
                    s.prog_active = false;
                    s.has_error = prev_err;
                    s.status = prev_status;
                }
                drop(s);
                super::workers::post(h);
                return;
            }
        };
        let mut s = st.lock().unwrap();
        if s.epoch == ep {
            s.busy = false;
            s.mutating = false;
            s.prog_active = false;
            reset_channel_state(&mut s, res);
        } else {
            s.mutating = false;
        }
        drop(s);
        super::workers::post(h);
    });
}
