//! Dedicated Developer Updates panel, toggles, signed/unsigned install, and de-elevated `winrust-dev-dl` launch for WinRust Updater.
use super::layout::*;
use crate::*;
use i18n::dev_updates::{DevBuild, DevError, DevManifest, dev_signing_configured, unsigned_install_spec};
use i18n::dialog::BTN_PRIMARY;
use i18n::install::{
    desktop_dev_downloads_dir, dev_autoupdate_enabled, dev_dl_exe, dev_notify_only_enabled,
    installed_dev_build, plugins_refresh_pending, read_dev_progress, stale_components,
};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}};

pub(super) fn row_dev_ch() -> Box4 { [24.0, 128.0, UW_W - 24.0, 164.0] }
pub(super) fn row_dev_auto() -> Box4 { [24.0, 168.0, UW_W - 24.0, 204.0] }
pub(super) fn row_dev_notify() -> Box4 { [24.0, 208.0, UW_W - 24.0, 244.0] }
pub(super) fn btn_dev_commit() -> Box4 { [24.0, 250.0, 180.0, 278.0] }
pub(super) fn btn_dev_folder() -> Box4 { [188.0, 250.0, 344.0, 278.0] }
pub(super) fn btn_dev_stable() -> Box4 { [352.0, 250.0, UW_W - 24.0, 278.0] }

pub(super) fn hit_dev(lx: f32, ly: f32, prog_active: bool) -> Option<usize> {
    let inside = |b: Box4| lx >= b[0] && lx < b[2] && ly >= b[1] && ly < b[3];
    if inside(row_dev_ch()) || (!prog_active && inside(btn_dev_stable())) { return Some(ID_DEV); }
    if inside(row_dev_auto()) { return Some(ID_DEV_AUTO); }
    if inside(row_dev_notify()) { return Some(ID_DEV_NOTIFY); }
    if !prog_active && inside(btn_dev_commit()) { return Some(ID_DEV_COMMIT); }
    if !prog_active && inside(btn_dev_folder()) { return Some(ID_DEV_FOLDER); }
    None
}

pub(super) fn primary_button(s: &State) -> (bool, &'static str) {
    if s.retry_refresh {
        return (!s.busy, super::channel::retry_label());
    }
    if s.dev_manifest.is_some() {
        return (!s.busy, tr!("installer.install_now"));
    }
    if s.dev_build.is_some() && s.dev_zip.is_some() {
        return (!s.busy, tr!("installer.install_anyway"));
    }
    if s.dev_build.is_some() {
        return (!s.busy, tr!("installer.download"));
    }
    (false, tr!("installer.install_3"))
}

#[path = "dev_download.rs"]
mod download;
pub(super) use download::find_existing_zip;
use download::read_helper_status;

