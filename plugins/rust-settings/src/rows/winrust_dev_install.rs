//! Dedicated Developer Updates section, signed/unsigned installation, and live progress polling in Settings.
use super::*;
use super::winrust_apply::{ElevatedErr, run_elevated_hidden};
use super::winrust_channel::{DEV_STATE, DevUiState, bump_epoch, current_epoch};
use super::winrust_channel_io::{begin_channel_op, channel_op_busy};
use std::path::Path;
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
use winrust_common::dev_updates::{DevBuild, DevError, dev_signing_configured, is_valid_commit_sha};
use winrust_common::install::{dev_autoupdate_enabled, dev_notify_only_enabled, installed_dev_build, plugins_refresh_pending, read_dev_progress, read_dev_update_state, self_exe};

pub(crate) fn winrust_dev_auto_on() -> Option<bool> {
    self_exe().is_file().then(dev_autoupdate_enabled)
}

pub(crate) fn winrust_dev_notify_on() -> Option<bool> {
    self_exe().is_file().then(|| !dev_signing_configured() || dev_notify_only_enabled())
}

pub(crate) fn set_dev_autoupdate(on: bool) {
    run_winrust(if on { "autoupdate dev-auto on" } else { "autoupdate dev-auto off" });
}

pub(crate) fn set_dev_notify_only(on: bool) {
    if !dev_signing_configured() {
        note(DevError::SigningKeyMissing.message());
        return;
    }
    run_winrust(if on { "autoupdate dev-notify on" } else { "autoupdate dev-notify off" });
}

pub(super) fn signed_install_args(sha: &str, run_id: u64) -> Option<String> {
    (is_valid_commit_sha(sha) && run_id > 0)
        .then(|| format!("autoupdate dev-apply {} {run_id}", sha.to_ascii_lowercase()))
}

pub(super) fn unsigned_install_args(zip: &Path, sha: &str, run_id: u64, artifact_id: u64) -> Option<String> {
    let p = zip.to_str()?.trim();
    if p.is_empty() || !is_valid_commit_sha(sha) || run_id == 0 || artifact_id == 0 { return None; }
    if p.bytes().any(|b| b == 0 || b == b'\r' || b == b'\n' || b == b'"') { return None; }
    Some(format!("autoupdate dev-install-unsigned \"{p}\" {} {run_id} {artifact_id}", sha.to_ascii_lowercase()))
}

fn spawn_elevated_dev_install(args: String, expected_sha: String, signed_verified: bool, avail: Option<DevBuild>, zip: Option<std::path::PathBuf>) {
    let exe = self_exe();
    if !exe.is_file() { return; }
    let Some(guard) = begin_channel_op() else { return };
    let ep = bump_epoch();
    let start_label = tr!("rust_settings.preparing_installation").to_string();
    *DEV_STATE.lock().unwrap() = Some(DevUiState {
        busy: true, signed_verified, available: avail.clone(), downloaded_zip: zip.clone(),
        prog_label: Some(start_label.clone()), prog_pct: 5, note: start_label, epoch: ep, ..Default::default()
    });
    ping();
    let done = Arc::new(AtomicBool::new(false));
    let done_p = done.clone();
    std::thread::spawn(move || {
        while !done_p.load(Ordering::Acquire) {
            std::thread::sleep(std::time::Duration::from_millis(250));
            if done_p.load(Ordering::Acquire) || ep != current_epoch() { break; }
            let pr = read_dev_progress();
            if pr.active {
                if let Some(st) = DEV_STATE.lock().unwrap().as_mut() {
                    st.prog_pct = pr.pct;
                    if !pr.stage.is_empty() { st.note = winrust_common::dev_updates::progress_label(&pr.stage).into(); st.prog_label = Some(st.note.clone()); }
                }
                ping();
            }
        }
    });
    std::thread::spawn(move || {
        let _guard = guard;
        let code = run_elevated_hidden(&exe, &args);
        done.store(true, Ordering::Release);
        let pr = read_dev_progress();
        let pending = plugins_refresh_pending();
        let installed_ok = !pending && installed_dev_build().is_some_and(|id| id.commit_sha.eq_ignore_ascii_case(&expected_sha));
        let next = match code {
            Ok(0) if installed_ok => DevUiState {
                prog_pct: 100, epoch: ep,
                note: tr!("rust_settings.developer_build_installed").into(),
                ..Default::default()
            },
            Err(ElevatedErr::Canceled) => DevUiState {
                is_error: true, signed_verified, available: avail, downloaded_zip: zip, epoch: ep,
                note: tr!("rust_settings.installation_canceled").into(),
                ..Default::default()
            },
            _ => DevUiState {
                is_error: true, signed_verified, available: avail, downloaded_zip: zip, epoch: ep,
                note: pr.error.map(|e| winrust_common::dev_updates::progress_label(&e).to_owned()).unwrap_or_else(|| if pending { super::winrust_channel_io::pending_note() } else { tr!("rust_settings.could_not_install_developer_build").into() }),
                ..Default::default()
            },
        };
        if ep == current_epoch() { *DEV_STATE.lock().unwrap() = Some(next); ping(); }
    });
}