pub(super) unsafe fn paint_dev_rows(
    g: *mut GpGraphics,
    dc: HDC,
    s: &State,
    round_box: unsafe fn(*mut GpGraphics, Box4, f32, u32, u32),
    round_fill: unsafe fn(*mut GpGraphics, Box4, f32, u32),
    draw_txt: unsafe fn(HDC, &str, Box4, f32, i32, u32, u32),
) {
    let key_ready = dev_signing_configured();
    let toggle = |b: Box4, id: usize, title: &str, sub: &str, on: bool| {
        let bg = if s.hover == Some(id) { lerp(PANEL, TEXT, 0.04) } else { PANEL };
        round_box(g, b, 6.0, bg, BORDER);
        draw_txt(dc, title, [36.0, b[1] + 2.0, UW_W - 92.0, b[1] + 19.0], 12.2, 600, TEXT, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
        draw_txt(dc, sub, [36.0, b[1] + 17.0, UW_W - 92.0, b[1] + 34.0], 10.6, 400, DIM, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
        let tr = [UW_W - 76.0, b[1] + 9.0, UW_W - 36.0, b[1] + 27.0];
        round_box(g, tr, 9.0, if on { ACCENT } else { rgb(70, 70, 70) }, if on { ACCENT } else { BORDER });
        let kx = if on { tr[2] - 11.0 } else { tr[0] + 11.0 };
        round_fill(g, [kx - 6.0, tr[1] + 3.0, kx + 6.0, tr[1] + 15.0], 6.0, TEXT);
    };
    let verify = if s.dev_manifest.is_some() {
        tr!("installer.signed_ed25519")
    } else if !key_ready {
        tr!("installer.unsigned_signing_key_not_configured")
    } else {
        tr!("installer.unsigned_github_actions_artifact")
    };
    toggle(row_dev_ch(), ID_DEV, tr!("installer.enable_developer_channel"), verify, s.dev_on);
    let auto_sub = if key_ready {
        tr!("installer.at_boot_and_hourly_when_online")
    } else {
        tr!("installer.discovery_alerts_only_signing_key_missin")
    };
    toggle(row_dev_auto(), ID_DEV_AUTO, tr!("installer.auto_update_to_latest_commit"), auto_sub, s.dev_auto_on);
    let notify_sub = if key_ready {
        tr!("installer.ask_before_installing")
    } else {
        tr!("installer.locked_on_unattended_install_disabled")
    };
    toggle(row_dev_notify(), ID_DEV_NOTIFY, tr!("installer.notify_only"), notify_sub, !key_ready || s.dev_notify_on);
    if !s.prog_active {
        let has_commit = s.dev_manifest.is_some() || s.dev_build.is_some();
        let has_zip = s.dev_zip.is_some();
        let chip = |b: Box4, id: usize, label: &str, on: bool| {
            let bg = if !on { rgb(44, 44, 44) } else if s.hover == Some(id) { lerp(PANEL, TEXT, 0.08) } else { PANEL };
            round_box(g, b, 5.0, bg, BORDER);
            draw_txt(dc, label, b, 11.0, 600, if on { TEXT } else { DIM }, DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
        };
        chip(btn_dev_commit(), ID_DEV_COMMIT, tr!("installer.view_commit"), has_commit);
        chip(btn_dev_folder(), ID_DEV_FOLDER, tr!("installer.open_folder"), has_zip);
        chip(btn_dev_stable(), ID_DEV, tr!("installer.return_to_stable"), true);
    }
}

pub(super) fn handle_dev_pref(hwnd: HWND, st: Arc<Mutex<State>>, auto: bool) {
    if st.lock().unwrap().busy { return; }
    if !auto && !dev_signing_configured() {
        let mut s = st.lock().unwrap();
        s.status = DevError::SigningKeyMissing.message();
        s.has_error = true;
        drop(s);
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return;
    }
    let res = if auto { update::set_dev_autoupdate(!dev_autoupdate_enabled()) } else { update::set_dev_notify_only(!dev_notify_only_enabled()) };
    let mut s = st.lock().unwrap();
    s.dev_auto_on = dev_autoupdate_enabled();
    s.dev_notify_on = !dev_signing_configured() || dev_notify_only_enabled();
    s.has_error = res.is_err();
    s.status = match res { Ok(m) => m, Err(e) => e };
    drop(s);
    unsafe { InvalidateRect(hwnd, null(), 0) };
}

pub(super) fn handle_dev_link(st: Arc<Mutex<State>>, folder: bool) {
    let s = st.lock().unwrap();
    if folder {
        let pair = s.dev_build.clone().zip(s.dev_zip.clone());
        drop(s);
        if let Some((build, zip)) = pair { download::open_folder(&build, &zip); }
        return;
    }
    let url = s.dev_manifest.as_ref().map(DevManifest::commit_url).or_else(|| s.dev_build.as_ref().map(DevBuild::commit_url));
    drop(s);
    if let Some(u) = url { super::channel::open_allowed_url(&u); }
}

pub(super) fn handle_dev_primary(hwnd: HWND, st: Arc<Mutex<State>>) {
    let (m, b, zip) = { let s = st.lock().unwrap(); (s.dev_manifest.clone(), s.dev_build.clone(), s.dev_zip.clone()) };
    if let Some(m) = m {
        spawn_install_dev(hwnd, st, m.commit_sha.clone(), move || update::install_signed_dev(&m.commit_sha, m.run_id, false));
    } else if let (Some(b), Some(zip)) = (b.clone(), zip) {
        let h = hwnd as isize;
        spawn_install_dev(hwnd, st, b.commit_sha.clone(), move || {
            update::install_unsigned_dev_with_consent(&zip, &b.commit_sha, b.run_id, b.artifact_id, move |vb| {
                let s = vb.sha256.get(..12).unwrap_or(&vb.sha256);
                ask_on_ui(h as HWND, unsigned_install_spec(vb.short_sha(), vb.run_number, s)) == BTN_PRIMARY
            })
        });
    } else if let Some(b) = b {
        spawn_dev_download(hwnd, st, b);
    }
}

fn spawn_dev_download(hwnd: HWND, st: Arc<Mutex<State>>, b: DevBuild) {
    update::sync_dev_dl_helper();
    let helper = dev_dl_exe();
    if !helper.is_file() {
        let mut s = st.lock().unwrap();
        s.has_error = true;
        s.status = tr!("installer.helper_winrust_dev_dl_exe_not_found").into();
        drop(s);
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return;
    }
    let dir = desktop_dev_downloads_dir();
    download::clear_status(&dir);
    let rid = b.run_id.to_string();
    let aid = b.artifact_id.to_string();
    let ep = {
        let mut s = st.lock().unwrap();
        if s.busy { return; }
        s.busy = true;
        s.has_error = false;
        s.epoch = s.epoch.wrapping_add(1);
        s.status = tr!("installer.downloading_via_unelevated_gcm_helper").into();
        s.epoch
    };
    if !winrust_common::launch::executable_args(&helper, &["--dev-download", &rid, &aid]) {
        let mut s = st.lock().unwrap();
        s.busy = false;
        s.has_error = true;
        s.status = tr!("installer.could_not_start_unelevated_download_help").into();
        drop(s);
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return;
    }
    let h = hwnd as isize;
    unsafe { InvalidateRect(hwnd, null(), 0) };
    thread::spawn(move || {
        let mut final_res: Option<(bool, Option<PathBuf>, Option<String>)> = None;
        for _ in 0..360 {
            thread::sleep(std::time::Duration::from_millis(500));
            if st.lock().unwrap().epoch != ep { return; }
            if let Some(r) = read_helper_status(&dir, &b) {
                final_res = Some(r);
                break;
            }
        }
        let mut s = st.lock().unwrap();
        if s.epoch != ep { return; }
        s.busy = false;
        match final_res {
            Some((true, Some(zip), _)) => {
                s.dev_zip = Some(zip);
                s.has_error = false;
                s.status = tr!("installer.archive_verified_click_install_anyway_to").into();
            }
            Some((_, _, Some(err))) => { s.has_error = true; s.status = i18n::dev_updates::progress_label(&err).into(); }
            _ => {
                s.has_error = true;
                s.status = tr!("installer.download_helper_timed_out_or_did_not_fin").into();
            }
        }
        drop(s);
        super::workers::post(h);
    });
}

fn spawn_install_dev(hwnd: HWND, st: Arc<Mutex<State>>, expected_sha: String, run: impl FnOnce() -> Result<String, String> + Send + 'static) {
    let ep = {
        let mut s = st.lock().unwrap();
        if s.busy { return; }
        s.busy = true;
        s.mutating = true;
        s.has_error = false;
        s.prog_active = true;
        s.prog_pct = 5;
        s.prog_label = tr!("installer.installing_developer_build").into();
        s.status = s.prog_label.clone();
        s.epoch = s.epoch.wrapping_add(1);
        s.epoch
    };
    let h = hwnd as isize;
    unsafe { InvalidateRect(hwnd, null(), 0) };
    let done = Arc::new(AtomicBool::new(false));
    let done_p = done.clone();
    let st_p = st.clone();
    thread::spawn(move || {
        while !done_p.load(Ordering::Acquire) {
            thread::sleep(std::time::Duration::from_millis(250));
            if done_p.load(Ordering::Acquire) { break; }
            let pr = read_dev_progress();
            if pr.active {
                let mut s = st_p.lock().unwrap();
                if s.epoch == ep { s.prog_pct = pr.pct; if !pr.stage.is_empty() { s.prog_label = i18n::dev_updates::progress_label(&pr.stage).into(); } }
                drop(s);
                super::workers::post(h);
            }
        }
    });
    thread::spawn(move || {
        let res = run();
        done.store(true, Ordering::Release);
        let pending = plugins_refresh_pending();
        let ok_id = !pending && installed_dev_build().is_some_and(|id| id.commit_sha.eq_ignore_ascii_case(&expected_sha));
        let comps = i18n::install::installed_components();
        let stale = stale_components(&comps);
        let mut s = st.lock().unwrap();
        s.busy = false;
        s.mutating = false;
        s.prog_active = false;
        s.components = comps;
        s.prev_backup = i18n::install::previous_backup_info();
        super::workers::apply_restart_state(&mut s, stale);
        s.retry_refresh = pending;
        match res {
            Ok(m) if ok_id => { s.has_error = false; s.dev_build = None; s.dev_manifest = None; s.dev_zip = None; s.latest = None; s.status = m; }
            Ok(m) => { s.has_error = true; s.latest = pending.then(|| super::channel::retry_label().into()); s.status = m; }
            Err(e) => { s.has_error = true; if pending { s.latest = Some(super::channel::retry_label().into()); } s.status = e; }
        }
        drop(s);
        super::workers::post(h);
    });
}