pub(crate) fn install_signed_dev(sha: String, run_id: u64) {
    if !dev_signing_configured() { note(DevError::SigningKeyMissing.message()); return; }
    let Some(args) = signed_install_args(&sha, run_id) else { return };
    let Some(build) = DEV_STATE.lock().unwrap().as_ref()
        .filter(|s| s.signed_verified && !s.busy)
        .and_then(|s| s.available.clone())
        .filter(|b| b.commit_sha == sha && b.run_id == run_id) else { return };
    spawn_elevated_dev_install(args, sha, true, Some(build), None);
}

pub(crate) fn install_unsigned_dev(_hwnd: HWND) {
    let (build, zip) = {
        let g = DEV_STATE.lock().unwrap();
        let Some(s) = g.as_ref() else { return };
        if s.busy || s.signed_verified || channel_op_busy() { return; }
        let (Some(b), Some(z)) = (s.available.clone(), s.downloaded_zip.clone()) else { return };
        (b, z)
    };
    if !zip.is_file() { return; }
    // `WinRust.exe autoupdate dev-install-unsigned` enforces per-build interactive confirmation after re-verifying metadata & SHA-256.
    let Some(args) = unsigned_install_args(&zip, &build.commit_sha, build.run_id, build.artifact_id) else { return };
    spawn_elevated_dev_install(args, build.commit_sha.clone(), false, Some(build), Some(zip));
}

fn short_commit(s: &str) -> &str {
    s.get(..7).unwrap_or(s)
}

pub(super) fn developer_section_rows(dev_st: &DevUiState, pending: bool, installed_row: Row) -> Vec<Row> {
    let key_ready = dev_signing_configured();
    let saved = read_dev_update_state();
    let latest_txt = match dev_st.available.as_ref().map(DevBuild::short_sha).or_else(|| saved.commit_sha.as_deref().map(short_commit)) {
        Some(short) => format!("Commit {short}"),
        None => tr!("rust_settings.up_to_date_2").into(),
    };
    let signed_verified = key_ready && dev_st.signed_verified && dev_st.available.is_some();
    let verify_txt = if key_ready && dev_st.available.is_none() {
        "—"
    } else if signed_verified {
        tr!("rust_settings.signed_ed25519")
    } else if !key_ready {
        tr!("rust_settings.unsigned_signing_key_not_configured")
    } else {
        tr!("rust_settings.unsigned_github_actions_artifact")
    };
    let status = if pending && (dev_st.note.is_empty() || winrust_common::install::is_up_to_date(&dev_st.note)) {
        super::winrust_channel_io::pending_note()
    } else if !dev_st.note.is_empty() {
        dev_st.note.clone()
    } else {
        tr!("rust_settings.not_checked_yet_2").into()
    };
    let mut rows = vec![
        Row::Header(tr!("rust_settings.developer_updates").into()),
        installed_row,
        Row::Info(tr!("rust_settings.latest_available").into(), latest_txt),
        Row::Info(tr!("rust_settings.verification").into(), verify_txt.into()),
        Row::Info(tr!("rust_settings.status_2").into(), status),
    ];
    if let Some(lbl) = &dev_st.prog_label {
        rows.push(Row::Progress(lbl.clone(), dev_st.prog_pct));
    }
    rows.push(Row::Switch(
        tr!("rust_settings.enable_developer_channel").into(),
        super::winrust_channel::winrust_dev_channel_on, Op::WinRustDevChannel,
    ));
    let auto_row = Row::Switch(
        tr!("rust_settings.automatically_update_to_the_latest_succe").into(),
        winrust_dev_auto_on, Op::WinRustDevAuto,
    );
    let notify_row = Row::Switch(
        tr!("rust_settings.notify_only_ask_before_installing").into(),
        winrust_dev_notify_on, Op::WinRustDevNotify,
    );
    if !key_ready {
        let hint = DevError::SigningKeyMissing.message();
        rows.push(Row::Hint(Box::new(auto_row), hint.clone()));
        rows.push(Row::Hint(Box::new(notify_row), hint));
    } else {
        rows.push(auto_row);
        rows.push(notify_row);
    }
    if !dev_st.busy && !channel_op_busy() {
        if pending {
            rows.push(Row::Item(tr!("rust_settings.retry_plugin_refresh").into(), String::new(), Cmd::WinRustDevRetry));
        }
        rows.push(Row::Item(tr!("rust_settings.check_for_developer_updates").into(), String::new(), Cmd::WinRustUpdate));
        if let Some(b) = &dev_st.available {
            let short = b.short_sha();
            if signed_verified {
                rows.push(Row::Item(trf!("rust_settings.install_now_commit", short = short), String::new(), Cmd::WinRustDevInstallSigned(b.commit_sha.clone(), b.run_id)));
            } else {
                rows.push(Row::Item(trf!("rust_settings.download_latest_build_commit", short = short), String::new(), Cmd::WinRustDevDownload));
            }
            if dev_st.downloaded_zip.is_some() && !signed_verified {
                rows.push(Row::Item(trf!("rust_settings.install_anyway_unsigned_commit", short = short), String::new(), Cmd::WinRustDevInstallUnsigned));
            }
            rows.push(Row::Item(trf!("rust_settings.view_commit_on_github", short = short), String::new(), Cmd::WinRustDevOpenUrl(b.commit_url())));
        }
        if dev_st.needs_git {
            rows.push(Row::Item(tr!("rust_settings.download_git_for_windows").into(), String::new(), Cmd::WinRustDevOpenUrl(super::winrust_channel_io::GIT_DOWNLOAD_URL.into())));
        }
        if let Some(dir) = dev_st.downloaded_zip.as_deref().and_then(|p| p.parent()) {
            rows.push(Row::Item(tr!("rust_settings.open_download_folder").into(), String::new(), Cmd::WinRustDevOpenFolder(dir.to_string_lossy().into_owned())));
        }
        rows.push(Row::Item(tr!("rust_settings.return_to_stable").into(), String::new(), Cmd::WinRustDevReturnStable));
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_commit_handles_truncated_or_non_ascii_state() {
        assert_eq!(short_commit("abc"), "abc");
        assert_eq!(short_commit("123456é"), "123456é");
        assert_eq!(short_commit("0123456789"), "0123456");
    }

    #[test]
    fn install_args_validate_sha_ids_and_paths() {
        let sha = "0123456789abcdef0123456789abcdef01234567";
        assert_eq!(signed_install_args(sha, 42).as_deref(), Some("autoupdate dev-apply 0123456789abcdef0123456789abcdef01234567 42"));
        assert_eq!(signed_install_args("bad", 42), None);
        assert_eq!(signed_install_args(sha, 0), None);
        assert_eq!(unsigned_install_args(Path::new(r"C:\tmp\a.zip"), sha, 42, 7).as_deref(), Some("autoupdate dev-install-unsigned \"C:\\tmp\\a.zip\" 0123456789abcdef0123456789abcdef01234567 42 7"));
        for bad in ["", "C:\\a\"b.zip", "C:\\a\nb.zip", "C:\\a\0b.zip"] {
            assert_eq!(unsigned_install_args(Path::new(bad), sha, 42, 7), None, "{bad:?}");
        }
        assert_eq!(unsigned_install_args(Path::new(r"C:\tmp\a.zip"), sha, 0, 7), None);
        assert_eq!(unsigned_install_args(Path::new(r"C:\tmp\a.zip"), sha, 42, 0), None);
    }
}
